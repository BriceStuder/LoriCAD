//! The R2007 page decompressor, another LZ77 variant (Open Design
//! Specification §5.10). Like the R2004 one it reads one input slice and
//! writes into a caller-sized output slice, so a hostile stream cannot make
//! it allocate.

use crate::error::{DwgError, DwgErrorKind, DwgStage};

fn invalid(at: usize) -> DwgError {
    DwgError::new(DwgErrorKind::InvalidCompression, DwgStage::Decompress).at(at as u64)
}

/// How a literal run of 1 to 32 bytes is laid out (§5.10.1): blocks of
/// (length, source index), in output order. Each block is itself laid out by
/// its own row, so 16 bytes come out as their two halves swapped and two
/// bytes reversed; four and eight bytes keep their order.
const LITERAL_ROWS: [&[(u8, u8)]; 32] = [
    &[(1, 0)],
    &[(1, 1), (1, 0)],
    &[(1, 2), (1, 1), (1, 0)],
    &[(1, 0), (1, 1), (1, 2), (1, 3)],
    &[(1, 4), (4, 0)],
    &[(1, 5), (4, 1), (1, 0)],
    &[(2, 5), (4, 1), (1, 0)],
    &[(4, 0), (4, 4)],
    &[(1, 8), (8, 0)],
    &[(1, 9), (8, 1), (1, 0)],
    &[(2, 9), (8, 1), (1, 0)],
    &[(4, 8), (8, 0)],
    &[(1, 12), (4, 8), (8, 0)],
    &[(1, 13), (4, 9), (8, 1), (1, 0)],
    &[(2, 13), (4, 9), (8, 1), (1, 0)],
    &[(8, 8), (8, 0)],
    &[(8, 9), (1, 8), (8, 0)],
    &[(1, 17), (16, 1), (1, 0)],
    &[(3, 16), (16, 0)],
    &[(4, 16), (16, 0)],
    &[(1, 20), (4, 16), (16, 0)],
    &[(2, 20), (4, 16), (16, 0)],
    &[(3, 20), (4, 16), (16, 0)],
    &[(8, 16), (16, 0)],
    &[(8, 17), (1, 16), (16, 0)],
    &[(1, 25), (8, 17), (1, 16), (16, 0)],
    &[(2, 25), (8, 17), (1, 16), (16, 0)],
    &[(4, 24), (8, 16), (16, 0)],
    &[(1, 28), (4, 24), (8, 16), (16, 0)],
    &[(2, 28), (4, 24), (8, 16), (16, 0)],
    &[(1, 30), (4, 26), (8, 18), (16, 2), (2, 0)],
    &[(16, 16), (16, 0)],
];

/// Lays out `src` (1 to 32 bytes) into `dst` of the same length.
fn literal_block(src: &[u8], dst: &mut [u8]) {
    if src.len() == 1 {
        dst[0] = src[0];
        return;
    }
    let mut written = 0;
    for &(size, at) in LITERAL_ROWS[src.len() - 1] {
        let (size, at) = (usize::from(size), usize::from(at));
        literal_block(&src[at..at + size], &mut dst[written..written + size]);
        written += size;
    }
}

struct State<'a, 'o> {
    input: &'a [u8],
    pos: usize,
    out: &'o mut [u8],
    written: usize,
}

impl State<'_, '_> {
    fn byte(&mut self) -> Result<u8, DwgError> {
        let b = self.input.get(self.pos).copied();
        self.pos += 1;
        b.ok_or_else(|| invalid(self.pos - 1))
    }

    fn at_end(&self) -> bool {
        self.pos >= self.input.len()
    }

    /// `ReadLiteralLength` (§5.10.1), for an opcode below 0x10.
    fn literal_length(&mut self, opcode: u8) -> Result<usize, DwgError> {
        let mut length = usize::from(opcode) + 8;
        if length == 0x17 {
            let n = self.byte()?;
            length += usize::from(n);
            if n == 0xFF {
                loop {
                    let n = u16::from_le_bytes([self.byte()?, self.byte()?]);
                    length += usize::from(n);
                    if n != 0xFFFF {
                        break;
                    }
                }
            }
        }
        Ok(length)
    }

    fn literal(&mut self, length: usize) -> Result<(), DwgError> {
        let src = self
            .pos
            .checked_add(length)
            .and_then(|end| self.input.get(self.pos..end))
            .ok_or_else(|| invalid(self.pos))?;
        let dst = self
            .written
            .checked_add(length)
            .and_then(|end| self.out.get_mut(self.written..end))
            .ok_or_else(|| invalid(self.pos))?;
        for (s, d) in src.chunks(32).zip(dst.chunks_mut(32)) {
            literal_block(s, d);
        }
        self.pos += length;
        self.written += length;
        Ok(())
    }

    /// `ReadInstructions` (§5.10.2): the back offset and length of a copy
    /// from the output, and the opcode that follows.
    fn instructions(&mut self, opcode: u8) -> Result<(usize, usize, u8), DwgError> {
        let op = usize::from(opcode);
        Ok(match opcode >> 4 {
            0 => {
                let offset = usize::from(self.byte()?);
                let next = self.byte()?;
                let n = usize::from(next);
                let length = (op & 0xF) + 0x13 + ((n >> 3) & 0x10);
                (((n & 0x78) << 5) + 1 + offset, length, next)
            }
            1 => {
                let offset = usize::from(self.byte()?);
                let next = self.byte()?;
                let n = usize::from(next);
                (((n & 0xF8) << 5) + 1 + offset, (op & 0xF) + 3, next)
            }
            2 => {
                let mut offset = usize::from(u16::from_le_bytes([self.byte()?, self.byte()?]));
                let mut length = op & 7;
                let next;
                if op & 8 == 0 {
                    next = self.byte()?;
                    length += usize::from(next) & 0xF8;
                } else {
                    offset += 1;
                    length += usize::from(self.byte()?) << 3;
                    next = self.byte()?;
                    length += ((usize::from(next) & 0xF8) << 8) + 0x100;
                }
                (offset, length, next)
            }
            _ => {
                let next = self.byte()?;
                let offset = ((usize::from(next) & 0xF8) << 1) + (op & 0xF) + 1;
                (offset, op >> 4, next)
            }
        })
    }

    /// Copies `length` bytes from `offset` bytes back in the output; the
    /// source may overlap what is being written.
    fn back_copy(&mut self, offset: usize, length: usize) -> Result<(), DwgError> {
        let from = self
            .written
            .checked_sub(offset)
            .filter(|_| offset > 0)
            .ok_or_else(|| invalid(self.pos))?;
        if self.written + length > self.out.len() {
            return Err(invalid(self.pos));
        }
        for i in 0..length {
            self.out[self.written + i] = self.out[from + i];
        }
        self.written += length;
        Ok(())
    }

    /// `CopyDecompressedChunks` (§5.10.2). Returns the length of the next
    /// literal run, zero when the next opcode gives it.
    fn copies(&mut self) -> Result<(usize, u8), DwgError> {
        let mut opcode = self.byte()?;
        let (mut offset, mut length, next) = self.instructions(opcode)?;
        opcode = next;
        loop {
            self.back_copy(offset, length)?;
            let literal = usize::from(opcode & 7);
            if literal != 0 || self.at_end() {
                return Ok((literal, opcode));
            }
            opcode = self.byte()?;
            if opcode >> 4 == 0 {
                return Ok((0, opcode));
            }
            if opcode >> 4 == 15 {
                opcode &= 15;
            }
            (offset, length, opcode) = self.instructions(opcode)?;
        }
    }
}

/// Decompresses `input` into `out`, returning how many bytes were written.
pub(crate) fn decompress(input: &[u8], out: &mut [u8]) -> Result<usize, DwgError> {
    let mut s = State {
        input,
        pos: 0,
        out,
        written: 0,
    };
    let mut opcode = s.byte()?;
    let mut length = 0;
    // §5.10: a first opcode 0x2? is followed by two bytes, then the length.
    if opcode >> 4 == 2 {
        s.pos = 3;
        length = usize::from(s.byte()? & 7);
    }
    loop {
        if length == 0 {
            length = s.literal_length(opcode)?;
        }
        s.literal(length)?;
        if s.at_end() {
            return Ok(s.written);
        }
        (length, opcode) = s.copies()?;
        if s.at_end() {
            return Ok(s.written);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(n: usize) -> Vec<u8> {
        let src: Vec<u8> = (0..n as u8).collect();
        let mut dst = vec![0; n];
        literal_block(&src, &mut dst);
        dst
    }

    #[test]
    fn literal_rows_cover_their_bytes_once() {
        for n in 1..=32 {
            let mut seen = layout(n);
            seen.sort_unstable();
            assert_eq!(seen, (0..n as u8).collect::<Vec<_>>(), "row {n}");
        }
    }

    #[test]
    fn literal_blocks_follow_their_own_rows() {
        assert_eq!(layout(2), [1, 0]);
        assert_eq!(layout(4), [0, 1, 2, 3]);
        assert_eq!(layout(7), [6, 5, 1, 2, 3, 4, 0]);
        assert_eq!(
            layout(16),
            [8, 9, 10, 11, 12, 13, 14, 15, 0, 1, 2, 3, 4, 5, 6, 7]
        );
    }

    #[test]
    fn a_literal_then_a_copy_from_the_output() {
        // 0x2? first: two bytes skipped, a 2-byte literal (reversed), then
        // opcode 0x60 copies six bytes from one back; the next opcode's low
        // bits give a 3-byte literal.
        let input = [0x20, 0, 0, 0x02, 0x00, 0x70, 0x60, 0x03, 0x01, 0x25, 0xE0];
        let mut out = [0u8; 11];
        assert_eq!(decompress(&input, &mut out), Ok(11));
        assert_eq!(out, [0x70, 0, 0, 0, 0, 0, 0, 0, 0xE0, 0x25, 0x01]);
    }

    #[test]
    fn a_long_literal_reads_its_length() {
        // Opcode 0x0F with 0x01: 0x17 + 1 = 24 bytes.
        let mut input = vec![0x0F, 0x01];
        input.extend(0..24u8);
        let mut out = [0u8; 24];
        assert_eq!(decompress(&input, &mut out), Ok(24));
        assert_eq!(out[..8], [16, 17, 18, 19, 20, 21, 22, 23]);
    }

    #[test]
    fn bad_streams_are_errors_not_panics() {
        let mut out = [0u8; 8];
        // A copy from before the start of the output.
        assert!(decompress(&[0x20, 0, 0, 0x01, 0xAA, 0x60, 0x50], &mut out).is_err());
        // A literal longer than the output.
        assert!(decompress(&[0x05, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13], &mut out).is_err());
        assert!(decompress(&[], &mut out).is_err());
        assert!(decompress(&[0x0F, 0xFF, 0xFF], &mut out).is_err());
    }
}

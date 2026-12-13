//! The checks of the R2007 container: its 64-bit CRCs (Open Design
//! Specification §5.12) and the 32-bit checksum of a data page (§5.4.1).
//!
//! Both flavours use a 256-entry table. The specification prints the two
//! tables; they are generated here from their polynomials, and a test checks
//! entries against the printed ones. Bytes are not fed in file order: in
//! every group of eight the specification takes them in the order of its
//! table (4..8 then 0..4, each half as 2..4 then 0..2), and a shorter tail
//! by its own rows of that table.

/// The ECMA-182 polynomial, shifted left (the "normal" CRC).
const NORMAL_POLY: u64 = 0x42F0_E1EB_A9EA_3693;
/// The polynomial of the "mirrored" CRC, shifted right: entry 128 of the
/// specification's table.
const MIRRORED_POLY: u64 = 0x95AC_9329_AC4B_C9B5;

const fn normal_table() -> [u64; 256] {
    let mut table = [0u64; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = (i as u64) << 56;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc >> 63 != 0 {
                (crc << 1) ^ NORMAL_POLY
            } else {
                crc << 1
            };
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
}

const fn mirrored_table() -> [u64; 256] {
    let mut table = [0u64; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u64;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ MIRRORED_POLY
            } else {
                crc >> 1
            };
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
}

static NORMAL: [u64; 256] = normal_table();
static MIRRORED: [u64; 256] = mirrored_table();

/// The order the bytes of a group of `n` (1 to 8) are taken in (§5.12).
fn order(n: usize) -> &'static [usize] {
    match n {
        1 => &[0],
        2 => &[0, 1],
        3 => &[0, 1, 2],
        4 => &[2, 3, 0, 1],
        5 => &[2, 3, 0, 1, 4],
        6 => &[2, 3, 0, 1, 4, 5],
        7 => &[2, 3, 0, 1, 4, 5, 6],
        _ => &[6, 7, 4, 5, 2, 3, 0, 1],
    }
}

fn run(mut crc: u64, data: &[u8], byte: impl Fn(u64, u8) -> u64) -> u64 {
    for group in data.chunks(8) {
        for &i in order(group.len()) {
            crc = byte(crc, group[i]);
        }
    }
    crc
}

/// The 32-bit checksum of a data page's decompressed bytes (§5.4.1): two
/// running sums, reduced every 0x15B0 bytes, over the bytes in the CRC's
/// order.
pub(crate) fn page_checksum(seed: u64, data: &[u8]) -> u32 {
    let seed = seed
        .wrapping_add(data.len() as u64)
        .wrapping_mul(0x343FD)
        .wrapping_add(0x26_9EC3);
    let (mut sum1, mut sum2) = (seed & 0xFFFF, (seed >> 16) & 0xFFFF);
    for chunk in data.chunks(0x15B0) {
        for group in chunk.chunks(8) {
            for &i in order(group.len()) {
                sum1 += u64::from(group[i]);
                sum2 += sum1;
            }
        }
        sum1 %= 0xFFF1;
        sum2 %= 0xFFF1;
    }
    ((sum2 << 16) | sum1) as u32
}

/// The normal CRC, inverted at the end (§5.12.1).
pub(crate) fn normal(seed: u64, data: &[u8]) -> u64 {
    !run(seed, data, |crc, b| {
        NORMAL[((u64::from(b) ^ (crc >> 56)) & 0xFF) as usize] ^ (crc << 8)
    })
}

/// The mirrored CRC, not inverted (§5.12.2).
pub(crate) fn mirrored(seed: u64, data: &[u8]) -> u64 {
    run(seed, data, |crc, b| {
        MIRRORED[((crc ^ u64::from(b)) & 0xFF) as usize] ^ (crc >> 8)
    })
}

/// `UpdateSeed1` (§5.12): the seed of a page's CRC from the file's seed.
pub(crate) fn update_seed1(seed: u64, length: usize) -> u64 {
    let mut seed = seed
        .wrapping_add(length as u64)
        .wrapping_mul(0x343FD)
        .wrapping_add(0x26_9EC3);
    seed |= seed
        .wrapping_mul(0x343FD << 32)
        .wrapping_add(0x26_9EC3 << 32);
    !seed
}

/// `UpdateSeed2` (§5.12): the seed of the file header's CRCs.
pub(crate) fn update_seed2(seed: u64, length: usize) -> u64 {
    let length = length as u64;
    let seed = seed
        .wrapping_add(length)
        .wrapping_mul(0x343FD)
        .wrapping_add(0x26_9EC3);
    !seed
        .wrapping_mul((1 << 32) + 0x343FD)
        .wrapping_add(length + 0x26_9EC3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_match_the_printed_ones() {
        // §5.12.1 and §5.12.2: the first, second, middle and last entries.
        assert_eq!(NORMAL[1], 0x42F0_E1EB_A9EA_3693);
        assert_eq!(NORMAL[2], 0x85E1_C3D7_53D4_6D26);
        assert_eq!(NORMAL[128], 0xF6FA_E5C0_7D32_74CD);
        assert_eq!(NORMAL[255], 0x9AFC_E626_CE85_B507);
        assert_eq!(MIRRORED[1], 0x7AD8_70C8_3035_8979);
        assert_eq!(MIRRORED[2], 0xF5B0_E190_606B_12F2);
        assert_eq!(MIRRORED[128], MIRRORED_POLY);
        assert_eq!(MIRRORED[255], 0x29B7_D047_EFEC_8728);
    }

    #[test]
    fn bytes_are_taken_in_the_specified_order() {
        // Swapping two bytes the order takes together changes the result;
        // the order itself is fixed by the files of the R2007 tests.
        let data = [1, 2, 3, 4, 5, 6, 7, 8, 9];
        let swapped = [1, 2, 3, 4, 5, 6, 8, 7, 9];
        assert_ne!(mirrored(0, &data), mirrored(0, &swapped));
        let by_hand = [7, 8, 5, 6, 3, 4, 1, 2, 9].iter().fold(0, |crc, &b| {
            MIRRORED[((crc ^ b) & 0xFF) as usize] ^ (crc >> 8)
        });
        assert_eq!(mirrored(0, &data), by_hand);
    }

    #[test]
    fn the_page_checksum_starts_from_the_seed_and_length() {
        // No data: the sums are the two halves of the derived seed.
        assert_eq!(page_checksum(0, &[]), 0x26_9EC3);
        let a = page_checksum(0, &[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_ne!(a, page_checksum(0, &[1, 2, 3, 4, 5, 6, 8, 7]));
    }

    #[test]
    fn the_normal_crc_is_inverted_and_the_mirrored_one_is_not() {
        assert_eq!(normal(0, &[]), u64::MAX);
        assert_eq!(mirrored(0, &[]), 0);
    }
}

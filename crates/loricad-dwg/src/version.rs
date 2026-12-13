use crate::error::{DwgError, DwgErrorKind, DwgStage};

/// The file-format generations this reader handles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DwgVersion {
    /// AC1014: AutoCAD R14.
    R14,
    /// AC1015: AutoCAD 2000 to 2002.
    R2000,
    /// AC1018: AutoCAD 2004 to 2006.
    R2004,
    /// AC1021: AutoCAD 2007 to 2009.
    R2007,
    /// AC1024: AutoCAD 2010 to 2012.
    R2010,
    /// AC1027: AutoCAD 2013 to 2017.
    R2013,
    /// AC1032: AutoCAD 2018 and later.
    R2018,
}

impl DwgVersion {
    /// Reads the six-byte marker at the start of a file.
    pub fn probe(bytes: &[u8]) -> Result<DwgVersion, DwgError> {
        let marker: [u8; 6] = bytes
            .get(..6)
            .and_then(|m| m.try_into().ok())
            .ok_or_else(|| DwgError::new(DwgErrorKind::Truncated, DwgStage::Probe))?;
        match &marker {
            b"AC1014" => Ok(DwgVersion::R14),
            b"AC1015" => Ok(DwgVersion::R2000),
            b"AC1018" => Ok(DwgVersion::R2004),
            b"AC1021" => Ok(DwgVersion::R2007),
            b"AC1024" => Ok(DwgVersion::R2010),
            b"AC1027" => Ok(DwgVersion::R2013),
            b"AC1032" => Ok(DwgVersion::R2018),
            [b'A', b'C', rest @ ..] if rest.iter().all(u8::is_ascii_digit) => Err(DwgError::new(
                DwgErrorKind::UnsupportedVersion(marker),
                DwgStage::Probe,
            )),
            _ => Err(DwgError::new(DwgErrorKind::InvalidHeader, DwgStage::Probe)),
        }
    }

    pub fn marker(self) -> &'static str {
        match self {
            DwgVersion::R14 => "AC1014",
            DwgVersion::R2000 => "AC1015",
            DwgVersion::R2004 => "AC1018",
            DwgVersion::R2007 => "AC1021",
            DwgVersion::R2010 => "AC1024",
            DwgVersion::R2013 => "AC1027",
            DwgVersion::R2018 => "AC1032",
        }
    }

    /// For messages. AC1032 is a generation, not one release.
    pub fn description(self) -> &'static str {
        match self {
            DwgVersion::R14 => "R14 (AC1014)",
            DwgVersion::R2000 => "2000 to 2002 (AC1015)",
            DwgVersion::R2004 => "2004 to 2006 (AC1018)",
            DwgVersion::R2007 => "2007 to 2009 (AC1021)",
            DwgVersion::R2010 => "2010 to 2012 (AC1024)",
            DwgVersion::R2013 => "2013 to 2017 (AC1027)",
            DwgVersion::R2018 => "2018 or later (AC1032)",
        }
    }

    /// The file is in pages, compressed, behind a masked header block (R2004
    /// and later); before, it is flat. R2007 has pages of its own kind (see
    /// [`DwgVersion::has_r2007_container`]).
    pub fn is_paged(self) -> bool {
        self >= DwgVersion::R2004
    }

    /// The R2007 container: a Reed-Solomon coded file header, 64-bit CRCs
    /// and a compression of its own (Open Design Specification chapter 5).
    /// R2010 went back to the R2004 container.
    pub fn has_r2007_container(self) -> bool {
        self == DwgVersion::R2007
    }

    /// An object opens with the bit length of its handle stream, and its
    /// type is an OT (R2010 and later); before, the type is a BS and the
    /// data's bit length follows it.
    pub fn has_handle_stream_size(self) -> bool {
        self >= DwgVersion::R2010
    }

    /// Text is UTF-16 in a string stream of its own (R2007 and later);
    /// before, it sits among the data in the drawing's code page.
    pub fn has_string_stream(self) -> bool {
        self > DwgVersion::R2004
    }

    /// A block, a reference with attributes and a polyline list what they
    /// own (R2004 and later); before, they give the first and the last, and
    /// the entities link to one another.
    pub fn lists_owned(self) -> bool {
        self >= DwgVersion::R2004
    }

    /// Objects carry the R2013 "has binary data" flag.
    pub fn has_r2013_object_binary_flag(self) -> bool {
        self >= DwgVersion::R2013
    }

    /// The auxiliary header ends with three extra zero shorts.
    pub fn has_r2018_aux_tail(self) -> bool {
        self >= DwgVersion::R2018
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_markers() {
        assert_eq!(DwgVersion::probe(b"AC1014"), Ok(DwgVersion::R14));
        assert_eq!(DwgVersion::probe(b"AC1015"), Ok(DwgVersion::R2000));
        assert_eq!(DwgVersion::probe(b"AC1018"), Ok(DwgVersion::R2004));
        assert_eq!(DwgVersion::probe(b"AC1021"), Ok(DwgVersion::R2007));
        assert_eq!(DwgVersion::probe(b"AC1024xx"), Ok(DwgVersion::R2010));
        assert_eq!(DwgVersion::probe(b"AC1027"), Ok(DwgVersion::R2013));
        assert_eq!(DwgVersion::probe(b"AC1032\0\0"), Ok(DwgVersion::R2018));
    }

    #[test]
    fn older_versions_are_unsupported_not_invalid() {
        let err = DwgVersion::probe(b"AC1012").unwrap_err();
        assert_eq!(err.kind, DwgErrorKind::UnsupportedVersion(*b"AC1012"));
        assert!(err.user_message().contains("AC1012"));
    }

    #[test]
    fn other_files_are_invalid_and_short_ones_truncated() {
        assert_eq!(
            DwgVersion::probe(b"PK\x03\x04..").unwrap_err().kind,
            DwgErrorKind::InvalidHeader
        );
        assert_eq!(
            DwgVersion::probe(b"AC10x4").unwrap_err().kind,
            DwgErrorKind::InvalidHeader
        );
        assert_eq!(
            DwgVersion::probe(b"AC102").unwrap_err().kind,
            DwgErrorKind::Truncated
        );
    }

    #[test]
    fn feature_predicates() {
        assert!(!DwgVersion::R14.is_paged() && !DwgVersion::R14.lists_owned());
        assert!(!DwgVersion::R2000.is_paged());
        assert!(DwgVersion::R2004.is_paged());
        assert!(!DwgVersion::R2004.has_string_stream());
        assert!(DwgVersion::R2007.is_paged() && DwgVersion::R2007.has_string_stream());
        assert!(
            DwgVersion::R2007.has_r2007_container() && !DwgVersion::R2010.has_r2007_container()
        );
        assert!(!DwgVersion::R2007.has_handle_stream_size());
        assert!(DwgVersion::R2010.has_handle_stream_size());
        assert!(DwgVersion::R2010.has_string_stream());
        assert!(!DwgVersion::R2010.has_r2013_object_binary_flag());
        assert!(DwgVersion::R2013.has_r2013_object_binary_flag());
        assert!(!DwgVersion::R2013.has_r2018_aux_tail());
        assert!(DwgVersion::R2018.has_r2018_aux_tail());
    }
}

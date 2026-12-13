//! The dimension variables as R14 stores them (Open Design Specification
//! chapter 9, "R13-R14 Only"): flags first as single bits and bytes, then
//! the sizes, then the texts that R2000 turned into handles.

use super::Streams;
use crate::error::DwgError;

pub(super) fn read_r14_dim_vars(s: &mut Streams<'_, '_>) -> Result<(), DwgError> {
    // DIMTOL, DIMLIM, DIMTIH, DIMTOH, DIMSE1, DIMSE2, DIMALT, DIMTOFL,
    // DIMSAH, DIMTIX, DIMSOXD
    s.bools(11)?;
    s.bytes(2)?; // DIMALTD, DIMZIN
    s.bools(2)?; // DIMSD1, DIMSD2
    s.bytes(3)?; // DIMTOLJ, DIMJUST, DIMFIT
    s.bools(1)?; // DIMUPT
    s.bytes(4)?; // DIMTZIN, DIMALTZ, DIMALTTZ, DIMTAD
    s.shorts(6)?; // DIMUNIT, DIMAUNIT, DIMDEC, DIMTDEC, DIMALTU, DIMALTTD
    s.handles(1)?; // DIMTXSTY
    s.bds(9)?; // DIMSCALE .. DIMTM
    s.bds(8)?; // DIMTXT .. DIMGAP
    s.texts(5)?; // DIMPOST, DIMAPOST, DIMBLK, DIMBLK1, DIMBLK2
    s.colors(3)?; // DIMCLRD, DIMCLRE, DIMCLRT
    Ok(())
}

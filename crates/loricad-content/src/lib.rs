//! The Content Manager's data side: the `.lcpack` envelope, the
//! `loricad.blocks` payload and the local library, with the hub client to
//! follow. No egui.

pub mod blocks_payload;
pub mod envelope;
pub mod lcblock;
pub mod library;

#[cfg(test)]
mod test_support;

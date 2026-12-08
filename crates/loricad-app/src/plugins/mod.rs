//! Plugins: third-party programs that add commands. This stage finds them on
//! disk, reads their manifests and lets the user switch them on or off; the
//! runner that starts them is a later stage (see "Plugins" in
//! `docs/ARCHITECTURE.md`).

mod discover;
mod manifest;
pub mod page;

pub use discover::{bundled_dir, discover, user_dir, Plugin, Source};
pub use manifest::Permissions;

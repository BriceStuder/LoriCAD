//! Plugins: third-party programs that add commands. They are found on disk,
//! their manifests read, the user switches them on or off, and the runner
//! starts each switched-on one as a program of its own (see "Plugins" in
//! `docs/ARCHITECTURE.md`).

mod discover;
mod launch;
mod manifest;
pub mod page;
mod runner;
#[cfg(test)]
mod runner_tests;

pub use discover::{bundled_dir, discover, user_dir, Plugin, Source};
pub use launch::Env;
pub use manifest::{Manifest, Permissions, API_VERSION};
pub use runner::{Runner, Status};

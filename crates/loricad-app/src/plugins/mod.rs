//! Plugins: third-party programs that add commands. They are found on disk,
//! their manifests read, the user switches them on or off, and the runner
//! starts each switched-on one as a program of its own (see "Plugins" in
//! `docs/ARCHITECTURE.md`).

mod binding_decl;
mod bindings;
mod blocks;
mod call;
mod call_data;
mod call_edits;
mod call_refs;
mod call_set;
mod catalogue;
#[cfg(test)]
mod command_tests;
mod conn;
mod discover;
pub mod events;
pub mod form;
mod hub;
pub mod icons;
mod launch;
mod manifest;
pub mod menu_decl;
pub mod object_decl;
pub mod package;
pub mod page;
mod page_row;
mod port;
mod review;
mod review_watch;
pub mod ribbon;
mod ribbon_decl;
mod runner;
#[cfg(test)]
mod runner_tests;
pub mod venv;

pub use bindings::{
    resolve as resolve_bindings, wanted as wanted_bindings, Bindings, Taken, Wanted,
};
pub use call::{run as run_command, Drawing};
pub use catalogue::{data_of, Catalogue, ObjectKind};
pub(crate) use conn::handle as handle_operation;
pub use discover::{bundled_dir, discover, user_dir, Plugin, Source};
pub use hub::Hub;
pub use hub::PanelState;
pub use hub::Registered;
pub use launch::Env;
pub use manifest::{Manifest, Permissions, API_VERSION};
pub use port::PickedObject;
pub(crate) use port::Port;
pub(crate) use review::for_commands as review_commands;
pub(crate) use review_watch::Reviewing;
pub use runner::{Runner, Status};

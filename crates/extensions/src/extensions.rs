//! Zed extensions: search the registry, install into `~/.mirai/extensions/<id>/`, uninstall, list installed.
//! Everything here blocks; call it from a background thread.

mod http;
pub mod install;
pub mod manifest;
pub mod registry;

pub use install::{extensions_root, install_extension, installed_manifests, uninstall_extension};
pub use manifest::Manifest;
pub use registry::{RegistryEntry, format_count, provides_label, search_registry};

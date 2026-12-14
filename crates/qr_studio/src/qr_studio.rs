//! QR Studio core: the design model in mm, QR content, scan check, SVG rendering, PDF and PNG export, saved designs. No UI.

pub mod batch;
pub mod bounds;
pub mod colour;
pub mod content;
pub mod document;
pub mod export;
pub mod fonts;
pub mod history;
pub mod page;
pub mod qr_matrix;
pub mod render;
pub mod scan_check;
pub mod snap;
pub mod store;
pub mod templates;

#[cfg(test)]
mod export_tests;

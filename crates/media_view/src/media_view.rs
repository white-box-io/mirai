//! Media and binary file previews for editor tabs: images, SVG, audio, paged hex, PDF, and video.

mod audio;
mod cache;
mod detect;
mod hex;
mod image_preview;
mod open_external;
mod pdf;
mod toolbar;
mod video;
mod view;
mod webview;

pub use detect::{MediaKind, detect, is_audio, is_image, is_pdf, is_svg, is_video};
pub use open_external::open_in_default_program;
pub use view::{MediaEvent, MediaView};
pub use webview::set_covers;

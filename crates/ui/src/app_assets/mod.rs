//! The app's asset source: Hairline icons over Lucide, Mirai's own icons and logo, and SVGs read
//! from disk. Mirai and the gallery both load `MiraiAssets`, so icons look the same in both.

mod disk;
mod embedded;

pub use embedded::MiraiAssets;

//! App assets: Hairline icons (MIT, github.com/Hairline-UI/hairline-icons) drawn over the bundled
//! Lucide set. An icon Hairline does not have falls back to the bundled one. Also the Mirai logo mark.

use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};
use rust_embed::RustEmbed;

use super::disk::{DISK_PREFIX, load_disk_svg};

#[derive(RustEmbed)]
#[folder = "assets/hairline-icons"]
#[include = "*.svg"]
struct HairlineIcons;

#[derive(RustEmbed)]
#[folder = "../../assets/logo"]
#[include = "mirai-mark.svg"]
struct LogoMarks;

#[derive(RustEmbed)]
#[folder = "../../assets/icons"]
#[include = "*.svg"]
struct MiraiIcons;

/// Lucide names that Hairline draws under another name.
fn hairline_name(lucide_name: &str) -> &str {
    match lucide_name {
        "close.svg" => "x.svg",
        "ellipsis.svg" => "more.svg",
        "circle-alert.svg" => "alert.svg",
        "message-square.svg" => "message.svg",
        "refresh-cw.svg" | "rotate-cw.svg" => "refresh.svg",
        "git-branch.svg" => "branch.svg",
        "file-text.svg" => "file.svg",
        "chart-column.svg" => "bar-chart.svg",
        "square-terminal.svg" => "terminal.svg",
        "loader-circle.svg" => "loader.svg",
        other => other,
    }
}

pub struct MiraiAssets;

impl AssetSource for MiraiAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path.starts_with(DISK_PREFIX) {
            return Ok(load_disk_svg(path).map(Cow::Owned));
        }
        if let Some(logo_file) = path.strip_prefix("logo/")
            && let Some(logo) = LogoMarks::get(logo_file)
        {
            return Ok(Some(logo.data));
        }
        if let Some(icon_file) = path.strip_prefix("mirai-icons/")
            && let Some(icon) = MiraiIcons::get(icon_file)
        {
            return Ok(Some(icon.data));
        }
        if let Some(icon_file) = path.strip_prefix("icons/")
            && let Some(icon) = HairlineIcons::get(hairline_name(icon_file))
        {
            return Ok(Some(icon.data));
        }
        gpui_kit::assets::AllAssets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit::assets::AllAssets.list(path)
    }
}

//! Remembers each site's icon on disk (`~/.mirai/browser/favicons/<host>.png`), so a tab that has not
//! loaded yet still shows the real site icon instead of a globe.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::{Image, ImageFormat};

#[derive(Default)]
pub(crate) struct SiteMemory {
    icons: HashMap<String, Option<Arc<Image>>>,
}

fn icon_folder() -> PathBuf {
    paths::mirai_dir().join("browser").join("favicons")
}

/// The host part of an address, safe to use as a file name: "https://mail.google.com/x" → "mail.google.com".
pub(crate) fn site_key(url: &str) -> Option<String> {
    let after_scheme = url.split("://").nth(1)?;
    let host = after_scheme.split(['/', '?', '#']).next()?.split('@').last()?;
    let safe: String = host.chars().map(|letter| if letter.is_ascii_alphanumeric() || letter == '.' || letter == '-' { letter } else { '_' }).collect();
    (!safe.is_empty()).then_some(safe.to_lowercase())
}

impl SiteMemory {
    pub(crate) fn icon_for(&mut self, url: &str) -> Option<Arc<Image>> {
        let key = site_key(url)?;
        self.icons
            .entry(key.clone())
            .or_insert_with(|| std::fs::read(icon_folder().join(format!("{key}.png"))).ok().map(|png| Arc::new(Image::from_bytes(ImageFormat::Png, png))))
            .clone()
    }

    pub(crate) fn save_icon(&mut self, url: &str, png: &[u8]) {
        let Some(key) = site_key(url) else { return };
        if png.is_empty() {
            return;
        }
        let _ = std::fs::create_dir_all(icon_folder());
        let _ = std::fs::write(icon_folder().join(format!("{key}.png")), png);
        self.icons.insert(key, Some(Arc::new(Image::from_bytes(ImageFormat::Png, png.to_vec()))));
    }
}

#[cfg(test)]
mod tests {
    use super::site_key;

    #[test]
    fn site_key_is_the_host() {
        assert_eq!(site_key("https://Mail.Google.com/mail/u/0?x=1").as_deref(), Some("mail.google.com"));
        assert_eq!(site_key("http://localhost:8080/a").as_deref(), Some("localhost_8080"));
        assert_eq!(site_key("about:blank"), None);
    }
}

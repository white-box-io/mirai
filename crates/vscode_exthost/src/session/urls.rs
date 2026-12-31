//! MainThreadUrls and `mirai://` links (mainThreadUrls.ts, extensionUrlHandler.ts). An extension's sign-in sends the
//! browser to `mirai://<publisher.name>/…`; Windows starts mirai.exe with that link, the running Mirai takes it and it
//! lands here. It goes to the extension's `registerUriHandler`; an extension that has none yet is activated with
//! `onUri:<id>` and gets the link once it registers. The first link for an extension asks the user, as VS Code does.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::asks::Question;
use super::{Session, URL_PROTOCOL};

/// Access entry for the extensions allowed to take links (see `auth::ACCESS_KEY`).
pub(super) const LINKS_KEY: &str = "$links";
/// A link for an extension that is still activating waits this long for its handler.
const LINK_WAIT: Duration = Duration::from_secs(60);

#[derive(Default)]
pub(super) struct Urls {
    /// `$registerUriHandler` handles by lowercase extension id.
    handlers: HashMap<String, u32>,
    /// Links waiting for their extension's handler: when they came, the lowercase id, the URI.
    pending: Vec<(Instant, String, Value)>,
}

impl Session {
    pub(super) fn register_uri_handler(&mut self, handle: u32, extension_id: &str) {
        let id = extension_id.to_lowercase();
        self.urls.handlers.insert(id.clone(), handle);
        self.main.shared.lock().unwrap().set_uri_handler(&id, true);
        crate::url_protocol::register_once();
        let now = Instant::now();
        let (ready, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.urls.pending).into_iter().filter(|(at, ..)| now.duration_since(*at) < LINK_WAIT).partition(|(_, extension, _)| *extension == id);
        self.urls.pending = rest;
        for (_, _, uri) in ready {
            self.send_uri(handle, uri);
        }
    }

    pub(super) fn unregister_uri_handler(&mut self, handle: u32) {
        let gone: Vec<String> = self.urls.handlers.iter().filter(|(_, registered)| **registered == handle).map(|(id, _)| id.clone()).collect();
        for id in gone {
            self.urls.handlers.remove(&id);
            self.main.shared.lock().unwrap().set_uri_handler(&id, false);
        }
    }

    /// A `mirai://<publisher.name>/…` link from the browser. Links for extensions this host does not run are dropped.
    pub fn open_app_uri(&mut self, text: &str) {
        let Some(uri) = parse_app_uri(text) else {
            eprintln!("[exthost] not a {URL_PROTOCOL}:// link for an extension");
            return;
        };
        let id = uri["authority"].as_str().unwrap_or_default().to_lowercase();
        if !self.extensions.contains_key(&id) {
            eprintln!("[exthost] a {URL_PROTOCOL}:// link for {id}, which is not installed here");
            return;
        }
        if self.access_allowed(LINKS_KEY, &id) {
            return self.deliver_uri(&id, uri);
        }
        let name = self.extension_display_name(&id);
        // The link's own text stays out of the notice: it can carry a sign-in token.
        let detail = format!("{URL_PROTOCOL}://{}", uri["authority"].as_str().unwrap_or_default());
        let extension = id.clone();
        self.ask_user(&extension, format!("Let {name} open this link?"), &detail, &["Open", "Cancel"], Question::OpenUri { extension_id: id, uri });
    }

    pub(super) fn deliver_uri(&mut self, id: &str, uri: Value) {
        match self.urls.handlers.get(id).copied() {
            Some(handle) => self.send_uri(handle, uri),
            None => {
                self.urls.pending.push((Instant::now(), id.to_owned(), uri));
                self.start_activation(&format!("onUri:{id}"));
            }
        }
    }

    fn send_uri(&mut self, handle: u32, uri: Value) {
        self.notify("ExtHostUrls", "$handleExternalUri", vec![json!(handle), uri]);
    }

    /// The name the user knows the extension by: `displayName` (unless a `%placeholder%`) up to its first `:` or
    /// `(` (`Windsurf Plugin (formerly Codeium): AI…` is `Windsurf Plugin`), else its name, else its id.
    fn extension_display_name(&self, id: &str) -> String {
        let description = self.extensions.get(id);
        let display = description.and_then(|description| description["displayName"].as_str()).filter(|name| !name.starts_with('%'));
        let name = description.and_then(|description| description["name"].as_str());
        let full = display.or(name).unwrap_or(id);
        let short = full.find([':', '(']).map_or(full, |at| &full[..at]).trim();
        let chosen = if short.is_empty() { full.trim() } else { short };
        chosen.to_owned()
    }
}

/// uri.ts `URI.parse` for `mirai://authority/path?query#fragment`, as `UriComponents` (parts percent-decoded, as
/// VS Code hands them to `handleUri`). `None` for any other scheme or a link without an extension id.
pub fn parse_app_uri(text: &str) -> Option<Value> {
    let text = text.trim().trim_matches('"');
    let (scheme, rest) = text.split_once(':')?;
    if !scheme.eq_ignore_ascii_case(URL_PROTOCOL) {
        return None;
    }
    let rest = rest.strip_prefix("//")?;
    let (rest, fragment) = rest.split_once('#').unwrap_or((rest, ""));
    let (rest, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (authority, path) = rest.find('/').map_or((rest, ""), |slash| rest.split_at(slash));
    if authority.is_empty() {
        return None;
    }
    Some(json!({
        "$mid": 1,
        "scheme": URL_PROTOCOL,
        "authority": percent_decode(authority),
        "path": percent_decode(path),
        "query": percent_decode(query),
        "fragment": percent_decode(fragment),
    }))
}

/// `%xx` sequences decoded as UTF-8; a broken sequence stays as it was (uri.ts `decodeURIComponentGraceful`).
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = |byte: u8| (byte as char).to_digit(16);
        if bytes[index] == b'%'
            && index + 2 < bytes.len()
            && let (Some(high), Some(low)) = (hex(bytes[index + 1]), hex(bytes[index + 2]))
        {
            out.push((high * 16 + low) as u8);
            index += 3;
            continue;
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sign_in_link_comes_apart_like_vscode_parses_it() {
        let uri = parse_app_uri("mirai://Codeium.codeium#access_token=a%2Bb&state=1").unwrap();
        assert_eq!(uri["authority"], "Codeium.codeium");
        assert_eq!(uri["path"], "");
        assert_eq!(uri["fragment"], "access_token=a+b&state=1");
        let uri = parse_app_uri("\"MIRAI://pub.ext/auth/callback?code=x%20y\"").unwrap();
        assert_eq!(uri["scheme"], "mirai");
        assert_eq!(uri["path"], "/auth/callback");
        assert_eq!(uri["query"], "code=x y");
    }

    #[test]
    fn other_links_are_not_ours() {
        assert!(parse_app_uri("https://example.com").is_none());
        assert!(parse_app_uri("mirai:///path").is_none());
        assert!(parse_app_uri(r"C:\projects\mirai").is_none());
    }

    #[test]
    fn broken_escapes_stay() {
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz%41"), "%zzA");
        assert_eq!(percent_decode("%E2%9C%93"), "\u{2713}");
    }
}

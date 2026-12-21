//! Pages an extension serves on this machine (`http://127.0.0.1:<port>`, `http://localhost:<port>`) and frames in
//! its webview. Desktop VS Code's webviews live on `vscode-webview:`, so such servers allow
//! `frame-ancestors ... vscode-webview:` and nothing else; Mirai's live on `https://*.vscode-webview.vscode-cdn.net`.
//! For a framed page from a loopback port, Mirai fetches the document itself and adds its own origin to
//! `frame-ancestors` (Google Antigravity's agent hub needs this). Only documents on loopback addresses.

use std::io::{Read as _, Write as _};
use std::net::TcpStream;
use std::time::Duration;

/// Status, headers and body of a fetched page.
pub(crate) type Fetched = (u16, Vec<(String, String)>, Vec<u8>);

/// `authority` and `path?query` of a loopback http URL, else `None`.
pub(crate) fn loopback_parts(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("http://")?;
    let (authority, path) = match rest.find(['/', '?', '#']) {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    let host = authority.rsplit_once(':').map(|(host, _)| host).unwrap_or(authority);
    if host != "127.0.0.1" && host != "localhost" {
        return None;
    }
    let path = path.split('#').next().unwrap_or("/");
    let path = if path.starts_with('?') { format!("/{path}") } else { path.to_string() };
    Some((authority.to_string(), path))
}

/// GETs `path` from `authority` (HTTP/1.0, no compression) and returns it ready to hand to the webview.
pub(crate) fn fetch_framed_document(authority: &str, path: &str) -> Option<Fetched> {
    let address = authority.replacen("localhost", "127.0.0.1", 1);
    let address = if address.contains(':') { address } else { format!("{address}:80") };
    let mut stream = TcpStream::connect_timeout(&address.parse().ok()?, Duration::from_secs(2)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(8))).ok()?;
    let request = format!("GET {path} HTTP/1.0\r\nHost: {authority}\r\nAccept: text/html,*/*\r\nAccept-Encoding: identity\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).ok()?;
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).ok()?;
    parse_response(&raw)
}

/// Runs first in a framed loopback page: messages from Mirai's webview read as coming from `vscode-webview://<id>`,
/// the origin desktop VS Code gives webviews, which such pages trust (Antigravity's hub drops any other).
const ORIGIN_SHIM: &str = r#"<script>(()=>{const site='.vscode-webview.vscode-cdn.net';const map=o=>{try{const u=new URL(o);if(u.protocol==='https:'&&u.hostname.endsWith(site))return 'vscode-webview://'+u.hostname.slice(0,-site.length)}catch{}return o};const view=e=>(e&&typeof e.origin==='string'&&e.origin.endsWith(site))?new Proxy(e,{get(t,k){if(k==='origin')return map(t.origin);const v=t[k];return typeof v==='function'?v.bind(t):v}}):e;const wrapped=new WeakMap();const add=EventTarget.prototype.addEventListener,remove=EventTarget.prototype.removeEventListener;EventTarget.prototype.addEventListener=function(type,fn,options){if(type==='message'&&fn&&this===window){let w=wrapped.get(fn);if(!w){w=typeof fn==='function'?function(e){return fn.call(this,view(e))}:{handleEvent:e=>fn.handleEvent(view(e))};wrapped.set(fn,w)}return add.call(this,type,w,options)}return add.call(this,type,fn,options)};EventTarget.prototype.removeEventListener=function(type,fn,options){return remove.call(this,type,(type==='message'&&fn&&wrapped.get(fn))||fn,options)};let handler=null;Object.defineProperty(window,'onmessage',{configurable:true,get:()=>handler,set:f=>{if(handler)window.removeEventListener('message',handler);handler=f;if(f)window.addEventListener('message',f)}})})();</script>"#;

fn with_origin_shim(body: Vec<u8>) -> Vec<u8> {
    let Ok(text) = String::from_utf8(body.clone()) else { return body };
    let lower = text.to_ascii_lowercase();
    let at = lower.find("<head").and_then(|start| lower[start..].find('>').map(|end| start + end + 1)).unwrap_or(0);
    let mut out = String::with_capacity(text.len() + ORIGIN_SHIM.len());
    out.push_str(&text[..at]);
    out.push_str(ORIGIN_SHIM);
    out.push_str(&text[at..]);
    out.into_bytes()
}

fn parse_response(raw: &[u8]) -> Option<Fetched> {
    let split = raw.windows(4).position(|window| window == b"\r\n\r\n")?;
    let head = std::str::from_utf8(&raw[..split]).ok()?;
    let mut body = raw[split + 4..].to_vec();
    let mut lines = head.split("\r\n");
    let status: u16 = lines.next()?.split_whitespace().nth(1)?.parse().ok()?;
    let mut headers = Vec::new();
    for line in lines {
        let Some((name, value)) = line.split_once(':') else { continue };
        let (name, value) = (name.trim(), value.trim());
        match name.to_ascii_lowercase().as_str() {
            "x-frame-options" | "transfer-encoding" | "connection" | "content-length" | "keep-alive" => {}
            "content-security-policy" => headers.push((name.to_string(), allow_mirai_ancestors(value))),
            _ => headers.push((name.to_string(), value.to_string())),
        }
    }
    let html = headers.iter().any(|(name, value)| name.eq_ignore_ascii_case("content-type") && value.to_ascii_lowercase().starts_with("text/html"));
    if html {
        body = with_origin_shim(body);
    }
    Some((status, headers, body))
}

/// Adds Mirai's webview origin to a `frame-ancestors` directive; other directives stay as they are.
fn allow_mirai_ancestors(policy: &str) -> String {
    policy
        .split(';')
        .map(|directive| {
            let trimmed = directive.trim();
            if trimmed.to_ascii_lowercase().starts_with("frame-ancestors") && !trimmed.contains("'none'") {
                format!("{trimmed} https://*.{}", crate::HOST_SITE)
            } else {
                trimmed.to_string()
            }
        })
        .filter(|directive| !directive.is_empty())
        .collect::<Vec<_>>()
        .join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_loopback_urls() {
        assert_eq!(loopback_parts("http://127.0.0.1:10842/?a=1#x"), Some(("127.0.0.1:10842".into(), "/?a=1".into())));
        assert_eq!(loopback_parts("http://localhost:3000"), Some(("localhost:3000".into(), "/".into())));
        assert_eq!(loopback_parts("http://127.0.0.1:9?q"), Some(("127.0.0.1:9".into(), "/?q".into())));
        assert_eq!(loopback_parts("http://example.com/"), None);
        assert_eq!(loopback_parts("https://127.0.0.1:1/"), None);
        assert_eq!(loopback_parts("http://127.0.0.1.evil.com/"), None);
    }

    #[test]
    fn frame_ancestors_gain_mirai() {
        let policy = allow_mirai_ancestors("default-src 'self'; frame-ancestors 'self' vscode-webview:");
        assert_eq!(policy, format!("default-src 'self'; frame-ancestors 'self' vscode-webview: https://*.{}", crate::HOST_SITE));
        assert_eq!(allow_mirai_ancestors("frame-ancestors 'none'"), "frame-ancestors 'none'");
    }

    #[test]
    fn shim_goes_first_in_head() {
        let out = String::from_utf8(with_origin_shim(b"<html><HEAD lang=x><title>t</title></HEAD></html>".to_vec())).unwrap();
        assert!(out.starts_with("<html><HEAD lang=x><script>"));
        assert!(out.ends_with("<title>t</title></HEAD></html>"));
    }

    #[test]
    fn parses_and_drops_hop_headers() {
        let raw = b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nX-Frame-Options: DENY\r\nContent-Length: 2\r\n\r\nhi";
        let (status, headers, body) = parse_response(raw).unwrap();
        assert_eq!(status, 200);
        assert_eq!(headers, vec![("Content-Type".to_string(), "text/plain".to_string())]);
        assert_eq!(body, b"hi");
    }
}

//! The data side of Cookies and storage: reading the DevTools cookie list, building edit and delete
//! calls, and the page scripts for localStorage and sessionStorage.

use serde_json::{Value, json};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum StorageArea {
    Local,
    Session,
}

impl StorageArea {
    fn js_name(self) -> &'static str {
        match self {
            StorageArea::Local => "localStorage",
            StorageArea::Session => "sessionStorage",
        }
    }
}

#[derive(Clone)]
pub(super) struct CookieRow {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    original: Value,
}

pub(super) const READ_STORAGE_SCRIPT: &str = "(() => { const read = (area) => { const out = {}; try { for (let i = 0; i < area.length; i++) { const key = area.key(i); out[key] = area.getItem(key); } } catch (error) {} return out; }; return { local: read(localStorage), session: read(sessionStorage) }; })()";
pub(super) const CLEAR_STORAGE_SCRIPT: &str = "(() => { try { localStorage.clear(); sessionStorage.clear(); } catch (error) {} return true; })()";

fn text_of(cookie: &Value, key: &str) -> String {
    cookie.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

/// The cookies of a `Network.getCookies` reply, sorted by name.
pub(super) fn parse_cookies(reply: &Value) -> Vec<CookieRow> {
    let mut rows: Vec<CookieRow> = reply
        .get("cookies")
        .and_then(Value::as_array)
        .map(|cookies| cookies.iter().map(|cookie| CookieRow { name: text_of(cookie, "name"), value: text_of(cookie, "value"), domain: text_of(cookie, "domain"), path: text_of(cookie, "path"), original: cookie.clone() }).collect())
        .unwrap_or_default();
    rows.sort_by(|first, second| first.name.cmp(&second.name));
    rows
}

/// `Network.setCookie` parameters: the same cookie with a new value, keeping Secure, HttpOnly, SameSite and expiry.
pub(super) fn cookie_update_params(row: &CookieRow, new_value: &str) -> Value {
    let mut params = json!({ "name": row.name, "value": new_value, "domain": row.domain, "path": row.path });
    for key in ["secure", "httpOnly", "sameSite"] {
        if let Some(kept) = row.original.get(key) {
            params[key] = kept.clone();
        }
    }
    let is_session = row.original.get("session").and_then(Value::as_bool).unwrap_or(true);
    if let (false, Some(expires)) = (is_session, row.original.get("expires")) {
        params["expires"] = expires.clone();
    }
    params
}

pub(super) fn cookie_delete_params(row: &CookieRow) -> Value {
    json!({ "name": row.name, "domain": row.domain, "path": row.path })
}

/// The (key, value) pairs of one storage area from the result of `READ_STORAGE_SCRIPT`.
pub(super) fn parse_storage(result: &Value, area: StorageArea) -> Vec<(String, String)> {
    let field = if area == StorageArea::Local { "local" } else { "session" };
    let mut pairs: Vec<(String, String)> = result.get(field).and_then(Value::as_object).map(|map| map.iter().map(|(key, value)| (key.clone(), value.as_str().unwrap_or_default().to_string())).collect()).unwrap_or_default();
    pairs.sort();
    pairs
}

pub(super) fn set_storage_script(area: StorageArea, key: &str, value: &str) -> String {
    format!("{}.setItem({}, {})", area.js_name(), Value::from(key), Value::from(value))
}

pub(super) fn remove_storage_script(area: StorageArea, key: &str) -> String {
    format!("{}.removeItem({})", area.js_name(), Value::from(key))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_reply() -> Value {
        json!({ "cookies": [
            { "name": "b", "value": "2", "domain": ".example.com", "path": "/", "secure": true, "httpOnly": true, "sameSite": "Lax", "session": false, "expires": 1900000000.0 },
            { "name": "a", "value": "1", "domain": "example.com", "path": "/app", "secure": false, "httpOnly": false, "session": true, "expires": -1 }
        ] })
    }

    #[::core::prelude::v1::test]
    fn cookies_are_read_and_sorted_by_name() {
        let rows = parse_cookies(&sample_reply());
        assert_eq!(rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(), vec!["a", "b"]);
        assert_eq!(rows[1].domain, ".example.com");
        assert!(parse_cookies(&json!({})).is_empty());
    }

    #[::core::prelude::v1::test]
    fn an_edit_keeps_flags_and_expiry_of_a_saved_cookie() {
        let rows = parse_cookies(&sample_reply());
        let params = cookie_update_params(&rows[1], "new");
        assert_eq!(params["value"], "new");
        assert_eq!(params["secure"], true);
        assert_eq!(params["httpOnly"], true);
        assert_eq!(params["sameSite"], "Lax");
        assert_eq!(params["expires"], 1900000000.0);
    }

    #[::core::prelude::v1::test]
    fn an_edit_of_a_session_cookie_adds_no_expiry() {
        let rows = parse_cookies(&sample_reply());
        assert!(cookie_update_params(&rows[0], "x").get("expires").is_none());
        assert_eq!(cookie_delete_params(&rows[0]), json!({ "name": "a", "domain": "example.com", "path": "/app" }));
    }

    #[::core::prelude::v1::test]
    fn storage_is_read_per_area_and_scripts_escape_quotes() {
        let result = json!({ "local": { "z": "1", "y": "2" }, "session": { "s": "x" } });
        assert_eq!(parse_storage(&result, StorageArea::Local), vec![("y".to_string(), "2".to_string()), ("z".to_string(), "1".to_string())]);
        assert_eq!(parse_storage(&result, StorageArea::Session).len(), 1);
        assert_eq!(set_storage_script(StorageArea::Local, "k\"1", "v'\n"), "localStorage.setItem(\"k\\\"1\", \"v'\\n\")");
        assert_eq!(remove_storage_script(StorageArea::Session, "a"), "sessionStorage.removeItem(\"a\")");
    }
}

//! MainThreadSecretState: extensions' `context.secrets`. Kept in `<userData>/User/secrets.json`, each value sealed with
//! Windows DPAPI for the current user (elsewhere: kept in memory only, never written in plain text).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use base64::Engine;
use serde_json::{Map, Value};

/// Several hosts (one per extension tab) share the file: one writes at a time.
static WRITING: Mutex<()> = Mutex::new(());

pub struct Secrets {
    file: PathBuf,
    /// `<extension id>/<key>` -> sealed bytes as base64.
    sealed: Map<String, Value>,
    /// Values for platforms without DPAPI, never written.
    memory: HashMap<String, String>,
}

fn entry_key(extension_id: &str, key: &str) -> String {
    format!("{}/{key}", extension_id.to_lowercase())
}

fn read_sealed(file: &Path) -> Option<Map<String, Value>> {
    let bytes = std::fs::read(file).ok()?;
    serde_json::from_slice::<Value>(&bytes).ok()?.as_object().cloned()
}

impl Secrets {
    /// Takes what other hosts saved since, before a change is written.
    fn reload(&mut self) {
        if let Some(sealed) = read_sealed(&self.file) {
            self.sealed = sealed;
        }
    }

    pub fn load(user_data: &Path) -> Self {
        let file = user_data.join("User").join("secrets.json");
        let sealed = read_sealed(&file).unwrap_or_default();
        Secrets { file, sealed, memory: HashMap::new() }
    }

    /// `$getPassword(extensionId, key)`.
    pub fn get(&self, extension_id: &str, key: &str) -> Option<String> {
        let entry = entry_key(extension_id, key);
        if let Some(value) = self.memory.get(&entry) {
            return Some(value.clone());
        }
        let encoded = self.sealed.get(&entry)?.as_str()?;
        let sealed = base64::engine::general_purpose::STANDARD.decode(encoded).ok()?;
        String::from_utf8(dpapi::unseal(&sealed)?).ok()
    }

    /// `$setPassword(extensionId, key, value)`.
    pub fn set(&mut self, extension_id: &str, key: &str, value: &str) {
        let entry = entry_key(extension_id, key);
        match dpapi::seal(value.as_bytes()) {
            Some(sealed) => {
                let _writing = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                self.reload();
                self.sealed.insert(entry, Value::String(base64::engine::general_purpose::STANDARD.encode(sealed)));
                self.save();
            }
            None => {
                self.memory.insert(entry, value.to_owned());
            }
        }
    }

    /// `$deletePassword(extensionId, key)`.
    pub fn delete(&mut self, extension_id: &str, key: &str) {
        let entry = entry_key(extension_id, key);
        self.memory.remove(&entry);
        let _writing = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        self.reload();
        if self.sealed.remove(&entry).is_some() {
            self.save();
        }
    }

    /// `$getKeys(extensionId)`.
    pub fn keys(&self, extension_id: &str) -> Vec<String> {
        let prefix = format!("{}/", extension_id.to_lowercase());
        self.sealed.keys().chain(self.memory.keys()).filter_map(|entry| entry.strip_prefix(&prefix)).map(str::to_owned).collect()
    }

    fn save(&self) {
        if let Some(parent) = self.file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_vec(&Value::Object(self.sealed.clone())) {
            let _ = std::fs::write(&self.file, text);
        }
    }
}

#[cfg(windows)]
mod dpapi {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};

    fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr() as *mut u8 }
    }

    fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        // SAFETY: DPAPI filled `out` with a LocalAlloc'd buffer of `cbData` bytes, freed here once copied.
        unsafe {
            let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(out.pbData as _);
            bytes
        }
    }

    pub fn seal(plain: &[u8]) -> Option<Vec<u8>> {
        let input = blob(plain);
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: valid in and out blobs; no prompt, entropy or description.
        let ok = unsafe { CryptProtectData(&input, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) };
        (ok != 0).then(|| take(out))
    }

    pub fn unseal(sealed: &[u8]) -> Option<Vec<u8>> {
        let input = blob(sealed);
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: as in `seal`.
        let ok = unsafe { CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) };
        (ok != 0).then(|| take(out))
    }
}

#[cfg(not(windows))]
mod dpapi {
    pub fn seal(_plain: &[u8]) -> Option<Vec<u8>> {
        None
    }

    pub fn unseal(_sealed: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_round_trip() {
        let folder = std::env::temp_dir().join(format!("mirai-secrets-test-{}", std::process::id()));
        let mut secrets = Secrets::load(&folder);
        secrets.set("Pub.Ext", "token", "s3cret");
        let again = Secrets::load(&folder);
        let value = again.get("pub.ext", "token").or_else(|| secrets.get("pub.ext", "token"));
        let keys = secrets.keys("PUB.EXT");
        secrets.delete("pub.ext", "token");
        let file_text = std::fs::read_to_string(folder.join("User").join("secrets.json")).unwrap_or_default();
        std::fs::remove_dir_all(&folder).ok();
        assert_eq!(value.as_deref(), Some("s3cret"));
        assert_eq!(keys, vec!["token".to_string()]);
        assert!(!file_text.contains("s3cret"));
    }
}

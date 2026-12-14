//! Mirai's own secret store: `~/.mirai/secrets.db` (SQLite), one row per secret (`mirai:<project>:<kind>`).
//! Values are encrypted with Windows DPAPI (CryptProtectData), so they only decrypt for this Windows user on this
//! machine; a copied secrets.db is useless. Secrets are never logged or returned to MCP callers.

use anyhow::{Context, Result};
use std::path::PathBuf;

fn database_path() -> PathBuf {
    paths::mirai_dir().join("secrets.db")
}

fn open() -> Result<rusqlite::Connection> {
    std::fs::create_dir_all(paths::mirai_dir())?;
    let database = rusqlite::Connection::open(database_path()).context("open secrets.db")?;
    database.execute("create table if not exists secrets (name text primary key, value blob not null)", [])?;
    Ok(database)
}

pub fn save(name: &str, secret: &str) -> Result<()> {
    let sealed = dpapi::protect(secret.as_bytes())?;
    open()?.execute("insert into secrets (name, value) values (?1, ?2) on conflict(name) do update set value = excluded.value", rusqlite::params![name, sealed])?;
    Ok(())
}

pub fn read(name: &str) -> Option<String> {
    let sealed: Vec<u8> = open().ok()?.query_row("select value from secrets where name = ?1", [name], |row| row.get(0)).ok()?;
    String::from_utf8(dpapi::unprotect(&sealed).ok()?).ok()
}

pub fn delete(name: &str) {
    if let Ok(database) = open() {
        let _ = database.execute("delete from secrets where name = ?1", [name]);
    }
}

/// Names only (never values), for the settings page.
pub fn names() -> Vec<String> {
    let Ok(database) = open() else { return Vec::new() };
    let Ok(mut query) = database.prepare("select name from secrets order by name") else { return Vec::new() };
    query.query_map([], |row| row.get(0)).map(|rows| rows.flatten().collect()).unwrap_or_default()
}

pub fn database_target(project_name: &str) -> String {
    format!("mirai:{project_name}:mysql")
}

pub fn mysql_target(id: &str) -> String {
    format!("mirai:mysql:{id}")
}

pub fn connector_password_name(connector_id: &str) -> String {
    format!("mirai:connector:{connector_id}:password")
}

pub fn connector_has_password(connector_id: &str) -> bool {
    names().contains(&connector_password_name(connector_id))
}

#[cfg(windows)]
mod dpapi {
    use anyhow::{Result, bail};
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CryptProtectData, CryptUnprotectData};

    fn run(input: &[u8], protect: bool) -> Result<Vec<u8>> {
        let input_blob = CRYPT_INTEGER_BLOB { cbData: input.len() as u32, pbData: input.as_ptr() as *mut u8 };
        let mut output_blob = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        let done = unsafe {
            if protect {
                CryptProtectData(&input_blob, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0, &mut output_blob)
            } else {
                CryptUnprotectData(&input_blob, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0, &mut output_blob)
            }
        };
        if done == 0 || output_blob.pbData.is_null() {
            bail!("Windows could not {} the secret", if protect { "encrypt" } else { "decrypt" });
        }
        let bytes = unsafe { std::slice::from_raw_parts(output_blob.pbData, output_blob.cbData as usize).to_vec() };
        unsafe { LocalFree(output_blob.pbData as _) };
        Ok(bytes)
    }

    pub fn protect(plain: &[u8]) -> Result<Vec<u8>> {
        run(plain, true)
    }

    pub fn unprotect(sealed: &[u8]) -> Result<Vec<u8>> {
        run(sealed, false)
    }
}

#[cfg(not(windows))]
mod dpapi {
    use anyhow::{Result, bail};

    pub fn protect(_: &[u8]) -> Result<Vec<u8>> {
        bail!("secrets need Windows DPAPI")
    }

    pub fn unprotect(_: &[u8]) -> Result<Vec<u8>> {
        bail!("secrets need Windows DPAPI")
    }
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn saves_reads_and_deletes_encrypted() {
        let _lock = crate::TEST_HOME_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let home = std::env::temp_dir().join(format!("mirai-secrets-test-{}", std::process::id()));
        unsafe { std::env::set_var("MIRAI_HOME", &home) };
        let name = "mirai:test:mysql";
        super::save(name, "not-a-real-secret").unwrap();
        assert_eq!(super::read(name).as_deref(), Some("not-a-real-secret"));
        let raw = std::fs::read(home.join("secrets.db")).unwrap();
        assert!(!raw.windows(17).any(|window| window == b"not-a-real-secret"), "value must not be stored in plain text");
        assert_eq!(super::names(), vec![name.to_string()]);
        super::delete(name);
        assert_eq!(super::read(name), None);
        let _ = std::fs::remove_dir_all(home);
    }
}

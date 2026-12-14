//! Small Windows helpers shared by both sides.

use std::fs::File;
use std::os::windows::io::FromRawHandle as _;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Foundation::{HANDLE, LocalFree};
use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CryptUnprotectData};
use windows_sys::Win32::System::Console::{GetStdHandle, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
use windows_sys::Win32::System::Pipes::CreatePipe;

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn last_error(action: &str) -> String {
    format!("{action} failed: {}", std::io::Error::last_os_error())
}

/// Mirai's stdin and stdout as files. They stay open for the whole run.
pub fn std_input() -> HANDLE {
    unsafe { GetStdHandle(STD_INPUT_HANDLE) }
}

pub fn std_output() -> HANDLE {
    unsafe { GetStdHandle(STD_OUTPUT_HANDLE) }
}

/// A `File` over a handle this process owns for its whole run.
pub fn file_of(handle: HANDLE) -> std::mem::ManuallyDrop<File> {
    std::mem::ManuallyDrop::new(unsafe { File::from_raw_handle(handle as _) })
}

/// (read end, write end), neither inherited.
pub fn pipe() -> Result<(HANDLE, HANDLE), String> {
    let (mut read_end, mut write_end): (HANDLE, HANDLE) = (std::ptr::null_mut(), std::ptr::null_mut());
    if unsafe { CreatePipe(&mut read_end, &mut write_end, std::ptr::null(), 0) } == 0 {
        return Err(last_error("CreatePipe"));
    }
    Ok((read_end, write_end))
}

pub fn password_file(user_name: &str) -> PathBuf {
    let home = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".agy-users").join(format!("{user_name}.pass"))
}

/// Decrypts a `ConvertFrom-SecureString` file (hex of a DPAPI blob only this Windows user can open).
pub fn read_password(path: &Path) -> Result<String, String> {
    let hex = std::fs::read_to_string(path).map_err(|error| format!("read {}: {error}", path.display()))?;
    let hex = hex.trim();
    let encrypted: Vec<u8> = (0..hex.len()).step_by(2).map(|index| u8::from_str_radix(hex.get(index..index + 2).unwrap_or("zz"), 16)).collect::<Result<_, _>>().map_err(|_| "password file is not hex".to_string())?;
    unsafe {
        let input = CRYPT_INTEGER_BLOB { cbData: encrypted.len() as u32, pbData: encrypted.as_ptr() as *mut u8 };
        let mut output: CRYPT_INTEGER_BLOB = std::mem::zeroed();
        if CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0, &mut output) == 0 {
            return Err(format!("could not decrypt {} (wrong Windows user?)", path.display()));
        }
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let utf16: Vec<u16> = bytes.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
        LocalFree(output.pbData as _);
        Ok(String::from_utf16_lossy(&utf16))
    }
}

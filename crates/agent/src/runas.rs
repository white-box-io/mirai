//! Start a program as another local Windows user with piped stdin/stdout/stderr.
//! Used for Antigravity: each account is its own Windows user, so each keeps its own Google
//! login (Windows Credential Manager is per user). Replaces a PowerShell launcher (~60 MB each).
//!
//! The password file is what PowerShell's `ConvertFrom-SecureString` wrote: hex of a
//! DPAPI blob that only this Windows user can decrypt.

use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};

pub struct RunAsChild {
    pub pid: u32,
    pub stdin: std::fs::File,
    pub stdout: std::fs::File,
    pub stderr: std::fs::File,
    /// Kills the process when dropped.
    pub process: ProcessHandle,
}

pub struct ProcessHandle(isize);

pub fn password_file(user_name: &str) -> PathBuf {
    let home = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".agy-users").join(format!("{user_name}.pass"))
}

/// A clear error when the user has no stored password file.
pub fn check_password_file(user_name: &str) -> Result<()> {
    let path = password_file(user_name);
    if path.is_file() {
        return Ok(());
    }
    bail!("no password file for Windows user {user_name} (expected {}); set the account up again", path.display())
}

/// Overwrites the text with zeros before it is freed.
fn wipe(text: String) {
    wipe_units(&mut text.into_bytes());
}

/// Volatile writes keep the compiler from dropping the zeroing.
fn wipe_units<T: Copy + Default>(units: &mut [T]) {
    for unit in units.iter_mut() {
        unsafe { std::ptr::write_volatile(unit, T::default()) };
    }
}

/// Environment for the other user: system basics plus that user's own profile folders.
fn environment_for(user_name: &str) -> Vec<(String, String)> {
    const KEPT: [&str; 14] = [
        "SystemRoot", "SystemDrive", "windir", "ComSpec", "PATH", "PATHEXT", "OS", "PROCESSOR_ARCHITECTURE",
        "NUMBER_OF_PROCESSORS", "ProgramFiles", "ProgramFiles(x86)", "ProgramData", "CommonProgramFiles", "PUBLIC",
    ];
    let home = crate::profile_folder::profile_folder(user_name);
    let mut variables: Vec<(String, String)> =
        KEPT.iter().filter_map(|name| Some((name.to_string(), std::env::var(name).ok()?))).collect();
    variables.extend([
        ("USERNAME".to_string(), user_name.to_string()),
        ("USERPROFILE".to_string(), home.clone()),
        ("HOME".to_string(), home.clone()),
        ("APPDATA".to_string(), format!(r"{home}\AppData\Roaming")),
        ("LOCALAPPDATA".to_string(), format!(r"{home}\AppData\Local")),
        ("TEMP".to_string(), format!(r"{home}\AppData\Local\Temp")),
        ("TMP".to_string(), format!(r"{home}\AppData\Local\Temp")),
    ]);
    variables.sort_by_key(|(name, _)| name.to_uppercase());
    variables
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::mem::{size_of, zeroed};
    use std::os::windows::io::FromRawHandle;
    use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT};
    use windows_sys::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
    use windows_sys::Win32::System::Pipes::CreatePipe;
    use windows_sys::Win32::System::Threading::{
        CreateProcessWithLogonW, TerminateProcess, CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, LOGON_WITH_PROFILE,
        PROCESS_INFORMATION, STARTF_USESHOWWINDOW, STARTF_USESTDHANDLES, STARTUPINFOW,
    };

    impl Drop for ProcessHandle {
        fn drop(&mut self) {
            unsafe {
                TerminateProcess(self.0 as HANDLE, 1);
                CloseHandle(self.0 as HANDLE);
            }
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Decrypt a `ConvertFrom-SecureString` file into the plain password.
    pub fn read_password(path: &Path) -> Result<String> {
        let hex = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        let hex = hex.trim();
        let encrypted: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&hex[index..index + 2], 16))
            .collect::<std::result::Result<_, _>>()
            .context("password file is not hex")?;
        unsafe {
            let input = CRYPT_INTEGER_BLOB { cbData: encrypted.len() as u32, pbData: encrypted.as_ptr() as *mut u8 };
            let mut output: CRYPT_INTEGER_BLOB = zeroed();
            if CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0, &mut output) == 0 {
                bail!("could not decrypt {} (wrong Windows user?)", path.display());
            }
            let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
            let utf16: Vec<u16> = bytes.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
            LocalFree(output.pbData as _);
            Ok(String::from_utf16_lossy(&utf16))
        }
    }

    /// One pipe: (end the child gets, end we keep). Our end is not inherited.
    fn pipe(child_reads: bool) -> Result<(HANDLE, HANDLE)> {
        unsafe {
            let attributes = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: std::ptr::null_mut(), bInheritHandle: 1 };
            let (mut read_end, mut write_end): (HANDLE, HANDLE) = (std::ptr::null_mut(), std::ptr::null_mut());
            if CreatePipe(&mut read_end, &mut write_end, &attributes, 0) == 0 {
                bail!("CreatePipe failed");
            }
            let (child_end, our_end) = if child_reads { (read_end, write_end) } else { (write_end, read_end) };
            SetHandleInformation(our_end, HANDLE_FLAG_INHERIT, 0);
            Ok((child_end, our_end))
        }
    }

    pub fn spawn(user_name: &str, program: &Path, args: &[&str], working_folder: &Path) -> Result<RunAsChild> {
        check_password_file(user_name)?;
        let password = read_password(&password_file(user_name))?;
        let mut password_wide = wide(&password);
        wipe(password);
        let (child_stdin, our_stdin) = pipe(true)?;
        let (child_stdout, our_stdout) = pipe(false)?;
        let (child_stderr, our_stderr) = pipe(false)?;

        let mut command_line = format!("\"{}\"", program.display());
        for argument in args {
            command_line.push_str(&format!(" \"{argument}\""));
        }
        let mut command_line = wide(&command_line);
        let environment: Vec<u16> = environment_for(user_name)
            .iter()
            .flat_map(|(name, value)| format!("{name}={value}").encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>())
            .chain(std::iter::once(0))
            .collect();

        unsafe {
            let mut startup: STARTUPINFOW = zeroed();
            startup.cb = size_of::<STARTUPINFOW>() as u32;
            startup.dwFlags = STARTF_USESTDHANDLES | STARTF_USESHOWWINDOW;
            startup.wShowWindow = 0; // SW_HIDE
            startup.hStdInput = child_stdin;
            startup.hStdOutput = child_stdout;
            startup.hStdError = child_stderr;
            let mut process: PROCESS_INFORMATION = zeroed();
            let started = CreateProcessWithLogonW(
                wide(user_name).as_ptr(),
                wide(".").as_ptr(),
                password_wide.as_ptr(),
                LOGON_WITH_PROFILE,
                wide(&program.to_string_lossy()).as_ptr(),
                command_line.as_mut_ptr(),
                CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW,
                environment.as_ptr() as *const _,
                wide(&working_folder.to_string_lossy()).as_ptr(),
                &startup,
                &mut process,
            );
            wipe_units(&mut password_wide);
            CloseHandle(child_stdin);
            CloseHandle(child_stdout);
            CloseHandle(child_stderr);
            if started == 0 {
                let os_error = std::io::Error::last_os_error();
                CloseHandle(our_stdin);
                CloseHandle(our_stdout);
                CloseHandle(our_stderr);
                let code = os_error.raw_os_error().unwrap_or(0) as u32;
                if let Some(message) = crate::winproc::logon_error_message(code, user_name) {
                    bail!(message);
                }
                bail!("CreateProcessWithLogonW failed: {os_error}");
            }
            CloseHandle(process.hThread);
            Ok(RunAsChild {
                pid: process.dwProcessId,
                stdin: std::fs::File::from_raw_handle(our_stdin as _),
                stdout: std::fs::File::from_raw_handle(our_stdout as _),
                stderr: std::fs::File::from_raw_handle(our_stderr as _),
                process: ProcessHandle(process.hProcess as isize),
            })
        }
    }
}

#[cfg(windows)]
pub use imp::spawn;

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn missing_password_file_gives_a_clear_error() {
        let error = check_password_file("no-such-agy-user-xyz").unwrap_err().to_string();
        assert!(error.contains("no password file"));
    }

    #[::core::prelude::v1::test]
    fn wipe_zeroes_every_unit() {
        let mut units = [1u16, 2, 3];
        wipe_units(&mut units);
        assert_eq!(units, [0, 0, 0]);
    }
}

#[cfg(not(windows))]
pub fn spawn(_: &str, _: &Path, _: &[&str], _: &Path) -> Result<RunAsChild> {
    bail!("running as another user is Windows only")
}

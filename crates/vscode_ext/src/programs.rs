//! An extension's own programs: language servers and other executables it starts from its folder. Windows won't
//! delete or replace a running program's file, and the extension host lets these outlive it, so removing or
//! updating an extension ends them first. Only processes whose executable sits inside that folder are touched.

use std::path::Path;

/// `path` lower case with `\` separators and no `\\?\` prefix, so Windows paths compare as Windows does.
fn comparable(path: &str) -> String {
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    path.replace('/', "\\").to_lowercase()
}

/// The prefixes a program inside `folder` starts with: the path as given and its resolved form.
fn folder_prefixes(folder: &Path) -> Vec<String> {
    let mut prefixes = Vec::new();
    let resolved = std::fs::canonicalize(folder).ok();
    for path in std::iter::once(folder.to_path_buf()).chain(resolved) {
        let mut prefix = comparable(&path.to_string_lossy());
        while prefix.ends_with('\\') {
            prefix.pop();
        }
        if prefix.is_empty() {
            continue;
        }
        prefix.push('\\');
        if !prefixes.contains(&prefix) {
            prefixes.push(prefix);
        }
    }
    prefixes
}

fn is_inside(executable: &str, prefixes: &[String]) -> bool {
    let executable = comparable(executable);
    prefixes.iter().any(|prefix| executable.starts_with(prefix.as_str()))
}

/// Ends every process whose executable is inside `folder` and waits briefly for each to exit. Returns how many ended.
pub(crate) fn stop_programs_in(folder: &Path) -> usize {
    if !folder.is_dir() {
        return 0;
    }
    let prefixes = folder_prefixes(folder);
    if prefixes.is_empty() {
        return 0;
    }
    imp::stop_matching(|executable| is_inside(executable, &prefixes))
}

#[cfg(windows)]
mod imp {
    use std::mem::{size_of, zeroed};

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, QueryFullProcessImageNameW, TerminateProcess,
        WaitForSingleObject,
    };

    /// How long to wait for one ended process to be gone (its files unlock when it is).
    const EXIT_WAIT_MS: u32 = 3000;

    struct OwnedHandle(HANDLE);

    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            // SAFETY: the handle came from OpenProcess or CreateToolhelp32Snapshot and only this guard closes it.
            unsafe { CloseHandle(self.0) };
        }
    }

    fn open(pid: u32, access: u32) -> Option<OwnedHandle> {
        // SAFETY: plain call; a null result means the process could not be opened.
        let handle = unsafe { OpenProcess(access, 0, pid) };
        (!handle.is_null()).then(|| OwnedHandle(handle))
    }

    fn process_ids() -> Vec<u32> {
        let mut ids = Vec::new();
        // SAFETY: the snapshot handle is checked, closed by the guard, and the entry has its size set.
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return ids;
            }
            let _guard = OwnedHandle(snapshot);
            let mut entry: PROCESSENTRY32W = zeroed();
            entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut has_entry = Process32FirstW(snapshot, &mut entry) != 0;
            while has_entry {
                ids.push(entry.th32ProcessID);
                has_entry = Process32NextW(snapshot, &mut entry) != 0;
            }
        }
        ids
    }

    fn executable(handle: HANDLE) -> Option<String> {
        let mut buffer = [0u16; 1024];
        let mut length = buffer.len() as u32;
        // SAFETY: the buffer and its length match; the handle has query rights.
        let succeeded = unsafe { QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut length) } != 0;
        succeeded.then(|| String::from_utf16_lossy(&buffer[..length as usize]))
    }

    pub(super) fn stop_matching(matches: impl Fn(&str) -> bool) -> usize {
        let own = std::process::id();
        let mut stopped = 0;
        for pid in process_ids() {
            if pid == 0 || pid == own {
                continue;
            }
            // Look first with query rights only, so other processes are never opened for anything more.
            let inside = open(pid, PROCESS_QUERY_LIMITED_INFORMATION).and_then(|process| executable(process.0)).is_some_and(|path| matches(path.as_str()));
            if !inside {
                continue;
            }
            let Some(process) = open(pid, PROCESS_TERMINATE | PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION) else { continue };
            // The pid may have been reused between the two opens: check the executable again on this handle.
            if !executable(process.0).is_some_and(|path| matches(path.as_str())) {
                continue;
            }
            // SAFETY: the handle has terminate and synchronize rights and stays open for both calls.
            unsafe {
                if TerminateProcess(process.0, 1) != 0 {
                    WaitForSingleObject(process.0, EXIT_WAIT_MS);
                    stopped += 1;
                }
            }
        }
        stopped
    }
}

#[cfg(not(windows))]
mod imp {
    /// Other systems delete files that running programs use, so nothing needs ending.
    pub(super) fn stop_matching(_matches: impl Fn(&str) -> bool) -> usize {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_only_programs_inside_the_folder() {
        let prefixes = vec![comparable(r"C:\Users\me\.mirai\vscode-extensions\Codeium.codeium") + "\\"];
        assert!(is_inside(r"c:\users\me\.mirai\vscode-extensions\codeium.codeium\dist\abc\language_server_windows_x64.exe", &prefixes));
        assert!(is_inside(r"\\?\C:\Users\me\.mirai\vscode-extensions\Codeium.codeium\bin\x.exe", &prefixes));
        assert!(!is_inside(r"C:\Users\me\.mirai\vscode-extensions\Codeium.codeium-other\x.exe", &prefixes));
        assert!(!is_inside(r"C:\Program Files\nodejs\node.exe", &prefixes));
    }
}

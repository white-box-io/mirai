//! Runs inside Mirai's terminal as you: starts the inner side as the account's Windows user, then relays.

use std::io::{Read as _, Write as _};
use std::path::PathBuf;
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, SetHandleInformation, HANDLE_FLAG_INHERIT};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::System::Console::{
    CONSOLE_SCREEN_BUFFER_INFO, DISABLE_NEWLINE_AUTO_RETURN, ENABLE_PROCESSED_OUTPUT, ENABLE_VIRTUAL_TERMINAL_INPUT, ENABLE_VIRTUAL_TERMINAL_PROCESSING,
    GetConsoleScreenBufferInfo, ReadConsoleW, SetConsoleCP, SetConsoleMode, SetConsoleOutputCP,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateProcessWithLogonW, GetExitCodeProcess, INFINITE, LOGON_WITH_PROFILE, PROCESS_INFORMATION, STARTF_USESHOWWINDOW,
    STARTF_USESTDHANDLES, STARTUPINFOW, WaitForSingleObject,
};

use crate::{frames, quote, win};

const UTF8: u32 = 65001;
const SIZE_POLL: Duration = Duration::from_millis(200);

fn console_size() -> (u16, u16) {
    let mut info: CONSOLE_SCREEN_BUFFER_INFO = unsafe { std::mem::zeroed() };
    if unsafe { GetConsoleScreenBufferInfo(win::std_output(), &mut info) } == 0 {
        return (80, 24);
    }
    let columns = (info.srWindow.Right - info.srWindow.Left + 1).max(1) as u16;
    let rows = (info.srWindow.Bottom - info.srWindow.Top + 1).max(1) as u16;
    (columns, rows)
}

/// Keys arrive as VT sequences, Ctrl+C as a byte; output is passed through untouched.
fn raw_console() {
    unsafe {
        SetConsoleCP(UTF8);
        SetConsoleOutputCP(UTF8);
        SetConsoleMode(win::std_input(), ENABLE_VIRTUAL_TERMINAL_INPUT);
        SetConsoleMode(win::std_output(), ENABLE_PROCESSED_OUTPUT | ENABLE_VIRTUAL_TERMINAL_PROCESSING | DISABLE_NEWLINE_AUTO_RETURN);
    }
}

/// System basics plus the other user's own profile folders.
fn environment_for(user_name: &str) -> Vec<u16> {
    const KEPT: [&str; 14] = [
        "SystemRoot", "SystemDrive", "windir", "ComSpec", "PATH", "PATHEXT", "OS", "PROCESSOR_ARCHITECTURE", "NUMBER_OF_PROCESSORS", "ProgramFiles", "ProgramFiles(x86)",
        "ProgramData", "CommonProgramFiles", "PUBLIC",
    ];
    let home = crate::profile_folder::profile_folder(user_name);
    let mut variables: Vec<(String, String)> = KEPT.iter().filter_map(|name| Some((name.to_string(), std::env::var(name).ok()?))).collect();
    variables.extend([
        ("USERNAME".to_string(), user_name.to_string()),
        ("USERPROFILE".to_string(), home.clone()),
        ("HOME".to_string(), home.clone()),
        ("APPDATA".to_string(), format!(r"{home}\AppData\Roaming")),
        ("LOCALAPPDATA".to_string(), format!(r"{home}\AppData\Local")),
        ("TEMP".to_string(), format!(r"{home}\AppData\Local\Temp")),
        ("TMP".to_string(), format!(r"{home}\AppData\Local\Temp")),
        ("TERM".to_string(), "xterm-256color".to_string()),
        ("COLORTERM".to_string(), "truecolor".to_string()),
    ]);
    variables.sort_by_key(|(name, _)| name.to_uppercase());
    variables.iter().flat_map(|(name, value)| format!("{name}={value}").encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>()).chain(std::iter::once(0)).collect()
}

/// One inheritable pipe end for the child, our end kept private: (child end, our end).
fn child_pipe(child_reads: bool) -> Result<(HANDLE, HANDLE), String> {
    let attributes = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: std::ptr::null_mut(), bInheritHandle: 1 };
    let (mut read_end, mut write_end): (HANDLE, HANDLE) = (std::ptr::null_mut(), std::ptr::null_mut());
    if unsafe { CreatePipe(&mut read_end, &mut write_end, &attributes, 0) } == 0 {
        return Err(win::last_error("CreatePipe"));
    }
    let (child_end, our_end) = if child_reads { (read_end, write_end) } else { (write_end, read_end) };
    unsafe { SetHandleInformation(our_end, HANDLE_FLAG_INHERIT, 0) };
    Ok((child_end, our_end))
}

struct Inner {
    process: HANDLE,
    stdin: HANDLE,
    stdout: HANDLE,
}

fn start_inner(user_name: &str, password: &str, command_line: &str, working_folder: &str) -> Result<Inner, String> {
    let program = std::env::current_exe().map_err(|error| format!("own path: {error}"))?;
    let (child_stdin, our_stdin) = child_pipe(true)?;
    let (child_stdout, our_stdout) = child_pipe(false)?;
    let mut command_line = win::wide(command_line);
    let environment = environment_for(user_name);
    let mut startup: STARTUPINFOW = unsafe { std::mem::zeroed() };
    startup.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    startup.dwFlags = STARTF_USESTDHANDLES | STARTF_USESHOWWINDOW;
    startup.wShowWindow = 0;
    startup.hStdInput = child_stdin;
    startup.hStdOutput = child_stdout;
    startup.hStdError = child_stdout;
    let mut process: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    let started = unsafe {
        CreateProcessWithLogonW(
            win::wide(user_name).as_ptr(),
            win::wide(".").as_ptr(),
            win::wide(password).as_ptr(),
            LOGON_WITH_PROFILE,
            win::wide(&program.to_string_lossy()).as_ptr(),
            command_line.as_mut_ptr(),
            CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW,
            environment.as_ptr() as *const _,
            win::wide(working_folder).as_ptr(),
            &startup,
            &mut process,
        )
    };
    unsafe {
        CloseHandle(child_stdin);
        CloseHandle(child_stdout);
    }
    if started == 0 {
        return Err(win::last_error(&format!("start as {user_name}")));
    }
    unsafe { CloseHandle(process.hThread) };
    Ok(Inner { process: process.hProcess, stdin: our_stdin, stdout: our_stdout })
}

/// Console keys (UTF-16) → UTF-8 INPUT frames. A surrogate split across reads waits for its partner.
fn relay_keys(inner_stdin: usize) {
    let mut inner_stdin = win::file_of(inner_stdin as HANDLE);
    let mut buffer = [0u16; 1024];
    let mut pending: Vec<u16> = Vec::new();
    loop {
        let mut read = 0u32;
        if unsafe { ReadConsoleW(win::std_input(), buffer.as_mut_ptr() as *mut _, buffer.len() as u32, &mut read, std::ptr::null()) } == 0 || read == 0 {
            return;
        }
        pending.extend_from_slice(&buffer[..read as usize]);
        let keep = pending.last().is_some_and(|unit| (0xD800..0xDC00).contains(unit));
        let ready_length = if keep { pending.len() - 1 } else { pending.len() };
        let text = String::from_utf16_lossy(&pending[..ready_length]);
        pending.drain(..ready_length);
        if inner_stdin.write_all(&frames::encode_input(text.as_bytes())).is_err() {
            return;
        }
    }
}

fn relay_size(inner_stdin: usize, mut last: (u16, u16)) {
    let mut inner_stdin = win::file_of(inner_stdin as HANDLE);
    loop {
        std::thread::sleep(SIZE_POLL);
        let size = console_size();
        if size != last {
            last = size;
            if inner_stdin.write_all(&frames::encode_resize(size.0, size.1)).is_err() {
                return;
            }
        }
    }
}

fn relay_screen(inner_stdout: usize) {
    let mut inner_stdout = win::file_of(inner_stdout as HANDLE);
    let mut screen = win::file_of(win::std_output());
    let mut buffer = [0u8; 16 * 1024];
    while let Ok(read) = inner_stdout.read(&mut buffer) {
        if read == 0 || screen.write_all(&buffer[..read]).is_err() {
            return;
        }
    }
}

pub fn run(args: &[String]) -> Result<i32, String> {
    let [user_name, working_folder, _mcp_file, _program, ..] = args else { return Err(crate::USAGE.to_string()) };
    let password = win::read_password(&win::password_file(user_name))?;
    let (columns, rows) = console_size();
    // Only the size goes on the command line (CreateProcessWithLogonW takes at most 1024 characters);
    // the folder, MCP file, program and its arguments (a long first message) follow on stdin.
    let inner_args = vec!["inner".to_string(), columns.to_string(), rows.to_string()];
    let own_path: PathBuf = std::env::current_exe().map_err(|error| format!("own path: {error}"))?;
    let command_line = quote::command_line(&own_path.to_string_lossy(), &inner_args);
    let inner = start_inner(user_name, &password, &command_line, working_folder)?;
    win::file_of(inner.stdin).write_all(&frames::encode_launch(&args[1..])).map_err(|error| format!("send launch: {error}"))?;
    raw_console();

    let (stdin, stdout) = (inner.stdin as usize, inner.stdout as usize);
    std::thread::spawn(move || relay_keys(stdin));
    std::thread::spawn(move || relay_size(stdin, (columns, rows)));
    let screen = std::thread::spawn(move || relay_screen(stdout));

    let mut exit_code = 1u32;
    unsafe {
        WaitForSingleObject(inner.process, INFINITE);
        GetExitCodeProcess(inner.process, &mut exit_code);
    }
    let _ = screen.join();
    Ok(exit_code as i32)
}

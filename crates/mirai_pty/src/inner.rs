//! Runs hidden as the account's Windows user: its own ConPTY with the program in it.
//! Frames come in on stdin (keys, size); the ConPTY's screen goes out on stdout.

use std::io::{Read as _, Write as _};
use std::path::Path;
use std::time::Duration;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Console::{COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole};
use windows_sys::Win32::System::Threading::{
    CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess, INFINITE, InitializeProcThreadAttributeList,
    LPPROC_THREAD_ATTRIBUTE_LIST, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute,
    WaitForSingleObject,
};

use crate::{frames, mcp_config, quote, win};

const DRAIN_TIME: Duration = Duration::from_millis(200);

fn size(columns: u16, rows: u16) -> COORD {
    COORD { X: columns.max(1) as i16, Y: rows.max(1) as i16 }
}

/// Starts `command_line` attached to the pseudo console. Std handles are set invalid on purpose: our own
/// stdin/stdout are pipes, and a child that inherits them would bypass the ConPTY.
fn start_in_console(console: HPCON, command_line: &str, working_folder: &str) -> Result<HANDLE, String> {
    unsafe {
        let mut list_size = 0usize;
        InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &mut list_size);
        let mut list_memory = vec![0u8; list_size];
        let list = list_memory.as_mut_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST;
        if InitializeProcThreadAttributeList(list, 1, 0, &mut list_size) == 0 {
            return Err(win::last_error("InitializeProcThreadAttributeList"));
        }
        if UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize, console as *const _, std::mem::size_of::<HPCON>(), std::ptr::null_mut(), std::ptr::null()) == 0 {
            return Err(win::last_error("UpdateProcThreadAttribute"));
        }
        let mut startup: STARTUPINFOEXW = std::mem::zeroed();
        startup.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        startup.StartupInfo.hStdInput = INVALID_HANDLE_VALUE;
        startup.StartupInfo.hStdOutput = INVALID_HANDLE_VALUE;
        startup.StartupInfo.hStdError = INVALID_HANDLE_VALUE;
        startup.lpAttributeList = list;
        let mut command_line = win::wide(command_line);
        let mut process: PROCESS_INFORMATION = std::mem::zeroed();
        let started = CreateProcessW(
            std::ptr::null(),
            command_line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
            std::ptr::null(),
            win::wide(working_folder).as_ptr(),
            &startup.StartupInfo,
            &mut process,
        );
        DeleteProcThreadAttributeList(list);
        if started == 0 {
            return Err(win::last_error("start program"));
        }
        CloseHandle(process.hThread);
        Ok(process.hProcess)
    }
}

fn relay_screen(console_output: usize) {
    let mut console_output = win::file_of(console_output as HANDLE);
    let mut screen = win::file_of(win::std_output());
    let mut buffer = [0u8; 16 * 1024];
    while let Ok(read) = console_output.read(&mut buffer) {
        if read == 0 || screen.write_all(&buffer[..read]).is_err() || screen.flush().is_err() {
            return;
        }
    }
}

/// Ends this process once the program exits, after its last screen bytes went out.
fn exit_with_program(program: usize, console: usize) {
    let mut exit_code = 1u32;
    unsafe {
        WaitForSingleObject(program as HANDLE, INFINITE);
        GetExitCodeProcess(program as HANDLE, &mut exit_code);
    }
    std::thread::sleep(DRAIN_TIME);
    unsafe { ClosePseudoConsole(console as HPCON) };
    std::process::exit(exit_code as i32);
}

pub fn run(args: &[String]) -> Result<i32, String> {
    let [columns, rows] = args else { return Err(crate::USAGE.to_string()) };
    let columns: u16 = columns.parse().map_err(|_| "columns must be a number".to_string())?;
    let rows: u16 = rows.parse().map_err(|_| "rows must be a number".to_string())?;
    let mut frames_in = win::file_of(win::std_input());
    let launch = frames::read_launch(&mut *frames_in).map_err(|error| format!("read launch: {error}"))?;
    let [working_folder, mcp_file, program, program_args @ ..] = launch.as_slice() else { return Err(crate::USAGE.to_string()) };
    if mcp_file != "-" {
        if let Err(message) = mcp_config::merge_file(Path::new(mcp_file)) {
            eprintln!("mirai-pty: {message}");
        }
    }

    let (input_read, input_write) = win::pipe()?;
    let (output_read, output_write) = win::pipe()?;
    let mut console: HPCON = 0 as HPCON;
    let result = unsafe { CreatePseudoConsole(size(columns, rows), input_read, output_write, 0, &mut console) };
    if result != 0 {
        return Err(format!("CreatePseudoConsole failed: 0x{result:08x}"));
    }
    let program_handle = start_in_console(console, &quote::command_line(program, program_args), working_folder)?;
    unsafe {
        CloseHandle(input_read);
        CloseHandle(output_write);
    }

    let (output, program_value, console_value) = (output_read as usize, program_handle as usize, console as usize);
    std::thread::spawn(move || relay_screen(output));
    std::thread::spawn(move || exit_with_program(program_value, console_value));

    let mut keys = win::file_of(input_write);
    while let Ok(Some((kind, payload))) = frames::read_frame(&mut *frames_in) {
        match kind {
            frames::INPUT => {
                if keys.write_all(&payload).is_err() {
                    break;
                }
            }
            frames::RESIZE => {
                if let Some((columns, rows)) = frames::decode_resize(&payload) {
                    unsafe { ResizePseudoConsole(console, size(columns, rows)) };
                }
            }
            _ => {}
        }
    }
    // Input closed (tab closed): give the program a moment to finish on its own, then stop it.
    unsafe {
        if WaitForSingleObject(program_handle, DRAIN_TIME.as_millis() as u32) != WAIT_OBJECT_0 {
            TerminateProcess(program_handle, 1);
        }
    }
    std::thread::sleep(DRAIN_TIME * 2);
    unsafe { ClosePseudoConsole(console) };
    Ok(1)
}

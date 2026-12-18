//! Per-run Windows job object: cancel kills the test process and every child it started.
//! Mirrors the pattern in crates/terminal/src/job.rs.

use std::process::Command;

#[cfg(windows)]
mod imp {
    use std::mem::{size_of, zeroed};
    use std::os::windows::process::CommandExt as _;
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE};

    pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    pub const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;

    pub struct RunJob {
        handle: HANDLE,
        pid: AtomicU32,
        terminated: AtomicBool,
    }

    unsafe impl Send for RunJob {}
    unsafe impl Sync for RunJob {}

    impl RunJob {
        pub fn new() -> Self {
            let handle = unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if job.is_null() {
                    std::ptr::null_mut()
                } else {
                    let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
                    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                    let ok = SetInformationJobObject(
                        job,
                        JobObjectExtendedLimitInformation,
                        &limits as *const _ as *const _,
                        size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                    );
                    if ok == 0 {
                        CloseHandle(job);
                        std::ptr::null_mut()
                    } else {
                        job
                    }
                }
            };
            Self {
                handle,
                pid: AtomicU32::new(0),
                terminated: AtomicBool::new(false),
            }
        }

        pub fn attach(&self, pid: u32) {
            self.pid.store(pid, Ordering::SeqCst);
            if self.handle.is_null() {
                return;
            }
            unsafe {
                let process = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
                if process.is_null() {
                    return;
                }
                AssignProcessToJobObject(self.handle, process);
                CloseHandle(process);
            }
            if self.terminated.load(Ordering::SeqCst) {
                unsafe {
                    TerminateJobObject(self.handle, 1);
                }
            }
        }

        pub fn terminate(&self) {
            self.terminated.store(true, Ordering::SeqCst);
            if !self.handle.is_null() && unsafe { TerminateJobObject(self.handle, 1) } != 0 {
                return;
            }
            let pid = self.pid.load(Ordering::SeqCst);
            if pid != 0 {
                let _ = Command::new("taskkill")
                    .args(["/PID", &pid.to_string(), "/T", "/F"])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn();
            }
        }
    }

    impl Drop for RunJob {
        fn drop(&mut self) {
            if !self.handle.is_null() {
                unsafe { CloseHandle(self.handle) };
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::process::Command;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

    pub const CREATE_NO_WINDOW: u32 = 0;

    pub struct RunJob {
        pid: AtomicU32,
        terminated: AtomicBool,
    }

    impl RunJob {
        pub fn new() -> Self {
            Self {
                pid: AtomicU32::new(0),
                terminated: AtomicBool::new(false),
            }
        }

        pub fn attach(&self, pid: u32) {
            self.pid.store(pid, Ordering::SeqCst);
        }

        pub fn terminate(&self) {
            self.terminated.store(true, Ordering::SeqCst);
            let pid = self.pid.load(Ordering::SeqCst);
            if pid != 0 {
                let _ = Command::new("kill").args(["-9", &pid.to_string()]).status();
            }
        }
    }
}

pub(crate) use imp::RunJob;

/// Apply CREATE_NO_WINDOW on Windows (no console flash for child tools).
pub(crate) fn hide_window(command: &mut Command) {
    set_process_flags(command, false);
}

/// Apply CREATE_NO_WINDOW plus BELOW_NORMAL_PRIORITY_CLASS on Windows.
pub(crate) fn set_low_priority(command: &mut Command) {
    set_process_flags(command, true);
}

fn set_process_flags(command: &mut Command, below_normal: bool) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        let mut flags = imp::CREATE_NO_WINDOW;
        if below_normal {
            flags |= imp::BELOW_NORMAL_PRIORITY_CLASS;
        }
        command.creation_flags(flags);
    }
    #[cfg(not(windows))]
    let _ = (command, below_normal);
}

/// Cargo children run below-normal priority with two build jobs.
pub(crate) fn configure_cargo_command(command: &mut Command) {
    command.env("CARGO_BUILD_JOBS", "2");
    set_low_priority(command);
}



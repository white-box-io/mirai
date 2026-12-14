//! Windows process tricks that keep idle agents cheap:
//! trim (push idle memory out of RAM), freeze/thaw (zero CPU), a job object
//! (all agents die with the app), and RAM/CPU readings for a process tree.

#[derive(Debug, Clone, Copy, Default)]
pub struct Usage {
    pub ram_bytes: u64,
    pub commit_bytes: u64,
    pub cpu_time_ms: u64,
}

#[cfg(windows)]
mod imp {
    use super::Usage;
    use std::collections::HashMap;
    use std::mem::{size_of, zeroed};
    use super::{load_orphans, save_orphans, OrphanRecord, ORPHAN_FILE_LOCK};
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, FILETIME, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::ProcessStatus::{
        EmptyWorkingSet, GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, TerminateProcess,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA, PROCESS_SUSPEND_RESUME, PROCESS_TERMINATE,
    };

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtSuspendProcess(process: HANDLE) -> i32;
        fn NtResumeProcess(process: HANDLE) -> i32;
    }

    struct OwnedHandle(HANDLE);
    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }

    fn open(pid: u32, access: u32) -> Option<OwnedHandle> {
        let handle = unsafe { OpenProcess(access, 0, pid) };
        (!handle.is_null()).then(|| OwnedHandle(handle))
    }

    /// The root pid plus every child, grandchild, and so on.
    pub fn process_tree(root_pid: u32) -> Vec<u32> {
        let mut children_of: HashMap<u32, Vec<u32>> = HashMap::new();
        unsafe {
            let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snapshot == INVALID_HANDLE_VALUE {
                return vec![root_pid];
            }
            let _guard = OwnedHandle(snapshot);
            let mut entry: PROCESSENTRY32W = zeroed();
            entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut has_entry = Process32FirstW(snapshot, &mut entry) != 0;
            while has_entry {
                children_of.entry(entry.th32ParentProcessID).or_default().push(entry.th32ProcessID);
                has_entry = Process32NextW(snapshot, &mut entry) != 0;
            }
        }
        let mut tree = vec![root_pid];
        let mut index = 0;
        while index < tree.len() {
            if let Some(children) = children_of.get(&tree[index]) {
                tree.extend(children.iter().copied().filter(|child| *child != 0));
            }
            index += 1;
        }
        tree
    }

    fn for_each_in_tree(root_pid: u32, access: u32, mut action: impl FnMut(HANDLE)) {
        for pid in process_tree(root_pid) {
            if let Some(handle) = open(pid, access) {
                action(handle.0);
            }
        }
    }

    pub fn trim(root_pid: u32) {
        for_each_in_tree(root_pid, PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION, |handle| unsafe {
            EmptyWorkingSet(handle);
        });
    }

    pub fn freeze(root_pid: u32) {
        for_each_in_tree(root_pid, PROCESS_SUSPEND_RESUME, |handle| unsafe {
            NtSuspendProcess(handle);
        });
    }

    pub fn thaw(root_pid: u32) {
        for_each_in_tree(root_pid, PROCESS_SUSPEND_RESUME, |handle| unsafe {
            NtResumeProcess(handle);
        });
    }

    pub fn usage(root_pid: u32) -> Usage {
        let mut total = Usage::default();
        for_each_in_tree(root_pid, PROCESS_QUERY_LIMITED_INFORMATION, |handle| unsafe {
            let mut counters: PROCESS_MEMORY_COUNTERS_EX = zeroed();
            counters.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
            if GetProcessMemoryInfo(handle, &mut counters as *mut _ as *mut _, counters.cb) != 0 {
                total.ram_bytes += counters.WorkingSetSize as u64;
                total.commit_bytes += counters.PrivateUsage as u64;
            }
            let (mut created, mut exited, mut kernel, mut user): (FILETIME, FILETIME, FILETIME, FILETIME) =
                (zeroed(), zeroed(), zeroed(), zeroed());
            if GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) != 0 {
                total.cpu_time_ms += (filetime_to_100ns(kernel) + filetime_to_100ns(user)) / 10_000;
            }
        });
        total
    }

    /// RAM of this process alone (not its agents).
    pub fn own_ram_bytes() -> u64 {
        let Some(process) = open(std::process::id(), PROCESS_QUERY_LIMITED_INFORMATION) else { return 0 };
        unsafe {
            let mut counters: PROCESS_MEMORY_COUNTERS_EX = zeroed();
            counters.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
            if GetProcessMemoryInfo(process.0, &mut counters as *mut _ as *mut _, counters.cb) != 0 {
                return counters.WorkingSetSize as u64;
            }
        }
        0
    }

    fn filetime_to_100ns(time: FILETIME) -> u64 {
        ((time.dwHighDateTime as u64) << 32) | time.dwLowDateTime as u64
    }

    /// One job for the whole app. Every agent joins it; closing the app kills them all.
    pub struct AgentJob(HANDLE);
    unsafe impl Send for AgentJob {}
    unsafe impl Sync for AgentJob {}

    impl AgentJob {
        pub fn new() -> Option<Self> {
            kill_leftover_orphans();
            unsafe {
                let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if job.is_null() {
                    return None;
                }
                let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    &limits as *const _ as *const _,
                    size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                Some(Self(job))
            }
        }

        /// Puts the process in the job. If that fails the pid is saved so the next start can end it.
        pub fn adopt(&self, pid: u32) {
            let Some(process) = open(pid, PROCESS_SET_QUOTA | PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION) else {
                log_adopt_failure(pid, unsafe { GetLastError() });
                remember_orphan_candidate(pid);
                return;
            };
            if unsafe { AssignProcessToJobObject(self.0, process.0) } == 0 {
                log_adopt_failure(pid, unsafe { GetLastError() });
                remember_orphan_candidate(pid);
            }
        }
    }

    fn log_adopt_failure(pid: u32, code: u32) {
        let reason = super::logon_error_message(code, "the agent user").unwrap_or_else(|| format!("Windows error {code}"));
        eprintln!("[agent] could not add process {pid} to the job object: {reason}; tracking it in orphans.json");
    }

    fn creation_time(handle: HANDLE) -> Option<u64> {
        unsafe {
            let (mut created, mut exited, mut kernel, mut user): (FILETIME, FILETIME, FILETIME, FILETIME) =
                (zeroed(), zeroed(), zeroed(), zeroed());
            (GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) != 0).then(|| filetime_to_100ns(created))
        }
    }

    fn exe_name(handle: HANDLE) -> Option<String> {
        let mut buffer = [0u16; 1024];
        let mut length = buffer.len() as u32;
        let succeeded = unsafe { QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut length) } != 0;
        if !succeeded {
            return None;
        }
        let full_path = String::from_utf16_lossy(&buffer[..length as usize]);
        full_path.rsplit(['\\', '/']).next().map(|name| name.to_lowercase())
    }

    fn identity_of(pid: u32) -> Option<OrphanRecord> {
        let process = open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
        Some(OrphanRecord { pid, exe: exe_name(process.0)?, started: creation_time(process.0)? })
    }

    fn remember_orphan_candidate(pid: u32) {
        let Some(record) = identity_of(pid) else { return };
        let _guard = ORPHAN_FILE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut records = load_orphans();
        records.retain(|existing| existing.pid != pid);
        records.push(record);
        save_orphans(&records);
    }

    fn matches_record(record: &OrphanRecord) -> bool {
        identity_of(record.pid).is_some_and(|live| live.exe == record.exe && live.started == record.started)
    }

    fn kill_record(record: &OrphanRecord) {
        kill_tree(record.pid);
    }

    /// Ends the process and everything it started.
    pub fn kill_tree(root_pid: u32) {
        for pid in process_tree(root_pid) {
            if let Some(process) = open(pid, PROCESS_TERMINATE) {
                unsafe { TerminateProcess(process.0, 1) };
            }
        }
    }

    /// On start: end agents left behind by a crashed Mirai, then clear the file.
    pub fn kill_leftover_orphans() {
        let _guard = ORPHAN_FILE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        for record in load_orphans() {
            if matches_record(&record) {
                eprintln!("[agent] ending leftover agent process {} ({})", record.pid, record.exe);
                kill_record(&record);
            }
        }
        save_orphans(&[]);
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct OrphanRecord {
    pid: u32,
    exe: String,
    started: u64,
}

static ORPHAN_FILE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn orphans_path() -> std::path::PathBuf {
    paths::mirai_dir().join("orphans.json")
}

fn load_orphans() -> Vec<OrphanRecord> {
    let Ok(text) = std::fs::read_to_string(orphans_path()) else { return Vec::new() };
    serde_json::from_str(&text).unwrap_or_default()
}

fn save_orphans(records: &[OrphanRecord]) {
    let Ok(text) = serde_json::to_string_pretty(records) else { return };
    if let Err(error) = paths::safe_file::atomic_write(&orphans_path(), text.as_bytes()) {
        eprintln!("[agent] could not save orphans.json: {error}");
    }
}

/// Windows error 1326 means the stored Windows password no longer works.
pub fn logon_error_message(code: u32, user: &str) -> Option<String> {
    (code == 1326).then(|| format!("Windows password for {user} changed; update it in Accounts"))
}

#[cfg(windows)]
pub use imp::{freeze, kill_tree, own_ram_bytes, thaw, trim, usage, AgentJob};

#[cfg(not(windows))]
mod imp_other {
    use super::Usage;
    pub fn trim(_: u32) {}
    pub fn freeze(_: u32) {}
    pub fn kill_tree(_: u32) {}
    pub fn thaw(_: u32) {}
    pub fn usage(_: u32) -> Usage {
        Usage::default()
    }
    pub fn own_ram_bytes() -> u64 {
        0
    }
    pub struct AgentJob;
    impl AgentJob {
        pub fn new() -> Option<Self> {
            Some(Self)
        }
        pub fn adopt(&self, _: u32) {}
    }
}

#[cfg(not(windows))]
pub use imp_other::{freeze, kill_tree, own_ram_bytes, thaw, trim, usage, AgentJob};

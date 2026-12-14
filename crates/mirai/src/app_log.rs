//! The window program has no console, so every `eprintln!` used to vanish. At start, stderr goes to
//! `~/.mirai/logs/mirai.log`, and a panic writes its message and backtrace there before the app dies.

mod redact;

use std::fs::{self, File, OpenOptions};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;

pub fn log_file() -> PathBuf {
    paths::mirai_dir().join("logs").join("mirai.log")
}

pub fn start() {
    let path = log_file();
    let Some(folder) = path.parent() else { return };
    if fs::create_dir_all(folder).is_err() {
        return;
    }
    if fs::metadata(&path).is_ok_and(|meta| meta.len() > MAX_LOG_BYTES) {
        let _ = fs::rename(&path, folder.join("mirai.old.log"));
    }
    let Ok(file) = OpenOptions::new().create(true).append(true).open(&path) else { return };
    send_stderr_through_redaction(file);
    eprintln!("\n[{}] mirai v{} started", seconds_now(), env!("CARGO_PKG_VERSION"));
    log_panics();
}

fn log_panics() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
        let backtrace = std::backtrace::Backtrace::force_capture();
        let timestamp = seconds_now();
        eprintln!("[{timestamp}] PANIC on thread {thread}: {info}\n{backtrace}");
        append_crash_log(&timestamp, &thread, info, &backtrace);
        default_hook(info);
    }));
}

fn append_crash_log(timestamp: &str, thread: &str, info: &std::panic::PanicHookInfo<'_>, backtrace: &std::backtrace::Backtrace) {
    let path = paths::crash_log_file();
    let Some(folder) = path.parent() else { return };
    if fs::create_dir_all(folder).is_err() {
        return;
    }

    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > 1024 * 1024 {
            if let Ok(bytes) = fs::read(&path) {
                if bytes.len() > 512 * 1024 {
                    let keep = &bytes[bytes.len() - 512 * 1024..];
                    let _ = fs::write(&path, keep);
                }
            }
        }
    }

    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        use std::io::Write as _;
        let _ = writeln!(file, "{}", redact::redact(&format!("[{timestamp}] PANIC on thread {thread}: {info}\n{backtrace}")));
    }
}

fn seconds_now() -> String {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_secs()).unwrap_or(0);
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    let (year, month, day) = civil_date(days as i64);
    format!("{year}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// Days since 1970-01-01 to (year, month, day), Howard Hinnant's algorithm.
fn civil_date(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    #[test]
    fn civil_date_matches_known_days() {
        assert_eq!(super::civil_date(0), (1970, 1, 1));
        assert_eq!(super::civil_date(20_417), (2025, 11, 25));
    }
}

/// Stderr goes into a pipe; a thread masks secrets in each line and appends it to the log file.
/// If the pipe cannot be made, nothing is logged rather than writing secrets unmasked.
#[cfg(windows)]
fn send_stderr_through_redaction(file: File) {
    use std::os::windows::io::{IntoRawHandle as _, OwnedHandle};
    use windows_sys::Win32::System::Console::{STD_ERROR_HANDLE, SetStdHandle};
    let Ok((reader, writer)) = std::io::pipe() else { return };
    std::thread::spawn(move || copy_redacted_lines(reader, file));
    // SAFETY: the pipe's write end is owned by this process and stays open for the life of the program.
    unsafe { SetStdHandle(STD_ERROR_HANDLE, OwnedHandle::from(writer).into_raw_handle() as _) };
}

#[cfg(windows)]
fn copy_redacted_lines(reader: std::io::PipeReader, mut file: File) {
    use std::io::{BufRead as _, BufReader, Write as _};
    let mut lines = BufReader::new(reader);
    let mut line = Vec::new();
    loop {
        line.clear();
        match lines.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {
                let text = String::from_utf8_lossy(&line);
                let _ = file.write_all(redact::redact(&text).as_bytes());
            }
        }
    }
}

#[cfg(not(windows))]
fn send_stderr_through_redaction(_: File) {}

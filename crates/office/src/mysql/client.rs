use super::*;

pub(crate) fn validate_identifier(name: &str) -> Result<()> {
    anyhow::ensure!(
        !name.is_empty() && name.chars().all(|character| character.is_ascii_alphanumeric() || character == '_' || character == '$' || character == '-'),
        "identifier must be ASCII alphanumeric, _, $, or -"
    );
    Ok(())
}

/// One live call at a time, so Mirai never stacks connections or SSH logins on the server.
pub(super) static LIVE_GATE: Mutex<()> = Mutex::new(());
pub(super) static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub(super) const QUERY_SECONDS: u32 = 20;
pub(crate) const DUMP_SECONDS: u32 = 300;
pub(super) const SCHEMA_ROW_LIMIT: u32 = 100_000;

/// Options file holding the password for one mysql.exe run; removed when dropped, even on an error.
pub(super) struct TempOptions(PathBuf);

impl TempOptions {
    fn write(connection: &MysqlConnection) -> Result<Self> {
        let number = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("mirai-mysql-{}-{number}.cnf", std::process::id()));
        std::fs::write(&path, options_file(connection)?)?;
        Ok(Self(path))
    }
}

impl Drop for TempOptions {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub(super) fn hidden(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

pub(crate) fn mysqldump_path() -> Result<PathBuf> {
    Ok(paths::local_mysql().parent().context("mysql folder")?.join("mysqldump.exe"))
}

/// A running mysql.exe / mysqldump.exe; the options file lives as long as this does.
pub(crate) struct LocalClient {
    pub child: std::process::Child,
    _options: TempOptions,
}

pub(crate) fn spawn_local_client(binary: &Path, connection: &MysqlConnection, charset: &str, arguments: &[String], stdin_piped: bool, stdout_piped: bool) -> Result<LocalClient> {
    anyhow::ensure!(binary.exists(), "{} not found (Settings → Advanced → local MySQL)", binary.display());
    let options = TempOptions::write(connection)?;
    let mut command = Command::new(binary);
    command.arg(format!("--defaults-extra-file={}", options.0.display()));
    command.arg(format!("--default-character-set={charset}"));
    let is_mysql_client = binary.file_stem().is_some_and(|stem| stem.eq_ignore_ascii_case("mysql"));
    if is_mysql_client {
        command.arg("--connect-timeout=10");
    }
    if connection.method == MysqlMethod::Pipe {
        command.arg("--protocol=PIPE").arg(format!("--socket={}", connection.socket));
    } else {
        command.arg("-h").arg(&connection.host).arg("-P").arg(connection.port.to_string());
    }
    command
        .args(arguments)
        .stdin(if stdin_piped { Stdio::piped() } else { Stdio::null() })
        .stdout(if stdout_piped { Stdio::piped() } else { Stdio::null() })
        .stderr(Stdio::piped());
    hidden(&mut command);
    let child = command.spawn().with_context(|| format!("run {}", binary.display()))?;
    Ok(LocalClient { child, _options: options })
}

pub(super) fn query_charset(connection: &MysqlConnection) -> &'static str {
    match connection.text_encoding {
        TextEncoding::Utf8mb4 => "utf8mb4",
        TextEncoding::Latin1Bytes => "latin1",
    }
}

/// Runs a local client (mysql.exe or mysqldump.exe) against a Direct or Pipe connection and returns stdout.
/// Queries use the connection's text encoding; dumps and loads always use utf8mb4.
pub(super) fn run_local_client(binary: &Path, connection: &MysqlConnection, arguments: &[String], stdin_bytes: Option<&[u8]>) -> Result<Vec<u8>> {
    let is_query = binary.file_stem().is_some_and(|stem| stem.eq_ignore_ascii_case("mysql")) && stdin_bytes.is_none();
    let charset = if is_query { query_charset(connection) } else { "utf8mb4" };
    let client = spawn_local_client(binary, connection, charset, arguments, stdin_bytes.is_some(), true)?;
    let LocalClient { mut child, _options } = client;
    if let (Some(bytes), Some(mut stdin)) = (stdin_bytes, child.stdin.take()) {
        use std::io::Write;
        stdin.write_all(bytes)?;
    }
    let output = child.wait_with_output()?;
    anyhow::ensure!(output.status.success(), "mysql: {}", String::from_utf8_lossy(&output.stderr).trim());
    Ok(output.stdout)
}

/// Runs a command on the server over the connection's SSH connector; `timeout` kills it there if it hangs.
pub(crate) fn run_over_ssh(connection: &MysqlConnection, seconds: u32, remote_command: &str) -> Result<String> {
    let connector = crate::connection::connectors()
        .into_iter()
        .find(|connector| connector.id == connection.connector_id)
        .with_context(|| format!("SSH connector {} not found", connection.connector_id))?;
    let ssh_connection = crate::Connection::for_connector(&connector);
    run_ssh(&ssh_connection, &format!("timeout {seconds} {remote_command}"), Some(&options_file(connection)?))
}

pub(crate) fn live_gate(connection: &MysqlConnection) -> Option<MutexGuard<'static, ()>> {
    (connection.kind == MysqlKind::Live).then(|| LIVE_GATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
}

use super::*;

/// One server Mirai can reach over SSH (key only).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Connector {
    /// Stable id, e.g. "acme-main". Projects point at it.
    pub id: String,
    pub name: String,
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    pub user: String,
    /// Private key for ssh.exe. SSH runs key-only (BatchMode), never with a typed password.
    #[serde(default)]
    pub key_path: String,
    /// "ssh" (default, empty), "sftp" or "ftp".
    #[serde(default)]
    pub protocol: String,
    /// "key" (default, empty) or "password". The password itself lives only in secrets.db.
    #[serde(default)]
    pub auth: String,
    #[serde(default)]
    pub notes: String,
}

/// "ssh", "sftp" or "ftp"; anything else (including empty, from old files) is "ssh".
pub fn effective_protocol(protocol: &str) -> &'static str {
    match protocol.trim().to_lowercase().as_str() {
        "sftp" => "sftp",
        "ftp" => "ftp",
        _ => "ssh",
    }
}

/// "password" only when asked for; otherwise "key".
pub fn effective_auth(auth: &str) -> &'static str {
    if auth.trim().eq_ignore_ascii_case("password") { "password" } else { "key" }
}

/// `acme-server` + `/home/x/ACME_NEW/` → `acme-server-acme-new`.
pub fn link_name_from(connector_name: &str, remote_root: &str) -> String {
    let last_folder = remote_root.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
    let joined = format!("{connector_name}-{last_folder}");
    let words: Vec<String> = joined.to_lowercase().split(|character: char| !character.is_ascii_alphanumeric()).filter(|word| !word.is_empty()).map(String::from).collect();
    words.join("-")
}

/// One project's link to a connector.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjectLink {
    /// Local project root, e.g. D:\projects\acme\shop.example.com
    pub local_root: String,
    /// Short project name, used for backup folders and secret names.
    pub name: String,
    pub connector_id: String,
    /// Remote project root, e.g. /home/site/public_html/app
    pub remote_root: String,
    /// Where backups go; empty = ~/.mirai/backups
    #[serde(default)]
    pub backup_root: String,
    /// Database name on `mysql_connection` (empty = no database).
    #[serde(default)]
    pub database: String,
    /// Back up a worker task's `owns` files before the task starts.
    #[serde(default = "default_true")]
    pub auto_backup: bool,
    /// Office lock: a worker task here must name its files, and starts only when each one matches the server.
    #[serde(default)]
    pub office_lock: bool,
    /// mirai_mysql connection id this project's database lives on (empty = none).
    #[serde(default)]
    pub mysql_connection: String,
    /// Names or project paths that are never uploaded or pulled, and that compare and the server browser skip.
    #[serde(default)]
    pub ignore: Vec<String>,
    /// Upload a linked file after each save in this project. None = follow the global setting.
    #[serde(default)]
    pub upload_on_save: Option<bool>,
    /// Pull the live copy of a linked file when it is opened in this project. None = follow the global setting.
    #[serde(default)]
    pub pull_on_open: Option<bool>,
    /// Model new threads in this project start on; None = the account's own default.
    #[serde(default)]
    pub default_model: Option<String>,
    /// Commands run on this computer after an agent turn that changed files (Settings → Projects → Checks).
    #[serde(default)]
    pub checks: Vec<crate::checks::CheckCommand>,
    /// Checks are switched off for this project.
    #[serde(default)]
    pub checks_off: bool,
    /// Commands agents in this project may run without asking ("cargo check").
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_commands: Vec<String>,
}

/// A project link joined with its connector: everything the office tools need for one project.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Connection {
    pub name: String,
    pub local_root: String,
    #[serde(default)]
    pub connector_id: String,
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    pub user: String,
    #[serde(default)]
    pub key_path: String,
    #[serde(default)]
    pub protocol: String,
    #[serde(default)]
    pub auth: String,
    pub remote_root: String,
    #[serde(default)]
    pub backup_root: String,
    #[serde(default)]
    pub database: String,
    #[serde(default)]
    pub mysql_connection: String,
    #[serde(default = "default_true")]
    pub auto_backup: bool,
    #[serde(default)]
    pub office_lock: bool,
    #[serde(default)]
    pub ignore: Vec<String>,
}

pub(super) fn default_port() -> u16 {
    22
}

pub(super) fn default_true() -> bool {
    true
}

impl Connection {
    pub fn from_parts(link: &ProjectLink, connector: Option<&Connector>) -> Self {
        let connector = connector.cloned().unwrap_or_default();
        Self {
            name: link.name.clone(),
            local_root: link.local_root.clone(),
            connector_id: link.connector_id.clone(),
            host: connector.host,
            port: connector.port,
            user: connector.user,
            key_path: connector.key_path,
            protocol: connector.protocol,
            auth: connector.auth,
            remote_root: link.remote_root.clone(),
            backup_root: link.backup_root.clone(),
            database: link.database.clone(),
            mysql_connection: link.mysql_connection.clone(),
            auto_backup: link.auto_backup,
            office_lock: link.office_lock,
            ignore: link.ignore.clone(),
        }
    }

    /// True when the project's ignore list covers this project path (`a/b/c.php`): an entry matches any one
    /// name in the path, or the path itself and everything under it. `/index.php` means the project root's only.
    pub fn is_ignored(&self, relative_path: &str) -> bool {
        let path = relative_path.replace('\\', "/");
        self.ignore.iter().map(|entry| entry.trim().trim_end_matches('/')).filter(|entry| !entry.is_empty()).any(|entry| {
            let from_root = entry.starts_with('/');
            let entry = entry.trim_start_matches('/');
            if from_root || entry.contains('/') { path == entry || path.starts_with(&format!("{entry}/")) } else { path.split('/').any(|name| name == entry) }
        })
    }

    /// A connection to a connector alone (no project), for "Test connection".
    pub fn for_connector(connector: &Connector) -> Self {
        Self {
            name: connector.name.clone(),
            connector_id: connector.id.clone(),
            host: connector.host.clone(),
            port: connector.port,
            user: connector.user.clone(),
            key_path: connector.key_path.clone(),
            protocol: connector.protocol.clone(),
            auth: connector.auth.clone(),
            remote_root: "/".into(),
            auto_backup: false,
            ..Default::default()
        }
    }

    pub fn backup_root(&self) -> PathBuf {
        if self.backup_root.trim().is_empty() { paths::mirai_dir().join("backups") } else { PathBuf::from(&self.backup_root) }
    }

    pub fn protocol_name(&self) -> &'static str {
        effective_protocol(&self.protocol)
    }

    /// FTP always logs in with a password; SSH and SFTP follow the connector's choice.
    pub fn uses_password(&self) -> bool {
        self.protocol_name() == "ftp" || effective_auth(&self.auth) == "password"
    }

    /// The saved password, if any. Never logged.
    pub fn password(&self) -> Option<String> {
        crate::secrets::read(&crate::secrets::connector_password_name(&self.connector_id))
    }

    /// FTP servers listen on 21; the connector's default of 22 is meant for SSH.
    pub fn effective_port(&self) -> u16 {
        if self.protocol_name() == "ftp" && self.port == 22 { 21 } else { self.port }
    }

    /// Host, user, remote root and a way to log in (a key path, or password auth).
    pub fn is_ready_for_ssh(&self) -> bool {
        let has_login = self.uses_password() || !self.key_path.is_empty();
        !self.host.is_empty() && !self.user.is_empty() && !self.remote_root.is_empty() && has_login
    }

    /// Absolute local path for a file given relative to the project root (or already absolute).
    pub fn local_path(&self, file: &str) -> PathBuf {
        let path = Path::new(file);
        if path.is_absolute() { path.to_path_buf() } else { Path::new(&self.local_root).join(file.replace('/', "\\")) }
    }

    /// Remote path for a local file inside the project. Errors when the file is outside the project.
    pub fn remote_path(&self, file: &str) -> Result<String> {
        let relative = self.relative_path(file)?;
        Ok(format!("{}/{}", self.remote_root.trim_end_matches('/'), relative.replace('\\', "/")))
    }

    /// `src\a.php` for `F:\root\src\a.php`.
    pub fn relative_path(&self, file: &str) -> Result<String> {
        let local = self.local_path(file);
        let local = local.to_string_lossy().replace('/', "\\");
        let root = self.local_root.replace('/', "\\");
        let root = root.trim_end_matches('\\');
        let inside = local.len() > root.len() && local[..root.len()].eq_ignore_ascii_case(root) && local[root.len()..].starts_with('\\');
        anyhow::ensure!(inside, "{local} is outside the project root {root}");
        Ok(local[root.len() + 1..].to_string())
    }
}

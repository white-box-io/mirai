use super::*;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MysqlKind {
    #[default]
    Live,
    Local,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MysqlMethod {
    #[default]
    Direct,
    Pipe,
    SshExec,
}

/// How cell text comes back from the server. `Latin1Bytes` reads raw bytes from latin1 columns and decodes
/// each cell as UTF-8 when valid, else as latin1 (old PHP apps stored UTF-8 bytes in latin1 columns).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextEncoding {
    #[default]
    Utf8mb4,
    Latin1Bytes,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MysqlConnection {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub kind: MysqlKind,
    #[serde(default)]
    pub method: MysqlMethod,
    #[serde(default = "default_host")]
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub socket: String,
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub ssl_mode: String,
    #[serde(default)]
    pub ssl_ca: String,
    #[serde(default)]
    pub default_database: String,
    #[serde(default)]
    pub connector_id: String,
    #[serde(default)]
    pub text_encoding: TextEncoding,
}

pub(super) fn default_host() -> String {
    "127.0.0.1".to_string()
}

pub(super) fn default_port() -> u16 {
    3306
}

pub fn mysql_target(id: &str) -> String {
    format!("mirai:mysql:{id}")
}

pub fn load() -> Vec<MysqlConnection> {
    let path = paths::mysql_connections_file();
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(_) => return Vec::new(),
    };
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn save(connections: &[MysqlConnection]) -> Result<()> {
    std::fs::create_dir_all(paths::mirai_dir())?;
    let path = paths::mysql_connections_file();
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, serde_json::to_vec_pretty(connections)?)?;
    std::fs::rename(temporary, path)?;
    Ok(())
}

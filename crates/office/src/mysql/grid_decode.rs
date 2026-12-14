use super::*;

#[derive(Debug, Clone, Serialize)]
pub struct Grid {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub millis: u128,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Column {
    pub name: String,
    #[serde(rename = "type")]
    pub column_type: String,
    pub null: String,
    pub key: String,
    pub default: String,
    pub extra: String,
    #[serde(default)]
    pub collation: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Index {
    pub name: String,
    pub unique: bool,
    pub columns: Vec<String>,
}

pub(super) fn options_file(connection: &MysqlConnection) -> Result<String> {
    let password = secrets::read(&mysql_target(&connection.id)).unwrap_or_default();
    let mut content = format!("[client]\nuser={}\n", connection.user);
    if !password.is_empty() {
        content.push_str(&format!("password={}\n", password));
    }
    if !connection.ssl_mode.is_empty() {
        content.push_str(&format!("ssl-mode={}\n", connection.ssl_mode));
    }
    if !connection.ssl_ca.is_empty() {
        content.push_str(&format!("ssl-ca={}\n", connection.ssl_ca));
    }
    Ok(content)
}

pub(super) fn parse_grid(output: &str, start: std::time::Instant) -> Grid {
    let mut lines = output.lines();
    let columns: Vec<String> = lines.next().map(|line| line.split('\t').map(unescape).collect()).unwrap_or_default();
    let rows: Vec<Vec<String>> = lines.map(|line| line.split('\t').map(unescape).collect()).collect();
    Grid { columns, rows, millis: start.elapsed().as_millis() }
}

pub(super) fn parse_grid_bytes(output: &[u8], start: std::time::Instant) -> Grid {
    let mut lines: Vec<&[u8]> = output.split(|byte| *byte == b'\n').collect();
    if lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    let mut lines = lines.into_iter();
    let columns = lines.next().map(parse_line_bytes).unwrap_or_default();
    let rows: Vec<Vec<String>> = lines.map(parse_line_bytes).collect();
    Grid { columns, rows, millis: start.elapsed().as_millis() }
}

pub(super) fn parse_line_bytes(line: &[u8]) -> Vec<String> {
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    line.split(|byte| *byte == b'\t').map(|cell| unescape(&decode_cell(cell))).collect()
}

/// UTF-8 when the bytes are valid UTF-8, otherwise every byte is one latin1 character.
pub(super) fn decode_cell(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => bytes.iter().map(|byte| *byte as char).collect(),
    }
}

pub(super) fn unescape(text: &str) -> String {
    if text == "NULL" {
        return "NULL".to_string();
    }
    let mut result = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(character) = chars.next() {
        if character == '\\' {
            match chars.next() {
                Some('t') => result.push('\t'),
                Some('n') => result.push('\n'),
                Some('\\') => result.push('\\'),
                Some(other) => {
                    result.push('\\');
                    result.push(other);
                }
                None => result.push('\\'),
            }
        } else {
            result.push(character);
        }
    }
    repair_double_encoded(result)
}

/// Old PHP apps often saved UTF-8 bytes (Marathi, Hindi) into latin1 columns; MySQL then hands them back
/// as "à¤°…". When every character maps back to one cp1252 byte and those bytes are valid UTF-8, use that.
pub(super) fn repair_double_encoded(text: String) -> String {
    if text.is_ascii() {
        return text;
    }
    let bytes: Option<Vec<u8>> = text.chars().map(cp1252_byte).collect();
    match bytes.and_then(|bytes| String::from_utf8(bytes).ok()) {
        Some(repaired) if !repaired.is_ascii() => repaired,
        _ => text,
    }
}

pub(super) fn cp1252_byte(character: char) -> Option<u8> {
    let code = character as u32;
    if code < 0x80 || (0xA0..=0xFF).contains(&code) || matches!(code, 0x81 | 0x8D | 0x8F | 0x90 | 0x9D) {
        return Some(code as u8);
    }
    let byte = match character {
        '€' => 0x80,
        '‚' => 0x82,
        'ƒ' => 0x83,
        '„' => 0x84,
        '…' => 0x85,
        '†' => 0x86,
        '‡' => 0x87,
        'ˆ' => 0x88,
        '‰' => 0x89,
        'Š' => 0x8A,
        '‹' => 0x8B,
        'Œ' => 0x8C,
        'Ž' => 0x8E,
        '‘' => 0x91,
        '’' => 0x92,
        '“' => 0x93,
        '”' => 0x94,
        '•' => 0x95,
        '–' => 0x96,
        '—' => 0x97,
        '˜' => 0x98,
        '™' => 0x99,
        'š' => 0x9A,
        '›' => 0x9B,
        'œ' => 0x9C,
        'ž' => 0x9E,
        'Ÿ' => 0x9F,
        _ => return None,
    };
    Some(byte)
}

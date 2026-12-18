//! The installed WSL distros, read from one `wsl.exe -l -v` call.

use std::process::Command;

use crate::commands::hide_window;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Distro {
    pub name: String,
    pub is_default: bool,
}

/// Installed distros, the default one marked. Empty when WSL is missing or has no distros.
pub fn list_distros() -> Vec<Distro> {
    let mut cmd = Command::new("wsl.exe");
    cmd.args(["-l", "-v"]);
    hide_window(&mut cmd);
    match cmd.output() {
        Ok(out) if out.status.success() => parse_list(&decode(&out.stdout)),
        _ => Vec::new(),
    }
}

/// `wsl.exe` writes UTF-16LE; fall back to UTF-8 when the bytes don't look like it.
fn decode(bytes: &[u8]) -> String {
    let looks_utf16 = bytes.len() >= 2 && bytes.len() % 2 == 0 && bytes.iter().skip(1).step_by(2).filter(|b| **b == 0).count() * 2 >= bytes.len() / 2;
    let text = if looks_utf16 {
        let units: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
    text.replace(['\u{feff}', '\0'], "")
}

/// Parses `wsl -l -v`: a header line (localised, so skipped by position), then
/// `[*] NAME STATE VERSION` rows. Distro names never contain spaces.
fn parse_list(text: &str) -> Vec<Distro> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .skip(1)
        .filter_map(|line| {
            let (is_default, rest) = match line.strip_prefix('*') {
                Some(rest) => (true, rest.trim_start()),
                None => (false, line),
            };
            let name = rest.split_whitespace().next()?;
            Some(Distro { name: name.to_string(), is_default })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn reads_names_and_default() {
        let bytes = utf16("\u{feff}  NAME            STATE           VERSION\r\n* Ubuntu-22.04    Running         2\r\n  Debian          Stopped         2\r\n");
        let distros = parse_list(&decode(&bytes));
        assert_eq!(
            distros,
            vec![
                Distro { name: "Ubuntu-22.04".into(), is_default: true },
                Distro { name: "Debian".into(), is_default: false },
            ]
        );
    }

    #[test]
    fn empty_output_gives_no_distros() {
        assert!(parse_list(&decode(&utf16(""))).is_empty());
        assert!(parse_list(&decode(&utf16("  NAME   STATE   VERSION\r\n"))).is_empty());
    }

    #[test]
    fn utf8_output_still_parses() {
        let distros = parse_list(&decode(b"NAME STATE VERSION\n* Alpine Stopped 2\n"));
        assert_eq!(distros, vec![Distro { name: "Alpine".into(), is_default: true }]);
    }
}

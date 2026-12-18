//! Small, strict ustar reader for the standalone JavaScript debug adapter archive.
use anyhow::{Context, Result, bail};
use std::path::{Component, Path, PathBuf};

pub(crate) fn unpack(bytes: &[u8], destination: &Path) -> Result<()> {
    std::fs::create_dir_all(destination)?;
    let mut offset = 0usize;
    let mut long_name: Option<String> = None;
    while offset + 512 <= bytes.len() {
        let header = &bytes[offset..offset + 512];
        if header.iter().all(|byte| *byte == 0) { break; }
        let size = octal(&header[124..136])?;
        let end = offset.checked_add(512).and_then(|n| n.checked_add(size)).context("tar size overflow")?;
        if end > bytes.len() { bail!("truncated tar entry"); }
        let kind = header[156];
        let name = if let Some(name) = long_name.take() { name } else {
            let base = field(&header[0..100]);
            let prefix = field(&header[345..500]);
            if prefix.is_empty() { base } else { format!("{prefix}/{base}") }
        };
        if kind == b'L' {
            let text = std::str::from_utf8(&bytes[offset + 512..end]).context("invalid GNU tar long name")?;
            long_name = Some(text.trim_end_matches('\0').trim_end_matches('\n').to_string());
        } else if kind == b'x' {
            // pax header: only the path record matters to us
            long_name = pax_path(&bytes[offset + 512..end]);
        } else if kind == 0 || kind == b'0' || kind == b'7' || kind == b'5' {
            let relative = safe_relative(&name)?;
            let path = destination.join(relative);
            if kind == b'5' { std::fs::create_dir_all(&path)?; }
            else {
                if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
                std::fs::write(path, &bytes[offset + 512..end])?;
            }
        }
        // Links, global pax headers and other entry types are skipped: the adapter needs none of them.
        offset = offset + 512 + size.div_ceil(512) * 512;
    }
    Ok(())
}

fn safe_relative(name: &str) -> Result<PathBuf> {
    let path = Path::new(name);
    if path.is_absolute() || name.starts_with('/') || name.starts_with('\\') { bail!("absolute tar path refused: {name}"); }
    for component in path.components() { if !matches!(component, Component::Normal(_)) { bail!("unsafe tar path: {name}"); } }
    Ok(path.to_path_buf())
}
fn pax_path(data: &[u8]) -> Option<String> {
    // Records look like "<len> key=value\n".
    let text = std::str::from_utf8(data).ok()?;
    text.lines().find_map(|line| line.split_once(' ')?.1.strip_prefix("path=").map(str::to_string))
}
fn field(bytes: &[u8]) -> String { String::from_utf8_lossy(bytes.split(|b| *b == 0).next().unwrap_or_default()).trim().to_string() }
fn octal(bytes: &[u8]) -> Result<usize> {
    let text = String::from_utf8_lossy(bytes).trim_matches(|c: char| c == '\0' || c.is_ascii_whitespace()).to_string();
    if text.is_empty() { return Ok(0); }
    usize::from_str_radix(&text, 8).context("invalid tar size")
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{Compression, write::GzEncoder};
    use std::io::{Read, Write};
    fn archive(entries: &[(&str, u8, &[u8])]) -> Vec<u8> {
        let mut tar = Vec::new();
        for (name, kind, data) in entries {
            let mut h = [0u8; 512];
            h[..name.len().min(100)].copy_from_slice(&name.as_bytes()[..name.len().min(100)]);
            h[100..108].copy_from_slice(b"0000644\0");
            let size = format!("{:011o}\0", data.len()); h[124..136].copy_from_slice(size.as_bytes());
            h[156] = *kind;
            h[257..263].copy_from_slice(b"ustar\0");
            let prefix = format!("{:06o}\0 ", 0); h[148..156].copy_from_slice(prefix.as_bytes());
            let checksum: usize = h.iter().map(|b| *b as usize).sum();
            let sum = format!("{:06o}\0 ", checksum); h[148..156].copy_from_slice(sum.as_bytes());
            tar.extend_from_slice(&h); tar.extend_from_slice(data); tar.resize(tar.len() + (512 - data.len() % 512) % 512, 0);
        }
        tar.resize(tar.len() + 1024, 0);
        let mut gz = GzEncoder::new(Vec::new(), Compression::default()); gz.write_all(&tar).unwrap(); gz.finish().unwrap()
    }
    fn untar(gz: &[u8], name: &str) -> PathBuf {
        let mut decoder = flate2::read::GzDecoder::new(gz); let mut tar = Vec::new(); decoder.read_to_end(&mut tar).unwrap();
        let root = std::env::temp_dir().join(format!("mirai-tar-{name}-{}", std::process::id())); std::fs::remove_dir_all(&root).ok();
        unpack(&tar, &root).unwrap(); root
    }
    #[test] fn unpacks_regular_files_and_directories() { let root=untar(&archive(&[("dir/",b'5',b""),("dir/file",b'0',b"ok")]),"basic"); assert_eq!(std::fs::read(root.join("dir/file")).unwrap(),b"ok"); std::fs::remove_dir_all(root).ok(); }
    #[test] fn supports_gnu_long_names() { let long="a/very/long/path/that/exceeds/the/standard/ustar/name/field/server.js"; let root=untar(&archive(&[("LongLink",b'L',format!("{long}\0").as_bytes()),("ignored",b'0',b"ok")]),"long"); assert!(root.join(long).exists()); std::fs::remove_dir_all(root).ok(); }
    /// Run by hand against a real release: MIRAI_JSDAP_TGZ=path cargo test -p vscode_ext real_js_debug -- --ignored
    #[test] #[ignore] fn real_js_debug_tarball() { let path=std::env::var("MIRAI_JSDAP_TGZ").unwrap(); let root=untar(&std::fs::read(path).unwrap(),"real"); assert!(root.join("js-debug/src/dapDebugServer.js").is_file()); std::fs::remove_dir_all(root).ok(); }
    #[test] fn refuses_parent_paths() { let gz=archive(&[("../x",b'0',b"bad")]); let mut d=flate2::read::GzDecoder::new(gz.as_slice()); let mut tar=Vec::new(); d.read_to_end(&mut tar).unwrap(); assert!(unpack(&tar,&std::env::temp_dir()).is_err()); }
}

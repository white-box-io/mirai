//! Reads a VSIX, which is a zip: stored and deflated entries, CRC checked, zip64 sizes.
//!
//! Ported from rscode (https://github.com/rokartur/rscode, commit f8fa477, Apache-2.0),
//! native/crates/exthost/src/zip.rs. Mirai change: only the reading half and `extract_extension_folder`,
//! which writes into a fresh folder and refuses any entry that would land outside it.

use std::io::Read;
use std::path::{Component, Path};

use anyhow::{Context, Result, bail};

/// Most bytes one VSIX may unpack to. Agent extensions with their own runtimes are big (Kilo Code's Windows
/// build unpacks to over 500 MB); this still stops a zip bomb.
const MAX_EXTRACTED_BYTES: usize = 2048 * 1024 * 1024;

struct Entry {
    name: String,
    method: u16,
    crc: u32,
    compressed_size: usize,
    size: usize,
    header_offset: usize,
}

struct Archive<'a> {
    bytes: &'a [u8],
    entries: Vec<Entry>,
}

const END_OF_CENTRAL_DIRECTORY: u32 = 0x0605_4b50;
const CENTRAL_DIRECTORY_HEADER: u32 = 0x0201_4b50;
const LOCAL_FILE_HEADER: u32 = 0x0403_4b50;
const ZIP64_END_OF_CENTRAL_DIRECTORY_LOCATOR: u32 = 0x0706_4b50;
const ZIP64_END_OF_CENTRAL_DIRECTORY: u32 = 0x0606_4b50;
const ZIP64_EXTENDED_INFORMATION: u16 = 0x0001;

/// Writes the entries under `extension/` into `dest`, without that prefix.
pub(crate) fn extract_extension_folder(zip_bytes: &[u8], dest: &Path) -> Result<()> {
    let archive = Archive::open(zip_bytes)?;
    std::fs::create_dir_all(dest)?;
    let mut written = 0usize;
    for entry in &archive.entries {
        let Some(relative) = entry.name.strip_prefix("extension/").filter(|name| !name.is_empty()) else { continue };
        let relative = safe_relative_path(relative)?;
        let path = dest.join(relative);
        if entry.name.ends_with('/') {
            std::fs::create_dir_all(&path)?;
            continue;
        }
        written = written.saturating_add(entry.size);
        if written > MAX_EXTRACTED_BYTES {
            bail!("the extension unpacks to more than {} MB", MAX_EXTRACTED_BYTES / 1024 / 1024);
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, archive.read(entry)?).with_context(|| format!("writing {}", path.display()))?;
    }
    Ok(())
}

/// The entry name as a relative path of plain components, or an error for anything that could leave the folder.
/// The bytes of one entry, or `None` when the archive has no entry with that name.
pub(crate) fn read_entry(zip_bytes: &[u8], name: &str) -> Result<Option<Vec<u8>>> {
    let archive = Archive::open(zip_bytes)?;
    archive.entries.iter().find(|entry| entry.name == name).map(|entry| archive.read(entry)).transpose()
}

fn safe_relative_path(name: &str) -> Result<&Path> {
    let suspicious = name.contains('\\') || name.contains(':') || name.starts_with('/');
    let path = Path::new(name);
    if suspicious || path.components().any(|component| !matches!(component, Component::Normal(_) | Component::CurDir)) {
        bail!("refused zip entry {name}: it points outside the extension folder");
    }
    Ok(path)
}

impl<'a> Archive<'a> {
    fn open(bytes: &'a [u8]) -> Result<Archive<'a>> {
        if bytes.len() < 22 {
            bail!("not a zip file");
        }
        // The end record is 22 bytes plus a comment of at most 65535.
        let search_from = bytes.len().saturating_sub(22 + 0xFFFF);
        let end = (search_from..bytes.len().saturating_sub(21)).rev().find(|&at| u32_at(bytes, at) == END_OF_CENTRAL_DIRECTORY).context("end of central directory record signature not found")?;
        let mut count = u16_at(bytes, end + 10) as usize;
        let mut at = u32_at(bytes, end + 16) as usize;
        if count == 0xFFFF || at == 0xFFFF_FFFF {
            if end < 20 || u32_at(bytes, end - 20) != ZIP64_END_OF_CENTRAL_DIRECTORY_LOCATOR {
                bail!("invalid zip64 end of central directory locator signature");
            }
            let record = u64_at(bytes, end - 20 + 8);
            if record.saturating_add(56) > bytes.len() || u32_at(bytes, record) != ZIP64_END_OF_CENTRAL_DIRECTORY {
                bail!("invalid zip64 end of central directory record signature");
            }
            count = u64_at(bytes, record + 32);
            at = u64_at(bytes, record + 48);
        }
        // Each central directory header takes at least 46 bytes: a forged count cannot reserve more.
        let mut entries = Vec::with_capacity(count.min(bytes.len() / 46));
        for _ in 0..count {
            if at.saturating_add(46) > bytes.len() || u32_at(bytes, at) != CENTRAL_DIRECTORY_HEADER {
                bail!("invalid central directory file header signature");
            }
            if u16_at(bytes, at + 8) & 1 != 0 {
                bail!("encrypted entries are not supported");
            }
            let name_length = u16_at(bytes, at + 28) as usize;
            let extra_length = u16_at(bytes, at + 30) as usize;
            let comment_length = u16_at(bytes, at + 32) as usize;
            let name = bytes.get(at + 46..at + 46 + name_length).context("entry name past the end of the archive")?;
            let name = String::from_utf8_lossy(name).into_owned();
            let mut size = u32_at(bytes, at + 24) as usize;
            let mut compressed_size = u32_at(bytes, at + 20) as usize;
            let mut header_offset = u32_at(bytes, at + 42) as usize;
            if size == 0xFFFF_FFFF || compressed_size == 0xFFFF_FFFF || header_offset == 0xFFFF_FFFF {
                let extra = bytes.get(at + 46 + name_length..at + 46 + name_length + extra_length).context("extra field past the end of the archive")?;
                let mut fields = zip64_extended_information(extra).context("expected zip64 extended information extra field")?.chunks_exact(8);
                for value in [&mut size, &mut compressed_size, &mut header_offset] {
                    if *value == 0xFFFF_FFFF {
                        let field = fields.next().context("zip64 extended information is too short")?;
                        *value = u64_at(field, 0);
                    }
                }
            }
            entries.push(Entry { name, method: u16_at(bytes, at + 10), crc: u32_at(bytes, at + 16), compressed_size, size, header_offset });
            at += 46 + name_length + extra_length + comment_length;
        }
        Ok(Archive { bytes, entries })
    }

    fn read(&self, entry: &Entry) -> Result<Vec<u8>> {
        let at = entry.header_offset;
        if at.saturating_add(30) > self.bytes.len() || u32_at(self.bytes, at) != LOCAL_FILE_HEADER {
            bail!("invalid local file header signature: {}", entry.name);
        }
        let start = at + 30 + u16_at(self.bytes, at + 26) as usize + u16_at(self.bytes, at + 28) as usize;
        let data = self.bytes.get(start..start.saturating_add(entry.compressed_size)).with_context(|| format!("{} runs past the end of the archive", entry.name))?;
        let contents = match entry.method {
            0 => data.to_vec(),
            8 => {
                let mut contents = Vec::with_capacity(entry.size.min(MAX_EXTRACTED_BYTES));
                flate2::read::DeflateDecoder::new(data).take(entry.size as u64 + 1).read_to_end(&mut contents).with_context(|| format!("inflating {}", entry.name))?;
                contents
            }
            method => bail!("unsupported compression method {method}: {}", entry.name),
        };
        let mut crc = flate2::Crc::new();
        crc.update(&contents);
        if contents.len() != entry.size || crc.sum() != entry.crc {
            bail!("invalid CRC or size: {}", entry.name);
        }
        Ok(contents)
    }
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    bytes.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    bytes.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn u64_at(bytes: &[u8], at: usize) -> usize {
    bytes.get(at..at + 8).and_then(|b| b.try_into().ok()).map_or(usize::MAX, |b| u64::from_le_bytes(b) as usize)
}

/// The data of the extra field with id 0x0001.
fn zip64_extended_information(mut extra: &[u8]) -> Option<&[u8]> {
    while extra.len() >= 4 {
        let (id, length) = (u16_at(extra, 0), u16_at(extra, 2) as usize);
        let data = extra.get(4..4 + length)?;
        if id == ZIP64_EXTENDED_INFORMATION {
            return Some(data);
        }
        extra = &extra[4 + length..];
    }
    None
}

/// Writes a stored zip, for tests.
#[cfg(test)]
pub(crate) fn write_stored(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, contents) in files {
        let mut crc = flate2::Crc::new();
        crc.update(contents);
        let offset = out.len() as u32;
        let fields = |out: &mut Vec<u8>| {
            out.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            out.extend_from_slice(&crc.sum().to_le_bytes());
            out.extend_from_slice(&(contents.len() as u32).to_le_bytes());
            out.extend_from_slice(&(contents.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
        };
        out.extend_from_slice(&LOCAL_FILE_HEADER.to_le_bytes());
        fields(&mut out);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(contents);
        central.extend_from_slice(&CENTRAL_DIRECTORY_HEADER.to_le_bytes());
        central.extend_from_slice(&[20, 3]);
        fields(&mut central);
        central.extend_from_slice(&[0; 6]);
        central.extend_from_slice(&(0o100644u32 << 16).to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let central_offset = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&END_OF_CENTRAL_DIRECTORY.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&central_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_folder;

    #[test]
    fn extracts_only_the_extension_folder() {
        let bytes = write_stored(&[("extension.vsixmanifest", b"<x/>"), ("extension/", b""), ("extension/package.json", b"{}"), ("extension/themes/dark.json", b"[]")]);
        let dest = test_folder("vsix-extract");
        extract_extension_folder(&bytes, &dest).unwrap();
        let found = (dest.join("package.json").is_file(), dest.join("themes/dark.json").is_file(), dest.join("extension.vsixmanifest").exists());
        std::fs::remove_dir_all(&dest).ok();
        assert_eq!(found, (true, true, false));
    }

    #[test]
    fn refuses_entries_that_leave_the_folder() {
        for name in ["extension/../evil", "extension/a/../../evil", "extension/C:/evil", "extension/..\\evil", "extension//etc/evil"] {
            let dest = test_folder("vsix-escape");
            let result = extract_extension_folder(&write_stored(&[(name, b"x")]), &dest);
            std::fs::remove_dir_all(&dest).ok();
            assert!(result.is_err(), "{name} was accepted");
        }
    }

    #[test]
    fn rejects_garbage() {
        let dest = test_folder("vsix-garbage");
        assert!(extract_extension_folder(b"not a zip at all, just some text", &dest).is_err());
        std::fs::remove_dir_all(&dest).ok();
    }
}

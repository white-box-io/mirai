//! Outer → inner messages on the inner's stdin: one kind byte, a u16 length, the payload.
//! The first message is LAUNCH (what to run); then INPUT and RESIZE. The screen goes back the other way as plain bytes.

#![cfg_attr(not(windows), allow(dead_code))]

use std::io::{self, Read};

pub const INPUT: u8 = 0;
pub const RESIZE: u8 = 1;
/// The working folder, MCP file, program and its arguments, NUL-separated, over as many frames as it
/// needs and ended by an empty LAUNCH frame. Sent this way, not on the command line, because the
/// run-as-user start takes at most 1024 characters of command line.
pub const LAUNCH: u8 = 2;
const MAX_PAYLOAD: usize = u16::MAX as usize;

pub fn encode(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(payload.len() + 3);
    frame.push(kind);
    frame.extend((payload.len() as u16).to_le_bytes());
    frame.extend(payload);
    frame
}

fn encode_chunks(kind: u8, bytes: &[u8]) -> Vec<u8> {
    bytes.chunks(MAX_PAYLOAD).flat_map(|chunk| encode(kind, chunk)).collect()
}

/// Key bytes as one or more INPUT frames.
pub fn encode_input(bytes: &[u8]) -> Vec<u8> {
    encode_chunks(INPUT, bytes)
}

pub fn encode_launch(parts: &[String]) -> Vec<u8> {
    let mut frames = encode_chunks(LAUNCH, parts.join("\0").as_bytes());
    frames.extend(encode(LAUNCH, &[]));
    frames
}

/// Reads the LAUNCH frames that open the stream.
pub fn read_launch(reader: &mut impl Read) -> io::Result<Vec<String>> {
    let mut bytes = Vec::new();
    loop {
        match read_frame(reader)? {
            Some((LAUNCH, payload)) if payload.is_empty() => break,
            Some((LAUNCH, payload)) => bytes.extend(payload),
            _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "expected the launch message first")),
        }
    }
    let text = String::from_utf8(bytes).map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "launch message is not UTF-8"))?;
    Ok(text.split('\0').map(str::to_string).collect())
}

pub fn encode_resize(columns: u16, rows: u16) -> Vec<u8> {
    let mut payload = columns.to_le_bytes().to_vec();
    payload.extend(rows.to_le_bytes());
    encode(RESIZE, &payload)
}

pub fn decode_resize(payload: &[u8]) -> Option<(u16, u16)> {
    let columns = u16::from_le_bytes([*payload.first()?, *payload.get(1)?]);
    let rows = u16::from_le_bytes([*payload.get(2)?, *payload.get(3)?]);
    Some((columns, rows))
}

/// The next frame; None at end of input.
pub fn read_frame(reader: &mut impl Read) -> io::Result<Option<(u8, Vec<u8>)>> {
    let mut header = [0u8; 3];
    match reader.read_exact(&mut header) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(error) => return Err(error),
    }
    let length = u16::from_le_bytes([header[1], header[2]]) as usize;
    let mut payload = vec![0u8; length];
    reader.read_exact(&mut payload)?;
    Ok(Some((header[0], payload)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_round_trip() {
        let mut stream = encode_input(b"hi\x1b[A");
        stream.extend(encode_resize(120, 40));
        let mut reader = stream.as_slice();
        assert_eq!(read_frame(&mut reader).unwrap(), Some((INPUT, b"hi\x1b[A".to_vec())));
        let (kind, payload) = read_frame(&mut reader).unwrap().unwrap();
        assert_eq!((kind, decode_resize(&payload)), (RESIZE, Some((120, 40))));
        assert_eq!(read_frame(&mut reader).unwrap(), None);
    }

    #[test]
    fn long_launch_round_trips() {
        let parts = vec!["C:\\work dir".to_string(), "-".to_string(), "agy.exe".to_string(), "".to_string(), "n".repeat(70_000)];
        let mut stream = encode_launch(&parts);
        stream.extend(encode_resize(80, 24));
        let mut reader = stream.as_slice();
        assert_eq!(read_launch(&mut reader).unwrap(), parts);
        assert_eq!(read_frame(&mut reader).unwrap().unwrap().0, RESIZE);
    }

    #[test]
    fn launch_must_come_first() {
        let stream = encode_resize(80, 24);
        assert!(read_launch(&mut stream.as_slice()).is_err());
    }

    #[test]
    fn long_input_splits() {
        let bytes = vec![b'a'; 70_000];
        let stream = encode_input(&bytes);
        let mut reader = stream.as_slice();
        let first = read_frame(&mut reader).unwrap().unwrap().1;
        let second = read_frame(&mut reader).unwrap().unwrap().1;
        assert_eq!(first.len() + second.len(), 70_000);
    }
}

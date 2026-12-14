//! Outer → inner messages on the inner's stdin: one kind byte, a u16 length, the payload.
//! The screen goes back the other way as plain bytes.

#![cfg_attr(not(windows), allow(dead_code))]

use std::io::{self, Read};

pub const INPUT: u8 = 0;
pub const RESIZE: u8 = 1;
const MAX_PAYLOAD: usize = u16::MAX as usize;

pub fn encode(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut frame = Vec::with_capacity(payload.len() + 3);
    frame.push(kind);
    frame.extend((payload.len() as u16).to_le_bytes());
    frame.extend(payload);
    frame
}

/// Key bytes as one or more INPUT frames.
pub fn encode_input(bytes: &[u8]) -> Vec<u8> {
    bytes.chunks(MAX_PAYLOAD).flat_map(|chunk| encode(INPUT, chunk)).collect()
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
    fn long_input_splits() {
        let bytes = vec![b'a'; 70_000];
        let stream = encode_input(&bytes);
        let mut reader = stream.as_slice();
        let first = read_frame(&mut reader).unwrap().unwrap().1;
        let second = read_frame(&mut reader).unwrap().unwrap().1;
        assert_eq!(first.len() + second.len(), 70_000);
    }
}

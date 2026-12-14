//! Just enough HTTP/1.1 for one JSON POST per connection.

use anyhow::Result;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const MAX_BODY_BYTES: usize = 1_000_000;

pub async fn read_request(stream: &mut TcpStream) -> Result<(String, Vec<u8>)> {
    let mut buffer = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        let count = stream.read(&mut chunk).await?;
        anyhow::ensure!(count > 0, "connection closed");
        buffer.extend_from_slice(&chunk[..count]);
        if let Some(position) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
            break position + 4;
        }
        anyhow::ensure!(buffer.len() < 64 * 1024, "headers too large");
    };
    let head = String::from_utf8_lossy(&buffer[..head_end]).into_owned();
    let length: usize = header(&head, "content-length").and_then(|value| value.parse().ok()).unwrap_or(0);
    anyhow::ensure!(length <= MAX_BODY_BYTES, "body too large");
    let mut body = buffer[head_end..].to_vec();
    while body.len() < length {
        let count = stream.read(&mut chunk).await?;
        anyhow::ensure!(count > 0, "connection closed");
        body.extend_from_slice(&chunk[..count]);
    }
    body.truncate(length);
    Ok((head, body))
}

pub fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().skip(1).find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.trim().eq_ignore_ascii_case(name).then(|| value.trim())
    })
}

pub async fn respond_json(stream: &mut TcpStream, body: &Value) -> Result<()> {
    let text = serde_json::to_string(body)?;
    let response = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len());
    stream.write_all(response.as_bytes()).await?;
    Ok(())
}

pub async fn respond(stream: &mut TcpStream, status: &str, body: &str) -> Result<()> {
    let response = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
    stream.write_all(response.as_bytes()).await?;
    Ok(())
}

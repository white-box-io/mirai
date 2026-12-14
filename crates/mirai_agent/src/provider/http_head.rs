const HEAD_END: &[u8] = b"\r\n\r\n";

pub enum HeadProgress {
    NeedMore,
    Ready { status: u16, retry_after_secs: Option<u64>, body_start: Vec<u8> },
}

#[derive(Default)]
pub struct HeadParser {
    buffer: Vec<u8>,
}

impl HeadParser {
    pub fn feed(&mut self, bytes: &[u8]) -> HeadProgress {
        self.buffer.extend_from_slice(bytes);
        loop {
            let Some(end) = find_head_end(&self.buffer) else {
                return HeadProgress::NeedMore;
            };
            let status = parse_status(&self.buffer[..end]);
            let retry_after_secs = parse_retry_after(&self.buffer[..end]);
            let rest = self.buffer.split_off(end + HEAD_END.len());
            self.buffer.clear();
            if (100..200).contains(&status) {
                self.buffer = rest;
                continue;
            }
            return HeadProgress::Ready { status, retry_after_secs, body_start: rest };
        }
    }
}

fn find_head_end(buffer: &[u8]) -> Option<usize> {
    buffer.windows(HEAD_END.len()).position(|window| window == HEAD_END)
}

fn parse_status(head: &[u8]) -> u16 {
    let text = String::from_utf8_lossy(head);
    let first_line = text.lines().next().unwrap_or("");
    first_line.split_whitespace().nth(1).and_then(|code| code.parse().ok()).unwrap_or(0)
}

/// The `Retry-After` header as whole seconds. A date value is not read (None).
fn parse_retry_after(head: &[u8]) -> Option<u64> {
    let text = String::from_utf8_lossy(head);
    text.lines().skip(1).find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if !name.trim().eq_ignore_ascii_case("retry-after") {
            return None;
        }
        value.trim().parse().ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn reads_retry_after_seconds() {
        let mut parser = HeadParser::default();
        let progress = parser.feed(b"HTTP/1.1 429 Too Many\r\nretry-after: 12\r\n\r\n");
        assert!(matches!(progress, HeadProgress::Ready { retry_after_secs: Some(12), .. }));
    }

    #[::core::prelude::v1::test]
    fn ignores_retry_after_date() {
        assert_eq!(parse_retry_after(b"HTTP/1.1 429 X\r\nRetry-After: Wed, 21 Oct 2026 07:28:00 GMT"), None);
        assert_eq!(parse_retry_after(b"HTTP/1.1 429 X\r\nA: b"), None);
    }

    fn ready(progress: HeadProgress) -> (u16, Vec<u8>) {
        match progress {
            HeadProgress::Ready { status, body_start, .. } => (status, body_start),
            HeadProgress::NeedMore => panic!("expected ready"),
        }
    }

    #[::core::prelude::v1::test]
    fn splits_head_from_body() {
        let mut parser = HeadParser::default();
        let (status, body) = ready(parser.feed(b"HTTP/1.1 200 OK\r\nA: b\r\n\r\ndata: x"));
        assert_eq!(status, 200);
        assert_eq!(body, b"data: x");
    }

    #[::core::prelude::v1::test]
    fn waits_for_split_head() {
        let mut parser = HeadParser::default();
        assert!(matches!(parser.feed(b"HTTP/1.1 429 Too"), HeadProgress::NeedMore));
        let (status, body) = ready(parser.feed(b" Many\r\n\r\n{}"));
        assert_eq!(status, 429);
        assert_eq!(body, b"{}");
    }

    #[::core::prelude::v1::test]
    fn skips_interim_continue_block() {
        let mut parser = HeadParser::default();
        let (status, body) = ready(parser.feed(b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 200 OK\r\n\r\nbody"));
        assert_eq!(status, 200);
        assert_eq!(body, b"body");
    }
}

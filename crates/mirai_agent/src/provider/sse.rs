#[derive(Debug, Clone, PartialEq)]
pub enum SseEvent {
    Data(String),
    Done,
}

#[derive(Default)]
pub struct SseParser {
    pending_bytes: Vec<u8>,
    data_lines: Vec<String>,
}

impl SseParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, bytes: &[u8]) -> Vec<SseEvent> {
        self.pending_bytes.extend_from_slice(bytes);
        let mut events = Vec::new();
        while let Some(line) = self.take_line() {
            if let Some(event) = self.handle_line(&line) {
                events.push(event);
            }
        }
        events
    }

    pub fn finish(&mut self) -> Vec<SseEvent> {
        let mut events = Vec::new();
        if !self.pending_bytes.is_empty() {
            let line = String::from_utf8_lossy(&std::mem::take(&mut self.pending_bytes)).into_owned();
            if let Some(event) = self.handle_line(line.trim_end_matches('\r')) {
                events.push(event);
            }
        }
        if let Some(event) = self.flush_event() {
            events.push(event);
        }
        events
    }

    fn take_line(&mut self) -> Option<String> {
        let newline_at = self.pending_bytes.iter().position(|byte| *byte == b'\n')?;
        let line_bytes: Vec<u8> = self.pending_bytes.drain(..=newline_at).collect();
        let line = String::from_utf8_lossy(&line_bytes[..line_bytes.len() - 1]).into_owned();
        Some(line.trim_end_matches('\r').to_string())
    }

    fn handle_line(&mut self, line: &str) -> Option<SseEvent> {
        if line.is_empty() {
            return self.flush_event();
        }
        if line.starts_with(':') {
            return None;
        }
        if let Some(value) = line.strip_prefix("data:") {
            self.data_lines.push(value.strip_prefix(' ').unwrap_or(value).to_string());
        }
        None
    }

    fn flush_event(&mut self) -> Option<SseEvent> {
        if self.data_lines.is_empty() {
            return None;
        }
        let payload = self.data_lines.drain(..).collect::<Vec<_>>().join("\n");
        if payload.trim() == "[DONE]" {
            return Some(SseEvent::Done);
        }
        Some(SseEvent::Data(payload))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(text: &str) -> SseEvent {
        SseEvent::Data(text.to_string())
    }

    #[::core::prelude::v1::test]
    fn parses_whole_events() {
        let mut parser = SseParser::new();
        let events = parser.feed(b"data: {\"a\":1}\n\ndata: {\"a\":2}\n\n");
        assert_eq!(events, vec![data("{\"a\":1}"), data("{\"a\":2}")]);
    }

    #[::core::prelude::v1::test]
    fn joins_event_split_across_chunks() {
        let mut parser = SseParser::new();
        assert!(parser.feed(b"data: {\"hel").is_empty());
        assert!(parser.feed(b"lo\":true}\n").is_empty());
        assert_eq!(parser.feed(b"\n"), vec![data("{\"hello\":true}")]);
    }

    #[::core::prelude::v1::test]
    fn handles_crlf_line_endings() {
        let mut parser = SseParser::new();
        let events = parser.feed(b"data: one\r\n\r\ndata: two\r\n\r\n");
        assert_eq!(events, vec![data("one"), data("two")]);
    }

    #[::core::prelude::v1::test]
    fn splits_crlf_between_chunks() {
        let mut parser = SseParser::new();
        assert!(parser.feed(b"data: one\r").is_empty());
        assert_eq!(parser.feed(b"\n\r\n"), vec![data("one")]);
    }

    #[::core::prelude::v1::test]
    fn skips_comments_and_other_fields() {
        let mut parser = SseParser::new();
        let events = parser.feed(b": keep-alive\n\nevent: ping\ndata: x\n\n");
        assert_eq!(events, vec![data("x")]);
    }

    #[::core::prelude::v1::test]
    fn recognises_done_marker() {
        let mut parser = SseParser::new();
        assert_eq!(parser.feed(b"data: [DONE]\n\n"), vec![SseEvent::Done]);
    }

    #[::core::prelude::v1::test]
    fn joins_multiple_data_lines_with_newline() {
        let mut parser = SseParser::new();
        assert_eq!(parser.feed(b"data: a\ndata: b\n\n"), vec![data("a\nb")]);
    }

    #[::core::prelude::v1::test]
    fn finish_flushes_unterminated_event() {
        let mut parser = SseParser::new();
        assert!(parser.feed(b"data: tail").is_empty());
        assert_eq!(parser.finish(), vec![data("tail")]);
    }

    #[::core::prelude::v1::test]
    fn data_without_space_is_accepted() {
        let mut parser = SseParser::new();
        assert_eq!(parser.feed(b"data:{\"a\":1}\n\n"), vec![data("{\"a\":1}")]);
    }
}

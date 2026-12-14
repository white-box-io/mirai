//! Streaming line filter for "structure only" imports: drops INSERT INTO statements, also multi-line ones.

#[derive(Debug, Default)]
pub struct InsertFilter {
    skipping: bool,
    carry: Vec<u8>,
}

fn ends_with_semicolon(line: &[u8]) -> bool {
    line.iter().rev().find(|byte| !byte.is_ascii_whitespace()) == Some(&b';')
}

fn starts_with_insert(line: &[u8]) -> bool {
    line.len() >= 11 && line[..11].eq_ignore_ascii_case(b"INSERT INTO")
}

fn keep_line(skipping: &mut bool, line: &[u8]) -> bool {
    let ends_statement = ends_with_semicolon(line);
    if *skipping {
        if ends_statement {
            *skipping = false;
        }
        return false;
    }
    if starts_with_insert(line) {
        *skipping = !ends_statement;
        return false;
    }
    true
}

impl InsertFilter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the kept bytes of every complete line; an unfinished last line waits for the next chunk.
    pub fn feed(&mut self, chunk: &[u8]) -> Vec<u8> {
        self.carry.extend_from_slice(chunk);
        let mut kept = Vec::new();
        let mut start = 0;
        while let Some(offset) = self.carry[start..].iter().position(|byte| *byte == b'\n') {
            let end = start + offset + 1;
            if keep_line(&mut self.skipping, &self.carry[start..end]) {
                kept.extend_from_slice(&self.carry[start..end]);
            }
            start = end;
        }
        self.carry.drain(..start);
        kept
    }

    /// The last line when the input did not end with a line break.
    pub fn finish(&mut self) -> Vec<u8> {
        let line = std::mem::take(&mut self.carry);
        if !line.is_empty() && keep_line(&mut self.skipping, &line) {
            return line;
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DUMP: &str = "CREATE TABLE a (\n  id int\n);\nINSERT INTO a VALUES (1);\nINSERT INTO a VALUES\n(1),\n(2);\nSELECT 1;\ninsert into b values (3);\nSELECT 2;";
    const EXPECTED: &str = "CREATE TABLE a (\n  id int\n);\nSELECT 1;\nSELECT 2;";

    fn run_in_chunks(chunk_size: usize) -> String {
        let mut filter = InsertFilter::new();
        let mut output = Vec::new();
        for chunk in DUMP.as_bytes().chunks(chunk_size) {
            output.extend(filter.feed(chunk));
        }
        output.extend(filter.finish());
        String::from_utf8(output).unwrap()
    }

    #[test]
    fn drops_single_and_multi_line_inserts() {
        assert_eq!(run_in_chunks(DUMP.len()), EXPECTED);
    }

    #[test]
    fn same_result_for_any_chunk_size() {
        assert_eq!(run_in_chunks(1), EXPECTED);
        assert_eq!(run_in_chunks(7), EXPECTED);
    }
}

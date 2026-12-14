//! Hunk bookkeeping ported from RTK `git_cmd.rs`: a hunk header declares how many lines the hunk has,
//! so the body ends where the count runs out and trailing text is never read as diff content.

pub struct HunkHeader {
    parents: Vec<usize>,
    new: usize,
    pub prefix_width: usize,
}

impl HunkHeader {
    pub fn exhausted(&self) -> bool {
        self.new == 0 && self.parents.iter().all(|&remaining| remaining == 0)
    }

    pub fn consume(&mut self, markers: &[u8]) {
        let is_add = markers.contains(&b'+');
        let is_del = markers.contains(&b'-');
        for (index, remaining) in self.parents.iter_mut().enumerate() {
            let column = markers.get(index).copied();
            let present = if is_del { column == Some(b'-') } else { column != Some(b'+') };
            if present {
                *remaining = remaining.saturating_sub(1);
            }
        }
        if is_add || !is_del {
            self.new = self.new.saturating_sub(1);
        }
    }
}

/// Parses `@@ -a,b +c,d @@` and the combined `@@@ -a,b -c,d +e,f @@@`.
pub fn parse_hunk_header(line: &str) -> Option<HunkHeader> {
    let at_run = line.len() - line.trim_start_matches('@').len();
    if at_run < 2 {
        return None;
    }
    let body = line[at_run..].split('@').next()?;

    let mut parents: Vec<usize> = Vec::new();
    let mut new = None;
    for group in body.split_whitespace() {
        let Some(rest) = group.strip_prefix(['-', '+']) else {
            continue;
        };
        let count = match rest.split_once(',') {
            Some((_, count)) => count.parse::<usize>().ok()?,
            None => 1,
        };
        if group.starts_with('-') {
            parents.push(count);
        } else {
            new = Some(count);
        }
    }

    let prefix_width = at_run - 1;
    if parents.len() != prefix_width {
        parents.resize(prefix_width, usize::MAX);
    }
    Some(HunkHeader { parents, new: new.unwrap_or(0), prefix_width })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn counts_run_out_at_the_hunk_end() {
        let mut header = parse_hunk_header("@@ -1,2 +1,2 @@ fn main").unwrap();
        header.consume(b"-");
        header.consume(b"+");
        assert!(!header.exhausted());
        header.consume(b" ");
        assert!(header.exhausted());
    }

    #[::core::prelude::v1::test]
    fn missing_count_means_one_line() {
        let mut header = parse_hunk_header("@@ -3 +3 @@").unwrap();
        header.consume(b"-");
        header.consume(b"+");
        assert!(header.exhausted());
    }

    #[::core::prelude::v1::test]
    fn not_a_header() {
        assert!(parse_hunk_header("+@@ nope").is_none());
    }
}

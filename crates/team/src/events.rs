//! Review findings and the counts the review loop needs: which round a file is on and how many findings were fixed.

use serde::{Deserialize, Serialize};

use crate::{PostKind, Team};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    MustFix,
    ShouldFix,
    LooksGood,
}

impl Severity {
    /// "must", "must fix", "blocker" → MustFix; "should", "nit", "minor" → ShouldFix; anything else LooksGood.
    pub fn from_label(label: &str) -> Self {
        let label = label.trim().to_lowercase();
        if label.starts_with("must") || label.contains("block") || label.contains("critical") {
            Self::MustFix
        } else if label.starts_with("should") || label.contains("nit") || label.contains("minor") {
            Self::ShouldFix
        } else {
            Self::LooksGood
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::MustFix => "Must fix",
            Self::ShouldFix => "Should fix",
            Self::LooksGood => "Looks good",
        }
    }

    /// The word in the header count: "1 must · 1 should · 1 ok".
    pub fn count_word(self) -> &'static str {
        match self {
            Self::MustFix => "must",
            Self::ShouldFix => "should",
            Self::LooksGood => "ok",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub severity: Severity,
    pub text: String,
    /// "refresh.ts:42" or just a file; empty when the finding is about the whole file.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub at: String,
}

/// "1 must · 1 should · 1 ok"; kinds with no finding are left out.
pub fn finding_counts(findings: &[Finding]) -> String {
    [Severity::MustFix, Severity::ShouldFix, Severity::LooksGood]
        .iter()
        .filter_map(|severity| {
            let count = findings.iter().filter(|finding| finding.severity == *severity).count();
            (count > 0).then(|| format!("{count} {}", severity.count_word()))
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

impl Team {
    /// Review posts on this file so far (each one is a round).
    pub fn review_rounds(&self, file: &str) -> u32 {
        self.room.iter().filter(|post| matches!(&post.kind, PostKind::Review { file: reviewed, .. } if reviewed.eq_ignore_ascii_case(file))).count() as u32
    }

    /// Must and should findings raised on this file since its last approval; they count as fixed when it is approved.
    pub fn open_findings(&self, file: &str) -> usize {
        let since = self.room.iter().rposition(|post| matches!(&post.kind, PostKind::Approved { file: approved, .. } if approved.eq_ignore_ascii_case(file))).map(|at| at + 1).unwrap_or(0);
        self.room[since..]
            .iter()
            .filter_map(|post| match &post.kind {
                PostKind::Review { file: reviewed, findings, .. } if reviewed.eq_ignore_ascii_case(file) => Some(findings.iter().filter(|finding| finding.severity != Severity::LooksGood).count()),
                _ => None,
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finding(severity: Severity) -> Finding {
        Finding { severity, text: "x".into(), at: String::new() }
    }

    #[test]
    fn counts_name_only_the_kinds_present() {
        assert_eq!(finding_counts(&[finding(Severity::MustFix), finding(Severity::LooksGood)]), "1 must · 1 ok");
        assert_eq!(finding_counts(&[]), "");
    }

    #[test]
    fn labels_map_to_severities() {
        assert_eq!(Severity::from_label("Must fix"), Severity::MustFix);
        assert_eq!(Severity::from_label("should"), Severity::ShouldFix);
        assert_eq!(Severity::from_label("ok"), Severity::LooksGood);
    }
}

// Ported from rscode (https://github.com/rokartur/rscode, commit f8fa477fa15), Apache-2.0. Modified for Mirai.
//! The parts of base/common/filters.ts the Quick Open scorer uses.

use std::cmp::Ordering;
use std::ops::Range;

pub type Matches = Vec<Range<usize>>;

pub fn matches_prefix(word: &str, target: &str) -> Option<Matches> {
    let word: Vec<char> = word.chars().collect();
    let target: Vec<char> = target.chars().collect();
    if target.is_empty() || target.len() < word.len() {
        return None;
    }
    if !word.iter().zip(&target).all(|(a, b)| chars_equal_ignore_case(*a, *b)) {
        return None;
    }
    Some(if word.is_empty() { vec![] } else { vec![0..word.len()] })
}

/// `compareAnything`: prefix matches first (shorter first), then suffix matches, then file names.
pub fn compare_anything(one: &str, other: &str, look_for: &str) -> Ordering {
    let a = one.to_lowercase();
    let b = other.to_lowercase();
    let a_prefix = a.starts_with(look_for);
    let b_prefix = b.starts_with(look_for);
    if a_prefix != b_prefix {
        return if a_prefix { Ordering::Less } else { Ordering::Greater };
    }
    if a_prefix && a.len() != b.len() {
        return a.len().cmp(&b.len());
    }
    let a_suffix = a.ends_with(look_for);
    let b_suffix = b.ends_with(look_for);
    if a_suffix != b_suffix {
        return if a_suffix { Ordering::Less } else { Ordering::Greater };
    }
    compare_file_names(&a, &b).then_with(|| a.cmp(&b))
}

/// `compareFileNames`: numeric, case-insensitive order; equal names under that order sort by code unit.
/// Rust std has no Intl.Collator locale rules (accents, punctuation weights): digits compare by value, other chars by lowercase code point.
pub fn compare_file_names(a: &str, b: &str) -> Ordering {
    let mut a_chars = a.chars().peekable();
    let mut b_chars = b.chars().peekable();
    loop {
        match (a_chars.peek().copied(), b_chars.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let number = |chars: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut digits = String::new();
                    while let Some(c) = chars.next_if(char::is_ascii_digit) {
                        digits.push(c);
                    }
                    let trimmed = digits.trim_start_matches('0').to_owned();
                    (trimmed.len(), trimmed)
                };
                let ordering = number(&mut a_chars).cmp(&number(&mut b_chars));
                if ordering != Ordering::Equal {
                    return ordering;
                }
            }
            (Some(x), Some(y)) => {
                let ordering = x.to_lowercase().cmp(y.to_lowercase());
                if ordering != Ordering::Equal {
                    return ordering;
                }
                a_chars.next();
                b_chars.next();
            }
        }
    }
}

fn chars_equal_ignore_case(a: char, b: char) -> bool {
    a == b || a.to_lowercase().eq(b.to_lowercase())
}


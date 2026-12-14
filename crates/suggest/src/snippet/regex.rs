#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum RegexNode {
    Literal(char),
    Any,
    Class { ranges: Vec<(CharacterClass, CharacterClass)>, negated: bool },
    Capture { index: usize, nodes: Vec<RegexNode> },
    NonCapture { nodes: Vec<RegexNode> },
    Alternate(Vec<Vec<RegexNode>>),
    Repeat { node: Box<RegexNode>, min: usize, max: Option<usize>, greedy: bool },
    Start,
    End,
    WordBoundary(bool),
    CharClass(CharacterClass, bool),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Regex {
    pub source: String,
    pub(super) nodes: Vec<RegexNode>,
}

/// One end of a character-class range: a plain character or a named class such as `\d`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CharacterClass {
    Char(char),
    Digit,
    Word,
    Space,
    Any,
}

impl CharacterClass {
    fn contains(self, character: char) -> bool {
        match self {
            CharacterClass::Char(expected) => expected.to_lowercase().eq(character.to_lowercase()),
            CharacterClass::Digit => character.is_ascii_digit(),
            CharacterClass::Word => is_word_character(character),
            CharacterClass::Any => true,
            CharacterClass::Space => matches!(character, '\t'..='\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'),
        }
    }
}

pub struct RegexMatch {
    pub start: usize,
    pub(super) end: usize,
    groups: Vec<Option<(usize, usize)>>,
}

impl Regex {
    /// An empty regex: it matches everywhere, like `new RegExp('')` in `Transform`.
    pub fn empty() -> Regex {
        Regex { source: String::new(), nodes: Vec::new() }
    }

    /// A regex from snippet text; falls back to the empty regex for syntax we do not support.
    pub fn new(source: &str) -> Regex {
        match parse_regex(source) {
            Some(nodes) => Regex { source: source.to_string(), nodes },
            None => Regex::empty(),
        }
    }

    fn ignore_case_nodes(&self) -> Vec<RegexNode> {
        lower_nodes(&self.nodes)
    }

    /// Byte offset in `text` of the character position `position`.
    pub fn byte_offset(text: &str, position: usize) -> usize {
        text.char_indices().nth(position).map_or(text.len(), |(byte, _)| byte)
    }

    /// All matches with their group texts, indexed by group number (index 0 is the whole match).
    pub fn find_iter(&self, text: &str, global: bool, ignore_case: bool) -> Vec<Vec<Option<String>>> {
        self.find_matches(text, global, ignore_case).into_iter().map(|(_, groups)| groups).collect()
    }

    pub fn find_matches(&self, text: &str, global: bool, ignore_case: bool) -> Vec<(RegexMatch, Vec<Option<String>>)> {
        let original: Vec<char> = text.chars().collect();
        let chars = if ignore_case { self.ignore_case_nodes() } else { self.nodes.clone() };
        let mut results = Vec::new();
        let mut from = 0;
        while from <= original.len() {
            let Some(found) = find_at(&chars, &original, from) else {
                break;
            };
            let end = found.end;
            let texts = found
                .groups
                .iter()
                .map(|group| {
                    group.and_then(|(start, end)| {
                        if start <= end && end <= original.len() {
                            Some(original[start..end].iter().collect::<String>())
                        } else {
                            None
                        }
                    })
                })
                .collect();
            results.push((found, texts));
            if !global {
                break;
            }
            from = if end == from { end + 1 } else { end };
        }
        results
    }
}

pub(super) fn parse_regex(source: &str) -> Option<Vec<RegexNode>> {
    let mut parser = RegexParser { characters: source.chars().collect(), position: 0, groups: 0 };
    let nodes = parser.alternation()?;
    if parser.position != parser.characters.len() {
        return None;
    }
    Some(nodes)
}

pub(super) struct RegexParser {
    characters: Vec<char>,
    position: usize,
    groups: usize,
}

impl RegexParser {
    fn peek(&self) -> Option<char> {
        self.characters.get(self.position).copied()
    }

    fn alternation(&mut self) -> Option<Vec<RegexNode>> {
        let mut options = vec![self.sequence()?];
        while self.peek() == Some('|') {
            self.position += 1;
            options.push(self.sequence()?);
        }
        if options.len() == 1 {
            return options.pop();
        }
        Some(vec![RegexNode::Alternate(options)])
    }

    fn sequence(&mut self) -> Option<Vec<RegexNode>> {
        let mut nodes = Vec::new();
        while !matches!(self.peek(), None | Some(')') | Some('|')) {
            let mut atom = self.atom()?;
            loop {
                match self.peek() {
                    Some('*') => atom = self.quantified(atom, 0, None),
                    Some('+') => atom = self.quantified(atom, 1, None),
                    Some('?') => atom = self.quantified(atom, 0, Some(1)),
                    Some('{') => atom = self.braces(atom)?,
                    _ => break,
                }
            }
            nodes.push(atom);
        }
        Some(nodes)
    }

    fn lazy(&mut self) -> bool {
        if self.peek() == Some('?') {
            self.position += 1;
            false
        } else {
            true
        }
    }

    fn quantified(&mut self, node: RegexNode, min: usize, max: Option<usize>) -> RegexNode {
        self.position += 1;
        let greedy = self.lazy();
        RegexNode::Repeat { node: Box::new(node), min, max, greedy }
    }

    fn braces(&mut self, node: RegexNode) -> Option<RegexNode> {
        let mut index = self.position + 1;
        let mut digits = String::new();
        while index < self.characters.len() && self.characters[index].is_ascii_digit() {
            digits.push(self.characters[index]);
            index += 1;
        }
        if digits.is_empty() {
            return None;
        }
        let min = digits.parse().ok()?;
        let mut max = Some(min);
        if index < self.characters.len() && self.characters[index] == ',' {
            index += 1;
            let mut upper = String::new();
            while index < self.characters.len() && self.characters[index].is_ascii_digit() {
                upper.push(self.characters[index]);
                index += 1;
            }
            max = if upper.is_empty() { None } else { Some(upper.parse().ok()?) };
        }
        if index >= self.characters.len() || self.characters[index] != '}' {
            return None;
        }
        self.position = index + 1;
        let greedy = self.lazy();
        Some(RegexNode::Repeat { node: Box::new(node), min, max, greedy })
    }

    fn atom(&mut self) -> Option<RegexNode> {
        let character = self.peek()?;
        self.position += 1;
        match character {
            '.' => Some(RegexNode::Any),
            '(' => self.group(),
            '[' => self.character_class(),
            '^' => Some(RegexNode::Start),
            '$' => Some(RegexNode::End),
            '\\' => {
                let escaped = self.peek()?;
                self.position += 1;
                escape_node(escaped)
            }
            _ => Some(RegexNode::Literal(character)),
        }
    }

    fn group(&mut self) -> Option<RegexNode> {
        let mut capture = true;
        if self.peek() == Some('?') {
            self.position += 1;
            if self.peek() != Some(':') {
                return None;
            }
            self.position += 1;
            capture = false;
        }
        let nodes = self.alternation()?;
        if self.peek() != Some(')') {
            return None;
        }
        self.position += 1;
        if capture {
            self.groups += 1;
            Some(RegexNode::Capture { index: self.groups, nodes })
        } else {
            Some(RegexNode::NonCapture { nodes })
        }
    }

    fn character_class(&mut self) -> Option<RegexNode> {
        let negated = if self.peek() == Some('^') {
            self.position += 1;
            true
        } else {
            false
        };
        let mut ranges = Vec::new();
        let mut first = true;
        loop {
            let character = self.peek()?;
            if character == ']' && !first {
                self.position += 1;
                return Some(RegexNode::Class { ranges, negated });
            }
            first = false;
            self.position += 1;
            let low = if character == '\\' {
                let escaped = self.peek()?;
                self.position += 1;
                match escaped {
                    'd' => CharacterClass::Digit,
                    'w' => CharacterClass::Word,
                    's' => CharacterClass::Space,
                    'n' => CharacterClass::Char('\n'),
                    't' => CharacterClass::Char('\t'),
                    'r' => CharacterClass::Char('\r'),
                    other => CharacterClass::Char(other),
                }
            } else {
                CharacterClass::Char(character)
            };
            let is_range = self.peek() == Some('-') && self.characters.get(self.position + 1).is_some_and(|next| *next != ']');
            if is_range {
                self.position += 1;
                let high = self.peek()?;
                self.position += 1;
                ranges.push((low, CharacterClass::Char(high)));
            } else {
                ranges.push((low, low));
            }
        }
    }
}

pub(super) fn escape_node(escaped: char) -> Option<RegexNode> {
    let class = |ranges: Vec<(CharacterClass, CharacterClass)>, negated: bool| RegexNode::Class { ranges, negated };
    match escaped {
        'd' => Some(class(vec![(CharacterClass::Digit, CharacterClass::Digit)], false)),
        'D' => Some(class(vec![(CharacterClass::Digit, CharacterClass::Digit)], true)),
        'w' => Some(class(vec![(CharacterClass::Word, CharacterClass::Word)], false)),
        'W' => Some(class(vec![(CharacterClass::Word, CharacterClass::Word)], true)),
        's' => Some(class(vec![(CharacterClass::Space, CharacterClass::Space)], false)),
        'S' => Some(class(vec![(CharacterClass::Space, CharacterClass::Space)], true)),
        'b' => Some(RegexNode::WordBoundary(true)),
        'B' => Some(RegexNode::WordBoundary(false)),
        'n' => Some(RegexNode::Literal('\n')),
        't' => Some(RegexNode::Literal('\t')),
        'r' => Some(RegexNode::Literal('\r')),
        _ => Some(RegexNode::Literal(escaped)),
    }
}

pub(super) fn is_match_char(character: char) -> bool {
    character != '\n' && character != '\r' && character != '\u{2028}' && character != '\u{2029}'
}

pub(super) fn is_word_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

pub(super) fn is_line_break(character: Option<char>) -> bool {
    matches!(character, Some('\n') | Some('\r') | Some('\u{2028}') | Some('\u{2029}'))
}

mod matcher;
use matcher::*;

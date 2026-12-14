use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transform {
    /// None when the regex is not valid for our engine or in JavaScript (`new RegExp` would throw).
    pub regexp: Option<Regex>,
    pub flags: Flags,
}

/// Flags of a JavaScript `RegExp`. `_transform_reg_exp` only looks at these two.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags {
    pub global: bool,
    pub ignore_case: bool,
}

impl Flags {
    pub fn parse(text: &str) -> Option<Flags> {
        let mut flags = Flags::default();
        for flag in text.chars() {
            match flag {
                'g' => flags.global = true,
                'i' => flags.ignore_case = true,
                'm' | 's' | 'u' | 'y' | 'd' | 'v' => {}
                _ => return None,
            }
        }
        Some(flags)
    }

    pub fn text(&self) -> String {
        let mut text = String::new();
        if self.ignore_case {
            text.push('i');
        }
        if self.global {
            text.push('g');
        }
        text
    }
}

/// One item of a formatted value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Literal(String),
    Escape(String),
    /// `$index` / `${index}` and the conditional `:+if` / `:-else` / `:?if:else` forms.
    FormatString {
        index: usize,
        shorthand_name: Option<String>,
        if_value: Option<String>,
        else_value: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Placeholder,
    Choice,
    Variable,
    Transform,
    Snippet,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub kind: Kind,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub text: String,
    pub options: Vec<String>,
    pub index: usize,
    pub name: String,
    pub transform: Option<Transform>,
    pub pieces: Vec<Piece>,
}

impl Node {
    pub(super) fn new(kind: Kind) -> Node {
        Node {
            kind,
            parent: None,
            children: Vec::new(),
            text: String::new(),
            options: Vec::new(),
            index: 0,
            name: String::new(),
            transform: None,
            pieces: Vec::new(),
        }
    }

    pub fn is_final_tabstop(&self) -> bool {
        self.kind == Kind::Placeholder && self.index == 0
    }

    pub fn is_choice(&self) -> bool {
        self.kind == Kind::Choice
    }

    pub fn compare_by_index(&self, other: &Node) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        if self.index == other.index {
            Ordering::Equal
        } else if self.is_final_tabstop() {
            Ordering::Greater
        } else if other.is_final_tabstop() {
            Ordering::Less
        } else {
            self.index.cmp(&other.index)
        }
    }

    pub(super) fn len(&self) -> usize {
        match self.kind {
            Kind::Text => self.text.len(),
            Kind::Choice => self.options.first().map_or(0, |option| option.len()),
            _ => 0,
        }
    }
}

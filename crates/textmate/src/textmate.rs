//! TextMate tokenization, ported from vscode-textmate 9.3.2 on Oniguruma, the regex engine
//! vscode-oniguruma runs.
//!
//! Copied from rscode (https://github.com/rokartur/rscode, native/crates/textmate at commit
//! f8fa477fa156023e8a1daf303ef6a292cf2af68e), Apache License 2.0, see LICENSE-APACHE.
//! Mirai change: the crate root is renamed from lib.rs to textmate.rs; no code changed.

#![forbid(unsafe_code)]

mod grammar;
mod matcher;
pub mod plist;
mod raw;
mod registry;
mod rule;
mod theme;

pub use grammar::{Grammar, ScopeStack, StandardTokenType, State, Token};
pub use registry::Registry;
pub use theme::{BOLD, FONT_STYLE_NOT_SET, ITALIC, STRIKETHROUGH, Style, Theme, UNDERLINE};

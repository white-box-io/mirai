//! VS Code's snippet parser, ported from `vs/editor/contrib/snippet/browser/snippetParser.ts`.
//!
//! The JavaScript code uses one flat class hierarchy with `instanceof` checks, parent pointers and
//! regex transforms. The port keeps the same shape: a `Node` tree with a `Kind`, arena indices as
//! parent pointers, and a small regex engine that covers the syntax snippets actually use.

use std::ops::Range;

mod scanner;
pub use scanner::*;
mod markers;
pub use markers::*;
mod textmate_snippet;
pub use textmate_snippet::*;
mod parser;
pub use parser::*;
mod parser_defaults;
use parser_defaults::*;
mod escape;
pub use escape::*;
mod format_string;
pub use format_string::*;
mod regex;
pub use regex::*;
#[cfg(test)]
mod tests;

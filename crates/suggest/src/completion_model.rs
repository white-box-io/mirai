//! VS Code's sorted, filtered completion view model, ported from `vs/editor/contrib/suggest/browser/completionModel.ts`.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use crate::filters::{self, FuzzyScore, FuzzyScoreOptions};
use crate::word_distance::{Position, WordDistance, WordDistanceItem};

/// VS Code's own `CompletionItemKind` numbering (languages.ts), not the LSP one; see [`vscode_kind`].
pub const SNIPPET_KIND: i64 = 28;

/// Maps an LSP completion kind (1 = Text … 25 = TypeParameter) to VS Code's `CompletionItemKind`.
pub fn vscode_kind(lsp_kind: u32) -> i64 {
    match lsp_kind {
        1 => 18,  // Text
        2 => 0,   // Method
        3 => 1,   // Function
        4 => 2,   // Constructor
        5 => 3,   // Field
        6 => 4,   // Variable
        7 => 5,   // Class
        8 => 7,   // Interface
        9 => 8,   // Module
        10 => 9,  // Property
        11 => 12, // Unit
        12 => 13, // Value
        13 => 15, // Enum
        14 => 17, // Keyword
        15 => SNIPPET_KIND,
        16 => 19, // Color
        17 => 20, // File
        18 => 21, // Reference
        19 => 23, // Folder
        20 => 16, // EnumMember
        21 => 14, // Constant
        22 => 6,  // Struct
        23 => 10, // Event
        24 => 11, // Operator
        25 => 24, // TypeParameter
        _ => 9,   // Property, VS Code's fallback
    }
}

mod items;
pub use items::*;
mod scorers;
pub use scorers::*;
mod completion_state;
mod sorting;
pub use sorting::*;
#[cfg(test)]
mod tests;

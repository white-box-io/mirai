// Tests ported from `vs/editor/contrib/snippet/test/browser/snippetParser.test.ts`.
// Skipped: "Unicode Variable Transformations" and "Snippet optional transforms ... #37702" need a
// variable resolver and a regex with `^`, `|` and groups; the port has no resolver (variables stay
// empty, like VS Code without one) and a simpler regex engine. The `FormatString` half of the
// Unicode test is ported below.

use super::*;

mod helpers;
use helpers::*;
mod fixture_tests;
mod node_helpers;
use node_helpers::*;
mod scanner_tests;
mod parser_tests;
mod tree_tests;
mod format_tests;
mod fixtures;
use fixtures::*;

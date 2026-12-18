//! Parsers for each tool's result output; one file per tool with fixture tests.

pub(crate) mod jest;
pub(crate) mod libtest;
pub(crate) mod phpunit;
pub(crate) mod vitest;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ParserKind {
    Libtest,
    PhpUnitJunit,
    VitestJson,
    JestJson,
}

pub(crate) use libtest::LiveParser;

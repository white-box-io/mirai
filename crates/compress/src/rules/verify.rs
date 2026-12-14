//! Runs the inline `[[tests.<filter>]]` cases that come with the built-in rules.

use super::apply::apply_rule;
use super::compile::compile_rule;
use super::registry::{BUILTIN_RULES_TOML, builtin_rule_count, load_rules};
use super::schema::RuleFile;

#[::core::prelude::v1::test]
fn all_builtin_rules_compile() {
    let file: RuleFile = toml::from_str(BUILTIN_RULES_TOML).expect("builtin toml parses");
    let defined = file.filters.len();
    assert_eq!(defined, 62, "one rule per built-in file");
    assert!(builtin_rule_count() >= defined - 2, "only unanchored rules may be skipped");
}

#[::core::prelude::v1::test]
fn builtin_inline_tests_pass() {
    let file: RuleFile = toml::from_str(BUILTIN_RULES_TOML).expect("builtin toml parses");
    let mut failures = Vec::new();
    let mut ran = 0;

    let mut rules = std::collections::BTreeMap::new();
    for (name, definition) in file.filters {
        let compiled = compile_rule(name.clone(), definition).expect("rule compiles");
        rules.insert(name, compiled);
    }
    for (name, tests) in file.tests {
        let rule = rules.get(&name).expect("tests reference a known rule");
        for case in tests {
            ran += 1;
            let actual = apply_rule(rule, &case.input);
            if actual.trim_end_matches('\n') != case.expected.trim_end_matches('\n') {
                failures.push(format!("{name} / {}\n  want: {:?}\n  got:  {:?}", case.name, case.expected, actual));
            }
        }
    }
    assert!(ran > 100, "expected the inline tests to run, ran {ran}");
    assert!(failures.is_empty(), "{} failed:\n{}", failures.len(), failures.join("\n"));
}

#[::core::prelude::v1::test]
fn bad_rules_are_reported() {
    assert!(load_rules("schema_version = 2").is_err());
    assert!(load_rules("not toml [").is_err());
}

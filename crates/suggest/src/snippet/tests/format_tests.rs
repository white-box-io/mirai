use super::*;

#[test]
pub(super) fn format_string_resolve() {
    fn format(shorthand: Option<&str>, if_value: Option<&str>, else_value: Option<&str>, value: &str) -> String {
        resolve_format_string(
            1,
            &shorthand.map(str::to_string),
            &if_value.map(str::to_string),
            &else_value.map(str::to_string),
            value,
        )
    }
    for (shorthand, value, expected) in [
        ("upcase", "foo", "FOO"),
        ("downcase", "FOO", "foo"),
        ("capitalize", "bar", "Bar"),
        ("capitalize", "bar no repeat", "Bar no repeat"),
        ("pascalcase", "bar-foo", "BarFoo"),
        ("pascalcase", "bar-42-foo", "Bar42Foo"),
        ("pascalcase", "snake_AndPascalCase", "SnakeAndPascalCase"),
        ("pascalcase", "kebab-AndPascalCase", "KebabAndPascalCase"),
        ("pascalcase", "_justPascalCase", "JustPascalCase"),
        ("camelcase", "bar-foo", "barFoo"),
        ("camelcase", "bar-42-foo", "bar42Foo"),
        ("camelcase", "snake_AndCamelCase", "snakeAndCamelCase"),
        ("camelcase", "kebab-AndCamelCase", "kebabAndCamelCase"),
        ("camelcase", "_JustCamelCase", "justCamelCase"),
        ("kebabcase", "barFoo", "bar-foo"),
        ("kebabcase", "BarFoo", "bar-foo"),
        ("kebabcase", "ABarFoo", "a-bar-foo"),
        ("kebabcase", "bar42Foo", "bar42-foo"),
        ("kebabcase", "snake_AndPascalCase", "snake-and-pascal-case"),
        ("kebabcase", "kebab-AndCamelCase", "kebab-and-camel-case"),
        ("kebabcase", "_justPascalCase", "just-pascal-case"),
        ("kebabcase", "__UPCASE__", "upcase"),
        ("kebabcase", "__BAR_FOO__", "bar-foo"),
        ("snakecase", "bar-foo", "bar_foo"),
        ("snakecase", "bar-42-foo", "bar_42_foo"),
        ("snakecase", "snake_AndPascalCase", "snake_and_pascal_case"),
        ("snakecase", "kebab-AndPascalCase", "kebab_and_pascal_case"),
        ("snakecase", "_justPascalCase", "_just_pascal_case"),
        ("notKnown", "input", "input"),
    ] {
        assert_eq!(format(Some(shorthand), None, None, value), expected, "{shorthand}({value})");
    }

    assert_eq!(format(None, Some("foo"), None, ""), "");
    assert_eq!(format(None, Some("foo"), None, "bar"), "foo");
    assert_eq!(format(None, None, Some("foo"), ""), "foo");
    assert_eq!(format(None, None, Some("foo"), "bar"), "bar");
    assert_eq!(format(None, Some("bar"), Some("foo"), ""), "foo");
    assert_eq!(format(None, Some("bar"), Some("foo"), "baz"), "bar");
}

#[test]
pub(super) fn formats_unicode_values_byte_for_byte() {
    fn format(shorthand: &str, value: &str) -> String {
        resolve_format_string(1, &Some(shorthand.to_string()), &None, &None, value)
    }
    assert_eq!(format("snakecase", "одинДва"), "один_два");
    assert_eq!(format("snakecase", "έναςΔύο"), "ένας_δύο");
    assert_eq!(format("camelcase", "одинДва"), "одинДва");
    assert_eq!(format("camelcase", "έναςΔύο"), "έναςΔύο");
    assert_eq!(format("pascalcase", "одинДва"), "ОдинДва");
    assert_eq!(format("pascalcase", "έναςΔύο"), "ΈναςΔύο");
    assert_eq!(format("upcase", "одинДва"), "ОДИНДВА");
    assert_eq!(format("kebabcase", "istanbulLı"), "istanbul-lı");
    assert_eq!(format("pascalcase", "istanbulLı"), "IstanbulLı");
    assert_eq!(format("upcase", "istanbulLı"), "ISTANBULLI");
    assert_eq!(format("upcase", "こんにちは"), "こんにちは");
    assert_eq!(format("kebabcase", "こんにちは"), "こんにちは");
}

#[test]
pub(super) fn undefined_variable_transform_51769() {
    let snippet = parser().parse("${X/foo/bar/gi}", false, false);
    let variable = snippet.nodes[snippet.root()].children[0];
    let transform = ResolvedTransform::from_snippet(&snippet, variable).unwrap();
    assert_eq!(transform.resolve("value"), "value");
    assert_eq!(transform.resolve("FOO"), "bar");
    assert_eq!(snippet.to_textmate_string(), "${X/foo/bar/ig}");
}

#[test]
pub(super) fn transform_serialization_joins_without_comma() {
    let snippet = parser().parse("${TM_FILENAME/foo/${1:/upcase}_/g}", false, false);
    let serialized = "/foo/${1:/upcase}_/g";
    assert_eq!(snippet.to_textmate_string(), format!("${{TM_FILENAME{serialized}}}"));
}

#[test]
pub(super) fn escape_closing_bracket_in_conditional_78883() {
    let snippet = parser().parse("${TM_DIRECTORY/(.+)/${1:+import { hello \\} from world}/}", false, false);
    let variable = snippet.nodes[snippet.root()].children[0];
    assert_eq!(kinds(&snippet), vec![Kind::Variable]);
    let pieces = &snippet.nodes[variable].pieces;
    assert_eq!(pieces.len(), 1);
    assert!(matches!(&pieces[0], Piece::FormatString { if_value: Some(value), else_value: None, .. } if value == "import { hello } from world"));
}

#[test]
pub(super) fn escape_backslashes_in_conditional_80394() {
    let snippet = parser().parse("${CURRENT_YEAR/(.+)/${1:+\\\\}/}", false, false);
    let variable = snippet.nodes[snippet.root()].children[0];
    assert_eq!(kinds(&snippet), vec![Kind::Variable]);
    let pieces = &snippet.nodes[variable].pieces;
    assert_eq!(pieces.len(), 1);
    assert!(matches!(&pieces[0], Piece::FormatString { if_value: Some(value), else_value: None, .. } if value == "\\"));
}

#[test]
pub(super) fn mirroring_nested_placeholders_58736() {
    let snippet = parser().parse("${3:nest1 ${1:nest2 ${2:nest3}}} $3", false, false);
    assert_eq!(kinds(&snippet), vec![Kind::Placeholder, Kind::Text, Kind::Placeholder]);
    for placeholder in snippet.placeholders() {
        let mut current = snippet.nodes[placeholder].parent;
        let mut reaches_root = false;
        while let Some(id) = current {
            reaches_root |= id == snippet.root();
            current = snippet.nodes[id].parent;
        }
        assert!(reaches_root);
    }
}

#[test]
pub(super) fn google_case_152553_placeholder_empty_right_after_expansion() {
    let snippet = parser().parse("${1:prog}: ${2:$1.cc} - $2", false, false);
    assert_eq!(snippet.to_plain_text(), "prog: prog.cc - prog.cc");
    let snippet = parser().parse("${1:prog}: ${3:${2:$1.cc}.33} - $2 $3", false, false);
    assert_eq!(snippet.to_plain_text(), "prog: prog.cc.33 - prog.cc prog.cc.33");
    let snippet = parser().parse("${1:$2.one} <> ${2:$1.two}", false, false);
    assert_eq!(snippet.to_plain_text(), ".two.one.two.one <> .one.two.one.two");
}

#[test]
pub(super) fn transform_engine_transforms_variable_value() {
    let snippet = parser().parse("${V/(.*)/<${1:/upcase}>/}", false, false);
    let variable = snippet.nodes[snippet.root()].children[0];
    let transform = ResolvedTransform::from_snippet(&snippet, variable).unwrap();
    assert_eq!(transform.resolve("foo"), "<FOO>");
    let snippet = parser().parse("${a/([a-z]+)([0-9]+)/<$1|$2>/g}", false, false);
    let variable = snippet.nodes[snippet.root()].children[0];
    let transform = ResolvedTransform::from_snippet(&snippet, variable).unwrap();
    assert_eq!(transform.resolve("ab12 cd34"), "<ab|12> <cd|34>");
}

#[test]
pub(super) fn expand_returns_text_and_tab_stops() {
    let (text, stops) = expand("${1:foo} $2 $1 end");
    assert_eq!(text, "foo  foo end");
    assert_eq!(stops, vec![vec![0..3, 5..8], vec![4..4], vec![12..12]]);

    let (text, stops) = expand("$1 $0");
    assert_eq!(text, " ");
    assert_eq!(stops, vec![vec![0..0], vec![1..1]]);

    let (text, stops) = expand("${1|one,two|}-${2:x}$0");
    assert_eq!(text, "one-x");
    assert_eq!(stops, vec![vec![0..3], vec![4..5], vec![5..5]]);

    let (text, stops) = expand("plain");
    assert_eq!(text, "plain");
    assert_eq!(stops, vec![vec![5..5]]);
}

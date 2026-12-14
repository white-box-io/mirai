use super::*;

#[test]
pub(super) fn scanner() {
    let mut scanner = Scanner::new();
    assert_eq!(scanner.next().kind, TokenType::Eof);

    scanner.text("abc");
    assert_eq!(scanner.next().kind, TokenType::VariableName);
    assert_eq!(scanner.next().kind, TokenType::Eof);

    scanner.text("{{abc}}");
    for expected in [TokenType::CurlyOpen, TokenType::CurlyOpen, TokenType::VariableName, TokenType::CurlyClose, TokenType::CurlyClose, TokenType::Eof] {
        assert_eq!(scanner.next().kind, expected);
    }

    scanner.text("abc() ");
    assert_eq!(scanner.next().kind, TokenType::VariableName);
    assert_eq!(scanner.next().kind, TokenType::Format);
    assert_eq!(scanner.next().kind, TokenType::Eof);

    scanner.text("abc 123");
    assert_eq!(scanner.next().kind, TokenType::VariableName);
    assert_eq!(scanner.next().kind, TokenType::Format);
    assert_eq!(scanner.next().kind, TokenType::Int);
    assert_eq!(scanner.next().kind, TokenType::Eof);

    scanner.text("$foo");
    assert_eq!(scanner.next().kind, TokenType::Dollar);
    assert_eq!(scanner.next().kind, TokenType::VariableName);
    assert_eq!(scanner.next().kind, TokenType::Eof);

    scanner.text("$foo_bar");
    assert_eq!(scanner.next().kind, TokenType::Dollar);
    assert_eq!(scanner.next().kind, TokenType::VariableName);
    assert_eq!(scanner.next().kind, TokenType::Eof);

    scanner.text("$foo-bar");
    assert_eq!(scanner.next().kind, TokenType::Dollar);
    assert_eq!(scanner.next().kind, TokenType::VariableName);
    assert_eq!(scanner.next().kind, TokenType::Dash);
    assert_eq!(scanner.next().kind, TokenType::VariableName);
    assert_eq!(scanner.next().kind, TokenType::Eof);

    scanner.text("${foo}");
    for expected in [TokenType::Dollar, TokenType::CurlyOpen, TokenType::VariableName, TokenType::CurlyClose, TokenType::Eof] {
        assert_eq!(scanner.next().kind, expected);
    }

    scanner.text("${1223:foo}");
    for expected in [
        TokenType::Dollar,
        TokenType::CurlyOpen,
        TokenType::Int,
        TokenType::Colon,
        TokenType::VariableName,
        TokenType::CurlyClose,
        TokenType::Eof,
    ] {
        assert_eq!(scanner.next().kind, expected);
    }

    scanner.text("\\${}");
    for expected in [TokenType::Backslash, TokenType::Dollar, TokenType::CurlyOpen, TokenType::CurlyClose] {
        assert_eq!(scanner.next().kind, expected);
    }

    scanner.text("${foo/regex/format/option}");
    for expected in [
        TokenType::Dollar,
        TokenType::CurlyOpen,
        TokenType::VariableName,
        TokenType::Forwardslash,
        TokenType::VariableName,
        TokenType::Forwardslash,
        TokenType::VariableName,
        TokenType::Forwardslash,
        TokenType::VariableName,
        TokenType::CurlyClose,
        TokenType::Eof,
    ] {
        assert_eq!(scanner.next().kind, expected);
    }
}

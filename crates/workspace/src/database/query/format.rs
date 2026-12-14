//! A small SQL formatter. It only changes white space and keyword case; strings, backticks and comments stay as typed.

const KEYWORDS: &[&str] = &[
    "SELECT", "FROM", "WHERE", "AND", "OR", "NOT", "IN", "IS", "NULL", "LIKE", "BETWEEN", "EXISTS", "AS", "ON", "USING", "JOIN", "INNER", "LEFT", "RIGHT", "OUTER", "CROSS", "NATURAL", "FULL", "GROUP", "BY",
    "ORDER", "HAVING", "LIMIT", "OFFSET", "UNION", "ALL", "DISTINCT", "INSERT", "INTO", "VALUES", "UPDATE", "SET", "DELETE", "CASE", "WHEN", "THEN", "ELSE", "END", "ASC", "DESC", "CREATE", "TABLE", "DROP",
    "ALTER", "ADD", "IF", "DUPLICATE", "KEY", "TRUE", "FALSE", "ANY", "SOME", "INTERVAL", "DIV", "MOD", "XOR", "REGEXP", "RLIKE", "IGNORE", "FOR", "WITH", "SHOW", "DESCRIBE", "EXPLAIN", "TRUNCATE",
];
const FUNCTIONS: &[&str] = &["COUNT", "SUM", "AVG", "MIN", "MAX", "NOW", "IFNULL", "COALESCE", "CONCAT", "REPLACE", "LENGTH", "LOWER", "UPPER", "DATE", "ROUND"];
const JOIN_MODIFIERS: &[&str] = &["LEFT", "RIGHT", "INNER", "OUTER", "CROSS", "NATURAL", "FULL"];
const WORDS_BEFORE_PAREN_WITHOUT_SPACE: &[&str] = &["LEFT", "RIGHT", "IF"];
const CONDITION_INDENT: &str = "    ";

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Word,
    Number,
    Text,
    LineComment,
    BlockComment,
    Punct,
}

struct Token {
    kind: Kind,
    text: String,
    space_before: bool,
}

#[derive(PartialEq)]
enum Placement {
    Inline,
    Clause,
    Condition,
}

#[derive(Default)]
struct State {
    depth: usize,
    in_condition: bool,
    between: bool,
}

pub(crate) fn format_sql(sql: &str) -> String {
    let tokens = tokenize(sql);
    let mut out = String::new();
    let mut state = State::default();
    let mut force_break = false;
    for (index, token) in tokens.iter().enumerate() {
        if token.text == ")" {
            state.depth = state.depth.saturating_sub(1);
        }
        let placement = placement_of(&tokens, index, &state);
        let text = display_text(&tokens, index);
        if index == 0 {
            out.push_str(&text);
        } else if placement == Placement::Clause {
            out.push('\n');
            out.push_str(&text);
        } else if placement == Placement::Condition || force_break {
            out.push('\n');
            if state.in_condition && placement != Placement::Clause {
                out.push_str(CONDITION_INDENT);
            }
            out.push_str(&text);
        } else {
            if space_between(&tokens[index - 1], token) {
                out.push(' ');
            }
            out.push_str(&text);
        }
        force_break = token.kind == Kind::LineComment || (token.text == ";" && state.depth == 0);
        update_state(&mut state, token, &placement);
    }
    out
}

fn upper_word(token: Option<&Token>) -> String {
    token.filter(|token| token.kind == Kind::Word).map(|token| token.text.to_uppercase()).unwrap_or_default()
}

fn is_keyword(token: &Token) -> bool {
    token.kind == Kind::Word && KEYWORDS.contains(&token.text.to_uppercase().as_str())
}

fn is_join_modifier(word: &str) -> bool {
    JOIN_MODIFIERS.contains(&word)
}

fn display_text(tokens: &[Token], index: usize) -> String {
    let token = &tokens[index];
    let called = tokens.get(index + 1).is_some_and(|next| next.text == "(" && !next.space_before);
    let upper = token.text.to_uppercase();
    let is_function = called && FUNCTIONS.contains(&upper.as_str());
    if token.kind == Kind::Word && (is_keyword(token) || is_function) { upper } else { token.text.clone() }
}

fn placement_of(tokens: &[Token], index: usize, state: &State) -> Placement {
    let token = &tokens[index];
    if token.kind != Kind::Word || state.depth > 0 {
        return Placement::Inline;
    }
    let word = token.text.to_uppercase();
    let previous = upper_word(index.checked_sub(1).and_then(|at| tokens.get(at)));
    let next = upper_word(tokens.get(index + 1));
    let clause = match word.as_str() {
        "SELECT" | "WHERE" | "HAVING" | "LIMIT" | "UNION" | "SET" | "VALUES" => true,
        "FROM" => previous != "DELETE",
        "GROUP" | "ORDER" => next == "BY",
        "JOIN" => !is_join_modifier(&previous),
        modifier if is_join_modifier(modifier) => !is_join_modifier(&previous) && (next == "JOIN" || is_join_modifier(&next)),
        _ => false,
    };
    if clause {
        Placement::Clause
    } else if (word == "AND" || word == "OR") && state.in_condition && !(word == "AND" && state.between) {
        Placement::Condition
    } else {
        Placement::Inline
    }
}

fn update_state(state: &mut State, token: &Token, placement: &Placement) {
    let word = upper_word(Some(token));
    if *placement == Placement::Clause {
        state.in_condition = word == "WHERE" || word == "HAVING";
        state.between = false;
    }
    if state.depth == 0 && word == "BETWEEN" {
        state.between = true;
    } else if word == "AND" {
        state.between = false;
    }
    match token.text.as_str() {
        "(" if token.kind == Kind::Punct => state.depth += 1,
        ";" if state.depth == 0 => state.in_condition = false,
        _ => {}
    }
}

fn is_punct(token: &Token, text: &str) -> bool {
    token.kind == Kind::Punct && token.text == text
}

fn space_between(previous: &Token, token: &Token) -> bool {
    if is_punct(previous, "(") || is_punct(previous, ".") || [")", ",", ";", "."].iter().any(|text| is_punct(token, text)) {
        return false;
    }
    if is_punct(previous, ",") {
        return true;
    }
    if is_punct(token, "(") {
        let exempt = WORDS_BEFORE_PAREN_WITHOUT_SPACE.contains(&previous.text.to_uppercase().as_str());
        return if is_keyword(previous) && !exempt { true } else { token.space_before };
    }
    if matches!(previous.kind, Kind::LineComment | Kind::BlockComment) || matches!(token.kind, Kind::BlockComment) {
        return true;
    }
    if is_keyword(previous) || is_keyword(token) {
        return true;
    }
    if previous.kind != Kind::Punct && token.kind != Kind::Punct {
        return true;
    }
    token.space_before
}

fn tokenize(sql: &str) -> Vec<Token> {
    let chars: Vec<char> = sql.chars().collect();
    let mut tokens = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        let start = at;
        while at < chars.len() && chars[at].is_whitespace() {
            at += 1;
        }
        let space_before = at > start;
        if at >= chars.len() {
            break;
        }
        let (kind, end) = read_token(&chars, at);
        tokens.push(Token { kind, text: chars[at..end].iter().collect(), space_before });
        at = end;
    }
    tokens
}

fn read_token(chars: &[char], at: usize) -> (Kind, usize) {
    let current = chars[at];
    let next = chars.get(at + 1).copied();
    if current == '\'' || current == '"' || current == '`' {
        return (Kind::Text, end_of_quoted(chars, at, current));
    }
    if (current == '-' && next == Some('-')) || current == '#' {
        return (Kind::LineComment, end_of_line(chars, at));
    }
    if current == '/' && next == Some('*') {
        return (Kind::BlockComment, end_of_block_comment(chars, at));
    }
    if current.is_ascii_digit() {
        return (Kind::Number, end_of_number(chars, at));
    }
    if current.is_alphabetic() || current == '_' || current == '$' || current == '@' {
        return (Kind::Word, end_of_word(chars, at));
    }
    (Kind::Punct, at + 1)
}

fn end_of_quoted(chars: &[char], at: usize, quote: char) -> usize {
    let mut position = at + 1;
    while position < chars.len() {
        if chars[position] == '\\' && quote != '`' {
            position += 2;
            continue;
        }
        if chars[position] == quote {
            if chars.get(position + 1) == Some(&quote) {
                position += 2;
                continue;
            }
            return position + 1;
        }
        position += 1;
    }
    chars.len()
}

fn end_of_line(chars: &[char], at: usize) -> usize {
    let mut position = at;
    while position < chars.len() && chars[position] != '\n' && chars[position] != '\r' {
        position += 1;
    }
    position
}

fn end_of_block_comment(chars: &[char], at: usize) -> usize {
    let mut position = at + 2;
    while position < chars.len() {
        if chars[position] == '*' && chars.get(position + 1) == Some(&'/') {
            return position + 2;
        }
        position += 1;
    }
    chars.len()
}

fn end_of_number(chars: &[char], at: usize) -> usize {
    let mut position = at;
    while position < chars.len() {
        let is_fraction_dot = chars[position] == '.' && chars.get(position + 1).is_some_and(|digit| digit.is_ascii_digit());
        if !(chars[position].is_alphanumeric() || chars[position] == '_' || is_fraction_dot) {
            break;
        }
        position += 1;
    }
    position
}

fn end_of_word(chars: &[char], at: usize) -> usize {
    let mut position = at + 1;
    while position < chars.len() && (chars[position].is_alphanumeric() || matches!(chars[position], '_' | '$' | '@')) {
        position += 1;
    }
    position
}

#[cfg(test)]
mod tests {
    use super::format_sql;

    #[test]
    fn breaks_clauses_and_indents_conditions() {
        let sql = "select a,b from t where x=1 and y='a and b' order by a limit 5";
        assert_eq!(format_sql(sql), "SELECT a, b\nFROM t\nWHERE x=1\n    AND y='a and b'\nORDER BY a\nLIMIT 5");
    }

    #[test]
    fn leaves_strings_backticks_and_comments_alone() {
        let sql = "select `from`, 'where x' -- and or\nfrom t";
        assert_eq!(format_sql(sql), "SELECT `from`, 'where x' -- and or\nFROM t");
    }

    #[test]
    fn keeps_function_calls_tight() {
        assert_eq!(format_sql("select count(*), now() from t"), "SELECT COUNT(*), NOW()\nFROM t");
    }

    #[test]
    fn between_and_stays_on_the_line() {
        assert_eq!(format_sql("select * from t where a between 1 and 2 and b=3"), "SELECT *\nFROM t\nWHERE a BETWEEN 1 AND 2\n    AND b=3");
    }

    #[test]
    fn join_variants_start_a_line() {
        assert_eq!(format_sql("select * from a left outer join b on a.id=b.id"), "SELECT *\nFROM a\nLEFT OUTER JOIN b ON a.id=b.id");
    }

    #[test]
    fn handles_escaped_quotes() {
        assert_eq!(format_sql("select 'it\\'s', 'a''b' from t"), "SELECT 'it\\'s', 'a''b'\nFROM t");
    }

    #[test]
    fn subquery_stays_inline() {
        assert_eq!(format_sql("select * from t where id in (select id from u)"), "SELECT *\nFROM t\nWHERE id IN (SELECT id FROM u)");
    }

    #[test]
    fn delete_from_stays_together() {
        assert_eq!(format_sql("delete from t where id=1"), "DELETE FROM t\nWHERE id=1");
    }

    #[test]
    fn formatting_twice_changes_nothing() {
        let once = format_sql("select a from t where x=1 and y=2 order by a");
        assert_eq!(format_sql(&once), once);
    }
}

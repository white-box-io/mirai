use super::*;

fn expand(abbr: &str) -> Option<String> {
    expand_abbreviation(abbr, "\t", false).map(|s| s.replace("$0", ""))
}

fn expand_jsx(abbr: &str) -> Option<String> {
    expand_abbreviation(abbr, "\t", true).map(|s| s.replace("$0", ""))
}

#[test]
fn test_basic_element() {
    assert_eq!(expand("div").unwrap(), "<div></div>");
}

#[test]
fn test_child_combinator() {
    assert_eq!(expand("ul>li").unwrap(), "<ul>\n\t<li></li>\n</ul>");
}

#[test]
fn test_sibling_combinator() {
    assert_eq!(expand("p+a").unwrap(), "<p></p>\n<a></a>");
}

#[test]
fn test_numbering_single() {
    assert_eq!(expand("ul>li.item$*3").unwrap(), "<ul>\n\t<li class=\"item1\"></li>\n\t<li class=\"item2\"></li>\n\t<li class=\"item3\"></li>\n</ul>");
}

#[test]
fn test_numbering_double() {
    assert_eq!(expand("li$$*2").unwrap(), "<li>01</li>\n<li>02</li>");
}

#[test]
fn test_text_content() {
    assert_eq!(expand("p{Hello}").unwrap(), "<p>Hello</p>");
}

#[test]
fn test_nested() {
    assert_eq!(expand("div>p>span^a").unwrap(), "<div>\n\t<p>\n\t\t<span></span>\n\t</p>\n\t<a></a>\n</div>");
}

#[test]
fn test_group() {
    assert_eq!(expand("(header>nav)+main").unwrap(), "<header>\n\t<nav></nav>\n</header>\n<main></main>");
}

#[test]
fn test_attributes() {
    assert_eq!(expand("input[type=email name=x]").unwrap(), "<input type=\"email\" name=\"x\">");
}

#[test]
fn test_quoted_attributes() {
    assert_eq!(expand("a[href=\"x y\"]{Go}").unwrap(), "<a href=\"x y\">Go</a>");
}

#[test]
fn test_implicit_li() {
    assert_eq!(expand("ul>.x").unwrap(), "<ul>\n\t<li class=\"x\"></li>\n</ul>");
}

#[test]
fn test_implicit_tr_td() {
    assert_eq!(expand("table>.r>.c").unwrap(), "<table>\n\t<tr class=\"r\">\n\t\t<td class=\"c\"></td>\n\t</tr>\n</table>");
}

#[test]
fn test_implicit_option() {
    assert_eq!(expand("select>.o*2").unwrap(), "<select>\n\t<option class=\"o\"></option>\n\t<option class=\"o\"></option>\n</select>");
}

#[test]
fn test_jsx_classname() {
    assert_eq!(expand_jsx("label.c[for=a]").unwrap(), "<label className=\"c\" htmlFor=\"a\"></label>");
}

#[test]
fn test_wrap_simple() {
    let result = wrap("div.box", "hi", "\t").unwrap();
    assert!(result.contains("div") && result.contains("hi"));
}

#[test]
fn test_wrap_multiline() {
    let result = wrap("ul>li*", "a\nb", "\t").unwrap();
    assert!(result.contains("<li>a</li>"));
    assert!(result.contains("<li>b</li>"));
}

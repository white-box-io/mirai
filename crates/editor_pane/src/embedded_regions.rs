//! Which language the caret is in, inside files that mix them: the PHP blocks and the HTML of a .php template, and
//! the `<style>` (CSS) and `<script>` (JavaScript) parts of an HTML or PHP file. Ctrl+/ uses it to pick the right
//! comment, and a .php file's HTML parts get HTML completion from the HTML language server (as in VS Code).

use std::ops::Range;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Region {
    Php,
    Html,
    Css,
    Js,
}

impl Region {
    /// The comment tokens of this part: line comment, and block comment pair.
    pub(crate) fn comment_tokens(self) -> (Option<&'static str>, Option<(&'static str, &'static str)>) {
        match self {
            Region::Php | Region::Js => (Some("//"), Some(("/*", "*/"))),
            Region::Css => (None, Some(("/*", "*/"))),
            Region::Html => (None, Some(("<!--", "-->"))),
        }
    }
}

fn extension(path: &Path) -> String {
    path.extension().map(|extension| extension.to_string_lossy().to_lowercase()).unwrap_or_default()
}

pub(crate) fn is_php(path: &Path) -> bool {
    matches!(extension(path).as_str(), "php" | "phtml")
}

fn is_html(path: &Path) -> bool {
    matches!(extension(path).as_str(), "html" | "htm" | "vue")
}

/// The PHP blocks of a template: `<?php ... ?>`, `<?= ... ?>` and `<? ... ?>`; an unclosed one runs to the end.
pub(crate) fn php_blocks(text: &str) -> Vec<Range<usize>> {
    let mut blocks = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find("<?") {
        let start = from + at;
        if text[start..].starts_with("<?xml") {
            from = start + 2;
            continue;
        }
        let end = text[start + 2..].find("?>").map(|close| start + 2 + close + 2).unwrap_or(text.len());
        blocks.push(start..end);
        from = end;
    }
    blocks
}

/// The last place before `offset` that opens or closes a `<tag ...>` element, ignoring case. Where the opener is
/// later than the closer, the caret is inside the element.
fn inside_element(text: &str, offset: usize, tag: &str) -> bool {
    let before = text[..offset].to_ascii_lowercase();
    let opener = before.rfind(&format!("<{tag}")).filter(|&at| {
        // `<script` but not `<scripts`: the name ends at a space, `>` or `/`.
        before[at + 1 + tag.len()..].chars().next().is_none_or(|next| next == '>' || next == '/' || next.is_whitespace())
    });
    let Some(opener) = opener else { return false };
    // The caret must be past the opening tag's own `>`.
    let Some(tag_end) = before[opener..].find('>') else { return false };
    let closer = before.rfind(&format!("</{tag}"));
    closer.is_none_or(|closer| closer < opener) && opener + tag_end < offset
}

/// The part of the file `offset` is in; None for files that hold one language only.
pub(crate) fn region_at(path: &Path, text: &str, offset: usize) -> Option<Region> {
    let offset = offset.min(text.len());
    if !text.is_char_boundary(offset) {
        return None;
    }
    let php = is_php(path);
    if !php && !is_html(path) {
        return None;
    }
    if php && php_blocks(text).iter().any(|block| block.start <= offset && offset < block.end) {
        return Some(Region::Php);
    }
    if inside_element(text, offset, "style") {
        return Some(Region::Css);
    }
    if inside_element(text, offset, "script") {
        return Some(Region::Js);
    }
    Some(Region::Html)
}

/// The template as the HTML language server should see it: every PHP block blanked out with spaces, so lines and
/// UTF-16 columns stay where they are in the real file.
pub(crate) fn html_view(text: &str) -> String {
    let blocks = php_blocks(text);
    let mut view = String::with_capacity(text.len());
    let mut from = 0;
    for block in blocks {
        view.push_str(&text[from..block.start]);
        for character in text[block.clone()].chars() {
            if character == '\n' || character == '\r' {
                view.push(character);
            } else {
                view.extend(std::iter::repeat_n(' ', character.len_utf16()));
            }
        }
        from = block.end;
    }
    view.push_str(&text[from..]);
    view
}

/// Where the HTML server keeps its copy of a .php file: beside it, so relative links still resolve.
pub(crate) fn html_companion_path(path: &Path) -> std::path::PathBuf {
    let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    path.with_file_name(format!("{name}.mirai.html"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEMPLATE: &str = "<?php $title = 'Hi'; ?>\n<html><head><style>\n.a { color: red; }\n</style></head>\n<body><h1><?= $title ?></h1>\n<script>\nlet x = 1;\n</script></body></html>";

    #[::core::prelude::v1::test]
    fn regions_of_a_php_template() {
        let path = Path::new("index.php");
        let at = |needle: &str| TEMPLATE.find(needle).unwrap();
        assert_eq!(region_at(path, TEMPLATE, at("$title =")), Some(Region::Php));
        assert_eq!(region_at(path, TEMPLATE, at(".a {")), Some(Region::Css));
        assert_eq!(region_at(path, TEMPLATE, at("<body>")), Some(Region::Html));
        assert_eq!(region_at(path, TEMPLATE, at("let x")), Some(Region::Js));
        assert_eq!(region_at(path, TEMPLATE, at("$title ?>") + 1), Some(Region::Php));
        assert_eq!(region_at(Path::new("app.js"), TEMPLATE, 3), None);
        assert_eq!(Region::Html.comment_tokens().1, Some(("<!--", "-->")));
    }

    #[::core::prelude::v1::test]
    fn the_html_view_blanks_php_and_keeps_positions() {
        let view = html_view("<p><?= $é ?></p>\n<?php\nfoo();");
        assert_eq!(view, format!("<p>{}</p>\n     \n      ", " ".repeat(9)));
        assert_eq!(html_companion_path(Path::new("C:/site/index.php")), Path::new("C:/site/index.php.mirai.html"));
        assert_eq!(php_blocks("<?xml version='1.0'?><a/>").len(), 0);
    }
}

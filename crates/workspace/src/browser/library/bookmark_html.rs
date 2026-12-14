//! Bookmarks as Netscape bookmark HTML (the file Chrome and Edge export): read it and write it.

use super::bookmark_tree::Bookmark;
use super::html_tokens::{Token, attribute, tokenize};

/// Builds the one-level tree Mirai keeps: bar pages and folders that hold pages.
/// A folder inside a folder puts its pages in the outer folder.
#[derive(Default)]
pub(super) struct TreeBuilder {
    pub entries: Vec<Bookmark>,
}

impl TreeBuilder {
    pub(super) fn ensure_folder(&mut self, name: &str) -> usize {
        if let Some(index) = self.entries.iter().position(|entry| entry.folder && entry.title == name) {
            return index;
        }
        self.entries.push(Bookmark::new_folder(name));
        self.entries.len() - 1
    }

    pub(super) fn add_page(&mut self, container: Option<&str>, url: &str, title: &str) {
        let url = url.trim();
        if url.is_empty() || url.to_ascii_lowercase().starts_with("javascript:") {
            return;
        }
        let title = if title.trim().is_empty() { url } else { title.trim() };
        let page = Bookmark::page(url, title);
        match container {
            Some(name) => {
                let index = self.ensure_folder(name);
                self.entries[index].children.push(page);
            }
            None => self.entries.push(page),
        }
    }
}

enum Capture {
    Heading { is_bar: bool, text: String },
    Link { url: String, text: String },
}

pub(super) fn parse_netscape(html: &str) -> Vec<Bookmark> {
    let mut builder = TreeBuilder::default();
    let mut containers: Vec<Option<String>> = Vec::new();
    let mut next_container: Option<Option<String>> = None;
    let mut capture: Option<Capture> = None;
    for token in tokenize(html) {
        let current = containers.last().cloned().flatten();
        match token {
            Token::Start { name, attributes } => match name.as_str() {
                "h3" => capture = Some(Capture::Heading { is_bar: attribute(&attributes, "personal_toolbar_folder").is_some_and(|flag| flag.eq_ignore_ascii_case("true")), text: String::new() }),
                "a" => capture = Some(Capture::Link { url: attribute(&attributes, "href").unwrap_or_default().to_string(), text: String::new() }),
                "dl" => containers.push(next_container.take().unwrap_or(current)),
                _ => {}
            },
            Token::End { name } => match (name.as_str(), capture.take()) {
                ("h3", Some(Capture::Heading { is_bar, text })) => next_container = Some(folder_for_heading(&mut builder, current, is_bar, &text)),
                ("a", Some(Capture::Link { url, text })) => builder.add_page(current.as_deref(), &url, &text),
                ("dl", _) => drop(containers.pop()),
                (_, still_open) => capture = still_open,
            },
            Token::Text(text) => match &mut capture {
                Some(Capture::Heading { text: collected, .. } | Capture::Link { text: collected, .. }) => collected.push_str(&text),
                None => {}
            },
        }
    }
    builder.entries
}

fn folder_for_heading(builder: &mut TreeBuilder, current: Option<String>, is_bar: bool, heading: &str) -> Option<String> {
    let name = heading.trim();
    if current.is_some() || is_bar || name.is_empty() {
        return current;
    }
    builder.ensure_folder(name);
    Some(name.to_string())
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn page_line(page: &Bookmark, indent: &str) -> String {
    format!("{indent}<DT><A HREF=\"{}\">{}</A>\n", escape(&page.url), escape(&page.title))
}

fn folder_block(folder: &Bookmark) -> String {
    let mut block = format!("        <DT><H3>{}</H3>\n        <DL><p>\n", escape(&folder.title));
    for child in &folder.children {
        block.push_str(&page_line(child, "            "));
    }
    block.push_str("        </DL><p>\n");
    block
}

pub(super) fn export_netscape(entries: &[Bookmark]) -> String {
    let mut html = String::from(
        "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<!-- This is an automatically generated file. It will be read and overwritten. DO NOT EDIT! -->\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n    <DT><H3 PERSONAL_TOOLBAR_FOLDER=\"true\">Bookmarks bar</H3>\n    <DL><p>\n",
    );
    for entry in entries {
        html.push_str(&if entry.folder { folder_block(entry) } else { page_line(entry, "        ") });
    }
    html.push_str("    </DL><p>\n</DL><p>\n");
    html
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<Bookmark> {
        let mut work = Bookmark::new_folder("Work & <play>");
        work.children.push(Bookmark::page("https://b.com/?a=1&b=2", "B \"quoted\""));
        vec![Bookmark::page("https://a.com", "A"), work, Bookmark::new_folder("Empty")]
    }

    #[::core::prelude::v1::test]
    fn export_then_parse_gives_the_same_tree() {
        let entries = sample();
        assert_eq!(parse_netscape(&export_netscape(&entries)), entries);
    }

    #[::core::prelude::v1::test]
    fn chrome_style_file_with_nested_folders_and_other_bookmarks() {
        let html = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<DL><p>
<DT><H3 ADD_DATE="1" PERSONAL_TOOLBAR_FOLDER="true">Bookmarks bar</H3>
<DL><p>
<DT><A HREF="https://a.com" ICON="data:image/png;base64,xx">A</A>
<DT><H3>Dev</H3>
<DL><p>
<DT><A HREF="https://d.com">D</A>
<DT><H3>Deep</H3>
<DL><p><DT><A HREF="https://e.com">E</A></DL><p>
</DL><p>
</DL><p>
<DT><H3>Other bookmarks</H3>
<DL><p><DT><A HREF="javascript:alert(1)">bad</A><DT><A HREF="https://o.com"></A></DL><p>
</DL><p>"#;
        let entries = parse_netscape(html);
        let titles: Vec<&str> = entries.iter().map(|entry| entry.title.as_str()).collect();
        assert_eq!(titles, vec!["A", "Dev", "Other bookmarks"]);
        let dev_urls: Vec<&str> = entries[1].children.iter().map(|page| page.url.as_str()).collect();
        assert_eq!(dev_urls, vec!["https://d.com", "https://e.com"]);
        assert_eq!(entries[2].children, vec![Bookmark::page("https://o.com", "https://o.com")]);
    }
}

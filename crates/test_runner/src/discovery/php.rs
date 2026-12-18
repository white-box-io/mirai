//! PHP test discovery: PHPUnit `--list-tests-xml`, or scan tests/**/*Test.php for test methods.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::discovery::{empty_file_node, relative_path, sorted_entries, temp_file_path};
use crate::job::hide_window;
use crate::model::{TestKind, TestNode};
use crate::xml;

pub(crate) fn test_id(rel_file: &str, class: &str, name: &str) -> String {
    format!("php:{rel_file}::{class}::{name}")
}

fn file_id(rel_file: &str) -> String {
    format!("php-file:{rel_file}")
}

fn suite_id(rel_file: &str, class: &str) -> String {
    format!("php-suite:{rel_file}::{class}")
}

pub(crate) fn present(root: &Path) -> bool {
    root.join("composer.json").is_file() || root.join("tests").is_dir()
}

/// Program and leading args needed to run the project's PHPUnit, if installed.
pub(crate) fn phpunit_command(root: &Path) -> Option<(String, Vec<String>)> {
    let bin = root.join("vendor").join("bin");
    let display = |path: PathBuf| path.to_string_lossy().into_owned();
    #[cfg(windows)]
    {
        let bat = bin.join("phpunit.bat");
        if bat.is_file() {
            return Some((display(bat), Vec::new()));
        }
        let cmd = bin.join("phpunit.cmd");
        if cmd.is_file() {
            return Some((display(cmd), Vec::new()));
        }
    }
    let script = bin.join("phpunit");
    if script.is_file() {
        #[cfg(windows)]
        {
            return Some(("php".to_string(), vec![display(script)]));
        }
        #[cfg(not(windows))]
        {
            return Some((display(script), Vec::new()));
        }
    }
    None
}

pub(crate) fn discover(root: &Path) -> Vec<TestNode> {
    if let Some((program, base_args)) = phpunit_command(root) {
        if let Some(entries) = list_via_phpunit(root, &program, &base_args) {
            return build_files(entries);
        }
    }
    build_files(scan_tests(root))
}

struct Entry {
    rel_file: String,
    class: String,
    name: String,
    line: Option<u32>,
}

fn list_via_phpunit(root: &Path, program: &str, base_args: &[String]) -> Option<Vec<Entry>> {
    let tmp = temp_file_path("phpunit-list");
    let mut command = Command::new(program);
    command
        .args(base_args)
        .args(["--list-tests-xml", &tmp.to_string_lossy()])
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    hide_window(&mut command);
    let status = command.status().ok()?;
    let xml_text = fs::read_to_string(&tmp).ok();
    let _ = fs::remove_file(&tmp);
    if !status.success() {
        return None;
    }
    let xml_text = xml_text?;
    Some(parse_list_xml(root, &xml_text))
}

fn parse_list_xml(root: &Path, xml_text: &str) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut suite_name = String::new();
    let mut suite_file = String::new();
    let mut pos = 0;
    while let Some(tag) = xml::next_tag(xml_text, pos) {
        pos = tag.end;
        match tag.name.as_str() {
            "testsuite" => {
                if tag.closing {
                    suite_name.clear();
                    suite_file.clear();
                } else {
                    suite_name = tag.attr("name").unwrap_or("").to_string();
                    suite_file = tag.attr("file").or_else(|| tag.attr("filename")).unwrap_or("").to_string();
                }
            }
            "testcase" => {
                if tag.closing {
                    continue;
                }
                let name = tag.attr("name").unwrap_or("").to_string();
                if name.is_empty() {
                    continue;
                }
                let class = tag
                    .attr("class")
                    .or_else(|| tag.attr("classname"))
                    .filter(|value| !value.is_empty())
                    .unwrap_or(suite_name.as_str())
                    .to_string();
                let file = tag
                    .attr("file")
                    .filter(|value| !value.is_empty())
                    .unwrap_or(suite_file.as_str());
                if file.is_empty() {
                    continue;
                }
                let rel_file = relative_path(root, file);
                let line = tag.attr("line").and_then(|value| value.parse::<u32>().ok());
                entries.push(Entry {
                    rel_file,
                    class,
                    name,
                    line,
                });
            }
            _ => {}
        }
    }
    entries
}

fn scan_tests(root: &Path) -> Vec<Entry> {
    let tests_dir = root.join("tests");
    if !tests_dir.is_dir() {
        return Vec::new();
    }
    let mut files = Vec::new();
    collect_test_files(&tests_dir, &mut files);
    files.sort();
    let mut entries = Vec::new();
    for path in files {
        let Ok(content) = fs::read_to_string(&path) else { continue };
        let rel_file = relative_path(root, &path.to_string_lossy());
        let class = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        for (name, line) in scan_source(&content) {
            entries.push(Entry {
                rel_file: rel_file.clone(),
                class: class.clone(),
                name,
                line: Some(line),
            });
        }
    }
    entries
}

fn collect_test_files(dir: &Path, files: &mut Vec<PathBuf>) {
    for path in sorted_entries(dir) {
        if path.is_dir() {
            collect_test_files(&path, files);
        } else if path
            .file_name()
            .map(|name| name.to_string_lossy().ends_with("Test.php"))
            .unwrap_or(false)
        {
            files.push(path);
        }
    }
}

pub(crate) fn scan_source(content: &str) -> Vec<(String, u32)> {
    let mut tests = Vec::new();
    let mut pending_attribute = false;
    for (index, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("#[Test]") {
            pending_attribute = true;
            continue;
        }
        let Some(name) = function_name(trimmed) else { continue };
        let test_prefixed = name.starts_with("test") && name.len() > 4;
        if test_prefixed || pending_attribute {
            tests.push((name, index as u32 + 1));
        }
        pending_attribute = false;
    }
    tests
}

fn function_name(line: &str) -> Option<String> {
    let index = find_word(line, "function")?;
    let rest = line[index + "function".len()..].trim_start();
    let rest = rest.strip_prefix('&').unwrap_or(rest).trim_start();
    let name: String = rest
        .chars()
        .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
        .collect();
    if name.is_empty() { None } else { Some(name) }
}

fn find_word(text: &str, word: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(pos) = text[from..].find(word) {
        let start = from + pos;
        let before_ok = start == 0
            || !text.as_bytes()[start - 1].is_ascii_alphanumeric() && text.as_bytes()[start - 1] != b'_';
        let after = start + word.len();
        let after_ok = after >= text.len()
            || !text.as_bytes()[after].is_ascii_alphanumeric() && text.as_bytes()[after] != b'_';
        if before_ok && after_ok {
            return Some(start);
        }
        from = start + word.len();
    }
    None
}

fn build_files(entries: Vec<Entry>) -> Vec<TestNode> {
    let mut files: Vec<FileGroup> = Vec::new();
    for entry in entries {
        let file_index = match files.iter().position(|f| f.rel_file == entry.rel_file) {
            Some(index) => index,
            None => {
                files.push(FileGroup {
                    rel_file: entry.rel_file.clone(),
                    classes: Vec::new(),
                });
                files.len() - 1
            }
        };
        let group = &mut files[file_index];
        let class = if entry.class.is_empty() {
            "Tests".to_string()
        } else {
            entry.class.clone()
        };
        let class_index = match group.classes.iter().position(|c| c.name == class) {
            Some(index) => index,
            None => {
                group.classes.push(ClassGroup {
                    name: class.clone(),
                    tests: Vec::new(),
                });
                group.classes.len() - 1
            }
        };
        group.classes[class_index].tests.push(TestLeaf {
            id: test_id(&entry.rel_file, &class, &entry.name),
            label: entry.name,
            rel_file: entry.rel_file.clone(),
            line: entry.line,
        });
    }
    files
        .into_iter()
        .map(|group| {
            let suites = group
                .classes
                .into_iter()
                .map(|class| {
                    let short = class.name.rsplit('\\').next().unwrap_or(&class.name).to_string();
                    let tests = class
                        .tests
                        .into_iter()
                        .map(|leaf| {
                            TestNode::new(leaf.id, leaf.label, TestKind::Test)
                                .with_file(leaf.rel_file, leaf.line)
                        })
                        .collect();
                    TestNode::new(suite_id(&group.rel_file, &class.name), short, TestKind::Suite)
                        .with_file(&group.rel_file, None)
                        .with_children(tests)
                })
                .collect();
            empty_file_node(&file_id(&group.rel_file), &group.rel_file, suites)
        })
        .collect()
}

struct FileGroup {
    rel_file: String,
    classes: Vec<ClassGroup>,
}

struct ClassGroup {
    name: String,
    tests: Vec<TestLeaf>,
}

struct TestLeaf {
    id: String,
    label: String,
    rel_file: String,
    line: Option<u32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_test_prefix_and_attribute() {
        let source = "<?php\nclass FooTest {\n  public function testOne() {}\n  #[Test]\n  public function itWorks() {}\n}\n";
        let tests = scan_source(source);
        assert_eq!(
            tests,
            vec![("testOne".to_string(), 3), ("itWorks".to_string(), 5)]
        );
    }

    #[test]
    fn parses_phpunit_list_xml() {
        let xml_text = r#"<?xml version="1.0"?>
<tests>
  <testsuite name="Tests\FooTest" file="/proj/tests/FooTest.php">
    <testcase name="testBar" file="/proj/tests/FooTest.php" line="12" class="Tests\FooTest"/>
  </testsuite>
</tests>"#;
        let entries = parse_list_xml(Path::new("/proj"), xml_text);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].rel_file, "tests/FooTest.php");
        assert_eq!(entries[0].class, "Tests\\FooTest");
        assert_eq!(entries[0].name, "testBar");
        assert_eq!(entries[0].line, Some(12));
    }
}

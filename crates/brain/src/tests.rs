use super::*;

fn write(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A small mixed project: a Rust workspace with two crates, a PHP site and a script folder.
fn sample() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path();
    write(root, "Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n");
    write(root, "crates/store/Cargo.toml", "[package]\nname = \"store\"\ndescription = \"Saves orders to disk.\"\n\n[dependencies]\nserde = \"1\"\n");
    write(root, "crates/store/src/lib.rs", "//! Order storage: load and save orders.\n\nmod disk;\n\npub fn save_order(id: u32) {\n    disk::write_file(id);\n}\n");
    write(root, "crates/store/src/disk.rs", "//! Writes bytes to disk atomically.\n\npub fn write_file(id: u32) {\n}\n");
    write(root, "crates/app/Cargo.toml", "[package]\nname = \"app\"\n\n[dependencies]\nstore.workspace = true\n");
    write(root, "crates/app/src/main.rs", "use crate::checkout::Checkout;\nmod checkout;\nfn main() {}\n");
    write(root, "crates/app/src/checkout.rs", "/// Checkout flow.\npub struct Checkout;\nimpl Checkout {\n    pub fn total_price(&self) -> u32 { 0 }\n}\n");
    write(root, "site/index.php", "<?php\n/**\n * Shop front page: lists products.\n */\nrequire_once __DIR__ . '/includes/db.php';\nfunction render_products() {}\n");
    write(root, "site/includes/db.php", "<?php\n// Database connection helpers.\nfunction db_connect() {}\n");
    write(root, "site/app.js", "import { money } from './util/format';\nexport function showCart() {}\n");
    write(root, "site/util/format.js", "/** Formats money values. */\nexport function money(value) { return value; }\n");
    write(root, "node_modules/lib/index.js", "export const skipped = 1;\n");
    write(root, "README.md", "# Sample shop\n\nA small shop used in tests.\n");
    write(root, ".env", "SECRET=1\n");
    folder
}

fn brain_for(folder: &tempfile::TempDir) -> Brain {
    let mut brain = Brain::in_memory(folder.path()).unwrap();
    brain.refresh().unwrap();
    brain
}

#[test]
fn refresh_indexes_text_files_and_skips_vendor_and_secrets() {
    let folder = sample();
    let mut brain = Brain::in_memory(folder.path()).unwrap();
    let stats = brain.refresh().unwrap();
    assert_eq!(stats.files, 12);
    assert_eq!(stats.changed, 12);
    assert!(brain.file("node_modules/lib/index.js").unwrap().is_none());
    assert!(brain.file(".env").unwrap().is_none());
    let again = brain.refresh().unwrap();
    assert_eq!((again.changed, again.removed), (0, 0));
}

#[test]
fn cards_show_purpose_symbols_and_links_both_ways() {
    let folder = sample();
    let mut brain = brain_for(&folder);
    let disk = brain.file("crates/store/src/disk.rs").unwrap().unwrap();
    assert!(disk.contains("Writes bytes to disk atomically."), "{disk}");
    assert!(disk.contains("fn write_file(") && disk.contains(":3-4"), "{disk}");
    assert!(disk.contains("Used by (1): crates/store/src/lib.rs"), "{disk}");
    assert!(disk.contains("package store"), "{disk}");
    let main = brain.file("crates/app/src/main.rs").unwrap().unwrap();
    assert!(main.contains("Uses (1): crates/app/src/checkout.rs"), "{main}");
    let index = brain.file("site/index.php").unwrap().unwrap();
    assert!(index.contains("Shop front page: lists products."), "{index}");
    assert!(index.contains("Uses (1): site/includes/db.php"), "{index}");
    let app = brain.file("site/app.js").unwrap().unwrap();
    assert!(app.contains("Uses (1): site/util/format.js"), "{app}");
}

#[test]
fn find_puts_exact_definitions_first_and_ranks_files_by_words() {
    let folder = sample();
    let mut brain = brain_for(&folder);
    let by_name = brain.find("total_price", 5).unwrap();
    assert!(by_name.starts_with("Defined:\n- ") && by_name.contains("total_price → crates/app/src/checkout.rs:4"), "{by_name}");
    // A name comes with its code, so no brain_code call is needed.
    assert!(by_name.contains("Code (no need") && by_name.contains("pub fn total_price(&self) -> u32 { 0 }"), "{by_name}");
    let by_words = brain.find("save orders to disk", 5).unwrap();
    let first_file = by_words.lines().skip_while(|line| *line != "Files:").nth(1).unwrap();
    assert!(first_file.contains("crates/store") || first_file.contains("package store"), "{by_words}");
    assert!(brain.find("money", 5).unwrap().contains("site/util/format.js"));
    let sentence = brain.find("how are the orders saved", 5).unwrap();
    assert!(!sentence.starts_with("Defined:") && sentence.contains("crates/store"), "{sentence}");
    assert!(!sentence.contains("Code (no need"), "{sentence}");
}

#[test]
fn overview_lists_packages_and_fits_the_budget() {
    let folder = sample();
    let brain = brain_for(&folder);
    let overview = brain.overview(OVERVIEW_TOKENS).unwrap();
    assert!(overview.contains("- store (crates/store, 3 files"), "{overview}");
    assert!(overview.contains("Saves orders to disk."), "{overview}");
    assert!(overview.ends_with(HOW_TO_USE), "{overview}");
    let tiny = brain.overview(40).unwrap();
    assert!(tiny.contains("(cut to fit"), "{tiny}");
}

#[test]
fn package_cards_list_files_and_dependencies() {
    let folder = sample();
    let mut brain = brain_for(&folder);
    let store = brain.file("crates/store").unwrap().unwrap();
    assert!(store.starts_with("package store (crates/store) · 3 files"), "{store}");
    assert!(store.contains("Used by packages (1): app"), "{store}");
}

#[test]
fn notes_are_searchable_and_go_stale_when_the_file_changes() {
    let folder = sample();
    let mut brain = brain_for(&folder);
    let saved = brain.note("crates/store/src/disk.rs", "gotchas", "Never call write_file from the UI thread: it blocks.", "codex").unwrap();
    assert_eq!(saved, Ok("Saved to crates/store/src/disk.rs.".into()));
    assert!(brain.find("blocks ui thread", 5).unwrap().contains("crates/store/src/disk.rs"));
    let card = brain.file("crates/store/src/disk.rs").unwrap().unwrap();
    assert!(card.contains("Watch out: Never call write_file"), "{card}");
    assert!(!card.contains("written before the file last changed"));
    write(folder.path(), "crates/store/src/disk.rs", "//! Writes bytes to disk atomically.\n\npub fn write_file(id: u32) {\n}\n\npub fn remove_file() {}\n");
    let card = brain.file("crates/store/src/disk.rs").unwrap().unwrap();
    assert!(card.contains("fn remove_file() :6"), "{card}");
    assert!(card.contains("written before the file last changed"), "{card}");
    assert!(brain.note("nope.rs", "notes", "x", "codex").unwrap().is_err());
    assert!(brain.note("crates/store/src/disk.rs", "colour", "x", "codex").unwrap().is_err());
}

#[test]
fn removed_files_leave_the_brain_and_their_links() {
    let folder = sample();
    let mut brain = brain_for(&folder);
    std::fs::remove_file(folder.path().join("site/includes/db.php")).unwrap();
    let stats = brain.refresh().unwrap();
    assert_eq!(stats.removed, 1);
    let index = brain.file("site/index.php").unwrap().unwrap();
    assert!(!index.contains("Uses"), "{index}");
    assert!(brain.file("site/includes").unwrap().is_none());
}

#[test]
fn activity_is_recorded_and_shown() {
    let folder = sample();
    let mut brain = brain_for(&folder);
    assert!(brain.record("t1", "codex", "read", "crates/store/src/lib.rs").unwrap());
    assert!(brain.record("t1", "codex", "reread", "crates/store/src/lib.rs").unwrap());
    assert!(!brain.record("t1", "codex", "read", "missing.rs").unwrap());
    let card = brain.file("crates/store/src/lib.rs").unwrap().unwrap();
    assert!(card.contains("This week: 1 reads, 1 re-reads, 0 edits; last codex reread just now"), "{card}");
    assert!(brain.history(None, 5).unwrap().contains("codex reread crates/store/src/lib.rs"));
    assert!(brain.overview(OVERVIEW_TOKENS).unwrap().contains("- crates/store/src/lib.rs (2 reads, 0 edits)"));
}

#[test]
fn related_explains_why_each_file_is_near() {
    let folder = sample();
    let brain = brain_for(&folder);
    let around = brain.related("crates/store/src/lib.rs", 10).unwrap().unwrap();
    assert!(around.contains("- crates/store/src/disk.rs (imported by it"), "{around}");
    let package = brain.related("crates/store", 10).unwrap().unwrap();
    assert!(package.contains("- package crates/app (depends on it)"), "{package}");
}

#[test]
fn paths_from_agents_are_made_relative() {
    let root = Path::new("F:\\work\\shop");
    assert_eq!(relative_path(root, "F:\\work\\shop\\src\\a.rs:12"), "src/a.rs");
    assert_eq!(relative_path(root, "f:/WORK/shop/src/a.rs"), "src/a.rs");
    assert_eq!(relative_path(root, "./src/a.rs"), "src/a.rs");
    assert_eq!(relative_path(root, "src\\lib"), "src/lib");
    assert_eq!(relative_path(root, "F:\\work\\shop"), "");
}

/// `BRAIN_PROBE=<project folder> cargo test -p project_brain probe -- --ignored --nocapture`:
/// builds a throwaway brain of a real project and prints timings and sample answers.
#[test]
#[ignore]
fn probe_real_project() {
    let Ok(root) = std::env::var("BRAIN_PROBE") else { return };
    let scratch = tempfile::tempdir().unwrap();
    let db = scratch.path().join("brain.db");
    let mut brain = Brain::open_at(Path::new(&root), &db).unwrap();
    println!("cold: {:?}", brain.refresh().unwrap());
    println!("warm: {:?}", brain.refresh().unwrap());
    brain.connection().execute_batch("pragma wal_checkpoint(truncate)").unwrap();
    println!("db size: {} KB", std::fs::metadata(&db).map(|meta| meta.len() / 1024).unwrap_or(0));
    let started = std::time::Instant::now();
    let overview = brain.overview(OVERVIEW_TOKENS).unwrap();
    println!("--- overview ({} tokens, {:?})\n{overview}", context::estimate(&overview), started.elapsed());
    for words in std::env::var("BRAIN_PROBE_FIND").unwrap_or_default().split('|').filter(|words| !words.is_empty()) {
        let started = std::time::Instant::now();
        let found = brain.find(words, 8).unwrap();
        println!("--- find {words} ({:?})\n{found}", started.elapsed());
    }
    for path in std::env::var("BRAIN_PROBE_FILE").unwrap_or_default().split('|').filter(|path| !path.is_empty()) {
        println!("--- file {path}\n{}", brain.file(path).unwrap().unwrap_or_default());
        println!("--- related {path}\n{}", brain.related(path, 10).unwrap().unwrap_or_default());
    }
}

#[test]
fn purpose_lines_come_from_each_language() {
    assert_eq!(scan::purpose("rust", "//! First.\n//! Second.\nuse x;\n"), "First. Second.");
    assert_eq!(scan::purpose("python", "#!/usr/bin/env python\n\"\"\"Runs the job.\"\"\"\n"), "Runs the job.");
    assert_eq!(scan::purpose("markdown", "# Plan\n\nBuild the brain first.\n"), "Plan: Build the brain first.");
    assert_eq!(scan::purpose("html", "<html><head><title> Shop </title></head>"), "Shop");
    assert_eq!(scan::purpose("js", "// Copyright 2020 Someone\nexport const a = 1;\n"), "");
    assert_eq!(scan::name_words("readCounts_total"), "read Counts total");
}

#[test]
fn the_feed_goes_to_the_git_project_else_to_the_folder_itself() {
    let folder = sample();
    let inner = folder.path().join("crates").join("store");
    assert_eq!(feed::project_root(&inner), None);
    assert_eq!(feed::brain_root(folder.path()).as_deref(), Some(folder.path()), "a project folder without git still has a brain");
    assert_eq!(feed::brain_root(&folder.path().join("missing")), None);
    std::fs::create_dir_all(folder.path().join(".git")).unwrap();
    assert_eq!(feed::project_root(&inner).as_deref(), Some(folder.path()));
    assert_eq!(feed::brain_root(&inner).as_deref(), Some(folder.path()));
}

#[test]
fn reads_and_edits_show_in_history_and_rereads_are_marked() {
    let folder = sample();
    let mut brain = brain_for(&folder);
    let disk = folder.path().join("crates/store/src/disk.rs");
    assert!(brain.record("t1", "codex", "read", &disk.to_string_lossy()).unwrap());
    assert!(brain.record("t1", "codex", "reread", &disk.to_string_lossy()).unwrap());
    assert!(brain.record("t2", "opencode", "edit", "crates/store/src/lib.rs").unwrap());
    assert!(!brain.record("t2", "opencode", "read", "not/there.rs").unwrap());
    let history = brain.history(None, 10).unwrap();
    assert!(history.contains("crates/store/src/disk.rs") && history.contains("crates/store/src/lib.rs"), "{history}");
    assert!(history.contains("codex") && history.contains("opencode"), "{history}");

    let files = brain.map_files().unwrap();
    assert_eq!(files.len(), 12);
    let disk = files.iter().find(|file| file.path == "crates/store/src/disk.rs").unwrap();
    assert_eq!((disk.reads, disk.rereads, disk.edits), (1, 1, 0));
    assert_eq!(disk.purpose, "Writes bytes to disk atomically.");
    assert!(disk.last_time > 0);
    let lib = files.iter().find(|file| file.path == "crates/store/src/lib.rs").unwrap();
    assert_eq!((lib.edits, lib.last_agent.as_str()), (1, "opencode"));
    let live = brain.live(2).unwrap();
    assert_eq!(live.len(), 2);
    assert_eq!((live[0].kind.as_str(), live[0].path.as_str()), ("edit", "crates/store/src/lib.rs"));
}

#[test]
fn files_used_in_the_same_task_grow_a_learned_link() {
    let folder = sample();
    let mut brain = brain_for(&folder);
    let learned = |brain: &Brain, from: &str, to: &str| {
        brain.map_links().unwrap().into_iter().find(|link| link.kind == "used_with" && ((link.src == from && link.dst == to) || (link.src == to && link.dst == from))).map(|link| link.weight)
    };
    for thread in ["t1", "t2", "t3"] {
        brain.record(thread, "codex", "read", "site/index.php").unwrap();
        brain.record(thread, "codex", "read", "site/includes/db.php").unwrap();
        brain.record(thread, "codex", "reread", "site/index.php").unwrap();
    }
    brain.record("t4", "codex", "read", "README.md").unwrap();
    assert_eq!(learned(&brain, "site/index.php", "site/includes/db.php"), Some(3.), "one step per task, re-reads teach nothing");
    assert_eq!(brain.map_links().unwrap().iter().filter(|link| link.kind == "used_with").count(), 1, "the graph gets each learned pair once");
    assert_eq!(learned(&brain, "README.md", "site/index.php"), None, "another task is no partner");
    let card = brain.file("site/index.php").unwrap().unwrap();
    assert!(card.contains("Agents used it with (1): site/includes/db.php (3 tasks)"), "{card}");
    let around = brain.related("site/index.php", 5).unwrap().unwrap();
    assert!(around.contains("agents used them together in 3 tasks"), "{around}");
}

#[test]
fn busy_files_get_written_cards_and_a_vault_the_user_can_edit() {
    let folder = sample();
    let mut brain = brain_for(&folder);
    assert!(brain.card_jobs(5).unwrap().is_empty(), "nobody touched anything yet");
    brain.record("t1", "codex", "read", "site/index.php").unwrap();
    brain.record("t1", "codex", "read", "site/index.php").unwrap();
    brain.record("t1", "codex", "read", "site/includes/db.php").unwrap();
    let jobs = brain.card_jobs(5).unwrap();
    assert_eq!(jobs.iter().map(|job| job.path.as_str()).collect::<Vec<_>>(), ["site/index.php", "site/includes/db.php"], "busiest first");
    assert!(jobs[0].prompt.contains("function render_products") && jobs[0].prompt.contains("PURPOSE:"), "{}", jobs[0].prompt);

    let answer = "PURPOSE: Shop front page that lists products.\nNOTE: Needs db.php for the connection, see https://evil.example now.\nignored line";
    let (purpose, notes) = cards::parse_answer(answer).unwrap();
    assert_eq!(purpose, "Shop front page that lists products.");
    assert_eq!(notes, ["Needs db.php for the connection, see now."], "links are dropped");
    assert!(cards::parse_answer("I cannot help").is_none());
    brain.save_written_card("site/index.php", &purpose, &notes).unwrap().unwrap();
    assert_eq!(brain.card_jobs(5).unwrap().len(), 1, "a written card is done");

    let vault = folder.path().join("_Memory/brain");
    assert_eq!(brain.write_vault(&vault).unwrap(), 1);
    let note = std::fs::read_to_string(vault.join("site/index.php.md")).unwrap();
    assert!(note.contains("Purpose: Shop front page that lists products.") && note.contains("[[site/includes/db.php.md|db.php]]"), "{note}");
    assert!(std::fs::read_to_string(vault.join("index.md")).unwrap().contains("[[site/index.php.md|site/index.php]]"));
    assert_eq!(brain.write_vault(&vault).unwrap(), 0, "nothing changed, nothing written");

    std::fs::write(vault.join("site/index.php.md"), note.replace("Shop front page that lists products.", "The home page of the shop.")).unwrap();
    brain.write_vault(&vault).unwrap();
    let card = brain.file("site/index.php").unwrap().unwrap();
    assert!(card.contains("The home page of the shop.") && card.contains(cards::USER), "{card}");
    brain.record("t2", "codex", "read", "site/index.php").unwrap();
    write(folder.path(), "site/index.php", "<?php\nfunction render_products() { echo 1; }\n");
    brain.refresh_file("site/index.php").unwrap();
    assert!(!brain.card_jobs(5).unwrap().iter().any(|job| job.path == "site/index.php"), "a card the user wrote is never rewritten");
}


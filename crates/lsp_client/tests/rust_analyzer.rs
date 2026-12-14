//! Runs the real rust-analyzer on this repo's `crates/paths` folder. Local only: `cargo test -p lsp_client -- --ignored`.
//! Set `RUST_ANALYZER` to a binary when the one on PATH is a rustup proxy without the component.

use lsp_client::{LspClient, find_on_path};
use lsp_types::Position;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const WAIT_FOR_INDEX: Duration = Duration::from_secs(120);

fn position_of(text: &str, needle: &str) -> Position {
    let offset = text.find(needle).expect("needle in file");
    let line = text[..offset].matches('\n').count();
    let line_start = text[..offset].rfind('\n').map_or(0, |index| index + 1);
    Position { line: line as u32, character: (offset - line_start) as u32 }
}

#[test]
#[ignore]
fn rust_analyzer_hovers_a_function_name() {
    let verbatim = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../paths").canonicalize().unwrap();
    let root = PathBuf::from(verbatim.to_string_lossy().trim_start_matches(r"\\?\"));
    let file = root.join("src/paths.rs");
    let text = std::fs::read_to_string(&file).unwrap();
    let program = std::env::var_os("RUST_ANALYZER").map(PathBuf::from).or_else(|| find_on_path("rust-analyzer")).expect("rust-analyzer on PATH");
    println!("program {program:?} root {root:?}");
    let client = LspClient::start("rust-analyzer", &program, &[], &root).expect("start");
    client.open_document(&file, "rust", &text);

    let position = position_of(&text, "pub fn mirai_dir");
    let position = Position { line: position.line, character: position.character + "pub fn ".len() as u32 + 1 };
    let started = Instant::now();
    let mut last_error = String::new();
    while started.elapsed() < WAIT_FOR_INDEX {
        match client.hover(&file, position) {
            Ok(Some(hover)) => {
                let text = format!("{:?}", hover.contents);
                println!("hover after {:?}: {text}", started.elapsed());
                assert!(text.contains("mirai_dir"));
                return;
            }
            Ok(None) => last_error = "empty hover".to_string(),
            Err(error) => last_error = error,
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    panic!("no hover within {WAIT_FOR_INDEX:?}: {last_error}");
}

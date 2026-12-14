//! Runs the real intelephense (PHP) on a small PHP folder. Local only: `cargo test -p lsp_client -- --ignored`.
//! Set `PHP_TEST_FOLDER` to a folder holding `two_sum.php`.

use lsp_client::{LspClient, find_on_path};
use lsp_types::Position;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const WAIT_FOR_INDEX: Duration = Duration::from_secs(60);

#[test]
#[ignore]
fn intelephense_hovers_a_php_function_call() {
    let Some(root) = std::env::var_os("PHP_TEST_FOLDER").map(PathBuf::from) else { return };
    let file = root.join("two_sum.php");
    let text = std::fs::read_to_string(&file).unwrap();
    let program = find_on_path("intelephense").expect("intelephense on PATH");
    let client = LspClient::start("intelephense", &program, &["--stdio"], &root).expect("start");
    client.open_document(&file, "php", &text);

    let offset = text.rfind("twoSum(").expect("a twoSum call");
    let line = text[..offset].matches('\n').count() as u32;
    let line_start = text[..offset].rfind('\n').map_or(0, |index| index + 1);
    let position = Position { line, character: (offset - line_start + 2) as u32 };
    let started = Instant::now();
    while started.elapsed() < WAIT_FOR_INDEX {
        if let Ok(Some(hover)) = client.hover(&file, position) {
            let contents = format!("{:?}", hover.contents);
            println!("hover after {:?}: {contents}", started.elapsed());
            assert!(contents.contains("twoSum"));
            if let Ok(definition) = client.definition(&file, position) {
                println!("definition: {definition:?}");
            }
            return;
        }
        std::thread::sleep(Duration::from_secs(1));
    }
    panic!("no hover within {WAIT_FOR_INDEX:?}");
}

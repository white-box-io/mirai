//! Manual check against the real ~/.mirai/extensions: `cargo test -p extension_languages --test installed_zig -- --ignored --nocapture`.

use std::path::Path;

#[test]
#[ignore]
fn installed_zig_extension_parses() {
    let count = extension_languages::load_installed_languages();
    println!("registered {count}");
    let name = extension_languages::language_name_for_path(Path::new("a.zig"));
    println!("name for a.zig = {name:?}");
    let root = extension_languages::extensions_root().unwrap();
    let factory = extension_languages::wasm_parser_factory("zig".into(), root.join("zig/grammars/zig.wasm"));
    let worker = std::thread::Builder::new().stack_size(64 << 20).spawn(move || {
        println!("building parser");
        let (mut parser, language) = factory().expect("parser error");
        parser.set_language(&language).expect("set language");
        println!("parsing");
        let tree = parser.parse("const x = 1;", None).expect("parse failed");
        println!("tree = {}", tree.root_node().to_sexp());
        let folder = extension_languages::extensions_root().unwrap().join("zig/languages/zig");
        for file in ["injections.scm", "highlights.scm"] {
            let source = std::fs::read_to_string(folder.join(file)).unwrap();
            match tree_sitter::Query::new(&language, &source) {
                Ok(query) => println!("{file}: ok, {} patterns", query.pattern_count()),
                Err(error) => println!("{file}: ERROR {error:?}"),
            }
        }
    });
    worker.unwrap().join().unwrap();
}

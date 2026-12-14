//! Parser factory that loads a compiled tree-sitter grammar (.wasm).

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use anyhow::anyhow;
use gpui_component::highlighter::LanguageParserFactory;
use tree_sitter::{Parser, WasmStore, wasmtime::Engine};

fn shared_engine() -> &'static Engine {
    static ENGINE: OnceLock<Engine> = OnceLock::new();
    ENGINE.get_or_init(Engine::default)
}

pub fn wasm_parser_factory(grammar_name: String, wasm_path: PathBuf) -> LanguageParserFactory {
    Arc::new(move || {
        let bytes = std::fs::read(&wasm_path)?;
        let mut store = WasmStore::new(shared_engine())
            .map_err(|error| anyhow!("wasm store: {error}"))?;
        let language = store
            .load_language(&grammar_name, &bytes)
            .map_err(|error| anyhow!("load grammar {grammar_name}: {error}"))?;
        let mut parser = Parser::new();
        parser
            .set_wasm_store(store)
            .map_err(|error| anyhow!("set wasm store: {error}"))?;
        Ok::<_, anyhow::Error>((parser, language))
    })
}

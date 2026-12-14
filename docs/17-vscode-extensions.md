# VS Code extensions

Mirai can install VS Code extensions from [Open VSX](https://open-vsx.org), the open registry of VS Code extensions, next to Zed extensions. No extension code runs: Mirai uses what an extension declares in its `package.json`.

## What works

- **Colour themes** appear in the theme picker right after install. A name that is already taken gets "(VS Code)" after it.
- **Snippets** join the completion list for their language.
- **Languages**: file names and extensions the extension declares open with its language, with its brackets, auto-closing pairs and indentation rules. Mirai's own languages keep their own rules.
- **Syntax colours** from the extension's TextMate grammar, for languages that have no tree-sitter grammar in Mirai or a Zed extension.

Snippets, languages and grammars load at startup, so restart Mirai after installing one.

## Using it

Open **Extensions**, pick **VS Code** at the top, search and press **Install**. An extension that declares none of the above (only code) is removed again with a note, since Mirai can't run it yet.

Extensions live in `~/.mirai/vscode-extensions/<publisher.name>/`. Deleting a folder there removes the extension.

## How it is built

| Part | Where |
|---|---|
| Open VSX search, install, manifests, theme and language-settings conversion | `crates/vscode_ext` |
| TextMate tokenizer (from rscode, Apache-2.0) | `crates/textmate`, with `vendor/onig` |
| Theme picker | `crates/theme/src/vscode_themes.rs` |
| Languages, editing rules, snippets | `crates/editor_pane/src/vscode_languages.rs`, `disk_snippets.rs` |
| TextMate highlighting | `crates/editor_pane/src/textmate_highlighter.rs` |
| Extensions page | `crates/workspace/src/extensions_view/vscode.rs` |

None of these depend on the Zed extension crates (`extension_host`, `extensions`, `extension_languages`), so either side can be removed on its own.

## Roadmap

### Layer 3: the full extension host (not started)

Running extension code means a JavaScript runtime (Node or Bun) per window speaking VS Code's extension host protocol, as VSCodium and Cursor do. It would bring commands, language features written in JS, and most of the marketplace. What it costs:

- **Memory**: about 60–150 MB per window for the runtime and loaded extensions.
- **A second language path** beside `lsp_client`: features from JS extensions arrive through the extension host API, not LSP, so the editor needs adapters for completions, hovers, diagnostics, code actions and more.
- **The `vscode` API surface**: thousands of functions. Only a subset is realistic, and every extension that touches a missing one breaks in its own way.
- **Shipping the runtime** with Mirai and keeping it updated.
- **Security**: extension code runs with your user's rights.

### Retiring the Zed extension engine

Zed extensions still supply two things layers 1 and 2 don't:

1. **Language servers.** Most are launched through Zed extensions today; `lsp_client/src/servers.rs` only finds eight on PATH. Mirai needs its own list of servers to download and run. `extension_host`'s GitHub release download code (`github_release.rs`, `download.rs`) can be reused for that.
2. **Tree-sitter grammars.** Languages that come only from Zed extensions need layer 2's TextMate highlighting or grammars bundled with Mirai.

Once both are covered, removing `extension_host`, `extensions` and `extension_languages` (and the Zed side of the Extensions page) is a small cleanup.

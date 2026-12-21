//! Installs (or reinstalls) VS Code extensions from Open VSX the way Mirai's Extensions page does, this machine's
//! build when the extension has per-platform builds.
//! `cargo run -p vscode_ext --example install -- devsense.phptools-vscode dbaeumer.vscode-eslint`

fn main() {
    let ids: Vec<String> = std::env::args().skip(1).collect();
    if ids.is_empty() {
        eprintln!("usage: install <publisher.name>...");
        std::process::exit(2);
    }
    let mut failed = false;
    for id in ids {
        match vscode_ext::install(&id) {
            Ok(extension) => println!("installed {} {} into {}", extension.id, extension.version, extension.folder.display()),
            Err(error) => {
                failed = true;
                eprintln!("{id}: {error:#}");
            }
        }
    }
    if failed {
        std::process::exit(1);
    }
}

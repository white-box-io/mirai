use super::*;

/// Freebuff is a Node CLI: start its script with node, like Cline, instead of its .cmd shim (which never prints a screen).
pub(super) fn freebuff_args() -> Result<(String, Vec<String>)> {
    let script = freebuff_script().ok_or_else(|| anyhow::anyhow!("Freebuff is not installed (npm install -g freebuff)"))?;
    Ok(("node.exe".to_string(), vec![script.to_string_lossy().into_owned()]))
}

/// `node_modules/freebuff/index.js` next to the global npm installs.
fn freebuff_script() -> Option<PathBuf> {
    let node_folders = [
        std::env::var_os("ProgramFiles").map(|root| PathBuf::from(root).join("nodejs")),
        std::env::var_os("APPDATA").map(|root| PathBuf::from(root).join("npm")),
    ];
    node_folders
        .into_iter()
        .flatten()
        .map(|folder| folder.join("node_modules").join("freebuff").join("index.js"))
        .find(|path| path.is_file())
}

//! Which formatter runs on save, per language: Prettier for web files, php-cs-fixer for PHP when the
//! project or PATH has it (else Prettier when the project has its PHP plugin). A project turns format on
//! save off with an empty `.mirai/format-off` file in its root.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

#[derive(Debug, PartialEq, Eq)]
pub enum Formatter {
    Prettier,
    PhpCsFixer,
    Rustfmt,
    Black,
    None,
}

const PRETTIER_EXTENSIONS: [&str; 11] = ["js", "ts", "jsx", "tsx", "css", "scss", "json", "html", "md", "yaml", "yml"];

fn project_root(path: &Path) -> Option<PathBuf> {
    path.ancestors().find(|folder| folder.join(".git").exists() || folder.join("composer.json").exists() || folder.join("package.json").exists()).map(Path::to_path_buf)
}

fn hidden(mut command: Command) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn fixer_on_path() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| hidden(Command::new("where")).arg("php-cs-fixer").output().map(|output| output.status.success()).unwrap_or(false))
}

/// The project's own php-cs-fixer (the .bat first: Windows cannot run the PHP script directly).
fn project_fixer(root: &Path) -> Option<PathBuf> {
    ["vendor/bin/php-cs-fixer.bat", "vendor/bin/php-cs-fixer"].into_iter().map(|relative| root.join(relative)).find(|candidate| candidate.exists())
}

fn has_fixer(root: Option<&Path>) -> bool {
    root.and_then(project_fixer).is_some() || fixer_on_path()
}

fn has_prettier_php(root: Option<&Path>) -> bool {
    root.is_some_and(|root| root.join("node_modules/@prettier/plugin-php").exists())
}

pub fn formatter_for(path: &Path) -> Formatter {
    let root = project_root(path);
    let extension = path.extension().and_then(|extension| extension.to_str()).unwrap_or("").to_ascii_lowercase();
    match extension.as_str() {
        "php" if has_fixer(root.as_deref()) => Formatter::PhpCsFixer,
        "php" if has_prettier_php(root.as_deref()) => Formatter::Prettier,
        "rs" if super::stdin_formatters::rustfmt_on_path() => Formatter::Rustfmt,
        "py" if super::stdin_formatters::black_on_path() => Formatter::Black,
        known if PRETTIER_EXTENSIONS.contains(&known) => Formatter::Prettier,
        _ => Formatter::None,
    }
}

pub(crate) fn format_off(path: &Path) -> bool {
    project_root(path).is_some_and(|root| root.join(".mirai/format-off").exists())
}

/// Formatted text; Ok(None) when the file has no formatter (or Prettier is not installed).
pub fn format(path: &Path, text: &str) -> Result<Option<String>, String> {
    if format_off(path) {
        return Ok(None);
    }
    match formatter_for(path) {
        Formatter::None => Ok(None),
        Formatter::Prettier => match super::prettier::script_for(path) {
            Some(script) => super::prettier::format(&script, path, text),
            None => Ok(None),
        },
        Formatter::PhpCsFixer => format_php(path, text),
        Formatter::Rustfmt => super::stdin_formatters::format_rust(path, text),
        Formatter::Black => super::stdin_formatters::format_python(path, text),
    }
}

fn unique_temp_file() -> PathBuf {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or(0);
    std::env::temp_dir().join(format!("mirai-format-{}-{stamp}.php", std::process::id()))
}

fn format_php(path: &Path, text: &str) -> Result<Option<String>, String> {
    let temporary = unique_temp_file();
    std::fs::write(&temporary, text).map_err(|error| error.to_string())?;
    let root = project_root(path);
    let program = root.as_deref().and_then(project_fixer).unwrap_or_else(|| PathBuf::from("php-cs-fixer"));
    let mut command = hidden(Command::new(program));
    command.arg("fix").arg(&temporary).arg("--quiet").arg("--using-cache=no");
    if let Some(config) = root.as_deref().and_then(|root| [".php-cs-fixer.php", ".php-cs-fixer.dist.php"].into_iter().map(|name| root.join(name)).find(|config| config.exists())) {
        command.arg("--config").arg(config);
    }
    let result = super::process_limit::run_limited(command, None, super::process_limit::FORMATTER_LIMIT).map_err(|error| format!("php-cs-fixer: {error}")).and_then(|output| {
        if output.status.success() {
            std::fs::read_to_string(&temporary).map(Some).map_err(|error| error.to_string())
        } else {
            Err(format!("php-cs-fixer: {}", String::from_utf8_lossy(&output.stderr).trim()))
        }
    });
    let _ = std::fs::remove_file(temporary);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("mirai-formatter-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("package.json"), "{}").unwrap();
        folder
    }

    #[::core::prelude::v1::test]
    fn picks_a_formatter_per_language() {
        let root = temp_folder("pick");
        assert_eq!(formatter_for(&root.join("app.js")), Formatter::Prettier);
        assert_eq!(formatter_for(&root.join("deploy.yml")), Formatter::Prettier);
        assert_eq!(formatter_for(&root.join("notes.txt")), Formatter::None);
        std::fs::create_dir_all(root.join("vendor/bin")).unwrap();
        std::fs::write(root.join("vendor/bin/php-cs-fixer.bat"), "").unwrap();
        assert_eq!(formatter_for(&root.join("index.php")), Formatter::PhpCsFixer);
        let _ = std::fs::remove_dir_all(root);
    }

    #[::core::prelude::v1::test]
    fn format_off_file_turns_it_off() {
        let root = temp_folder("off");
        std::fs::create_dir_all(root.join(".mirai")).unwrap();
        std::fs::write(root.join(".mirai/format-off"), "").unwrap();
        assert_eq!(format(&root.join("app.js"), "const a=1").unwrap(), None);
        let _ = std::fs::remove_dir_all(root);
    }

    #[::core::prelude::v1::test]
    fn temp_files_never_collide() {
        assert_ne!(unique_temp_file(), unique_temp_file());
    }
}

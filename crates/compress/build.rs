use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=src/rules/builtin");
    let combined = combine_builtin_filters(Path::new("src/rules/builtin"))?;
    let out_dir = std::env::var("OUT_DIR")?;
    fs::write(Path::new(&out_dir).join("builtin_filters.toml"), combined)?;
    Ok(())
}

fn combine_builtin_filters(dir: &Path) -> Result<String, Box<dyn Error>> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "toml"))
        .collect();
    paths.sort();

    let mut combined = String::from("schema_version = 1\n\n");
    for path in paths {
        combined.push_str(&fs::read_to_string(&path)?);
        combined.push_str("\n\n");
    }
    Ok(combined)
}

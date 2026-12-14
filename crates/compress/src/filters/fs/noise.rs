//! Folders that only add noise to a listing. Same list as RTK `system/constants.rs`.

pub const NOISE_DIRS: [&str; 26] = [
    "node_modules", ".git", "target", "__pycache__", ".next", "dist", "build", ".cache", ".turbo", ".vercel",
    ".pytest_cache", ".mypy_cache", ".tox", ".venv", "venv", "env", "coverage", ".nyc_output", ".DS_Store",
    "Thumbs.db", ".idea", ".vscode", ".vs", "*.egg-info", ".eggs", ".gradle",
];

pub fn is_noise_dir(name: &str) -> bool {
    let name = name.trim_end_matches('/');
    NOISE_DIRS.iter().any(|noise| match noise.strip_prefix('*') {
        Some(suffix) => name.ends_with(suffix),
        None => name == *noise,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn matches_names_and_patterns() {
        assert!(is_noise_dir("node_modules/"));
        assert!(is_noise_dir("pkg.egg-info"));
        assert!(!is_noise_dir(".env"));
        assert!(!is_noise_dir("src"));
    }
}

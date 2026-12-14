use super::*;

#[test]
fn offered_model_matches_short_names() {
    let models = vec![("default".to_string(), "Default (Opus)".to_string()), ("claude-haiku-4-5".to_string(), "Haiku 4.5".to_string())];
    assert_eq!(offered_model("default", &models).as_deref(), Some("default"));
    assert_eq!(offered_model("haiku", &models).as_deref(), Some("claude-haiku-4-5"));
    assert_eq!(offered_model("Opus", &models).as_deref(), Some("default"));
    assert_eq!(offered_model("gpt", &models), None);
}

#[test]
fn relative_path_drops_the_project_folder() {
    assert_eq!(relative_path("F:/work/app/src/a.php", "F:\\work\\app"), "src\\a.php");
    assert_eq!(relative_path("F:\\other\\a.php", "F:\\work\\app"), "F:\\other\\a.php");
    assert_eq!(relative_path("F:\\work\\app-two\\a.php", "F:\\work\\app"), "F:\\work\\app-two\\a.php");
}

use super::*;

/// Dropdown of the themes for one mode. Picking one saves it and repaints at once.
pub(super) fn theme_picker(dark: bool, preferences: &agent::store::Preferences, cx: &App) -> impl IntoElement {
    let saved = if dark { preferences.dark_theme_name.clone() } else { preferences.light_theme_name.clone() };
    let current = if saved.is_empty() { (if dark { theme::DARK_THEME } else { theme::LIGHT_THEME }).to_string() } else { saved };
    let names = theme::theme_names(dark, cx);
    Button::new(if dark { "dark-theme-name" } else { "light-theme-name" }).outline().label(current).dropdown_caret(true).dropdown_menu(move |menu, _, cx| {
        let was_dark = theme::is_dark(cx);
        let mut menu = ui::picker_menu(menu)
            .on_highlight(move |name, _, cx| preview_theme(dark, &name, cx))
            .on_close_unpicked(move |_, cx| restore_saved_theme(was_dark, cx));
        for name in names.clone() {
            menu = menu.item(PopupMenuItem::new(name.clone()).on_click(move |_, _, cx| choose_theme(dark, &name, cx)));
        }
        menu
    })
}

/// Dropdown of file icon themes: Seti plus the Zed-format ones on disk. Picking one saves it and repaints at once.
pub(super) fn icon_theme_picker(preferences: &agent::store::Preferences) -> impl IntoElement {
    let saved = preferences.icon_theme_name.clone();
    let current = if saved.is_empty() { PLAIN_ICONS.to_string() } else { saved };
    let names = cached_icon_theme_names();
    Button::new("icon-theme-name").outline().label(current).dropdown_caret(true).dropdown_menu(move |menu, _, _| {
        let mut menu = ui::picker_menu(menu);
        for name in names.clone() {
            menu = menu.item(PopupMenuItem::new(name.clone()).on_click(move |_, _, cx| choose_icon_theme(&name, cx)));
        }
        menu
    })
}

static ICON_THEME_NAMES: std::sync::Mutex<Option<Vec<String>>> = std::sync::Mutex::new(None);
static ICON_THEME_SCAN_STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The default: Mirai's own file icons. Saved as an empty name.
const PLAIN_ICONS: &str = "Plain (built-in)";

fn cached_icon_theme_names() -> Vec<String> {
    let cached = ICON_THEME_NAMES.lock().ok().and_then(|names| names.clone());
    let themes = cached.unwrap_or_else(|| vec![project_panel::BUILT_IN_ICON_THEME.to_string()]);
    std::iter::once(PLAIN_ICONS.to_string()).chain(themes).collect()
}

/// Marks the cached list stale; the next Appearance render rescans in the background.
pub(crate) fn refresh_icon_theme_names() {
    ICON_THEME_SCAN_STARTED.store(false, std::sync::atomic::Ordering::Relaxed);
}

/// Scans the extensions folder once in the background, then repaints.
pub(super) fn ensure_icon_theme_scan(cx: &mut Context<MiraiWindow>) {
    if ICON_THEME_SCAN_STARTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    cx.spawn(async move |this, cx| {
        let names = cx.background_executor().spawn(async { project_panel::available_icon_themes() }).await;
        if let Ok(mut cached) = ICON_THEME_NAMES.lock() {
            *cached = Some(names);
        }
        this.update(cx, |_, cx| cx.notify()).ok();
    })
    .detach();
}

pub(super) fn choose_icon_theme(name: &str, cx: &mut App) {
    let stored = if name == PLAIN_ICONS { "" } else { name };
    let mut preferences = agent::store::load_preferences();
    preferences.icon_theme_name = stored.to_string();
    agent::store::save_preferences(&preferences);
    project_panel::set_icon_theme(stored, cx);
}

/// Two tiles, each with a live preview of its animation. Picking one saves it and repaints at once.
pub(super) fn working_animation_picker(cx: &App) -> impl IntoElement {
    let chosen = agent::store::working_animation();
    let options = [(WorkingAnimation::Drive, "Drive", "working-animation-drive"), (WorkingAnimation::Bloom, "Bloom", "working-animation-bloom")];
    let tiles = options.into_iter().map(|(animation, label, id)| {
        let theme = cx.theme();
        let hover_fill = ui::kit::tokens::row_hover(cx);
        h_flex()
            .id(id)
            .h(px(28.))
            .px_2p5()
            .gap_2()
            .items_center()
            .rounded(ui::kit::tokens::button_radius())
            .border_1()
            .border_color(ui::kit::tokens::border(cx))
            .text_size(text_ui(cx))
            .cursor_pointer()
            .when(animation == chosen, |tile| tile.bg(ui::kit::tokens::secondary_fill(cx)).text_color(theme.foreground))
            .when(animation != chosen, |tile| tile.text_color(theme.muted_foreground).hover(move |style| style.bg(hover_fill)))
            .child(div().w(px(16.)).flex().justify_center().child(ui::working_loader(animation, theme.primary)))
            .child(label)
            .on_click(move |_, _, cx| choose_working_animation(animation, cx))
    });
    h_flex().gap_2().items_center().children(tiles)
}

pub(super) fn choose_working_animation(animation: WorkingAnimation, cx: &mut App) {
    let mut preferences = agent::store::load_preferences();
    preferences.working_animation = animation;
    agent::store::save_preferences(&preferences);
    cx.refresh_windows();
}

pub(super) fn choose_theme(dark: bool, name: &str, cx: &mut App) {
    let mut preferences = agent::store::load_preferences();
    if dark {
        preferences.dark_theme_name = name.to_string();
    } else {
        preferences.light_theme_name = name.to_string();
    }
    agent::store::save_preferences(&preferences);
    theme::set_theme_names(&preferences.dark_theme_name, &preferences.light_theme_name, cx);
    let showing_dark = theme::is_dark(cx);
    theme::set_dark(showing_dark, cx);
}

/// Shows a theme while the keyboard rests on it; nothing is saved.
fn preview_theme(dark: bool, name: &str, cx: &mut App) {
    let preferences = agent::store::load_preferences();
    let (dark_name, light_name) = if dark { (name, preferences.light_theme_name.as_str()) } else { (preferences.dark_theme_name.as_str(), name) };
    theme::set_theme_names(dark_name, light_name, cx);
    theme::set_dark(dark, cx);
}

/// The menu closed with no pick: put the saved themes and mode back.
fn restore_saved_theme(was_dark: bool, cx: &mut App) {
    let preferences = agent::store::load_preferences();
    theme::set_theme_names(&preferences.dark_theme_name, &preferences.light_theme_name, cx);
    theme::set_dark(was_dark, cx);
}

/// Runs a mirai-mcp tool from the window, for actions that live there (Kaggle switch, office tools).
pub(crate) async fn mirai_tool(hub: &hub::HubHandle, name: &str, arguments: Value) -> Value {
    mirai_mcp::run_tool(hub, name, &arguments).await.unwrap_or_else(|error| serde_json::json!({ "error": error.to_string() }))
}

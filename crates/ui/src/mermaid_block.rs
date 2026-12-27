//! A ` ```mermaid ` block in chat or the markdown preview, drawn as a diagram. The SVG is drawn off the UI thread
//! (`mermaid_render`, cached on disk), so the code shows until it is ready, and a source the renderer can't read
//! (a block still streaming in, or a mistake) simply stays code. "Code" flips a diagram back to its source.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::*;

/// Diagrams wider than this are scaled down to it; a chat column is about this wide.
const MAX_WIDTH: f32 = 720.;
/// Results kept in memory before the map is cleared (a streamed block leaves one per partial source).
const MAX_RESULTS: usize = 400;

#[derive(Clone)]
struct Drawn {
    path: PathBuf,
    width: f32,
    height: f32,
}

#[derive(Default)]
struct Diagrams {
    results: HashMap<String, Option<Drawn>>,
    drawing: HashSet<String>,
}

fn diagrams() -> &'static Mutex<Diagrams> {
    static DIAGRAMS: OnceLock<Mutex<Diagrams>> = OnceLock::new();
    DIAGRAMS.get_or_init(Default::default)
}

/// The number in an attribute like `width="640"` or `width="640px"`.
fn attribute_number(svg_head: &str, name: &str) -> Option<f32> {
    let start = svg_head.find(&format!(" {name}=\""))? + name.len() + 3;
    let value: String = svg_head[start..].chars().take_while(|ch| ch.is_ascii_digit() || *ch == '.').collect();
    value.parse().ok()
}

/// The drawn size from the `<svg>` tag: width and height, else the viewBox.
fn svg_size(svg: &str) -> Option<(f32, f32)> {
    let head = &svg[svg.find("<svg")?..];
    let head = &head[..head.find('>').unwrap_or(head.len())];
    if let (Some(width), Some(height)) = (attribute_number(head, "width"), attribute_number(head, "height")) {
        return Some((width, height));
    }
    let start = head.find("viewBox=\"")? + 9;
    let numbers: Vec<f32> = head[start..].split('"').next()?.split([' ', ',']).filter_map(|part| part.parse().ok()).collect();
    (numbers.len() == 4).then(|| (numbers[2], numbers[3]))
}

fn fitted(width: f32, height: f32) -> (f32, f32) {
    if width <= MAX_WIDTH || width <= 0. { (width, height) } else { (MAX_WIDTH, height * MAX_WIDTH / width) }
}

fn draw(source: &str, dark: bool) -> Option<Drawn> {
    let path = mermaid_render::render_cached(source, dark).ok()?;
    let svg = std::fs::read_to_string(&path).ok()?;
    let (width, height) = svg_size(&svg).map(|(width, height)| fitted(width, height))?;
    Some(Drawn { path, width, height })
}

/// Starts drawing in the background once; the windows redraw when it is done.
fn start_drawing(key: String, source: String, dark: bool, cx: &mut App) {
    {
        let Ok(mut state) = diagrams().lock() else { return };
        if state.drawing.contains(&key) || state.results.contains_key(&key) {
            return;
        }
        state.drawing.insert(key.clone());
    }
    let task = cx.background_executor().spawn(async move { draw(&source, dark) });
    cx.spawn(async move |cx| {
        let drawn = task.await;
        if let Ok(mut state) = diagrams().lock() {
            state.drawing.remove(&key);
            if state.results.len() >= MAX_RESULTS {
                state.results.clear();
            }
            state.results.insert(key, drawn);
        }
        let _ = cx.update(|cx| cx.refresh_windows());
    })
    .detach();
}

fn show_code_state(key: &str, window: &mut Window, cx: &mut App) -> Entity<bool> {
    window.use_keyed_state(SharedString::from(format!("mermaid-code-{key}")), cx, |_, _| false)
}

/// The diagram for a mermaid block, or None to draw the block as code (not mermaid, not drawn yet, can't be drawn,
/// or the user asked for the code).
pub fn view(language: Option<SharedString>, source: &str, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    if !language.is_some_and(|language| mermaid_render::is_mermaid(&language)) || source.trim().is_empty() {
        return None;
    }
    let dark = cx.theme().mode.is_dark();
    let key = mermaid_render::cache_key(source, dark);
    let show_code = show_code_state(&key, window, cx);
    if *show_code.read(cx) {
        return None;
    }
    let result = diagrams().lock().ok().and_then(|state| state.results.get(&key).cloned());
    let drawn = match result {
        Some(drawn) => drawn?,
        None => {
            start_drawing(key, source.to_string(), dark, cx);
            return None;
        }
    };
    let theme = cx.theme().clone();
    let flip = show_code.clone();
    Some(
        v_flex()
            .w_full()
            .my_1()
            .border_1()
            .border_color(theme.border)
            .rounded(crate::kit::scale::radius_row())
            .child(
                h_flex()
                    .h(px(30.))
                    .px_2()
                    .gap_1()
                    .items_center()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(div().flex_1().text_xs().text_color(theme.muted_foreground).child("Diagram"))
                    .child(
                        Button::new(SharedString::from(format!("mermaid-show-code-{key}")))
                            .ghost()
                            .small()
                            .label("Code")
                            .tooltip("Show the diagram's source")
                            .on_click(move |_, _, cx| flip.update(cx, |value, cx| {
                                *value = true;
                                cx.notify();
                            })),
                    )
                    .child(crate::code_copy::code_copy_button(source.to_string(), window, cx)),
            )
            .child(div().id(SharedString::from(format!("mermaid-scroll-{key}"))).w_full().p_3().overflow_x_scroll().child(img(drawn.path).w(px(drawn.width)).h(px(drawn.height))))
            .into_any_element(),
    )
}

/// For a mermaid block shown as code by the user's choice: the button that brings the diagram back.
pub fn back_to_diagram(language: Option<SharedString>, source: &str, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    if !language.is_some_and(|language| mermaid_render::is_mermaid(&language)) {
        return None;
    }
    let key = mermaid_render::cache_key(source, cx.theme().mode.is_dark());
    let show_code = show_code_state(&key, window, cx);
    if !*show_code.read(cx) {
        return None;
    }
    Some(
        Button::new(SharedString::from(format!("mermaid-show-diagram-{key}")))
            .ghost()
            .small()
            .label("Diagram")
            .tooltip("Draw the diagram again")
            .on_click(move |_, _, cx| show_code.update(cx, |value, cx| {
                *value = false;
                cx.notify();
            }))
            .into_any_element(),
    )
}

/// The corner of a code block: "Diagram" for a mermaid block shown as code, then Copy.
pub fn code_block_actions(language: Option<SharedString>, source: &str, window: &mut Window, cx: &mut App) -> AnyElement {
    h_flex()
        .gap_1()
        .items_center()
        .children(back_to_diagram(language, source, window, cx))
        .child(crate::code_copy::code_copy_button(source.to_string(), window, cx))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn size_comes_from_width_and_height_or_the_view_box() {
        assert_eq!(svg_size(r#"<?xml?><svg xmlns="x" width="640" height="320">"#), Some((640., 320.)));
        assert_eq!(svg_size(r#"<svg viewBox="0 0 300 150" xmlns="x">"#), Some((300., 150.)));
        assert_eq!(svg_size("no svg here"), None);
    }

    #[::core::prelude::v1::test]
    fn wide_diagrams_are_scaled_to_the_column() {
        assert_eq!(fitted(1440., 200.), (720., 100.));
        assert_eq!(fitted(400., 200.), (400., 200.));
    }
}

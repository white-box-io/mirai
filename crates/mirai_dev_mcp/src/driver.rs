//! Runs on the GPUI main thread: turns tool calls into real window events (the same handlers a person triggers).

use gpui_kit::{
    AnyWindowHandle, App, AsyncApp, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, OperatingSystem, PlatformInput, Point,
    ScrollDelta, ScrollEvent, Window, point, px,
};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tokio::sync::{mpsc::UnboundedReceiver, oneshot};
use ui_probe::ProbeEntry;

type Outcome = Result<Value, String>;

pub struct Command {
    pub tool: String,
    pub args: Value,
    pub reply: oneshot::Sender<Outcome>,
}

const CLICK_GAP: Duration = Duration::from_millis(60);
const SETTLE: Duration = Duration::from_millis(150);

pub async fn run(mut received: UnboundedReceiver<Command>, cx: &mut AsyncApp) {
    while let Some(command) = received.recv().await {
        let outcome = handle(&command.tool, &command.args, cx).await;
        let _ = command.reply.send(outcome);
    }
}

async fn handle(tool: &str, args: &Value, cx: &mut AsyncApp) -> Outcome {
    ui_probe::note_agent_action();
    refresh_windows(cx);
    let outcome = run_tool(tool, args, cx).await;
    refresh_windows(cx);
    let clear_later = cx.clone();
    cx.spawn(async move |_| {
        clear_later.background_executor().timer(ui_probe::BUSY_FOR).await;
        let _ = clear_later.update(|app| app.refresh_windows());
    })
    .detach();
    outcome
}

/// Redraws every window, so the status bar shows the agent mark right away and clears it later.
fn refresh_windows(cx: &mut AsyncApp) {
    let _ = cx.update(|app| app.refresh_windows());
}

async fn run_tool(tool: &str, args: &Value, cx: &mut AsyncApp) -> Outcome {
    match tool {
        "ui_tree" => tree_tool(args, cx).await,
        "ui_click" => click_tool(args, cx).await,
        "ui_hover" => hover_tool(args, cx).await,
        "ui_type" => type_tool(args, cx),
        "ui_key" => key_tool(args, cx),
        "ui_scroll" => scroll_tool(args, cx).await,
        "ui_state" => state_tool(cx),
        "ui_wait" => wait_tool(args, cx).await,
        "ui_actions" => actions_tool(args, cx),
        other => Err(format!("unknown tool {other}")),
    }
}

fn main_window(cx: &AsyncApp) -> Result<AnyWindowHandle, String> {
    cx.update(|app| app.windows().into_iter().next()).ok_or_else(|| "no Mirai window".to_string())
}

fn in_window<R>(cx: &mut AsyncApp, action: impl FnOnce(&mut Window, &mut App) -> R) -> Result<R, String> {
    let window = main_window(cx)?;
    window.update(cx, |_, window, app| action(window, app)).map_err(|error| error.to_string())
}

fn dispatch(cx: &mut AsyncApp, input: PlatformInput) -> Result<(), String> {
    in_window(cx, |window, app| {
        window.dispatch_event(input, app);
    })
}

/// Redraws the whole window, then returns what the probes recorded in that frame.
async fn visible_elements(cx: &mut AsyncApp) -> Result<Vec<ProbeEntry>, String> {
    let since = Instant::now();
    in_window(cx, |window, _| window.refresh())?;
    cx.background_executor().timer(SETTLE).await;
    let entries = ui_probe::entries_since(since);
    if entries.is_empty() {
        return Err("no elements recorded: is the window visible?".into());
    }
    Ok(entries)
}

fn entry_json(entry: &ProbeEntry, panels: &[&ProbeEntry]) -> Value {
    let [x, y, width, height] = entry.bounds;
    let (center_x, center_y) = (x + width / 2., y + height / 2.);
    let panel = panels
        .iter()
        .filter(|panel| panel.id != entry.id && contains(panel.bounds, center_x, center_y))
        .min_by(|left, right| (left.bounds[2] * left.bounds[3]).total_cmp(&(right.bounds[2] * right.bounds[3])))
        .map(|panel| panel.id.clone());
    json!({
        "id": entry.id, "kind": entry.kind, "label": entry.label, "focused": entry.focused, "panel": panel,
        "bounds": { "x": x, "y": y, "w": width, "h": height }, "center": { "x": center_x, "y": center_y },
    })
}

fn contains(bounds: [f32; 4], x: f32, y: f32) -> bool {
    x >= bounds[0] && x <= bounds[0] + bounds[2] && y >= bounds[1] && y <= bounds[1] + bounds[3]
}

async fn tree_tool(args: &Value, cx: &mut AsyncApp) -> Outcome {
    let entries = visible_elements(cx).await?;
    let panels: Vec<&ProbeEntry> = entries.iter().filter(|entry| entry.kind == "panel").collect();
    let wanted_kind = args.get("kind").and_then(Value::as_str);
    let elements: Vec<Value> = entries.iter().filter(|entry| wanted_kind.is_none_or(|kind| entry.kind == kind)).map(|entry| entry_json(entry, &panels)).collect();
    Ok(json!({ "count": elements.len(), "elements": elements }))
}

async fn target_point(args: &Value, cx: &mut AsyncApp) -> Result<Point<gpui_kit::Pixels>, String> {
    if let Some(id) = args.get("id").and_then(Value::as_str) {
        let entries = visible_elements(cx).await?;
        let entry = entries.iter().find(|entry| entry.id == id).ok_or_else(|| format!("no visible element with id {id}"))?;
        let [x, y, width, height] = entry.bounds;
        let (centre_x, centre_y) = (x + width / 2., y + height / 2.);
        ui_probe::note_agent_aim(centre_x, centre_y, width, height);
        return Ok(point(px(centre_x), px(centre_y)));
    }
    let number = |key: &str| args.get(key).and_then(Value::as_f64).map(|value| value as f32);
    match (number("x"), number("y")) {
        (Some(x), Some(y)) => {
            ui_probe::note_agent_aim(x, y, 0., 0.);
            Ok(point(px(x), px(y)))
        }
        _ => Err("give an id, or x and y".into()),
    }
}

fn modifiers_from(args: &Value) -> Modifiers {
    let names: Vec<&str> = args.get("modifiers").and_then(Value::as_array).map(|list| list.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    Modifiers { control: names.contains(&"ctrl"), shift: names.contains(&"shift"), alt: names.contains(&"alt"), ..Modifiers::default() }
}

fn move_mouse(cx: &mut AsyncApp, position: Point<gpui_kit::Pixels>, modifiers: Modifiers) -> Result<(), String> {
    dispatch(cx, PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: None, modifiers }))
}

async fn hover_tool(args: &Value, cx: &mut AsyncApp) -> Outcome {
    let position = target_point(args, cx).await?;
    move_mouse(cx, position, modifiers_from(args))?;
    cx.background_executor().timer(SETTLE).await;
    Ok(json!({ "hovered": { "x": f32::from(position.x), "y": f32::from(position.y) } }))
}

async fn click_tool(args: &Value, cx: &mut AsyncApp) -> Outcome {
    let position = target_point(args, cx).await?;
    let modifiers = modifiers_from(args);
    let button = match args.get("button").and_then(Value::as_str) {
        Some("right") => MouseButton::Right,
        Some("middle") => MouseButton::Middle,
        _ => MouseButton::Left,
    };
    let count = args.get("count").and_then(Value::as_u64).unwrap_or(1).clamp(1, 3) as usize;
    move_mouse(cx, position, modifiers)?;
    cx.background_executor().timer(CLICK_GAP).await;
    for click_count in 1..=count {
        dispatch(cx, PlatformInput::MouseDown(MouseDownEvent { button, position, modifiers, click_count, first_mouse: false }))?;
        cx.background_executor().timer(CLICK_GAP).await;
        dispatch(cx, PlatformInput::MouseUp(MouseUpEvent { button, position, modifiers, click_count }))?;
        cx.background_executor().timer(CLICK_GAP).await;
    }
    Ok(json!({ "clicked": { "x": f32::from(position.x), "y": f32::from(position.y) } }))
}

async fn scroll_tool(args: &Value, cx: &mut AsyncApp) -> Outcome {
    let position = target_point(args, cx).await?;
    let number = |key: &str| args.get(key).and_then(Value::as_f64).unwrap_or(0.) as f32;
    move_mouse(cx, position, Modifiers::default())?;
    // GPUI wheel deltas are negative when the content moves up, so "scroll down" is a negative y.
    let delta = ScrollDelta::Pixels(point(px(-number("dx")), px(-number("dy"))));
    dispatch(cx, PlatformInput::Scroll(ScrollEvent { position, delta, ..ScrollEvent::default() }))?;
    cx.background_executor().timer(SETTLE).await;
    Ok(json!({ "scrolled": true }))
}

fn key_tool(args: &Value, cx: &mut AsyncApp) -> Outcome {
    let key = args.get("key").and_then(Value::as_str).ok_or("key is required")?;
    // Chords may be written ctrl+p or ctrl-p; GPUI only reads the dash form.
    let chord = key.replace('+', "-");
    let keystroke = Keystroke::parse_with_os(&chord, OperatingSystem::Windows).map_err(|error| format!("bad key {key}: {error:?}"))?;
    let handled = in_window(cx, |window, app| window.dispatch_keystroke(keystroke, app))?;
    Ok(json!({ "key": key, "handled": handled }))
}

fn type_tool(args: &Value, cx: &mut AsyncApp) -> Outcome {
    let text = args.get("text").and_then(Value::as_str).ok_or("text is required")?;
    for character in text.chars() {
        let keystroke = keystroke_for_character(character);
        in_window(cx, |window, app| window.dispatch_keystroke(keystroke, app))?;
    }
    Ok(json!({ "typed": text.chars().count() }))
}

fn keystroke_for_character(character: char) -> Keystroke {
    let key = match character {
        ' ' => "space".to_string(),
        '\n' => "enter".to_string(),
        other => other.to_lowercase().to_string(),
    };
    let modifiers = Modifiers { shift: character.is_uppercase(), ..Modifiers::default() };
    Keystroke { modifiers, key, key_char: (character != '\n').then(|| character.to_string()) }
}

fn state_tool(cx: &mut AsyncApp) -> Outcome {
    in_window(cx, |window, app| {
        let size = window.viewport_size();
        json!({
            "window": { "width": f32::from(size.width), "height": f32::from(size.height) },
            "app": ui_probe::state_snapshot(window, app),
        })
    })
}

async fn wait_tool(args: &Value, cx: &mut AsyncApp) -> Outcome {
    let id = args.get("id").and_then(Value::as_str).ok_or("id is required")?;
    let gone = args.get("gone").and_then(Value::as_bool).unwrap_or(false);
    let timeout = Duration::from_millis(args.get("timeout_ms").and_then(Value::as_u64).unwrap_or(5000));
    let started = Instant::now();
    loop {
        let entries = visible_elements(cx).await.unwrap_or_default();
        if entries.iter().any(|entry| entry.id == id) != gone {
            return Ok(json!({ "id": id, "gone": gone, "waited_ms": started.elapsed().as_millis() as u64 }));
        }
        if started.elapsed() > timeout {
            return Err(format!("timeout waiting for {id} to {}", if gone { "disappear" } else { "appear" }));
        }
    }
}

fn actions_tool(args: &Value, cx: &mut AsyncApp) -> Outcome {
    if let Some(name) = args.get("name").and_then(Value::as_str) {
        let action = cx.update(|app| app.build_action(name, None)).map_err(|error| format!("no action {name}: {error}"))?;
        in_window(cx, |window, app| window.dispatch_action(action, app))?;
        return Ok(json!({ "dispatched": name }));
    }
    let filter = args.get("filter").and_then(Value::as_str).unwrap_or_default().to_lowercase();
    let only_available = args.get("available").and_then(Value::as_bool).unwrap_or(false);
    let names: Vec<String> = if only_available {
        in_window(cx, |window, app| window.available_actions(app).iter().map(|action| action.name().to_string()).collect())?
    } else {
        cx.update(|app| app.all_action_names().iter().map(|name| name.to_string()).collect())
    };
    let matching: Vec<String> = names.into_iter().filter(|name| name.to_lowercase().contains(&filter)).take(300).collect();
    Ok(json!({ "count": matching.len(), "actions": matching }))
}

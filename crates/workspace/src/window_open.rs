use super::*;

/// Keys are bound once per run; the main window can open again after it was closed while mmwm stayed open.
static KEYS_BOUND: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Opens Mirai's main window. Call after `gpui_kit::init` and `theme::init`.
pub fn open_main_window(hub: HubHandle, cx: &mut App) {
    project_panel::set_icon_theme(&agent::store::load_preferences().icon_theme_name, cx);
    let options = WindowOptions {
        window_bounds: Some(saved_window_bounds(cx)),
        window_min_size: Some(size(px(760.), px(480.))),
        app_id: Some("mirai".into()),
        ..TitleBar::window_options()
    };
    if !KEYS_BOUND.swap(true, std::sync::atomic::Ordering::SeqCst) {
        keymap::bind_keys(cx);
    }
    let bridge_hub = hub.clone();
    let opened = gpui_kit::open_window(options, cx, |window, cx| {
        window.set_window_title("Mirai");
        let view = cx.new(|cx| MiraiWindow::new(hub, window, cx));
        mmwm_bridge::register_main_window(window.window_handle(), &view, bridge_hub, cx);
        let close_view = view.clone();
        window.on_window_should_close(cx, move |window, cx| {
            save_window_bounds(window.window_bounds());
            close_view.update(cx, |this, cx| this.allow_window_close(window, cx))
        });
        let bounds_subscription = view.update(cx, |_, cx| {
            cx.observe_window_bounds(window, |this, window, cx| {
                let bounds = window.window_bounds();
                this.bounds_save_task = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(std::time::Duration::from_millis(400)).await;
                    let _ = this.update(cx, |_, _| save_window_bounds(bounds));
                }));
            })
        });
        bounds_subscription.detach();
        let quit_view = view.downgrade();
        cx.on_app_quit(move |cx| {
            let _ = quit_view.update(cx, |this, cx| {
                this.save_layout_now();
                this.editor_pane.update(cx, |editor_pane, _| editor_pane.stop_language_servers());
            });
            agent::store::flush_preferences();
            layout_state::LayoutState::flush();
            async {}
        })
        .detach();
        ui_state::register(&view);
        mirai_dev_mcp::set_enabled(agent::store::load_preferences().dev_mcp, cx);
        let composer = view.read(cx).composer.clone();
        composer.update(cx, |composer, cx| composer.focus(window, cx));
        view.update(cx, |this, cx| {
            this.restore_unsaved_files(window, cx);
            this.open_command_line_paths(window, cx);
        });
        view
    });
    if let Err(error) = opened {
        eprintln!("Mirai could not open its window: {error:#}");
        cx.quit();
    }
}

/// The last saved frame, or maximized when there is none (or it was maximized).
pub(super) fn saved_window_bounds(cx: &App) -> WindowBounds {
    let default_bounds = Bounds::centered(None, size(px(1360.), px(860.)), cx);
    let mut preferences = agent::store::load_preferences();
    if let Some(layout) = layout_state::LayoutState::load() {
        layout.apply_to(&mut preferences);
    }
    match preferences.window_frame.as_slice() {
        [x, y, width, height] if preferences.window_not_maximized && *width >= 760. && *height >= 480. => {
            let saved = Bounds::new(point(px(*x), px(*y)), size(px(*width), px(*height)));
            match display_containing(saved, cx) {
                Some(display_bounds) => WindowBounds::Windowed(clamp_to_display(saved, display_bounds)),
                None => WindowBounds::Windowed(default_bounds),
            }
        }
        _ => WindowBounds::Maximized(default_bounds),
    }
}

/// The bounds of the display where the frame's title bar area is visible.
fn display_containing(frame: Bounds<Pixels>, cx: &App) -> Option<Bounds<Pixels>> {
    let title_bar_probe = Bounds::new(point(frame.origin.x + px(40.), frame.origin.y + px(10.)), size(px(120.), px(20.)));
    cx.displays().iter().map(|display| display.bounds()).find(|bounds| bounds.intersects(&title_bar_probe))
}

/// Shrinks the frame to the display and moves it fully inside (logical pixels).
fn clamp_to_display(frame: Bounds<Pixels>, display: Bounds<Pixels>) -> Bounds<Pixels> {
    let (x, y, width, height) = clamp_frame(
        [f32::from(frame.origin.x), f32::from(frame.origin.y), f32::from(frame.size.width), f32::from(frame.size.height)],
        [f32::from(display.origin.x), f32::from(display.origin.y), f32::from(display.size.width), f32::from(display.size.height)],
    );
    Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
}

fn clamp_frame(frame: [f32; 4], display: [f32; 4]) -> (f32, f32, f32, f32) {
    let width = frame[2].min(display[2]).max(760f32.min(display[2]));
    let height = frame[3].min(display[3]).max(480f32.min(display[3]));
    let x = frame[0].clamp(display[0], display[0] + display[2] - width);
    let y = frame[1].clamp(display[1], display[1] + display[3] - height);
    (x, y, width, height)
}

#[cfg(test)]
mod tests {
    use super::clamp_frame;

    #[::core::prelude::v1::test]
    fn frame_larger_than_display_shrinks_and_moves_inside() {
        assert_eq!(clamp_frame([-100., 900., 2000., 1200.], [0., 0., 1920., 1080.]), (0., 0., 1920., 1080.));
    }

    #[::core::prelude::v1::test]
    fn frame_inside_display_is_unchanged() {
        assert_eq!(clamp_frame([100., 50., 1000., 700.], [0., 0., 1920., 1080.]), (100., 50., 1000., 700.));
    }
}

pub(super) fn save_window_bounds(bounds: WindowBounds) {
    layout_state::LayoutState::update(|state| match bounds {
        WindowBounds::Windowed(frame) => {
            state.window_maximized = false;
            state.window_frame = vec![f32::from(frame.origin.x), f32::from(frame.origin.y), f32::from(frame.size.width), f32::from(frame.size.height)];
        }
        _ => state.window_maximized = true,
    });
}

pub(crate) fn short_folder_name(folder: &str) -> String {
    agent::projects::short_folder_name(folder)
}

pub(crate) use ui::muted_row;

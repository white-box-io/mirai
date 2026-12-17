use super::*;

pub(super) fn tab_shell(id: SharedString, active: bool, theme: &Theme) -> Stateful<Div> {
    h_flex()
        .id(id)
        .h_full()
        .flex_none()
        .max_w(TAB_MAX_WIDTH)
        .px_3()
        .gap_2()
        .items_center()
        .cursor_pointer()
        .text_sm()
        .border_r_1()
        .border_color(theme.border)
        .bg(if active { theme.tab_active } else { theme.tab_bar })
        .text_color(if active { theme.tab_active_foreground } else { theme.tab_foreground })
}

/// The x of a tab: shown on hover and on the active tab.
pub(super) fn close_slot(index: usize, active: bool, group: SharedString, cx: &mut Context<ClaudePanel>) -> impl IntoElement + use<> {
    let close = div()
        .absolute()
        .inset_0()
        .when(!active, |slot| slot.invisible())
        .group_hover(group, |style| style.visible())
        .child(
            Button::new(("close-claude-tab", index))
                .ghost()
                .with_size(CLOSE_BUTTON)
                .rounded(ui::kit::tokens::button_radius())
                .icon(ui::mirai_icon("close").text_color(cx.theme().muted_foreground))
                .tooltip("Close session (Ctrl+Shift+W)")
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.close_terminal_tab(index, window, cx);
                })),
        );
    div().relative().size(CLOSE_BUTTON).mr(px(-6.)).flex_none().child(close)
}

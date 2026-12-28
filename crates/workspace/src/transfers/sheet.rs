use super::*;

/// Everything a row's buttons need: which transfer and file, and whether it is an upload.
#[derive(Clone)]
pub(super) struct RowTarget {
    transfer_id: u64,
    path: PathBuf,
    upload: bool,
    download_cancel: Option<Arc<AtomicBool>>,
}

pub(super) fn small_button(id: impl Into<ElementId>, label: &'static str) -> Button {
    Button::new(id).ghost().label(label)
}

pub(super) fn compare_button(id: impl Into<ElementId>, view: &Entity<MiraiWindow>, target: &RowTarget) -> Button {
    let (view, path) = (view.clone(), target.path.clone());
    small_button(id, "Compare").on_click(move |_, window, cx| {
        let path = path.clone();
        view.update(cx, |this, cx| this.diff_with_server(path, window, cx));
    })
}

pub(super) fn upload_button(id: impl Into<ElementId>, label: &'static str, force: bool, view: &Entity<MiraiWindow>, target: &RowTarget) -> Button {
    let (view, target) = (view.clone(), target.clone());
    small_button(id, label).on_click(move |_, window, cx| {
        view.update(cx, |this, cx| {
            this.transfers.set_item_state(target.transfer_id, &target.path, ItemState::Skipped);
            this.upload_list(vec![target.path.clone()], force, window, cx);
        });
    })
}

pub(super) fn skip_button(id: impl Into<ElementId>, view: &Entity<MiraiWindow>, target: &RowTarget) -> Button {
    let (view, target) = (view.clone(), target.clone());
    small_button(id, "Skip").on_click(move |_, _, cx| {
        view.update(cx, |this, cx| {
            this.transfers.set_item_state(target.transfer_id, &target.path, ItemState::Skipped);
            cx.notify();
        });
    })
}

pub(super) fn reveal_button(id: impl Into<ElementId>, target: &RowTarget) -> Button {
    let path = target.path.clone();
    small_button(id, "Reveal").on_click(move |_, _, _| reveal_file(&path))
}

pub(super) fn cancel_button(id: impl Into<ElementId>, view: &Entity<MiraiWindow>, cancel: Arc<AtomicBool>) -> Button {
    let view = view.clone();
    small_button(id, "Cancel").on_click(move |_, _, cx| {
        cancel.store(true, Ordering::Relaxed);
        view.update(cx, |_, cx| cx.notify());
    })
}

pub(super) fn state_text(item: &ItemState, finished_at: Option<Instant>) -> String {
    match item {
        ItemState::Queued => "Queued".to_string(),
        ItemState::Active => "Uploading".to_string(),
        ItemState::Done => format!("Done · {}", finished_at.map(format_elapsed).unwrap_or_default()),
        ItemState::Failed(reason) if reason.is_empty() => "Failed".to_string(),
        ItemState::Failed(reason) => format!("Failed: {}", truncate_middle(reason, 40)),
        ItemState::Blocked => "Blocked: live copy changed".to_string(),
        ItemState::Skipped => "Skipped".to_string(),
    }
}

pub(super) fn state_color(state: &ItemState, theme: &gpui_kit::component::Theme) -> Hsla {
    match state {
        ItemState::Done => theme.success,
        ItemState::Failed(_) => theme.danger,
        ItemState::Blocked => theme.warning,
        ItemState::Active => theme.primary,
        ItemState::Queued | ItemState::Skipped => theme.muted_foreground,
    }
}

pub(super) fn thin_bar(share: f32, theme: &gpui_kit::component::Theme) -> Div {
    div().h(px(2.)).w_full().bg(theme.muted).child(div().h_full().bg(theme.primary).w(relative(share)))
}

pub(super) fn render_item_row(view: &Entity<MiraiWindow>, transfer: &Transfer, item_index: usize, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let item = &transfer.items[item_index];
    let key = transfer.id as usize * 10_000 + item_index;
    let group = SharedString::from(format!("transfer-row-{key}"));
    let target = RowTarget { transfer_id: transfer.id, path: item.path.clone(), upload: transfer.kind == TransferKind::Upload, download_cancel: (transfer.kind == TransferKind::Download && !transfer.finished).then(|| transfer.cancel.clone()) };
    let active = item.state == ItemState::Active;
    let failed = matches!(item.state, ItemState::Failed(_));
    let palette = ::theme::palette(cx);
    let (row_hover, small) = (palette.hover, ui::kit::tokens::text_ui_sm(cx));
    let mut actions = h_flex().gap_1().absolute().right_1().top_1().px_1().rounded(ui::kit::tokens::radius_md()).bg(palette.raised).invisible().group_hover(group.clone(), |style| style.visible());
    if target.upload && failed {
        actions = actions.child(upload_button(("transfer-retry", key), "Retry", false, view, &target));
    }
    if target.upload && (failed || item.state == ItemState::Blocked) {
        actions = actions.child(compare_button(("transfer-compare", key), view, &target));
    }
    actions = actions.child(reveal_button(("transfer-reveal", key), &target));
    if let Some(cancel) = target.download_cancel.clone() {
        actions = actions.child(cancel_button(("transfer-cancel", key), view, cancel));
    }
    let state_label = h_flex().gap_1().flex_none().items_center().text_size(small).text_color(state_color(&item.state, theme)).when(active, |label| label.child(ui::spinner(theme.primary))).child(state_text(&item.state, item.finished_at));
    h_flex()
        .id(("transfer-item", key))
        .group(group)
        .relative()
        .gap_2()
        .mx_1()
        .px_2()
        .py_2()
        .items_start()
        .rounded(ui::kit::tokens::radius_lg())
        .hover(move |row| row.bg(row_hover))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(
                    h_flex()
                        .gap_2()
                        .items_baseline()
                        .child(div().min_w_0().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).truncate().child(item.name.clone()))
                        .children(item.size.map(|size| div().flex_none().text_size(small).text_color(theme.muted_foreground).child(format_size(size)))),
                )
                .child(div().text_size(small).text_color(theme.muted_foreground).truncate().child(truncate_middle(&item.relative, PATH_CHARS)))
                .when(active, |column| column.child(div().pt_1().child(thin_bar(transfer.share(), theme)))),
        )
        .child(state_label)
        .child(actions)
        .into_any_element()
}

pub(super) fn render_group_header(label: &str, cx: &App) -> AnyElement {
    div().px_3().pt_3().pb_1().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(::theme::palette(cx).text_muted).truncate().child(label.to_string()).into_any_element()
}

pub(super) fn render_transfer_header(view: &Entity<MiraiWindow>, transfer: &Transfer, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let cancel = (!transfer.finished && !transfer.cancelled() && transfer.kind == TransferKind::Download).then(|| cancel_button(("transfer-cancel-all", transfer.id as usize), view, transfer.cancel.clone()));
    let bar_color = if transfer.error.is_some() || transfer.failed > 0 { theme.danger } else if transfer.finished { theme.success } else { theme.primary };
    v_flex()
        .px_3()
        .py_1()
        .gap_1()
        .child(h_flex().gap_2().items_center().child(div().flex_1().min_w_0().text_size(ui::kit::tokens::text_ui(cx)).truncate().child(transfer.summary())).children(cancel))
        .child(div().h(px(2.)).w_full().bg(theme.muted).child(div().h_full().bg(bar_color).w(relative(transfer.share()))))
        .when_some(transfer.error.clone(), |column, error| column.child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.danger).child(error)))
        .into_any_element()
}

pub(super) fn render_blocked_callout(view: &Entity<MiraiWindow>, transfers: &[Transfer], cx: &App) -> Option<AnyElement> {
    let theme = cx.theme();
    let mut rows = Vec::new();
    for transfer in transfers {
        for (item_index, item) in transfer.items.iter().enumerate().filter(|(_, item)| item.state == ItemState::Blocked) {
            let key = transfer.id as usize * 10_000 + item_index;
            let target = RowTarget { transfer_id: transfer.id, path: item.path.clone(), upload: true, download_cancel: None };
            rows.push(
                h_flex()
                    .gap_2()
                    .items_center()
                    .flex_wrap()
                    .child(div().flex_1().min_w(px(120.)).text_size(ui::kit::tokens::text_ui(cx)).truncate().child(truncate_middle(&item.relative, PATH_CHARS)))
                    .child(compare_button(("blocked-compare", key), view, &target))
                    .child(upload_button(("blocked-anyway", key), "Upload anyway", true, view, &target))
                    .child(skip_button(("blocked-skip", key), view, &target)),
            );
        }
    }
    if rows.is_empty() {
        return None;
    }
    Some(
        v_flex()
            .m_3()
            .p_3()
            .gap_2()
            .rounded(ui::kit::tokens::radius_xl())
            .border_1()
            .border_color(::theme::palette(cx).line)
            .child(div().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).text_color(theme.warning).child("Blocked: the live copy changed since your last pull"))
            .children(rows)
            .into_any_element(),
    )
}

pub(super) fn render_list(view: &Entity<MiraiWindow>, transfers: &Transfers, cx: &App) -> (Vec<AnyElement>, Option<usize>) {
    let mut children = Vec::new();
    let mut first_active = None;
    children.extend(render_blocked_callout(view, &transfers.list, cx));
    let mut seen_servers: Vec<&str> = Vec::new();
    for transfer in transfers.list.iter().rev() {
        if seen_servers.contains(&transfer.server.as_str()) {
            continue;
        }
        seen_servers.push(&transfer.server);
        let label = if transfer.server.is_empty() { "Other" } else { transfer.server.as_str() };
        children.push(render_group_header(label, cx));
        for member in transfers.list.iter().rev().filter(|member| member.server == transfer.server) {
            children.push(render_transfer_header(view, member, cx));
            if first_active.is_none() && member.items.iter().any(|item| item.state == ItemState::Active) {
                first_active = Some(children.len() + member.items.iter().position(|item| item.state == ItemState::Active).unwrap_or(0));
            }
            if member.hidden_lines > 0 {
                children.push(ui::muted_row(format!("{} earlier files not shown", member.hidden_lines), cx).px_3().into_any_element());
            }
            for item_index in 0..member.items.len() {
                if member.items[item_index].state == ItemState::Blocked {
                    continue;
                }
                children.push(render_item_row(view, member, item_index, cx));
            }
        }
    }
    (children, first_active)
}

pub(super) fn render_sheet_header(view: &Entity<MiraiWindow>, transfers: &Transfers, cx: &App) -> Div {
    let theme = cx.theme();
    let retry = transfers.has_failed_uploads().then(|| {
        let view = view.clone();
        Button::new("transfers-retry-failed").outline().label("Retry failed").on_click(move |_, window, cx| view.update(cx, |this, cx| this.retry_failed_uploads(window, cx)))
    });
    let clear = {
        let view = view.clone();
        Button::new("transfers-clear-done").outline().label("Clear done").on_click(move |_, _, cx| {
            view.update(cx, |this, cx| {
                this.transfers.clear_done();
                cx.notify();
            })
        })
    };
    h_flex()
        .px_3()
        .py_2()
        .gap_2()
        .items_center()
        .border_b_1()
        .border_color(ui::kit::tokens::border(cx))
        .child(div().flex_1().min_w_0().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).truncate().child(transfers.summary_line()))
        .children(retry)
        .child(clear)
}

pub(super) fn fill_sheet(sheet: Sheet, view: &Entity<MiraiWindow>, cx: &App) -> Sheet {
    let transfers = &view.read(cx).transfers;
    let header = render_sheet_header(view, transfers, cx);
    if transfers.list.is_empty() {
        let empty = crate::drawer::state_note("upload", "No transfers yet. Uploads and downloads show up here.", None, cx);
        return sheet.title("Transfers").size(SHEET_WIDTH).child(v_flex().child(header).child(empty));
    }
    let (children, first_active) = render_list(view, transfers, cx);
    if first_active.is_some() && transfers.followed.get() != first_active {
        transfers.followed.set(first_active);
        if let Some(index) = first_active {
            transfers.scroll.scroll_to_item(index);
        }
    }
    let rows = v_flex().id("transfers-scroll").size_full().overflow_y_scroll().track_scroll(&transfers.scroll).children(children);
    let list = div().relative().flex_1().min_h_0().child(rows).vertical_scrollbar(&transfers.scroll);
    sheet.title("Transfers").size(SHEET_WIDTH).child(v_flex().size_full().child(header).child(list))
}

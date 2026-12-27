use super::*;
use super::drag_move::DraggedPaths;
use super::file_icons::{FileIcon, icon_for_file};
use super::icon_theme_choice::{seti_chosen, themed_chevron, themed_file_icon, themed_folder_icon};
use ui::kit::shell::icon_button::small_icon_button;
use ui_probe::ProbeExt as _;

const HEADER_HEIGHT: Pixels = px(32.);
const ROW_GAP: Pixels = px(6.);
const LIST_PADDING: Pixels = px(6.);
const IGNORED_ROW_OPACITY: f32 = 0.5;
const SKELETON_ROWS: usize = 7;

impl ProjectPanel {
    /// The project name, the four everyday icons, and everything else in the ⋯ menu.
    pub(super) fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = theme::palette(cx);
        let title = match self.upload_view {
            UploadView::Off => self.root.as_deref().map(name_of).unwrap_or_else(|| "No folder".to_string()),
            _ => self.upload_view.title(),
        };
        let mode = self.upload_view.mode();
        let to_upload = self.upload_view.all_files();
        let has_root = self.root.is_some();
        h_flex()
            .h(HEADER_HEIGHT)
            .flex_none()
            .pl(px(14.))
            .pr(px(6.))
            .gap(px(2.))
            .items_center()
            .text_color(palette.text_soft)
            .child(div().flex_1().min_w_0().truncate().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).child(title))
            .when(!to_upload.is_empty(), |header| {
                header.child(
                    Button::new("project-panel-upload")
                        .primary()
                        .label("Upload all")
                        .tooltip("Upload every listed file (asks first)")
                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(ProjectPanelEvent::UploadFiles(to_upload.clone())))),
                )
            })
            .when(mode.is_some(), |header| {
                header.child(small_icon_button("project-panel-leave-upload", "close", cx).tooltip("Back to all files").on_click(cx.listener(|this, _, _, cx| this.close_upload_list(cx))))
            })
            .when(mode.is_none() && has_root, |header| {
                header
                    .child(small_icon_button("project-panel-new-file", "file-add", cx).tooltip("New file").on_click(cx.listener(|this, _, window, cx| this.start_new_in_selected(false, window, cx))))
                    .child(small_icon_button("project-panel-new-folder", "folder-add", cx).tooltip("New folder").on_click(cx.listener(|this, _, window, cx| this.start_new_in_selected(true, window, cx))))
                    .child(small_icon_button("project-panel-refresh", "refresh", cx).tooltip("Refresh").on_click(cx.listener(|this, _, _, cx| this.refresh(cx))))
                    .child(small_icon_button("project-panel-collapse", "collapse", cx).tooltip("Collapse all folders").on_click(cx.listener(|this, _, _, cx| this.collapse_all(cx))))
            })
            .when(has_root, |header| header.child(self.render_more_menu(cx)))
    }

    pub(super) fn render_more_menu(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let linked = self.root.as_deref().is_some_and(|root| self.is_office_linked(root));
        let mode = self.upload_view.mode();
        small_icon_button("project-panel-more", "more", cx).tooltip("More file actions").dropdown_menu(move |mut menu, _, _| {
            let item = |label: &'static str, checked: bool, action: fn(&mut ProjectPanel, &mut Context<ProjectPanel>)| {
                let view = view.clone();
                PopupMenuItem::new(label).checked(checked).on_click(move |_, _, cx| view.update(cx, |panel, cx| action(panel, cx)))
            };
            if mode.is_none() {
                let (file_view, folder_view) = (view.clone(), view.clone());
                menu = menu
                    .item(PopupMenuItem::new("New file").on_click(move |_, window, cx| file_view.update(cx, |panel, cx| panel.start_new_in_selected(false, window, cx))))
                    .item(PopupMenuItem::new("New folder").on_click(move |_, window, cx| folder_view.update(cx, |panel, cx| panel.start_new_in_selected(true, window, cx))))
                    .item(item("Refresh", false, |panel, cx| panel.refresh(cx)))
                    .item(item("Reset panel width", false, |_, cx| cx.emit(ProjectPanelEvent::ResetPanelWidth)))
                    .separator();
            }
            if linked {
                let server_view = view.clone();
                menu = menu
                    .label("Server")
                    .item(PopupMenuItem::new("Browse the server").on_click(move |_, _, cx| {
                        server_view.update(cx, |panel, cx| {
                            if let Some(root) = panel.root.clone() {
                                cx.emit(ProjectPanelEvent::OpenServerBrowser(root));
                            }
                        })
                    }))
                    .item(item("Files queued by agents", mode == Some(UploadMode::Queued), |panel, cx| panel.toggle_upload_list(UploadMode::Queued, cx)))
                    .item(item("Compare whole project with server", mode == Some(UploadMode::ServerCompare), |panel, cx| panel.toggle_upload_list(UploadMode::ServerCompare, cx)))
                    .separator();
            }
            ui::picker_menu(
                menu.item(item("Scroll to top", false, |panel, cx| panel.scroll_to_end(false, cx)))
                    .item(item("Scroll to bottom", false, |panel, cx| panel.scroll_to_end(true, cx))),
            )
        })
    }

    pub fn collapse_all(&mut self, cx: &mut Context<Self>) {
        self.expanded.clear();
        self.reload(cx);
        self.scroll_to_end(false, cx);
    }

    pub(super) fn render_name(&self, entry: &Entry, cx: &App) -> AnyElement {
        let editing = self.pending.as_ref().filter(|pending| pending.row_path() == entry.path);
        if let Some(pending) = editing {
            return div().flex_1().min_w_0().child(Input::new(&pending.input).small().h(NAME_INPUT_HEIGHT)).into_any_element();
        }
        let theme = cx.theme();
        let color = self.git.get(&entry.path).map(|kind| match kind {
            GitKind::Added => theme.success,
            GitKind::Modified => theme.warning,
            GitKind::Deleted => theme.danger,
        });
        div().flex_1().min_w_0().truncate().when_some(color, |name, color| name.text_color(color)).child(name_of(&entry.path)).into_any_element()
    }

    pub(super) fn render_row(&self, index: usize, entry: &Entry, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let palette = theme::palette(cx);
        let selected = self.is_row_selected(&entry.path);
        let open = entry.is_dir && self.expanded.contains(&entry.path);
        let icons = row_icons(entry, open, cx);
        let target = MenuTarget { path: entry.path.clone(), is_dir: entry.is_dir, is_root: false };
        let right_clicked = entry.path.clone();
        let drop_path = entry.path.clone();
        let drop_is_dir = entry.is_dir;
        let dragged = self.paths_for_drag(&entry.path);
        let view = cx.entity();
        let name = self.render_name(entry, cx);
        h_flex()
            .id(("project-row", index))
            .h(TREE_ROW_HEIGHT)
            .w_full()
            .pl(ROW_PADDING + INDENT * entry.depth as f32)
            .pr(ROW_PADDING)
            .gap(ROW_GAP)
            .items_center()
            .rounded(ui::kit::tokens::radius_lg())
            .cursor_pointer()
            .text_size(ui::synara::ui_size(cx))
            .text_color(palette.text_soft)
            .when(entry.ignored, |row| row.opacity(IGNORED_ROW_OPACITY))
            .when(selected, |row| row.bg(palette.active).text_color(palette.text).font_weight(FontWeight::MEDIUM))
            .when(!selected, |row| row.hover(move |style| style.bg(palette.hover)))
            .children(icons)
            .child(name)
            .probe(format!("tree-row:{}", entry.path.to_string_lossy()), "row", name_of(&entry.path))
            .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
            .when(drop_is_dir, |row| row.drag_over::<DraggedPaths>(|style, _, _, cx| style.bg(cx.theme().drop_target)))
            .on_drop(cx.listener(move |this, dragged: &DraggedPaths, _, cx| this.drop_dragged(dragged, &drop_path, drop_is_dir, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| {
                    this.select_for_context_menu(right_clicked.clone());
                    cx.notify();
                }),
            )
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| this.select_row_with_modifiers(index, event.modifiers(), window, cx)))
            .context_menu(move |popup, _, cx| menu::build(popup, &view, &target, cx))
    }

    pub(super) fn render_rows(&mut self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if self.upload_view != UploadView::Off {
            return self.render_upload_rows(range, cx);
        }
        range
            .filter_map(|index| self.entries.get(index).cloned().map(|entry| (index, entry)))
            .map(|(index, entry)| self.render_row(index, &entry, cx).into_any_element())
            .collect()
    }

    /// The same menu a file row shows, for callers outside the tree (editor tabs). Server items arrive as `ProjectPanelEvent`s.
    pub fn file_menu(popup: gpui_kit::component::menu::PopupMenu, panel: &Entity<Self>, path: PathBuf, cx: &App) -> gpui_kit::component::menu::PopupMenu {
        menu::build(popup, panel, &MenuTarget { path, is_dir: false, is_root: false }, cx)
    }

    pub(super) fn scroll_to_end(&mut self, bottom: bool, cx: &mut Context<Self>) {
        let index = if bottom { self.row_count().saturating_sub(1) } else { 0 };
        self.scroll.scroll_to_item(index, if bottom { ScrollStrategy::Bottom } else { ScrollStrategy::Top });
        cx.notify();
    }

    pub(super) fn render_body(&self, root: PathBuf, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let target = MenuTarget { path: root.clone(), is_dir: true, is_root: true };
        let loading = self.upload_view == UploadView::Off && self.entries.is_empty() && self.reload_task.is_some();
        let content: AnyElement = if loading {
            self.render_tree_skeleton(cx)
        } else {
            let list = div()
                .size_full()
                .px(LIST_PADDING)
                .pb(LIST_PADDING)
                .child(uniform_list("project-rows", self.row_count(), cx.processor(|this, range, _, cx| this.render_rows(range, cx))).track_scroll(&self.scroll).size_full());
            if self.upload_view == UploadView::Off {
                let animation_id = ElementId::Name(format!("project-rows-enter:{}", root.display()).into());
                ui::motion::pane_enter(list, animation_id)
            } else {
                list.into_any_element()
            }
        };
        div()
            .id("project-body")
            .relative()
            .flex_1()
            .min_h_0()
            .child(content)
            .vertical_scrollbar(&self.scroll)
            .context_menu(move |popup, _, cx| menu::build(popup, &view, &target, cx))
    }

    fn render_tree_skeleton(&self, cx: &App) -> AnyElement {
        v_flex()
            .px(LIST_PADDING)
            .children((0..SKELETON_ROWS).map(|index| {
                let depth = index % 3;
                h_flex()
                    .h(TREE_ROW_HEIGHT)
                    .w_full()
                    .pl(ROW_PADDING + INDENT * depth as f32)
                    .pr(ROW_PADDING)
                    .gap(ROW_GAP)
                    .items_center()
                    .child(ui::kit::skeleton::skeleton(
                        format!("project-row-skeleton-icon-{index}"),
                        ui::kit::tokens::ICON_14,
                        ui::kit::tokens::ICON_14,
                        cx,
                    ))
                    .child(ui::kit::skeleton::skeleton(
                        format!("project-row-skeleton-name-{index}"),
                        px(140. + depth as f32 * 24.),
                        ui::kit::tokens::ICON_12,
                        cx,
                    ))
                    .into_any_element()
            }))
            .into_any_element()
    }
}

/// The icons before a row's name. Folders show a chevron, files a plain file icon; a picked icon theme draws its own.
fn row_icons(entry: &Entry, open: bool, cx: &App) -> Vec<AnyElement> {
    let name = name_of(&entry.path);
    if entry.is_dir {
        let chevron = themed_chevron(open, cx).unwrap_or_else(|| plain_icon(if open { "chevron-down" } else { "chevron-right" }, cx));
        return std::iter::once(chevron).chain(themed_folder_icon(&name, open, cx)).collect();
    }
    let themed = themed_file_icon(&name, cx);
    if let Some(icon) = themed {
        // Under an icon theme folders have a chevron and an icon, so file icons stay under the folder icons.
        return vec![div().size(ui::kit::tokens::ICON).flex_none().into_any_element(), icon];
    }
    if seti_chosen(cx) {
        return vec![file_glyph(&icon_for_file(&name)).into_any_element()];
    }
    vec![plain_icon("file-code", cx)]
}

fn plain_icon(name: &'static str, cx: &App) -> AnyElement {
    ui::mirai_icon(name).text_color(theme::palette(cx).text_muted).into_any_element()
}

fn file_glyph(icon: &FileIcon) -> impl IntoElement + use<> {
    div()
        .w(px(16.))
        .h(px(16.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .font_family("seti")
        .text_size(px(21.))
        .line_height(px(16.))
        .text_color(rgb(icon.color))
        .child(icon.glyph.to_string())
}

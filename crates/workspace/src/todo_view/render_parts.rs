use super::*;
use crate::settings_kit::{CONTROL_HEIGHT, segment, segment_track};
use ui::kit::shell::icon_button::held_icon_button;

impl TodoView {
    pub(super) fn render_project_picker(&self, compact: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let choices = self.project_choices();
        let current = self.folder.clone();
        let label = if current.is_empty() { "Choose project".to_string() } else { folder_name(&current) };
        let button = Button::new("todo-project").ghost().label(label).dropdown_caret(true).tooltip("Project");
        div().flex_none().max_w(if compact { px(130.) } else { px(220.) }).child(button.dropdown_menu(move |mut menu, _, _| {
            for (folder, name) in &choices {
                let (view, folder) = (view.clone(), folder.clone());
                menu = menu.item(PopupMenuItem::new(name.clone()).checked(folder == current).on_click(move |_, _, cx| view.update(cx, |this, cx| this.set_project(folder.clone(), cx))));
            }
            ui::picker_menu(menu)
        }))
    }

    pub(super) fn render_tabs(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tab_button = |id: &'static str, label: &'static str, tab: Tab, cx: &mut Context<Self>| {
            segment(id, self.tab == tab, cx).child(label).on_click(cx.listener(move |this, _, _, cx| {
                this.tab = tab;
                cx.notify();
            }))
        };
        segment_track(cx).child(tab_button("todo-tab-issues", "Issues", Tab::Issues, cx)).child(tab_button("todo-tab-notes", "Notes", Tab::Notes, cx))
    }

    pub(super) fn render_filter_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let filter = self.filter.clone();
        let labels = self.store.labels();
        let active = !(filter.status.is_none() && filter.priority.is_none() && filter.label.is_none());
        let button = held_icon_button("todo-filter", "filter", active, cx).tooltip("Filter");
        button.dropdown_menu(move |menu, _, _| {
            let mut menu = ui::picker_menu(menu).label("Status");
            for status in Status::ALL {
                let view = view.clone();
                let on = filter.status == Some(status);
                menu = menu.item(PopupMenuItem::new(status.label()).checked(on).on_click(move |_, _, cx| view.update(cx, |this, cx| this.set_status_filter(if on { None } else { Some(status) }, cx))));
            }
            menu = menu.separator().label("Priority");
            for priority in Priority::ALL {
                let view = view.clone();
                let on = filter.priority == Some(priority);
                menu = menu.item(PopupMenuItem::new(priority.label()).checked(on).on_click(move |_, _, cx| view.update(cx, |this, cx| this.set_priority_filter(if on { None } else { Some(priority) }, cx))));
            }
            if !labels.is_empty() {
                menu = menu.separator().label("Label");
                for label in &labels {
                    let (view, name) = (view.clone(), label.clone());
                    let on = filter.label.as_deref() == Some(label.as_str());
                    menu = menu.item(PopupMenuItem::new(label.clone()).checked(on).on_click(move |_, _, cx| view.update(cx, |this, cx| this.set_label_filter(if on { None } else { Some(name.clone()) }, cx))));
                }
            }
            if active {
                let view = view.clone();
                menu = menu.separator().item(PopupMenuItem::new("Clear filters").on_click(move |_, window, cx| view.update(cx, |this, cx| this.clear_filters(window, cx))));
            }
            menu
        })
    }

    pub(super) fn set_status_filter(&mut self, status: Option<Status>, cx: &mut Context<Self>) {
        self.filter.status = status;
        cx.notify();
    }

    pub(super) fn set_priority_filter(&mut self, priority: Option<Priority>, cx: &mut Context<Self>) {
        self.filter.priority = priority;
        cx.notify();
    }

    pub(super) fn set_label_filter(&mut self, label: Option<String>, cx: &mut Context<Self>) {
        self.filter.label = label;
        cx.notify();
    }

    pub(crate) fn clear_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filter = Filter::default();
        self.search.update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    pub(super) fn render_top_bar(&self, compact: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let new_button = Button::new("todo-new").primary().small().h(CONTROL_HEIGHT).icon(ui::mirai_icon("plus").size(tokens::ICON_16)).tooltip("New (C)").on_click(cx.listener(|this, _, window, cx| {
            if this.tab == Tab::Notes { this.new_note(window, cx) } else { this.focus_quick_add(window, cx) }
        }));
        let new_button = if compact { new_button } else { new_button.label("New") };
        let issues = self.tab == Tab::Issues;
        h_flex()
            .flex_none()
            .gap_2()
            .px_3()
            .h(px(44.))
            .items_center()
            .border_b_1()
            .border_color(::theme::palette(cx).line)
            .child(self.render_project_picker(compact, cx))
            .child(self.render_tabs(cx))
            .child(div().flex_1().min_w_0())
            .when(issues, |bar| bar.child(self.render_filter_button(cx)))
            .child(div().flex_none().w(if compact { px(110.) } else { px(180.) }).child(Input::new(&self.search).cleanable(true).prefix(ui::mirai_icon("search").size(tokens::ICON_14))))
            .child(new_button)
    }

    pub(super) fn render_notice(&self, cx: &mut Context<Self>) -> Option<Div> {
        let message = self.message.clone()?;
        Some(div().px_3().py_1().text_size(tokens::text_ui_sm(cx)).text_color(::theme::palette(cx).text_muted).child(message))
    }
}

//! Live: the full feed of what agents read and change, newest first. A band of counts for the last
//! hour (re-reads are what the brain is meant to save), the files agents keep going back to, the agents
//! at work with a filter, and every action grouped by minute. A row opens the file in Atlas.

use std::collections::HashMap;

use super::palette;
use super::*;

const AGENT_COLUMN: Pixels = px(240.);
const HOUR_MILLIS: i64 = 60 * 60 * 1000;
const HOT_MILLIS: i64 = 15 * 60 * 1000;

struct AgentSummary {
    name: String,
    reads: u32,
    rereads: u32,
    edits: u32,
    last: i64,
}

impl BrainView {
    fn toggle_agent(&mut self, agent: Option<String>, cx: &mut Context<Self>) {
        self.agent_filter = if self.agent_filter == agent { None } else { agent };
        cx.notify();
    }

    pub(super) fn render_live(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let now = now_millis();
        v_flex()
            .flex_1()
            .min_h_0()
            .child(self.render_live_stats(now, cx))
            .child(self.render_hot(now, cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .border_t_1()
                    .border_color(theme.border)
                    .child(self.render_agents(now, cx))
                    .child(self.render_feed(now, cx)),
            )
    }

    fn render_live_stats(&self, now: i64, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let (mut reads, mut rereads, mut edits) = (0u32, 0u32, 0u32);
        let mut agents: Vec<&str> = Vec::new();
        for event in self.live.iter().filter(|event| now - event.time < HOUR_MILLIS) {
            match event.kind.as_str() {
                "read" => reads += 1,
                "reread" => rereads += 1,
                "edit" => edits += 1,
                _ => {}
            }
            if !agents.contains(&event.agent.as_str()) {
                agents.push(event.agent.as_str());
            }
        }
        let looks = reads + rereads;
        let reread_note = if looks == 0 { "no reads yet".to_string() } else { format!("{}% of all reads", rereads * 100 / looks) };
        let card = |label: &'static str, value: String, note: String, accent: Hsla| {
            v_flex()
                .flex_1()
                .min_w_0()
                .px_3()
                .py_2()
                .gap_0p5()
                .rounded(ui::kit::tokens::radius_2xl())
                .border_1()
                .border_color(theme.border)
                .bg(theme.sidebar)
                .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child(label))
                .child(div().text_2xl().font_weight(FontWeight::MEDIUM).text_color(accent).child(value))
                .child(div().text_size(ui::kit::tokens::text_ui_sm(cx)).truncate().text_color(theme.muted_foreground).child(note))
        };
        h_flex()
            .flex_none()
            .p_3()
            .gap_3()
            .child(card("Reads, last hour", reads.to_string(), "first look at a file".into(), theme.foreground))
            .child(card("Re-reads, last hour", rereads.to_string(), reread_note, if rereads > 0 { theme.warning } else { theme.foreground }))
            .child(card("Edits, last hour", edits.to_string(), "changes agents made".into(), theme.ring))
            .child(card("Agents at work", agents.len().to_string(), "in the last hour".into(), theme.foreground))
    }

    /// Files touched most in the last 15 minutes, as chips.
    fn render_hot(&self, now: i64, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let mut counts: Vec<(&str, u32)> = Vec::new();
        for event in self.live.iter().filter(|event| now - event.time < HOT_MILLIS) {
            match counts.iter_mut().find(|(path, _)| *path == event.path) {
                Some((_, count)) => *count += 1,
                None => counts.push((event.path.as_str(), 1)),
            }
        }
        counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        counts.truncate(8);
        let mut row = h_flex().flex_none().px_3().pb_3().gap_1p5().items_center().flex_wrap().text_size(ui::kit::tokens::text_ui_sm(cx)).child(div().flex_none().mr_1().text_color(theme.muted_foreground).child("Busy in the last 15 min"));
        if counts.is_empty() {
            return row.child(div().text_color(theme.muted_foreground).child("nothing yet"));
        }
        for (index, (path, count)) in counts.into_iter().enumerate() {
            let name = path.rsplit('/').next().unwrap_or(path).to_string();
            let path = path.to_string();
            let lang = self.files.iter().find(|file| file.path == path).map_or("other", |file| file.lang.as_str());
            row = row.child(
                h_flex()
                    .id(("brain-hot", index))
                    .flex_none()
                    .gap_1()
                    .items_center()
                    .px_2()
                    .h(px(22.))
                    .rounded_full()
                    .border_1()
                    .border_color(theme.border)
                    .cursor_pointer()
                    .hover(|style| style.bg(theme.foreground.opacity(0.05)))
                    .child(div().size(px(7.)).rounded_full().bg(palette::kind_color(lang)))
                    .child(div().text_color(theme.foreground).child(name))
                    .child(div().text_color(theme.muted_foreground).child(format!("\u{d7}{count}")))
                    .tooltip({
                        let path = path.clone();
                        move |window, cx| gpui_kit::component::tooltip::Tooltip::new(path.clone()).build(window, cx)
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.reveal(path.clone(), cx))),
            );
        }
        row
    }

    fn render_agents(&self, now: i64, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let mut by_name: HashMap<&str, AgentSummary> = HashMap::new();
        for event in &self.live {
            let summary = by_name.entry(event.agent.as_str()).or_insert_with(|| AgentSummary { name: event.agent.clone(), reads: 0, rereads: 0, edits: 0, last: 0 });
            match event.kind.as_str() {
                "read" => summary.reads += 1,
                "reread" => summary.rereads += 1,
                "edit" => summary.edits += 1,
                _ => {}
            }
            summary.last = summary.last.max(event.time);
        }
        let mut agents: Vec<AgentSummary> = by_name.into_values().collect();
        agents.sort_by(|a, b| b.last.cmp(&a.last).then_with(|| a.name.cmp(&b.name)));
        let mut column = v_flex().id("brain-agents").flex_none().w(AGENT_COLUMN).h_full().overflow_y_scroll().border_r_1().border_color(theme.border).bg(theme.sidebar).pb_2();
        column = column.child(
            h_flex().h(px(28.)).mt_1().px_3().items_center().text_size(ui::kit::tokens::text_ui_sm(cx)).font_weight(FontWeight::MEDIUM).text_color(theme.muted_foreground).child("AGENTS"),
        );
        let all_selected = self.agent_filter.is_none();
        column = column.child(
            h_flex()
                .id("brain-agent-all")
                .h(px(28.))
                .px_3()
                .gap_2()
                .items_center()
                .text_size(ui::kit::tokens::text_ui_sm(cx))
                .cursor_pointer()
                .when(all_selected, |row| row.bg(theme.foreground.opacity(0.06)))
                .hover(|style| style.bg(theme.foreground.opacity(0.05)))
                .child(div().flex_1().text_color(theme.foreground).when(all_selected, |label| label.font_weight(FontWeight::MEDIUM)).child("All agents"))
                .child(div().text_color(theme.muted_foreground).child(self.live.len().to_string()))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_agent(None, cx))),
        );
        if agents.is_empty() {
            column = column.child(div().px_3().py_1().text_size(ui::kit::tokens::text_ui_sm(cx)).text_color(theme.muted_foreground).child("No agent has used the brain's files yet."));
        }
        for (index, agent) in agents.into_iter().enumerate() {
            let selected = self.agent_filter.as_deref() == Some(agent.name.as_str());
            let name = agent.name.clone();
            let counts = format!("{} reads \u{b7} {} again \u{b7} {} edits", agent.reads, agent.rereads, agent.edits);
            column = column.child(
                v_flex()
                    .id(("brain-agent", index))
                    .px_3()
                    .py_1p5()
                    .gap_0p5()
                    .cursor_pointer()
                    .when(selected, |row| row.bg(theme.foreground.opacity(0.06)))
                    .hover(|style| style.bg(theme.foreground.opacity(0.05)))
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .text_size(ui::kit::tokens::text_ui_sm(cx))
                            .child(div().flex_none().size(px(8.)).rounded_full().bg(palette::agent_color(&agent.name)))
                            .child(div().flex_1().min_w_0().truncate().text_color(theme.foreground).when(selected, |label| label.font_weight(FontWeight::MEDIUM)).child(agent.name.clone()))
                            .child(div().flex_none().text_color(theme.muted_foreground).child(age(now - agent.last))),
                    )
                    .child(div().pl(px(16.)).text_size(ui::kit::tokens::text_ui_sm(cx)).truncate().text_color(theme.muted_foreground).child(counts))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_agent(Some(name.clone()), cx))),
            );
        }
        column
    }

    fn render_feed(&self, now: i64, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme().clone();
        let mut feed = v_flex().id("brain-feed").flex_1().min_w_0().h_full().overflow_y_scroll().pb_3();
        let events: Vec<&LiveEvent> = self.live.iter().filter(|event| self.agent_filter.as_deref().is_none_or(|agent| agent == event.agent)).collect();
        if events.is_empty() {
            let text = if self.agent_filter.is_some() { "This agent has no actions in the feed." } else { "Agents' reads and edits show here as they happen. Start a thread and ask an agent to work on the project." };
            return feed.child(v_flex().size_full().items_center().justify_center().p_6().child(div().max_w(px(380.)).text_size(ui::kit::tokens::text_ui_sm(cx)).text_center().text_color(theme.muted_foreground).child(text)));
        }
        let mut last_minute = String::new();
        for (index, event) in events.into_iter().enumerate() {
            let minute = clock(event.time);
            if minute != last_minute {
                let label = if now - event.time < 60_000 { format!("{minute} \u{b7} just now") } else { format!("{minute} \u{b7} {}", age(now - event.time)) };
                feed = feed.child(
                    h_flex()
                        .h(px(26.))
                        .mt_1()
                        .px_3()
                        .gap_2()
                        .items_center()
                        .text_size(ui::kit::tokens::text_ui_sm(cx))
                        .text_color(theme.muted_foreground)
                        .child(div().flex_none().font_family(theme::CODE_FONT).child(label))
                        .child(div().flex_1().h(px(1.)).bg(theme.border)),
                );
                last_minute = minute;
            }
            let path = event.path.clone();
            let name = path.rsplit('/').next().unwrap_or(&path).to_string();
            let folder = super::layout::folder_of(&path);
            let (kind_color, tint) = match event.kind.as_str() {
                "edit" => (theme.ring, None),
                "reread" => (theme.warning, Some(theme.warning.opacity(0.07))),
                _ => (theme.muted_foreground, None),
            };
            feed = feed.child(
                h_flex()
                    .id(("brain-feed-row", index))
                    .h(px(28.))
                    .px_3()
                    .gap_3()
                    .items_center()
                    .text_size(ui::kit::tokens::text_ui_sm(cx))
                    .cursor_pointer()
                    .when_some(tint, |row, tint| row.bg(tint))
                    .hover(|style| style.bg(theme.foreground.opacity(0.05)))
                    .child(
                        h_flex()
                            .flex_none()
                            .w(px(150.))
                            .gap_1p5()
                            .items_center()
                            .child(div().flex_none().size(px(7.)).rounded_full().bg(palette::agent_color(&event.agent)))
                            .child(div().min_w_0().truncate().text_color(theme.foreground).child(event.agent.clone())),
                    )
                    .child(
                        div()
                            .flex_none()
                            .w(px(64.))
                            .child(div().px_1p5().rounded(ui::kit::tokens::radius_md()).bg(kind_color.opacity(0.14)).text_color(kind_color).text_center().child(kind_label(&event.kind))),
                    )
                    .child(div().flex_none().max_w(px(260.)).truncate().font_weight(FontWeight::MEDIUM).text_color(theme.foreground).child(name))
                    .child(div().flex_1().min_w_0().truncate().text_color(theme.muted_foreground).child(folder))
                    .on_click(cx.listener(move |this, _, _, cx| this.reveal(path.clone(), cx))),
            );
        }
        feed
    }
}

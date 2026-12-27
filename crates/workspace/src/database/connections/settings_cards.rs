//! Settings → Databases: the figure cards and a card per saved connection.

use ui::kit::accounts::figure_card;
use crate::database::prelude::*;
use crate::settings_kit::CONTROL_HEIGHT;
use crate::settings_cards::{CardFacts, card_grid, item_card, test_state};
use crate::settings_list::plural_projects;

fn connection_sub(connection: &MysqlConnection, connectors: &[(String, String)]) -> String {
    match connection.method {
        MysqlMethod::Direct => format!("{}@{}:{}", connection.user, connection.host, connection.port),
        MysqlMethod::Pipe => format!("{} · pipe {}", connection.user, connection.socket),
        MysqlMethod::SshExec => {
            let connector = connectors.iter().find(|(id, _)| *id == connection.connector_id).map(|(_, name)| name.as_str()).unwrap_or("no connector");
            format!("{} · via {connector}", connection.user)
        }
    }
}

fn access_word(connection: &MysqlConnection) -> &'static str {
    match connection.kind {
        MysqlKind::Live => "read-only",
        MysqlKind::Local => "read and write",
    }
}

fn connection_facts(connection: &MysqlConnection, connectors: &[(String, String)], used: &[String]) -> CardFacts {
    let (state, state_tone) = test_state(&database_test_key(&connection.id));
    let mut lines = vec![("engine", "MySQL".to_string()), ("connect by", method_label(&connection.method).to_string()), ("access", access_word(connection).to_string())];
    if !connection.default_database.is_empty() {
        lines.push(("database", connection.default_database.clone()));
    }
    CardFacts { name: connection.name.clone(), sub: connection_sub(connection, connectors), state, state_tone, lines, note: settings_list::used_by_text(used) }
}

pub(super) fn database_figures(connections: &[MysqlConnection], links: &[office::ProjectLink], cx: &App) -> Div {
    let read_only = connections.iter().filter(|connection| connection.kind == MysqlKind::Live).count();
    let linked = links.iter().filter(|link| !link.mysql_connection.is_empty()).count();
    h_flex()
        .w_full()
        .flex_wrap()
        .items_stretch()
        .gap_3()
        .child(figure_card(connections.len().to_string(), "connections", None, "saved on this PC".into(), cx))
        .child(figure_card(read_only.to_string(), "read-only", None, "remote, cannot change data".into(), cx))
        .child(figure_card(linked.to_string(), "projects linked", None, plural_projects(linked) + " use a database", cx))
}

impl MiraiWindow {
    pub(super) fn render_database_cards(&mut self, connections: &[MysqlConnection], links: &[office::ProjectLink], cx: &mut Context<Self>) -> Div {
        let projects = self.project_choices();
        let connectors: Vec<(String, String)> = office::connection::connectors().into_iter().map(|connector| (connector.id, connector.name)).collect();
        let cards: Vec<AnyElement> = connections
            .iter()
            .enumerate()
            .map(|(position, connection)| {
                let used = used_by_names(links, &projects, &connection.id);
                self.render_database_card(position, connection, &connectors, &used, cx)
            })
            .collect();
        card_grid(cards)
    }

    fn render_database_card(&mut self, position: usize, connection: &MysqlConnection, connectors: &[(String, String)], used: &[String], cx: &mut Context<Self>) -> AnyElement {
        let (edit, test, assign, delete) = (connection.clone(), connection.clone(), connection.clone(), connection.clone());
        let used_count = used.len();
        let actions = h_flex()
            .gap_1()
            .items_center()
            .child(Button::new(("mysql-edit", position)).outline().h(CONTROL_HEIGHT).label("Edit").on_click(cx.listener(move |this, _, window, cx| {
                this.mysql.fill(&edit, window, cx);
                cx.notify();
            })))
            .child(Button::new(("mysql-test-saved", position)).outline().h(CONTROL_HEIGHT).label("Test").on_click(cx.listener(move |this, _, _, cx| this.test_saved_database(test.clone(), cx))))
            .child(Button::new(("mysql-assign", position)).outline().h(CONTROL_HEIGHT).icon(ui::mirai_icon("link")).label("Assign…").on_click(cx.listener(move |this, _, window, cx| this.assign_database(assign.clone(), window, cx))))
            .child(
                Button::new(("mysql-remove", position))
                    .ghost()
                    .with_size(CONTROL_HEIGHT)
                    .icon(ui::mirai_icon("trash"))
                    .tooltip("Remove this database")
                    .on_click(cx.listener(move |this, _, window, cx| this.confirm_delete_database(delete.clone(), used_count, window, cx))),
            );
        item_card(connection_facts(connection, connectors, used), actions, cx)
    }
}

fn used_by_names(links: &[office::ProjectLink], projects: &[(String, String)], connection_id: &str) -> Vec<String> {
    links
        .iter()
        .filter(|link| link.mysql_connection == connection_id)
        .map(|link| {
            let known = projects.iter().find(|(folder, _)| settings_list::same_folder(folder, &link.local_root)).map(|(_, name)| name.clone()).filter(|name| !name.is_empty());
            known.unwrap_or_else(|| if link.name.is_empty() { link.local_root.clone() } else { link.name.clone() })
        })
        .collect()
}

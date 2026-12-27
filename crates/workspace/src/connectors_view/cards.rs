//! Settings → Servers page: header, figure cards, a card per server, and the import rows.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Sizable as _, v_flex};
use gpui_kit::*;
use office::Connector;
use ui::kit::settings::{settings_card, settings_page_header, settings_row, settings_section};

use super::{login_summary, project_names_where, test_key};
use crate::MiraiWindow;
use crate::settings_kit::{CONTROL_HEIGHT, empty_list};
use ui::kit::accounts::figure_card;
use crate::settings_cards::{CardFacts, card_grid, item_card, test_state};
use crate::settings_list::{Health, health_of, plural_projects, used_by_text};

fn login_word(connector: &Connector) -> String {
    login_summary(connector).rsplit(" · ").next().unwrap_or_default().to_string()
}

fn server_facts(connector: &Connector, used: &[String]) -> CardFacts {
    let (state, state_tone) = test_state(&test_key(&connector.id));
    let protocol = office::connection::effective_protocol(&connector.protocol).to_uppercase();
    CardFacts {
        name: connector.name.clone(),
        sub: format!("{}@{}:{}", connector.user, connector.host, connector.port),
        state,
        state_tone,
        lines: vec![("protocol", protocol), ("login with", login_word(connector))],
        note: used_by_text(used),
    }
}

impl MiraiWindow {
    /// Settings → Servers.
    pub(crate) fn render_connectors_page(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let connectors = office::connection::connectors();
        let links = office::connection::links();
        let projects = self.project_choices();
        let figures = server_figures(&connectors, &links, cx);
        let cards: Vec<AnyElement> = connectors
            .iter()
            .enumerate()
            .map(|(index, connector)| {
                let used = project_names_where(&links, &projects, |link| link.connector_id == connector.id);
                self.render_server_card(index, connector, &used, cx)
            })
            .collect();
        let list: AnyElement = if cards.is_empty() {
            let add_first = Button::new("connector-first").outline().h(CONTROL_HEIGHT).label("Add server").on_click(cx.listener(|this, _, window, cx| this.open_connector_sheet(Connector::default(), window, cx)));
            empty_list("server", "No servers yet. Add one, or import from ~/.ssh/config below.", Some(add_first.into_any_element()), cx).into_any_element()
        } else {
            card_grid(cards).into_any_element()
        };
        let add_server = Button::new("connector-new").primary().h(CONTROL_HEIGHT).label("Add server").icon(ui::mirai_icon("plus")).on_click(cx.listener(|this, _, window, cx| this.open_connector_sheet(Connector::default(), window, cx)));
        let import_ssh = Button::new("import-ssh-config").outline().h(CONTROL_HEIGHT).label("Import").on_click(cx.listener(|this, _, _, cx| this.import_ssh_config(cx)));
        let import_sftp = Button::new("import-vscode-sftp").outline().h(CONTROL_HEIGHT).label("Import").on_click(cx.listener(|this, _, _, cx| this.import_vscode_sftp(cx)));
        let quick_add = settings_card(
            vec![
                settings_row("Import from ~/.ssh/config", "Adds each Host as an SSH server. Servers you already have are skipped.", import_ssh, cx).into_any_element(),
                settings_row("Import from VS Code SFTP", "Reads .vscode/sftp.json in every known project.", import_sftp, cx).into_any_element(),
            ],
            cx,
        );
        v_flex()
            .gap_6()
            .child(settings_page_header("Servers", "Servers Mirai can reach. Each project uses one.", add_server, cx))
            .child(figures)
            .child(settings_section("Your servers", "", list, cx))
            .child(settings_section("Quick add", "", quick_add, cx))
    }

    fn render_server_card(&mut self, index: usize, connector: &Connector, used: &[String], cx: &mut Context<Self>) -> AnyElement {
        let (edit, assign, delete, menu_connector) = (connector.clone(), connector.clone(), connector.clone(), connector.clone());
        let used_count = used.len();
        let actions = h_flex_actions()
            .child(Button::new(("server-edit", index)).outline().h(CONTROL_HEIGHT).label("Edit").on_click(cx.listener(move |this, _, window, cx| this.open_connector_sheet(edit.clone(), window, cx))))
            .child(Button::new(("server-assign", index)).outline().h(CONTROL_HEIGHT).icon(ui::mirai_icon("link")).label("Assign…").on_click(cx.listener(move |this, _, window, cx| this.assign_server(assign.clone(), window, cx))))
            .child(
                Button::new(("server-remove", index))
                    .ghost()
                    .with_size(CONTROL_HEIGHT)
                    .icon(ui::mirai_icon("trash"))
                    .tooltip("Remove this server")
                    .on_click(cx.listener(move |this, _, window, cx| this.confirm_delete_server(delete.clone(), used_count, window, cx))),
            )
            .child(self.server_menu(index, menu_connector, used_count, cx));
        item_card(server_facts(connector, used), actions, cx)
    }
}

fn h_flex_actions() -> Div {
    gpui_kit::component::h_flex().gap_1().items_center()
}

fn server_figures(connectors: &[Connector], links: &[office::ProjectLink], cx: &App) -> Div {
    let connected = connectors.iter().filter(|connector| health_of(&test_key(&connector.id)) == Health::Connected).count();
    let linked = links.iter().filter(|link| !link.connector_id.is_empty()).count();
    gpui_kit::component::h_flex()
        .w_full()
        .flex_wrap()
        .items_stretch()
        .gap_3()
        .child(figure_card(connectors.len().to_string(), "servers", None, "saved on this PC".into(), cx))
        .child(figure_card(connected.to_string(), "connected", None, "passed the last test".into(), cx))
        .child(figure_card(linked.to_string(), "projects linked", None, plural_projects(linked) + " use a server", cx))
}

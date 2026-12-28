//! Settings → Servers: the servers Mirai can reach (SSH, SFTP or FTP), one row each with status and the
//! projects that use it. A server opens in a sheet to edit, test or delete. Projects pick a server in
//! Settings → Projects, or here with Assign….

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::sheet::Sheet;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use office::{Connection, Connector};
use ui::kit::settings::{settings_card, settings_row, settings_section};

use crate::MiraiWindow;
use crate::settings_kit::{CONTROL_HEIGHT, segment, segment_track};
use crate::settings_list::{self, AssignPick, plural_projects, remember_test, same_folder};

const SHEET_WIDTH: Pixels = px(520.);
const PROTOCOLS: &[(&str, &str)] = &[("ssh", "SSH"), ("sftp", "SFTP"), ("ftp", "FTP")];
const LOGINS: &[(&str, &str)] = &[("key", "Key"), ("password", "Password")];

fn test_key(connector_id: &str) -> String {
    format!("server:{connector_id}")
}

/// The connector open in the sheet.
pub(crate) struct ConnectorForm {
    /// Saved connector being edited; None = a new one.
    editing: Option<String>,
    name: Entity<InputState>,
    host: Entity<InputState>,
    port: Entity<InputState>,
    user: Entity<InputState>,
    key: Entity<InputState>,
    notes: Entity<InputState>,
    password: Entity<InputState>,
    protocol: String,
    auth: String,
    /// A password for this connector is already in secrets.db.
    password_saved: bool,
    /// Result of the last Test, Save or Delete: (ok, text).
    result: Option<(bool, String)>,
    busy: bool,
}

impl ConnectorForm {
    pub fn new(window: &mut Window, cx: &mut App) -> Self {
        let input = |placeholder: &'static str, window: &mut Window, cx: &mut App| cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        Self {
            editing: None,
            name: input("prod-web", window, cx),
            host: input("203.0.113.10", window, cx),
            port: input("22", window, cx),
            user: input("deploy", window, cx),
            key: input("~/.ssh/id_ed25519", window, cx),
            notes: input("Optional", window, cx),
            password: cx.new(|cx| InputState::new(window, cx).placeholder("Saved encrypted on this PC").masked(true)),
            protocol: "sftp".into(),
            auth: "password".into(),
            password_saved: false,
            result: None,
            busy: false,
        }
    }

    fn fill(&mut self, connector: &Connector, window: &mut Window, cx: &mut App) {
        self.editing = (!connector.id.is_empty()).then(|| connector.id.clone());
        let port = if connector.id.is_empty() { String::new() } else { connector.port.to_string() };
        for (input, value) in [
            (&self.name, connector.name.clone()),
            (&self.host, connector.host.clone()),
            (&self.port, port),
            (&self.user, connector.user.clone()),
            (&self.key, connector.key_path.clone()),
            (&self.notes, connector.notes.clone()),
            (&self.password, String::new()),
        ] {
            input.update(cx, |input, cx| input.set_value(value, window, cx));
        }
        self.protocol = if connector.id.is_empty() { "sftp".into() } else { office::connection::effective_protocol(&connector.protocol).into() };
        self.auth = if connector.id.is_empty() { "password".into() } else { office::connection::effective_auth(&connector.auth).into() };
        self.password_saved = !connector.id.is_empty() && office::secrets::connector_has_password(&connector.id);
        self.result = None;
        self.busy = false;
    }

    fn read(&self, cx: &App) -> Connector {
        let value = |input: &Entity<InputState>| input.read(cx).value().trim().to_string();
        let default_port = if self.protocol == "ftp" { 21 } else { 22 };
        Connector {
            id: self.editing.clone().unwrap_or_default(),
            name: value(&self.name),
            host: value(&self.host),
            port: value(&self.port).parse().unwrap_or(default_port),
            user: value(&self.user),
            key_path: crate::ssh_import::expand_home(&value(&self.key)),
            protocol: self.protocol.clone(),
            auth: self.auth.clone(),
            notes: value(&self.notes),
        }
    }

    fn uses_password(&self) -> bool {
        self.protocol == "ftp" || self.auth == "password"
    }

    /// Writes a typed password to secrets.db for this connector, then clears the field.
    fn save_typed_password(&mut self, connector_id: &str, window: &mut Window, cx: &mut App) -> anyhow::Result<()> {
        let typed = self.password.read(cx).value().to_string();
        if typed.is_empty() {
            return Ok(());
        }
        office::secrets::save(&office::secrets::connector_password_name(connector_id), &typed)?;
        self.password.update(cx, |input, cx| input.set_value("", window, cx));
        self.password_saved = true;
        Ok(())
    }
}

/// "SFTP · password", "SSH · key", "SSH · no key".
pub(crate) fn login_summary(connector: &Connector) -> String {
    let protocol = office::connection::effective_protocol(&connector.protocol);
    let login = if protocol == "ftp" || office::connection::effective_auth(&connector.auth) == "password" {
        "password"
    } else if connector.key_path.is_empty() {
        "no key"
    } else {
        "key"
    };
    format!("{} · {login}", protocol.to_uppercase())
}

fn ssh_command(connector: &Connector) -> String {
    let key = if connector.key_path.is_empty() { String::new() } else { format!(" -i \"{}\"", connector.key_path) };
    format!("ssh -p {}{key} {}@{}", connector.port, connector.user, connector.host)
}

/// What each protocol can do, for the sheet's "What works" list.
fn capabilities(protocol: &str) -> Vec<(&'static str, bool)> {
    let shell = protocol == "ssh";
    vec![
        ("Check, pull, diff and upload files", true),
        ("Download a whole folder", true),
        ("Full compare with the server", true),
        ("Fast check (one command for many files)", shell),
        ("Uploaded files get the site owner", shell),
    ]
}

fn choice_buttons(id: &'static str, choices: &'static [(&'static str, &'static str)], current: &str, view: &Entity<MiraiWindow>, set: fn(&mut ConnectorForm, &'static str), cx: &App) -> Div {
    let mut row = segment_track(cx);
    for (index, (value, label)) in choices.iter().enumerate() {
        let view = view.clone();
        row = row.child(segment((id, index), *value == current, cx).child(*label).on_click(move |_, _, cx| {
            view.update(cx, |this, cx| {
                set(&mut this.connector_form, value);
                cx.notify();
            })
        }));
    }
    row
}

/// Display names of the projects linked through `matches`, using the project list's names when known.
fn project_names_where(links: &[office::ProjectLink], projects: &[(String, String)], matches: impl Fn(&office::ProjectLink) -> bool) -> Vec<String> {
    links
        .iter()
        .filter(|link| matches(link))
        .map(|link| {
            let known = projects.iter().find(|(folder, _)| same_folder(folder, &link.local_root)).map(|(_, name)| name.clone());
            known.filter(|name| !name.is_empty()).unwrap_or_else(|| if link.name.is_empty() { link.local_root.clone() } else { link.name.clone() })
        })
        .collect()
}

mod actions;
mod cards;
fn fill_connector_sheet(sheet: Sheet, view: &Entity<MiraiWindow>, cx: &App) -> Sheet {
    let theme = cx.theme();
    let form = &view.read(cx).connector_form;
    let editing = form.editing.clone();
    let title = editing.as_ref().map(|_| form.name.read(cx).value().to_string()).filter(|name| !name.is_empty()).unwrap_or_else(|| "New server".into());
    let used_by: Vec<String> = editing.as_ref().map(|id| office::connection::links().into_iter().filter(|link| &link.connector_id == id).map(|link| link.name).collect()).unwrap_or_default();
    let field = |label: &str, description: &str, input: &Entity<InputState>, width: f32| settings_row(label.to_string(), description.to_string(), div().w(px(width)).child(Input::new(input).h(CONTROL_HEIGHT)), cx).into_any_element();
    let connection = settings_card(
        vec![
            field("Name", "", &form.name, 240.),
            settings_row("Protocol", "", choice_buttons("connector-protocol", PROTOCOLS, &form.protocol, view, |form, value| form.protocol = value.into(), cx), cx).into_any_element(),
            field("Host", "", &form.host, 240.),
            field("Port", "", &form.port, 90.),
            field("User", "", &form.user, 240.),
        ],
        cx,
    );
    let mut login_rows: Vec<AnyElement> = Vec::new();
    if form.protocol != "ftp" {
        login_rows.push(settings_row("Login with", "", choice_buttons("connector-auth", LOGINS, &form.auth, view, |form, value| form.auth = value.into(), cx), cx).into_any_element());
    }
    login_rows.push(if form.uses_password() {
        field("Password", if form.password_saved { "Saved. Type a new one to replace it." } else { "Saved encrypted on this PC." }, &form.password, 240.)
    } else {
        field("Private key", "Only the path is saved.", &form.key, 240.)
    });
    let works: Vec<AnyElement> = capabilities(&form.protocol)
        .into_iter()
        .map(|(label, ok)| {
            let answer = div().text_size(ui::kit::tokens::text_ui(cx)).font_weight(FontWeight::MEDIUM).text_color(if ok { theme.foreground } else { theme.muted_foreground }).child(if ok { "Yes" } else { "SSH only" });
            settings_row(label, "", answer, cx).into_any_element()
        })
        .collect();
    let result = form.result.clone().map(|(ok, text)| {
        let color = if ok { theme.muted_foreground } else { theme.danger };
        div().px_3().py_2().rounded(theme.radius).bg(color.opacity(0.1)).text_size(ui::kit::tokens::text_ui(cx)).text_color(color).child(text)
    });
    let protocol_label = PROTOCOLS.iter().find(|(value, _)| *value == form.protocol).map(|(_, label)| *label).unwrap_or("SSH");
    let body = v_flex()
        .gap_6()
        .pb_4()
        .when(!used_by.is_empty(), |body| body.child(div().text_size(ui::kit::tokens::text_ui(cx)).text_color(theme.muted_foreground).child(format!("Used by {}", used_by.join(", ")))))
        .child(settings_section("Connection", "", connection, cx))
        .child(settings_section("Login", "", settings_card(login_rows, cx), cx))
        .child(settings_section(format!("What works over {protocol_label}"), "", settings_card(works, cx), cx))
        .child(settings_section("Notes", "", settings_card(vec![field("Notes", "", &form.notes, 240.)], cx), cx))
        .children(result);
    let busy = form.busy;
    let (test_view, save_view, delete_view) = (view.clone(), view.clone(), view.clone());
    let footer = h_flex()
        .w_full()
        .gap_2()
        .when(editing.is_some(), |footer| {
            footer.child(Button::new("connector-delete").outline().h(CONTROL_HEIGHT).text_color(theme.danger).label("Delete").on_click(move |_, window, cx| delete_view.update(cx, |this, cx| this.delete_connector(window, cx))))
        })
        .child(div().flex_1())
        .child(Button::new("connector-test").outline().h(CONTROL_HEIGHT).label("Test connection").disabled(busy).on_click(move |_, _, cx| test_view.update(cx, |this, cx| this.test_connector(cx))))
        .child(Button::new("connector-save").primary().h(CONTROL_HEIGHT).label("Save").on_click(move |_, window, cx| save_view.update(cx, |this, cx| this.save_connector(window, cx))));
    sheet.title(title).size(SHEET_WIDTH).child(body).footer(footer)
}

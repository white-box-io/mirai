use crate::database::prelude::*;

impl MysqlInputs {
    pub(crate) fn fill(&mut self, connection: &MysqlConnection, window: &mut Window, cx: &mut App) {
        self.editing = (!connection.id.is_empty()).then(|| connection.id.clone());
        let port = if connection.port == 0 { String::new() } else { connection.port.to_string() };
        for (input, value) in [
            (&self.name, connection.name.clone()),
            (&self.host, connection.host.clone()),
            (&self.port, port),
            (&self.socket, connection.socket.clone()),
            (&self.user, connection.user.clone()),
            (&self.ssl_ca, connection.ssl_ca.clone()),
            (&self.default_database, connection.default_database.clone()),
        ] {
            input.update(cx, |input, cx| input.set_value(value, window, cx));
        }
        self.password.update(cx, |input, cx| input.set_value("", window, cx));
        self.kind = connection.kind.clone();
        self.method = connection.method.clone();
        self.ssl_mode = connection.ssl_mode.clone();
        self.connector_id = connection.connector_id.clone();
        self.text_encoding = connection.text_encoding.clone();
        self.password_saved = !connection.id.is_empty() && office::secrets::read(&office::mysql::mysql_target(&connection.id)).is_some();
        self.output.clear();
    }

    pub(crate) fn read(&self, cx: &App) -> MysqlConnection {
        let value = |input: &Entity<InputState>| input.read(cx).value().trim().to_string();
        let host = value(&self.host);
        MysqlConnection {
            id: self.editing.clone().unwrap_or_else(new_connection_id),
            name: value(&self.name),
            kind: self.kind.clone(),
            method: self.method.clone(),
            host: if host.is_empty() { "127.0.0.1".into() } else { host },
            port: value(&self.port).parse().unwrap_or(3306),
            socket: value(&self.socket),
            user: value(&self.user),
            ssl_mode: self.ssl_mode.clone(),
            ssl_ca: value(&self.ssl_ca),
            default_database: value(&self.default_database),
            connector_id: self.connector_id.clone(),
            text_encoding: self.text_encoding.clone(),
        }
    }

    /// Saves the form (and a typed password) and returns the saved connection.
    pub(crate) fn save(&mut self, window: &mut Window, cx: &mut App) -> anyhow::Result<MysqlConnection> {
        let connection = self.read(cx);
        anyhow::ensure!(!connection.name.is_empty(), "give the connection a name");
        anyhow::ensure!(connection.method != MysqlMethod::SshExec || !connection.connector_id.is_empty(), "pick the SSH connector it runs through");
        let mut all = office::mysql::load();
        match all.iter_mut().find(|saved| saved.id == connection.id) {
            Some(saved) => *saved = connection.clone(),
            None => all.push(connection.clone()),
        }
        office::mysql::save(&all)?;
        let typed = self.password.read(cx).value().to_string();
        if !typed.is_empty() {
            office::secrets::save(&office::mysql::mysql_target(&connection.id), &typed)?;
            self.password.update(cx, |input, cx| input.set_value("", window, cx));
            self.password_saved = true;
        }
        self.editing = Some(connection.id.clone());
        Ok(connection)
    }
}

pub(crate) fn new_connection_id() -> String {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_millis()).unwrap_or(0);
    format!("mysql-{stamp:x}")
}

pub(crate) fn kind_label(kind: &MysqlKind) -> &'static str {
    match kind {
        MysqlKind::Live => "Remote (read-only)",
        MysqlKind::Local => "Local",
    }
}

pub(crate) fn database_test_key(connection_id: &str) -> String {
    format!("db:{connection_id}")
}

pub(crate) fn kind_short(kind: &MysqlKind) -> &'static str {
    match kind {
        MysqlKind::Live => "Remote",
        MysqlKind::Local => "Local",
    }
}

pub(crate) fn method_label(method: &MysqlMethod) -> &'static str {
    match method {
        MysqlMethod::Direct => "TCP",
        MysqlMethod::Pipe => "Named pipe",
        MysqlMethod::SshExec => "Over SSH",
    }
}

pub(crate) fn connection_by_id(id: &Option<String>) -> Option<MysqlConnection> {
    let id = id.as_deref()?;
    office::mysql::load().into_iter().find(|connection| connection.id == id)
}

pub(crate) fn connection_name(id: &Option<String>) -> String {
    connection_by_id(id).map(|connection| format!("{} ({})", connection.name, kind_short(&connection.kind))).unwrap_or_else(|| "Pick a connection".into())
}
pub(crate) fn mono_box(text: &str, id: &'static str, cx: &App) -> impl IntoElement {
    let recess = ::theme::palette(cx).recess;
    div().id(id).max_h(px(260.)).overflow_y_scrollbar().p_2().rounded(ui::kit::tokens::radius_md()).bg(recess).font_family(::theme::CODE_FONT).text_size(ui::kit::tokens::text_ui_sm(cx)).child(text.to_string())
}

/// A dropdown button that lists every option and calls `pick` with the chosen value.
pub(crate) fn picker(id: impl Into<ElementId>, shown: String, options: Vec<(String, String)>, pick: fn(&mut MiraiWindow, String, &mut Context<MiraiWindow>), view: Entity<MiraiWindow>) -> impl IntoElement {
    Button::new(id).outline().h(px(28.)).label(shown).dropdown_caret(true).dropdown_menu(move |menu, _, _| {
        let mut menu = menu;
        for (value, label) in options.clone() {
            let view = view.clone();
            menu = menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| {
                let value = value.clone();
                view.update(cx, |this, cx| {
                    pick(this, value, cx);
                    cx.notify();
                })
            }));
        }
        ui::picker_menu(menu)
    })
}

pub(crate) fn connection_options() -> Vec<(String, String)> {
    office::mysql::load().into_iter().map(|connection| (connection.id.clone(), format!("{} ({})", connection.name, kind_short(&connection.kind)))).collect()
}

use crate::database::prelude::*;

pub(crate) type DatabasePicker =SelectState<SearchableVec<String>>;

pub(crate) fn database_picker(window: &mut Window, cx: &mut App) -> Entity<DatabasePicker> {
    cx.new(|cx| SelectState::new(SearchableVec::new(Vec::<String>::new()), None, window, cx).searchable(true))
}

/// Picking a database in either searchable picker loads its tables; typing in table search redraws the list.
pub(crate) fn subscribe_database_pickers(mysql: &MysqlInputs, window: &mut Window, cx: &mut Context<MiraiWindow>) -> Vec<Subscription> {
    let redraw_on_change = |_: &mut MiraiWindow, _: Entity<InputState>, event: &InputEvent, cx: &mut Context<MiraiWindow>| {
        if matches!(event, InputEvent::Change) {
            cx.notify();
        }
    };
    let table_search = cx.subscribe(&mysql.table_search, redraw_on_change);
    let result_search = cx.subscribe(&mysql.result_search, redraw_on_change);
    let compare_find = cx.subscribe(&mysql.tools.compare.find, redraw_on_change);
    let columns_search = cx.subscribe(&mysql.columns_search, redraw_on_change);
    let row_search = cx.subscribe(&mysql.row_search, redraw_on_change);
    [(false, &mysql.main_database_picker), (true, &mysql.other_database_picker)]
        .into_iter()
        .map(|(other, picker)| {
            cx.subscribe_in(picker, window, move |this, _, event: &SelectEvent<SearchableVec<String>>, _, cx| {
                let SelectEvent::Confirm(Some(database)) = event else { return };
                let side = if other { &this.mysql.other } else { &this.mysql.main };
                if side.database != *database {
                    this.pick_database(other, database.clone(), cx);
                    cx.notify();
                }
            })
        })
        .chain([table_search, result_search, columns_search, row_search, compare_find])
        .collect()
}

/// One side of the Database tool: a saved connection and a database on it.
#[derive(Default)]
pub(crate) struct DatabaseSide {
    pub(crate) connection: Option<String>,
    pub(crate) database: String,
    pub(crate) databases: Vec<String>,
    pub(crate) tables: Vec<String>,
    /// Estimated row count per table name.
    pub(crate) table_rows: std::collections::HashMap<String, String>,
    pub(crate) loading_databases: bool,
    pub(crate) loading_tables: bool,
    /// `databases` is already in the side's searchable picker.
    pub(crate) picker_synced: bool,
    /// `tables` is already in the Query tab's table picker.
    pub(crate) table_picker_synced: bool,
}

pub(crate) struct MysqlInputs {
    pub(crate) editing: Option<String>,
    pub(crate) name: Entity<InputState>,
    pub(crate) host: Entity<InputState>,
    pub(crate) port: Entity<InputState>,
    pub(crate) socket: Entity<InputState>,
    pub(crate) user: Entity<InputState>,
    pub(crate) password: Entity<InputState>,
    pub(crate) ssl_ca: Entity<InputState>,
    pub(crate) default_database: Entity<InputState>,
    pub(crate) kind: MysqlKind,
    pub(crate) method: MysqlMethod,
    pub(crate) ssl_mode: String,
    pub(crate) connector_id: String,
    pub(crate) text_encoding: office::mysql::TextEncoding,
    pub(crate) password_saved: bool,
    pub(crate) output: String,
    pub(crate) busy: bool,
    pub(crate) page: DatabasePage,
    pub(crate) tools: crate::database::pull::jobs::ToolsState,
    pub(crate) main: DatabaseSide,
    pub(crate) other: DatabaseSide,
    pub(crate) table: Option<String>,
    pub(crate) columns: Vec<Column>,
    pub(crate) indexes: Vec<Index>,
    pub(crate) foreign_keys: Vec<office::db_foreign_keys::ForeignKey>,
    pub(crate) sql: Entity<TextareaState>,
    pub(crate) table_search: Entity<InputState>,
    pub(crate) main_database_picker: Entity<DatabasePicker>,
    pub(crate) other_database_picker: Entity<DatabasePicker>,
    pub(crate) result_search: Entity<InputState>,
    pub(crate) columns_search: Entity<InputState>,
    pub(crate) row_search: Entity<InputState>,
    pub(crate) grid_scroll: ScrollHandle,
    /// Focus target of the Database page, so page-scoped keys (template numbers) work after a click on a row.
    pub(crate) page_focus: FocusHandle,
    pub(crate) grid: Option<QueryResult>,
    pub(crate) picked: BTreeSet<String>,
    pub(crate) tool_output: String,
    pub(crate) tool_busy: bool,
    /// The Activity view's refresh loop is running.
    pub(crate) watching: bool,
    /// The page was just opened and should take focus on its next render.
    pub(crate) focus_page_pending: bool,
    pub(crate) activity_range: ActivityRange,
    pub(crate) activity_oldest_first: bool,
    /// Activity entries opened to show their result.
    pub(crate) expanded: std::collections::HashSet<u64>,
}

impl MysqlInputs {
    pub fn new(window: &mut Window, cx: &mut App) -> Self {
        let input = |placeholder: &'static str, window: &mut Window, cx: &mut App| cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let sql = new_sql_state(window, cx);
        Self {
            editing: None,
            name: input("Production (read-only)", window, cx),
            host: input("127.0.0.1", window, cx),
            port: input("3306", window, cx),
            socket: input("Pipe name, e.g. MySQL (named pipe only)", window, cx),
            user: input("MySQL user, e.g. root", window, cx),
            password: cx.new(|cx| InputState::new(window, cx).placeholder("Password (saved encrypted in ~/.mirai/secrets.db)").masked(true)),
            ssl_ca: input(r"CA file for SSL, e.g. C:\certs\ca.pem (optional)", window, cx),
            default_database: input("Default database (optional)", window, cx),
            kind: MysqlKind::Local,
            method: MysqlMethod::Direct,
            ssl_mode: String::new(),
            connector_id: String::new(),
            text_encoding: Default::default(),
            password_saved: false,
            output: String::new(),
            busy: false,
            page: DatabasePage::new(sql.clone()),
            tools: crate::database::pull::jobs::ToolsState::new(window, cx),
            main: DatabaseSide::default(),
            other: DatabaseSide::default(),
            table: None,
            columns: Vec::new(),
            indexes: Vec::new(),
            foreign_keys: Vec::new(),
            sql,
            table_search: input("Search tables", window, cx),
            main_database_picker: database_picker(window, cx),
            other_database_picker: database_picker(window, cx),
            result_search: input("Search the result", window, cx),
            columns_search: input("Search columns", window, cx),
            row_search: input("Find column", window, cx),
            grid_scroll: ScrollHandle::new(),
            page_focus: cx.focus_handle(),
            grid: None,
            picked: BTreeSet::new(),
            tool_output: String::new(),
            tool_busy: false,
            watching: false,
            focus_page_pending: false,
            activity_range: ActivityRange::All,
            activity_oldest_first: false,
            expanded: std::collections::HashSet::new(),
        }
    }
}

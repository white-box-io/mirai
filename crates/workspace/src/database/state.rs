use crate::database::prelude::*;
use crate::database::sidebar::panels::{default_panels, with_missing_panels};
use office::db_prefs::DbPrefs;
use office::db_templates::DbTemplate;

/// What one page tab shows.
pub(crate) enum DatabaseTab {
    Query { title: String },
    Table { name: String },
    Compare,
    Pull,
    Activity,
}

impl DatabaseTab {
    pub(crate) fn label(&self) -> String {
        match self {
            DatabaseTab::Query { title, .. } => title.clone(),
            DatabaseTab::Table { name } => name.clone(),
            DatabaseTab::Compare => "Compare".into(),
            DatabaseTab::Pull => "Pull to local".into(),
            DatabaseTab::Activity => "Activity".into(),
        }
    }

    pub(crate) fn icon_name(&self) -> &'static str {
        match self {
            DatabaseTab::Query { .. } => "code",
            DatabaseTab::Table { .. } => "layout",
            DatabaseTab::Compare => "compare",
            DatabaseTab::Pull => "download",
            DatabaseTab::Activity => "clock",
        }
    }

    pub(crate) fn same_kind(&self, other: &DatabaseTab) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

/// A tab plus what it keeps while it is not shown: its own SQL box and its own result.
pub(crate) struct OpenTab {
    pub(crate) key: u64,
    pub(crate) tab: DatabaseTab,
    pub(crate) sql: Option<Entity<TextareaState>>,
    pub(crate) grid: Option<QueryResult>,
}

/// What the right drawer shows. U2 fills RowDetails and Columns, U3 fills Pulls.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DrawerContent {
    None,
    RowDetails(usize),
    Columns,
    Pulls,
}

/// Which fields the row drawer lists.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowFilter {
    All,
    WithValue,
    Empty,
    ShownInTable,
}

impl RowFilter {
    pub(crate) fn label(self) -> &'static str {
        match self {
            RowFilter::All => "All",
            RowFilter::WithValue => "With value",
            RowFilter::Empty => "Empty",
            RowFilter::ShownInTable => "Shown in table",
        }
    }
}

/// The Columns drawer's work in progress: column order, ticks, and the "Remember" box.
#[derive(Default)]
pub(crate) struct ColumnsDraft {
    pub(crate) order: Vec<usize>,
    pub(crate) checked: BTreeSet<usize>,
    pub(crate) remember: bool,
}

/// Which row the drawer opens once the next or previous page has loaded.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowAfterLoad {
    First,
    Last,
}

pub(crate) struct DatabasePage {
    pub(crate) row_after_load: Option<RowAfterLoad>,
    pub(crate) tabs: Vec<OpenTab>,
    pub(crate) active: usize,
    pub(crate) next_key: u64,
    pub(crate) prefs: DbPrefs,
    pub(crate) templates: Vec<DbTemplate>,
    pub(crate) drawer: DrawerContent,
    pub(crate) row_filter: RowFilter,
    pub(crate) columns_draft: ColumnsDraft,
}

impl DatabasePage {
    /// Starts with one Query tab that uses `first_sql`.
    pub(crate) fn new(first_sql: Entity<TextareaState>) -> Self {
        let mut prefs = office::db_prefs::load();
        if prefs.panels.is_empty() {
            prefs.panels = default_panels();
            prefs.sidebar_open = true;
        }
        prefs.panels = with_missing_panels(prefs.panels);
        if prefs.page_size == 0 {
            prefs.page_size = 100;
        }
        let first = OpenTab { key: 1, tab: DatabaseTab::Query { title: "Query 1".into() }, sql: Some(first_sql), grid: None };
        Self { row_after_load: None, tabs: vec![first], active: 0, next_key: 2, prefs, templates: office::db_templates::load(), drawer: DrawerContent::None, row_filter: RowFilter::All, columns_draft: ColumnsDraft::default() }
    }

    pub(crate) fn save_prefs(&self) {
        let _ = office::db_prefs::save(&self.prefs);
    }

    pub(crate) fn active_key(&self) -> Option<u64> {
        self.tabs.get(self.active).map(|slot| slot.key)
    }
}

pub(crate) fn new_sql_state(window: &mut Window, cx: &mut App) -> Entity<TextareaState> {
    cx.new(|cx| TextareaState::new(window, cx).rows(8).placeholder("SELECT … FROM … WHERE …   (remote: read-only, auto LIMIT 200)"))
}

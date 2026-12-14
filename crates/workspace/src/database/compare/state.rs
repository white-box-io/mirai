use crate::database::prelude::*;
use office::mysql_compare::Difference;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CompareFilter {
    All,
    InSync,
    OutOfSync,
    NotPulled,
}

/// One compared database. `outcome` is the differences from the reference, or the error text.
pub(crate) struct CompareRow {
    pub(crate) database: String,
    pub(crate) outcome: Result<Vec<Difference>, String>,
    pub(crate) age_seconds: Option<u64>,
    pub(crate) fix_sql: String,
}

impl CompareRow {
    pub(crate) fn difference_count(&self) -> usize {
        self.outcome.as_ref().map(|found| found.len()).unwrap_or(0)
    }

    pub(crate) fn in_sync(&self) -> bool {
        matches!(&self.outcome, Ok(found) if found.is_empty())
    }

    pub(crate) fn not_pulled(&self) -> bool {
        self.age_seconds.is_none()
    }

    pub(crate) fn matches(&self, filter: CompareFilter) -> bool {
        match filter {
            CompareFilter::All => true,
            CompareFilter::InSync => self.in_sync() && !self.not_pulled(),
            CompareFilter::OutOfSync => !self.in_sync() && !self.not_pulled(),
            CompareFilter::NotPulled => self.not_pulled(),
        }
    }
}

pub(crate) struct CompareState {
    pub(crate) connection: Option<String>,
    pub(crate) databases: Vec<String>,
    pub(crate) databases_loaded: bool,
    pub(crate) loading_databases: bool,
    pub(crate) reference: Option<String>,
    pub(crate) all_local: bool,
    pub(crate) picked: BTreeSet<String>,
    pub(crate) find: Entity<InputState>,
    pub(crate) filter: CompareFilter,
    pub(crate) rows: Vec<CompareRow>,
    pub(crate) selected: Option<String>,
    pub(crate) running: bool,
    /// (done, total, database being read), written by the compare thread.
    pub(crate) progress: Arc<Mutex<(usize, usize, String)>>,
    pub(crate) error: Option<String>,
}

impl CompareState {
    pub(crate) fn new(window: &mut Window, cx: &mut App) -> Self {
        Self {
            connection: None,
            databases: Vec::new(),
            databases_loaded: false,
            loading_databases: false,
            reference: None,
            all_local: true,
            picked: BTreeSet::new(),
            find: cx.new(|cx| InputState::new(window, cx).placeholder("Find a database")),
            filter: CompareFilter::All,
            rows: Vec::new(),
            selected: None,
            running: false,
            progress: Arc::new(Mutex::new((0, 0, String::new()))),
            error: None,
        }
    }

    pub(crate) fn count_for(&self, filter: CompareFilter) -> usize {
        self.rows.iter().filter(|row| row.matches(filter)).count()
    }

    pub(crate) fn selected_row(&self) -> Option<&CompareRow> {
        let name = self.selected.as_deref()?;
        self.rows.iter().find(|row| row.database == name)
    }
}

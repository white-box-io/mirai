use super::*;

pub(super) const QUERY_LOG_SIZE: usize = 300;
pub(super) const LOGGED_SQL_CHARS: usize = 2000;

/// One query as the Database page's Activity view shows it.
#[derive(Debug, Clone, Serialize)]
pub struct QueryLogEntry {
    pub at: u64,
    pub source: String,
    pub connection: String,
    pub live: bool,
    pub database: String,
    pub sql: String,
    pub rows: usize,
    pub millis: u128,
    pub error: Option<String>,
    /// Unique per entry, so the view can remember which ones are open.
    pub id: u64,
    /// The first rows of the result, cells cut short, so the log stays small.
    pub preview: Option<std::sync::Arc<Grid>>,
}

pub(super) const PREVIEW_ROWS: usize = 20;
pub(super) const PREVIEW_CELL_CHARS: usize = 120;

pub(super) fn preview_of(grid: &Grid) -> std::sync::Arc<Grid> {
    let cut = |cell: &String| if cell.chars().count() > PREVIEW_CELL_CHARS { format!("{}…", cell.chars().take(PREVIEW_CELL_CHARS).collect::<String>()) } else { cell.clone() };
    std::sync::Arc::new(Grid { columns: grid.columns.clone(), rows: grid.rows.iter().take(PREVIEW_ROWS).map(|row| row.iter().map(cut).collect()).collect(), millis: grid.millis })
}

/// Empties the Activity log.
pub fn clear_query_log() {
    if let Ok(mut log) = QUERY_LOG.lock() {
        log.clear();
    }
    QUERY_LOG_VERSION.fetch_add(1, Ordering::Relaxed);
}

pub(super) static QUERY_LOG: Mutex<VecDeque<QueryLogEntry>> = Mutex::new(VecDeque::new());
pub(super) static QUERY_LOG_VERSION: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static QUERY_SOURCE: std::cell::RefCell<&'static str> = const { std::cell::RefCell::new("You") };
}

/// Runs `work` with its queries logged under `source` (e.g. "Claude or worker (MCP)").
pub fn with_source<T>(source: &'static str, work: impl FnOnce() -> T) -> T {
    let previous = QUERY_SOURCE.with(|current| current.replace(source));
    let result = work();
    QUERY_SOURCE.with(|current| *current.borrow_mut() = previous);
    result
}

/// Newest first.
pub fn query_log() -> Vec<QueryLogEntry> {
    QUERY_LOG.lock().map(|log| log.iter().rev().cloned().collect()).unwrap_or_default()
}

/// Changes whenever a query is logged, so a view redraws only then.
pub fn query_log_version() -> u64 {
    QUERY_LOG_VERSION.load(Ordering::Relaxed)
}

pub(super) fn record_query(connection: &MysqlConnection, database: &str, sql: &str, outcome: &Result<Grid>, millis: u128) {
    let entry = QueryLogEntry {
        at: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_secs()).unwrap_or(0),
        source: QUERY_SOURCE.with(|current| current.borrow().to_string()),
        connection: connection.name.clone(),
        live: connection.kind == MysqlKind::Live,
        database: database.to_string(),
        sql: sql.chars().take(LOGGED_SQL_CHARS).collect(),
        rows: outcome.as_ref().map(|grid| grid.rows.len()).unwrap_or(0),
        millis,
        error: outcome.as_ref().err().map(|error| format!("{error:#}")),
        id: QUERY_LOG_VERSION.load(Ordering::Relaxed) + 1,
        preview: outcome.as_ref().ok().map(preview_of),
    };
    if let Ok(mut log) = QUERY_LOG.lock() {
        if log.len() >= QUERY_LOG_SIZE {
            log.pop_front();
        }
        log.push_back(entry);
    }
    QUERY_LOG_VERSION.fetch_add(1, Ordering::Relaxed);
}

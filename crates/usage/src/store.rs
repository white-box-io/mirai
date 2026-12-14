//! `~/.mirai/usage.db`: which log files were read (size + time) and the rows they gave. Reports are SQL group-bys.

use anyhow::Result;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;

use crate::{UsageRow, price_for};

pub fn open() -> Result<rusqlite::Connection> {
    std::fs::create_dir_all(paths::mirai_dir())?;
    let database = rusqlite::Connection::open(paths::mirai_dir().join("usage.db"))?;
    database.execute_batch(
        "pragma journal_mode = wal;
         create table if not exists files (path text primary key, stamp text not null);
         create table if not exists rows (
             key text primary key, file text not null, day text not null, provider text not null, model text not null,
             input integer not null, cache_read integer not null, cache_write integer not null, output integer not null,
             reported_cost real);
         create index if not exists rows_day on rows(day);
         create index if not exists rows_file on rows(file);",
    )?;
    Ok(database)
}

/// Size and modified time of a file, as text ("" when missing).
#[derive(Debug, Clone, PartialEq)]
pub struct FileStamp(String);

impl FileStamp {
    pub fn of(path: &Path) -> Self {
        let stamp = std::fs::metadata(path)
            .map(|metadata| {
                let modified = metadata.modified().ok().and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok()).map(|elapsed| elapsed.as_millis()).unwrap_or(0);
                format!("{}:{modified}", metadata.len())
            })
            .unwrap_or_default();
        Self(stamp)
    }

    pub fn combined(self, other: FileStamp) -> Self {
        Self(format!("{}|{}", self.0, other.0))
    }
}

pub fn refresh_file(database: &rusqlite::Connection, file: &Path, parse: impl FnOnce() -> Result<Vec<(String, UsageRow)>>) -> Result<usize> {
    refresh_with_stamp(database, file, FileStamp::of(file), parse)
}

/// Re-parses `file` only when its stamp changed. Returns 1 when it was read, else 0.
pub fn refresh_with_stamp(database: &rusqlite::Connection, file: &Path, stamp: FileStamp, parse: impl FnOnce() -> Result<Vec<(String, UsageRow)>>) -> Result<usize> {
    let path = file.to_string_lossy().into_owned();
    let known: Option<String> = database.query_row("select stamp from files where path = ?1", [&path], |row| row.get(0)).ok();
    if known.as_deref() == Some(stamp.0.as_str()) {
        return Ok(0);
    }
    let rows = match parse() {
        Ok(rows) => rows,
        Err(_) => return Ok(0), // locked or half-written: try again next refresh
    };
    let transaction = database.unchecked_transaction()?;
    transaction.execute("delete from rows where file = ?1", [&path])?;
    {
        let mut insert = transaction.prepare(
            "insert or ignore into rows (key, file, day, provider, model, input, cache_read, cache_write, output, reported_cost) values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        )?;
        for (key, row) in rows {
            insert.execute(rusqlite::params![key, path, row.day, row.provider, row.model, row.input, row.cache_read, row.cache_write, row.output, row.reported_cost])?;
        }
    }
    transaction.execute("insert into files (path, stamp) values (?1, ?2) on conflict(path) do update set stamp = excluded.stamp", [&path, &stamp.0])?;
    transaction.commit()?;
    Ok(1)
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Totals {
    pub input: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub output: u64,
    pub cost: f64,
    /// Rows whose model has no price (counted in tokens, not in cost).
    pub unpriced_rows: u64,
    /// What cached reads saved compared with full input price.
    pub cache_savings: f64,
    /// Usage records read from the logs (one per model reply).
    pub requests: u64,
}

impl Totals {
    pub fn tokens(&self) -> u64 {
        self.input + self.cache_read + self.cache_write + self.output
    }

    fn add(&mut self, row: &UsageRow) {
        self.input += row.input;
        self.cache_read += row.cache_read;
        self.cache_write += row.cache_write;
        self.output += row.output;
        let price = price_for(&row.model);
        match (row.reported_cost, price) {
            (Some(cost), _) => self.cost += cost,
            (None, Some(price)) => self.cost += price.cost(row.input, row.cache_read, row.cache_write, row.output),
            (None, None) => self.unpriced_rows += 1,
        }
        if let Some(price) = price {
            self.cache_savings += row.cache_read as f64 * (price.input - price.cache_read).max(0.0) / 1_000_000.0;
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ProviderTotals {
    pub provider: String,
    pub totals: Totals,
    /// Newest day with records ("" when none).
    pub last_day: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct DayTotals {
    pub day: String,
    pub by_provider: BTreeMap<String, Totals>,
    pub totals: Totals,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ModelTotals {
    pub provider: String,
    pub model: String,
    pub totals: Totals,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Report {
    pub since_day: String,
    pub totals: Totals,
    pub providers: Vec<ProviderTotals>,
    /// Oldest first, every day of the window (empty days included).
    pub days: Vec<DayTotals>,
    /// Most cost first, then most tokens.
    pub models: Vec<ModelTotals>,
}

/// The last `days` days (today included), from the cache. Call `refresh` first for fresh numbers.
pub fn report(days: u32) -> Result<Report> {
    let database = open()?;
    let today = chrono::Local::now().date_naive();
    let since = today - chrono::Days::new(u64::from(days.max(1) - 1));
    let since_day = since.format("%Y-%m-%d").to_string();
    let mut query = database.prepare(
        "select day, provider, model, sum(input), sum(cache_read), sum(cache_write), sum(output), sum(reported_cost), count(reported_cost), count(*)
         from rows where day >= ?1 group by day, provider, model",
    )?;
    let grouped = query.query_map([&since_day], |row| {
        let reported_count: i64 = row.get(8)?;
        let usage_row = UsageRow {
            day: row.get(0)?,
            provider: row.get(1)?,
            model: row.get(2)?,
            input: row.get::<_, i64>(3)? as u64,
            cache_read: row.get::<_, i64>(4)? as u64,
            cache_write: row.get::<_, i64>(5)? as u64,
            output: row.get::<_, i64>(6)? as u64,
            reported_cost: if reported_count > 0 { row.get::<_, Option<f64>>(7)? } else { None },
        };
        Ok((usage_row, row.get::<_, i64>(9)? as u64))
    })?;
    let mut report = Report { since_day: since_day.clone(), ..Default::default() };
    let mut providers: BTreeMap<String, Totals> = BTreeMap::new();
    let mut days_map: BTreeMap<String, DayTotals> = BTreeMap::new();
    let mut models: BTreeMap<(String, String), Totals> = BTreeMap::new();
    let mut last_days: BTreeMap<String, String> = BTreeMap::new();
    for (row, requests) in grouped.flatten() {
        report.totals.add(&row);
        report.totals.requests += requests;
        let provider = providers.entry(row.provider.clone()).or_default();
        provider.add(&row);
        provider.requests += requests;
        let newest = last_days.entry(row.provider.clone()).or_default();
        if row.day > *newest {
            newest.clone_from(&row.day);
        }
        let day = days_map.entry(row.day.clone()).or_insert_with(|| DayTotals { day: row.day.clone(), ..Default::default() });
        day.totals.add(&row);
        day.totals.requests += requests;
        let day_provider = day.by_provider.entry(row.provider.clone()).or_default();
        day_provider.add(&row);
        day_provider.requests += requests;
        let model = models.entry((row.provider.clone(), row.model.clone())).or_default();
        model.add(&row);
        model.requests += requests;
    }
    let mut day = since;
    while day <= today {
        let key = day.format("%Y-%m-%d").to_string();
        report.days.push(days_map.remove(&key).unwrap_or(DayTotals { day: key, ..Default::default() }));
        day = day.succ_opt().unwrap_or(today + chrono::Days::new(1));
    }
    report.providers = providers.into_iter().map(|(provider, totals)| ProviderTotals { last_day: last_days.remove(&provider).unwrap_or_default(), provider, totals }).collect();
    report.providers.sort_by(|left, right| right.totals.cost.total_cmp(&left.totals.cost).then(right.totals.tokens().cmp(&left.totals.tokens())));
    report.models = models.into_iter().map(|((provider, model), totals)| ModelTotals { provider, model, totals }).collect();
    report.models.sort_by(|left, right| right.totals.cost.total_cmp(&left.totals.cost).then(right.totals.tokens().cmp(&left.totals.tokens())));
    Ok(report)
}

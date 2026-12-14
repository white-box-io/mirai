use super::state::CompareRow;
use crate::database::pull::jobs::JobKind;
use crate::database::prelude::*;
use office::mysql_compare::{compare_many, fix_sql, local_copy_age};
use std::sync::{Arc, Mutex};

type SharedProgress = Arc<Mutex<(usize, usize, String)>>;

fn compare_rows(local: MysqlConnection, reference: String, others: Vec<String>, shared: SharedProgress) -> anyhow::Result<Vec<CompareRow>> {
    let results = compare_many(&local, &reference, &others, |done, total, name| {
        if let Ok(mut slot) = shared.lock() {
            *slot = (done, total, name.to_string());
        }
    })?;
    let reference_schema = office::mysql::schema(&local, &reference)?;
    Ok(results
        .into_iter()
        .map(|(database, outcome)| {
            let fix = outcome.as_ref().map(|found| fix_sql(&reference, found, &reference_schema).join("\n")).unwrap_or_default();
            let age_seconds = local_copy_age(&local, &database);
            CompareRow { database, outcome, age_seconds, fix_sql: fix }
        })
        .collect())
}

fn first_connection_of(kind: MysqlKind) -> Option<MysqlConnection> {
    office::mysql::load().into_iter().find(|connection| connection.kind == kind)
}

impl MiraiWindow {
    /// First local connection is picked by itself; its databases load once.
    pub(crate) fn ensure_compare_ready(&mut self, cx: &mut Context<Self>) {
        if self.mysql.tools.compare.connection.is_none() {
            self.mysql.tools.compare.connection = first_connection_of(MysqlKind::Local).map(|connection| connection.id);
        }
        let compare = &self.mysql.tools.compare;
        if compare.databases_loaded || compare.loading_databases {
            return;
        }
        let Some(local) = connection_by_id(&compare.connection) else { return };
        self.mysql.tools.compare.loading_databases = true;
        self.run_mysql(
            move || office::mysql::databases(&local),
            |this, outcome| {
                let compare = &mut this.mysql.tools.compare;
                compare.loading_databases = false;
                compare.databases_loaded = true;
                match outcome {
                    Ok(databases) => compare.databases = databases,
                    Err(error) => compare.error = Some(format!("Could not list local databases: {error:#}")),
                }
            },
            cx,
        );
    }

    pub(crate) fn pick_compare_connection(&mut self, id: String, cx: &mut Context<Self>) {
        let compare = &mut self.mysql.tools.compare;
        compare.connection = Some(id);
        compare.databases_loaded = false;
        compare.reference = None;
        compare.rows.clear();
        compare.selected = None;
        cx.notify();
    }

    pub(crate) fn pick_compare_reference(&mut self, database: String, cx: &mut Context<Self>) {
        self.mysql.tools.compare.reference = Some(database);
        cx.notify();
    }

    pub(crate) fn run_compare_many(&mut self, cx: &mut Context<Self>) {
        let compare = &mut self.mysql.tools.compare;
        let (Some(local), Some(reference)) = (connection_by_id(&compare.connection), compare.reference.clone()) else {
            compare.error = Some("Pick a local connection and a reference database first.".into());
            cx.notify();
            return;
        };
        let others: Vec<String> = if compare.all_local { compare.databases.iter().filter(|name| **name != reference).cloned().collect() } else { compare.picked.iter().cloned().collect() };
        if others.is_empty() {
            compare.error = Some("No databases to compare against.".into());
            cx.notify();
            return;
        }
        compare.running = true;
        compare.error = None;
        compare.rows.clear();
        compare.selected = None;
        let shared = compare.progress.clone();
        let task = cx.background_executor().spawn(async move { compare_rows(local, reference, others, shared) });
        cx.spawn(async move |this, cx| {
            let outcome = task.await;
            let _ = this.update(cx, |this, cx| {
                let compare = &mut this.mysql.tools.compare;
                compare.running = false;
                match outcome {
                    Ok(rows) => compare.rows = rows,
                    Err(error) => compare.error = Some(format!("Compare failed: {error:#}")),
                }
                cx.notify();
            });
        })
        .detach();
        self.watch_tools(cx);
        cx.notify();
    }

    /// Queues a pull of the whole database from the live connection that is picked (or the first Live one).
    pub(crate) fn pull_compare_database(&mut self, database: String, cx: &mut Context<Self>) {
        let live = connection_by_id(&self.mysql.main.connection).filter(|connection| connection.kind == MysqlKind::Live).or_else(|| first_connection_of(MysqlKind::Live));
        let (Some(live), Some(local)) = (live, connection_by_id(&self.mysql.tools.compare.connection)) else {
            self.mysql.tools.compare.error = Some("Add a Live connection in Settings to pull from.".into());
            cx.notify();
            return;
        };
        self.enqueue_job(JobKind::Pull { live, live_db: database.clone(), tables: None, local, local_db: database }, cx);
    }

    pub(crate) fn pull_missing_databases(&mut self, cx: &mut Context<Self>) {
        let missing: Vec<String> = self.mysql.tools.compare.rows.iter().filter(|row| row.not_pulled()).map(|row| row.database.clone()).collect();
        for database in missing {
            self.pull_compare_database(database, cx);
        }
        self.open_singleton_tab(DatabaseTab::Pull, cx);
    }
}

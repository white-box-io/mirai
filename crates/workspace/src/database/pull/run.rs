use super::jobs::{Job, JobKind, JobStatus};
use crate::database::prelude::*;
use office::db_jobs::{CancelFlag, JobProgress};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

const UI_REFRESH: Duration = Duration::from_millis(400);

fn run_job(kind: JobKind, cancel: CancelFlag, shared: Arc<Mutex<Option<JobProgress>>>) -> anyhow::Result<String> {
    let report = move |progress: &JobProgress| {
        if let Ok(mut slot) = shared.lock() {
            *slot = Some(progress.clone());
        }
    };
    match kind {
        JobKind::Pull { live, live_db, tables, local, local_db } => office::db_jobs::pull_database(&live, &live_db, tables, &local, &local_db, cancel, report).map(|path| path.display().to_string()),
        JobKind::Import { local, file, local_db, options } => office::db_jobs::import_sql(&local, &file, &local_db, options, cancel, report).map(|_| "Imported".to_string()),
    }
}

fn status_after(outcome: anyhow::Result<String>) -> JobStatus {
    match outcome {
        Ok(note) => JobStatus::Done(note),
        Err(error) if format!("{error:#}").contains(office::db_jobs::progress::CANCELLED) => JobStatus::Cancelled,
        Err(error) => JobStatus::Failed(format!("{error:#}")),
    }
}

impl MiraiWindow {
    pub(crate) fn enqueue_job(&mut self, kind: JobKind, cx: &mut Context<Self>) {
        let id = self.mysql.tools.next_job_id;
        self.mysql.tools.next_job_id += 1;
        self.mysql.tools.jobs.push(Job::new(id, kind));
        self.start_next_job(cx);
        self.watch_tools(cx);
        cx.notify();
    }

    fn start_next_job(&mut self, cx: &mut Context<Self>) {
        let jobs = &mut self.mysql.tools.jobs;
        if jobs.iter().any(|job| job.status == JobStatus::Running) {
            return;
        }
        let Some(job) = jobs.iter_mut().find(|job| job.status == JobStatus::Queued) else { return };
        job.status = JobStatus::Running;
        let (id, kind, cancel, shared) = (job.id, job.kind.clone(), job.cancel.clone(), job.progress.clone());
        let task = cx.background_executor().spawn(async move { run_job(kind, cancel, shared) });
        cx.spawn(async move |this, cx| {
            let outcome = task.await;
            let _ = this.update(cx, |this, cx| this.finish_job(id, outcome, cx));
        })
        .detach();
    }

    fn finish_job(&mut self, id: u64, outcome: anyhow::Result<String>, cx: &mut Context<Self>) {
        if let Some(job) = self.mysql.tools.jobs.iter_mut().find(|job| job.id == id) {
            job.status = status_after(outcome);
            if let Some(record) = job.finished_record() {
                self.mysql.tools.saved_now.push((id, record));
            }
        }
        self.save_job_history(cx);
        if self.mysql.other.connection.is_some() {
            self.load_databases(true, cx);
        }
        self.mysql.tools.compare.databases_loaded = false;
        self.start_next_job(cx);
        cx.notify();
    }

    pub(crate) fn cancel_job(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(job) = self.mysql.tools.jobs.iter().find(|job| job.id == id) else { return };
        match job.status {
            JobStatus::Running => job.cancel.store(true, Ordering::Relaxed),
            JobStatus::Queued => self.mysql.tools.jobs.retain(|job| job.id != id),
            _ => {}
        }
        cx.notify();
    }

    pub(crate) fn remove_job(&mut self, id: u64, cx: &mut Context<Self>) {
        self.mysql.tools.jobs.retain(|job| job.id != id || job.status == JobStatus::Running);
        self.mysql.tools.saved_now.retain(|(job_id, _)| *job_id != id);
        self.save_job_history(cx);
        cx.notify();
    }

    pub(crate) fn open_pulls_drawer(&mut self, cx: &mut Context<Self>) {
        self.mysql.page.drawer = DrawerContent::Pulls;
        self.mysql.page.prefs.drawer_open = true;
        self.mysql.page.save_prefs();
        cx.notify();
    }

    fn save_job_history(&self, cx: &mut Context<Self>) {
        let tools = &self.mysql.tools;
        let records: Vec<_> = tools.earlier.iter().cloned().chain(tools.saved_now.iter().map(|(_, record)| record.clone())).collect();
        cx.background_spawn(async move {
            let _ = office::db_job_history::save(&records);
        })
        .detach();
    }

    pub(crate) fn retry_job(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(kind) = self.mysql.tools.jobs.iter().find(|job| job.id == id).map(|job| job.kind.clone()) else { return };
        self.enqueue_job(kind, cx);
    }

    /// Shows the finished job's local database in the page's left picker.
    pub(crate) fn open_job_database(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(job) = self.mysql.tools.jobs.iter().find(|job| job.id == id) else { return };
        let (local, local_db) = job.local_target();
        let (connection_id, database) = (local.id.clone(), local_db.to_string());
        self.pick_connection(false, connection_id, cx);
        self.pick_database(false, database, cx);
    }

    /// Redraws about twice a second while a job or a compare runs, so the numbers move.
    pub(crate) fn watch_tools(&mut self, cx: &mut Context<Self>) {
        if self.mysql.tools.polling {
            return;
        }
        self.mysql.tools.polling = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(UI_REFRESH).await;
                let keep_going = this
                    .update(cx, |this, cx| {
                        let active = this.mysql.tools.any_active();
                        this.mysql.tools.polling = active;
                        if this.page == crate::Page::Database {
                            cx.notify();
                        }
                        active
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }
}

use crate::database::compare::CompareState;
use crate::database::prelude::*;
use office::db_jobs::{CancelFlag, ImportOptions, JobProgress};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub(crate) enum JobKind {
    Pull { live: MysqlConnection, live_db: String, tables: Option<Vec<String>>, local: MysqlConnection, local_db: String },
    Import { local: MysqlConnection, file: PathBuf, local_db: String, options: ImportOptions },
}

#[derive(Clone, PartialEq)]
pub(crate) enum JobStatus {
    Queued,
    Running,
    Done(String),
    Failed(String),
    Cancelled,
}

pub(crate) struct Job {
    pub(crate) id: u64,
    pub(crate) kind: JobKind,
    pub(crate) status: JobStatus,
    pub(crate) cancel: CancelFlag,
    pub(crate) progress: Arc<Mutex<Option<JobProgress>>>,
}

impl Job {
    pub(crate) fn new(id: u64, kind: JobKind) -> Self {
        Self { id, kind, status: JobStatus::Queued, cancel: CancelFlag::default(), progress: Arc::new(Mutex::new(None)) }
    }

    pub(crate) fn title(&self) -> String {
        match &self.kind {
            JobKind::Pull { live_db, tables, .. } => match tables {
                Some(tables) => format!("Pull {live_db} ({} tables)", tables.len()),
                None => format!("Pull {live_db}"),
            },
            JobKind::Import { file, .. } => format!("Import {}", file.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()),
        }
    }

    pub(crate) fn subtitle(&self) -> String {
        match &self.kind {
            JobKind::Pull { live, live_db, local_db, .. } => format!("{} · {live_db} → local {local_db}", live.name),
            JobKind::Import { local_db, .. } => format!("into local {local_db}"),
        }
    }

    pub(crate) fn local_target(&self) -> (&MysqlConnection, &str) {
        match &self.kind {
            JobKind::Pull { local, local_db, .. } | JobKind::Import { local, local_db, .. } => (local, local_db),
        }
    }

    pub(crate) fn latest_progress(&self) -> Option<JobProgress> {
        self.progress.lock().ok().and_then(|slot| slot.clone())
    }

    pub(crate) fn finished_record(&self) -> Option<office::db_job_history::FinishedRecord> {
        let (label, detail) = match &self.status {
            JobStatus::Done(note) => ("Done", note.clone()),
            JobStatus::Failed(error) => ("Failed", error.clone()),
            JobStatus::Cancelled => ("Cancelled", String::new()),
            JobStatus::Queued | JobStatus::Running => return None,
        };
        Some(office::db_job_history::FinishedRecord { title: self.title(), subtitle: self.subtitle(), label: label.into(), detail, finished_at: chrono::Local::now().timestamp() })
    }

    pub(crate) fn is_active(&self) -> bool {
        matches!(self.status, JobStatus::Queued | JobStatus::Running)
    }
}

/// Everything the Compare, Pull and Import views keep between redraws.
pub(crate) struct ToolsState {
    pub(crate) jobs: Vec<Job>,
    pub(crate) next_job_id: u64,
    pub(crate) polling: bool,
    pub(crate) compare: CompareState,
    /// Jobs finished in earlier sessions, oldest first.
    pub(crate) earlier: Vec<office::db_job_history::FinishedRecord>,
    /// Records of this session's finished jobs, with the job id they came from.
    pub(crate) saved_now: Vec<(u64, office::db_job_history::FinishedRecord)>,
}

impl ToolsState {
    pub(crate) fn new(window: &mut Window, cx: &mut App) -> Self {
        Self { jobs: Vec::new(), next_job_id: 1, polling: false, compare: CompareState::new(window, cx), earlier: office::db_job_history::load(), saved_now: Vec::new() }
    }

    pub(crate) fn any_active(&self) -> bool {
        self.jobs.iter().any(Job::is_active) || self.compare.running
    }
}

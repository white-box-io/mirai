//! Database page backend: paging, export, jobs, compare, templates, prefs. Re-exported in office.rs and
//! mysql.rs under the names the workspace uses.

pub mod compare;
pub mod export;
pub mod foreign_keys;
pub mod job_history;
pub mod jobs;
pub mod paging;
pub mod prefs;
pub mod templates;

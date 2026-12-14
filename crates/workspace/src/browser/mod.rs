//! Mirai's Browser pane, and everything agents do in it.
//!
//! - `engine`: the WebView2 page (scripts, DevTools calls, screenshots).
//! - `pane`, `view`, `overlay`, `urls`: the pane itself, its tabs and address bar.
//! - `studio`: recording, device frames (iPhone mockup) and agent presence.
//! - `scripts/`: JavaScript put in every page: `page_core.js` (pick, click, type, read, inspect),
//!   `presence.js` (one cursor per agent), `guide.js` (teacher-style callouts).

pub(crate) mod agent_queue;
pub(crate) mod agent_requests;
pub(crate) mod agent_tabs;
pub(crate) mod clipboard;
pub(crate) mod engine;
pub(crate) mod input;
pub(crate) mod keys;
pub(crate) mod library;
pub(crate) mod overlay;
pub(crate) mod chrome;
pub(crate) mod pane;
pub(crate) mod pointer;
pub(crate) mod screenshots;
pub(crate) mod site_memory;
pub(crate) mod site_permissions;
pub(crate) mod studio;
pub(crate) mod tools;
pub(crate) mod urls;
pub(crate) mod view;

/// Every page script, in load order: core first, the others add to `window.__mirai`.
pub(crate) const PAGE_SCRIPT: &str = concat!(include_str!("scripts/page_core.js"), "\n", include_str!("scripts/presence.js"), "\n", include_str!("scripts/guide.js"), "\n", include_str!("scripts/tour.js"), "\n", include_str!("scripts/scan_checks.js"), "\n", include_str!("scripts/scan_kit.js"), "\n", include_str!("scripts/scan.js"), "\n", include_str!("scripts/snapshot.js"), "\n", include_str!("scripts/network.js"), "\n", include_str!("scripts/wait_check.js"));

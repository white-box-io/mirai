//! Search Open VSX, install, update, enable, disable and uninstall into `~/.mirai/vscode-extensions`.
//! Extensions with code run in the extension host, which starts again after each change.

use anyhow::Result;
use gpui_kit::*;
use std::time::Duration;
use vscode_ext::{InstalledExtension, Listing};

use super::{ExtensionsView, PAGE_SIZE};

/// How many search results to fetch; the list shows them `PAGE_SIZE` at a time.
const RESULT_LIMIT: usize = 200;

/// Key in `busy` while a picked VSIX file installs.
const VSIX_FILE_JOB: &str = "vsix-file";

#[derive(Default)]
pub(super) struct VsCodeState {
    pub(super) results: VsCodeResults,
    /// Every installed extension, disabled ones too.
    pub(super) installed: Vec<InstalledExtension>,
    pub(super) disabled: Vec<String>,
    request: u64,
    pub(super) started: bool,
}

#[derive(Default)]
pub(super) enum VsCodeResults {
    #[default]
    Loading,
    Ready(Vec<Listing>),
    Failed(String),
}

/// What happened to an extension, for the notice.
enum Outcome {
    Installed(InstalledExtension),
    Removed(vscode_ext::Removal),
    Toggled { disabled: bool },
}

impl ExtensionsView {
    pub(super) fn start_search(&mut self, delay: Duration, cx: &mut Context<Self>) {
        self.vscode.request += 1;
        self.vscode.started = true;
        self.shown = PAGE_SIZE;
        self.vscode.results = VsCodeResults::Loading;
        let (request, query) = (self.vscode.request, self.query(cx));
        cx.notify();
        cx.spawn(async move |this, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let current = this.update(cx, |this, _| this.vscode.request == request).unwrap_or(false);
            if !current {
                return;
            }
            let answer = cx.background_executor().spawn(async move { vscode_ext::search(&query, 0, RESULT_LIMIT) }).await;
            this.update(cx, |this, cx| this.finish_vscode_search(request, answer, cx)).ok();
        })
        .detach();
    }

    fn finish_vscode_search(&mut self, request: u64, answer: Result<Vec<Listing>>, cx: &mut Context<Self>) {
        if request != self.vscode.request {
            return;
        }
        self.vscode.results = match answer {
            Ok(listings) => VsCodeResults::Ready(listings),
            Err(error) => VsCodeResults::Failed(format!("{error:#}")),
        };
        cx.notify();
    }

    pub(super) fn reload_vscode_installed(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let (installed, disabled) = cx.background_executor().spawn(async move { (vscode_ext::installed_all(), vscode_ext::disabled_ids()) }).await;
            this.update(cx, |this, cx| {
                this.vscode.installed = installed;
                this.vscode.disabled = disabled;
                this.check_updates(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn is_vscode_installed(&self, id: &str) -> bool {
        self.vscode.installed.iter().any(|extension| extension.has_id(id))
    }

    pub(super) fn is_disabled(&self, id: &str) -> bool {
        self.vscode.disabled.contains(&id.to_lowercase())
    }

    pub(super) fn is_busy(&self, id: &str) -> bool {
        self.busy.contains(id)
    }

    /// Whether `id` is installed, enabled and has code: the extension host runs it, and its programs may hold its files.
    fn runs_in_host(&self, id: &str) -> bool {
        !self.is_disabled(id) && self.vscode.installed.iter().any(|extension| extension.has_id(id) && extension.has_code)
    }

    pub(super) fn install_vscode(&mut self, id: String, cx: &mut Context<Self>) {
        // An update replaces files the running extension uses: stop it first, like an uninstall.
        let stops_host = self.runs_in_host(&id);
        self.run_change(id.clone(), stops_host, cx, move || {
            if stops_host {
                ext_host_ui::stop_hosts_running(&id);
            }
            Ok(Outcome::Installed(vscode_ext::install(&id)?))
        });
    }

    pub(super) fn uninstall_vscode(&mut self, id: String, cx: &mut Context<Self>) {
        let stops_host = self.runs_in_host(&id);
        self.run_change(id.clone(), stops_host, cx, move || {
            // Stopped first, so the extension can't start its programs again while its folder is deleted.
            if stops_host {
                ext_host_ui::stop_hosts_running(&id);
            }
            vscode_ext::set_disabled(&id, false)?;
            vscode_ext::uninstall(&id).map(Outcome::Removed)
        });
    }

    pub(super) fn set_vscode_disabled(&mut self, id: String, disabled: bool, cx: &mut Context<Self>) {
        self.run_change(id.clone(), false, cx, move || vscode_ext::set_disabled(&id, disabled).map(|()| Outcome::Toggled { disabled }));
    }

    pub(super) fn pick_vsix_file(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Install from VSIX".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(files))) = picked.await else { return };
            let Some(file) = files.into_iter().next() else { return };
            this.update(cx, |this, cx| {
                if !file.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("vsix")) {
                    this.notice = Some("Pick a .vsix file.".to_string());
                    cx.notify();
                    return;
                }
                this.run_change(VSIX_FILE_JOB.to_string(), false, cx, move || Ok(Outcome::Installed(vscode_ext::install_vsix_file(&file)?)));
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn is_installing_vsix_file(&self) -> bool {
        self.busy.contains(VSIX_FILE_JOB)
    }

    /// Runs `change` off the UI thread, then reloads the installed list and restarts the extension host.
    /// `stops_host`: `change` stops the host first, so it starts again even when the change fails.
    fn run_change(&mut self, job: String, stops_host: bool, cx: &mut Context<Self>, change: impl FnOnce() -> Result<Outcome> + Send + 'static) {
        self.busy.insert(job.clone());
        self.notice = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let outcome = cx.background_executor().spawn(async move { change().map(|outcome| (outcome, vscode_ext::installed_all(), vscode_ext::disabled_ids())) }).await;
            this.update(cx, |this, cx| this.finish_change(job, stops_host, outcome, cx)).ok();
        })
        .detach();
    }

    fn finish_change(&mut self, job: String, stops_host: bool, outcome: Result<(Outcome, Vec<InstalledExtension>, Vec<String>)>, cx: &mut Context<Self>) {
        self.busy.remove(&job);
        match outcome {
            Ok((outcome, installed, disabled)) => {
                self.vscode.installed = installed;
                self.vscode.disabled = disabled;
                self.notice = Some(match outcome {
                    Outcome::Installed(extension) => {
                        theme::load_vscode_extension_themes(&extension, cx);
                        self.updates.remove(&extension.id.to_lowercase());
                        let notice = installed_notice(&extension);
                        self.select(extension.id.clone(), cx);
                        notice
                    }
                    Outcome::Removed(vscode_ext::Removal::Done) => format!("Removed {job}. Restart Mirai to drop its themes, snippets and languages."),
                    Outcome::Removed(vscode_ext::Removal::AtNextStart) => format!("Removed {job}. A few of its files were in use; they go when Mirai restarts."),
                    Outcome::Toggled { disabled: true } => format!("Disabled {job}."),
                    Outcome::Toggled { disabled: false } => format!("Enabled {job}."),
                });
                crate::settings_view::refresh_icon_theme_names();
                // Extensions with code start (or stop) with the extension host, which starts again with them.
                ext_host_ui::ExtHost::global(cx).update(cx, |host, cx| host.restart_current(cx));
                cx.refresh_windows();
            }
            Err(error) => {
                self.notice = Some(if job == VSIX_FILE_JOB { format!("Could not install the VSIX: {error:#}") } else { format!("Could not change {job}: {error:#}") });
                // The host was stopped for the change: bring the extensions back.
                if stops_host {
                    ext_host_ui::ExtHost::global(cx).update(cx, |host, cx| host.restart_current(cx));
                }
            }
        }
        cx.notify();
    }
}

fn installed_notice(extension: &InstalledExtension) -> String {
    let kinds = extension.contributes.kinds();
    let has_themes = kinds.iter().any(|kind| kind == "themes");
    let rest: Vec<&str> = kinds.iter().map(String::as_str).filter(|kind| *kind != "themes").collect();
    let name = &extension.display_name;
    if extension.has_code && kinds.is_empty() {
        return format!("Installed {name}. It is running now.");
    }
    match (has_themes, rest.is_empty()) {
        (true, true) => format!("Installed {name}. Its themes are in the theme picker."),
        (true, false) => format!("Installed {name}. Its themes are in the theme picker; restart Mirai to load its {}.", rest.join(", ")),
        _ => format!("Installed {name}. Restart Mirai to load its {}.", rest.join(", ")),
    }
}

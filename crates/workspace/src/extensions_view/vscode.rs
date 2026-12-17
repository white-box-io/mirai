//! Search Open VSX, install and uninstall into `~/.mirai/vscode-extensions`.
//! What an extension declares is used: colour themes, icon themes, snippets, language settings and grammars.

use anyhow::Result;
use gpui_kit::*;
use std::time::Duration;
use vscode_ext::{InstalledExtension, Listing};

use super::ExtensionsView;

/// How many search results to fetch; the page shows them `PAGE_SIZE` at a time.
const RESULT_LIMIT: usize = 100;

/// Key in `busy` while a picked VSIX file installs.
const VSIX_FILE_JOB: &str = "vsix-file";

#[derive(Default)]
pub(super) struct VsCodeState {
    pub(super) results: VsCodeResults,
    pub(super) installed: Vec<InstalledExtension>,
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

/// What happened to an installed extension, for the notice.
enum Outcome {
    Installed(InstalledExtension),
    /// It declares nothing Mirai can use, so it was removed again.
    NothingUsable(String),
    Removed,
}

impl ExtensionsView {
    pub(super) fn start_search(&mut self, delay: Duration, cx: &mut Context<Self>) {
        self.vscode.request += 1;
        self.vscode.started = true;
        self.page = 0;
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
            let installed = cx.background_executor().spawn(async move { vscode_ext::installed() }).await;
            this.update(cx, |this, cx| {
                this.vscode.installed = installed;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn is_vscode_installed(&self, id: &str) -> bool {
        self.vscode.installed.iter().any(|extension| extension.id == id)
    }

    pub(super) fn install_vscode(&mut self, id: String, cx: &mut Context<Self>) {
        self.run_vscode_change(id, true, cx);
    }

    pub(super) fn uninstall_vscode(&mut self, id: String, cx: &mut Context<Self>) {
        self.run_vscode_change(id, false, cx);
    }

    pub(super) fn pick_vsix_file(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some("Install from VSIX".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(files))) = picked.await else { return };
            let Some(file) = files.into_iter().next() else { return };
            this.update(cx, |this, cx| this.install_vsix_file(file, cx)).ok();
        })
        .detach();
    }

    fn install_vsix_file(&mut self, file: std::path::PathBuf, cx: &mut Context<Self>) {
        if !file.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("vsix")) {
            self.notice = Some("Pick a .vsix file.".to_string());
            cx.notify();
            return;
        }
        self.busy.insert(VSIX_FILE_JOB.to_string());
        self.notice = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move {
                    let outcome = keep_if_usable(vscode_ext::install_vsix_file(&file)?)?;
                    Ok((outcome, vscode_ext::installed()))
                })
                .await;
            this.update(cx, |this, cx| this.finish_vscode_change(VSIX_FILE_JOB.to_string(), outcome, cx)).ok();
        })
        .detach();
    }

    pub(super) fn is_installing_vsix_file(&self) -> bool {
        self.busy.contains(VSIX_FILE_JOB)
    }

    fn run_vscode_change(&mut self, id: String, install: bool, cx: &mut Context<Self>) {
        self.busy.insert(id.clone());
        self.notice = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let job_id = id.clone();
            let outcome = cx
                .background_executor()
                .spawn(async move {
                    let outcome = if install { install_keeping_usable(&job_id)? } else { vscode_ext::uninstall(&job_id).map(|()| Outcome::Removed)? };
                    Ok((outcome, vscode_ext::installed()))
                })
                .await;
            this.update(cx, |this, cx| this.finish_vscode_change(id, outcome, cx)).ok();
        })
        .detach();
    }

    fn finish_vscode_change(&mut self, id: String, outcome: Result<(Outcome, Vec<InstalledExtension>)>, cx: &mut Context<Self>) {
        self.busy.remove(&id);
        match outcome {
            Ok((outcome, installed)) => {
                self.vscode.installed = installed;
                self.notice = Some(match outcome {
                    Outcome::Installed(extension) => {
                        theme::load_vscode_extension_themes(&extension, cx);
                        installed_notice(&extension)
                    }
                    Outcome::NothingUsable(name) => format!(
                        "{name} has no themes, icon themes, snippets, languages or grammars, so it was not kept."
                    ),
                    Outcome::Removed => format!("Removed {id}. Restart Mirai to drop its themes, snippets and languages."),
                });
                crate::settings_view::refresh_icon_theme_names();
                cx.refresh_windows();
            }
            Err(error) if id == VSIX_FILE_JOB => self.notice = Some(format!("Could not install the VSIX: {error:#}")),
            Err(error) => self.notice = Some(format!("Could not change {id}: {error:#}")),
        }
        cx.notify();
    }
}

/// Installs, then removes the extension again if it declares nothing Mirai can use.
fn install_keeping_usable(id: &str) -> Result<Outcome> {
    keep_if_usable(vscode_ext::install(id)?)
}

fn keep_if_usable(extension: InstalledExtension) -> Result<Outcome> {
    if extension.contributes.is_empty() {
        let name = if extension.display_name.is_empty() { extension.id.clone() } else { extension.display_name.clone() };
        vscode_ext::uninstall(&extension.id)?;
        return Ok(Outcome::NothingUsable(name));
    }
    Ok(Outcome::Installed(extension))
}

fn installed_notice(extension: &InstalledExtension) -> String {
    let kinds = extension.contributes.kinds();
    let has_themes = kinds.iter().any(|kind| kind == "themes");
    let rest: Vec<&str> = kinds.iter().map(String::as_str).filter(|kind| *kind != "themes").collect();
    let name = &extension.display_name;
    match (has_themes, rest.is_empty()) {
        (true, true) => format!("Installed {name}. Its themes are in the theme picker."),
        (true, false) => format!("Installed {name}. Its themes are in the theme picker; restart Mirai to load its {}.", rest.join(", ")),
        _ => format!("Installed {name}. Restart Mirai to load its {}.", rest.join(", ")),
    }
}

//! Saving files and designs: PDF, PNG, print, my designs, my templates.

use std::path::{Path, PathBuf};

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{WindowExt as _, v_flex};
use gpui_kit::*;
use qr_studio::store::Kind;

use super::QrStudioView;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Export {
    Pdf,
    Png,
}

/// Where saved files go by default: `Documents/Mirai QR`.
fn export_folder() -> PathBuf {
    let folder = paths::home_dir().join("Documents").join("Mirai QR");
    let _ = std::fs::create_dir_all(&folder);
    folder
}

fn file_stem(name: &str) -> String {
    let clean: String = name.chars().map(|character| if character.is_alphanumeric() || character == '-' { character } else { '_' }).collect();
    if clean.trim_matches('_').is_empty() { "qr-design".into() } else { clean }
}

fn write_export(document: &qr_studio::document::Document, kind: Export, target: &Path) -> Result<String, String> {
    match kind {
        Export::Pdf => {
            let bytes = qr_studio::export::export_pdf(document)?;
            std::fs::write(target, bytes).map_err(|error| error.to_string())?;
            Ok(format!("Saved {}", target.display()))
        }
        Export::Png => {
            let pages = qr_studio::render::page_count(document);
            for index in 0..pages {
                let bytes = qr_studio::export::export_png(document, index)?;
                let file = if pages == 1 { target.to_path_buf() } else { target.with_file_name(format!("{}-{}.png", target.file_stem().and_then(|stem| stem.to_str()).unwrap_or("qr"), index + 1)) };
                std::fs::write(file, bytes).map_err(|error| error.to_string())?;
            }
            Ok(if pages == 1 { format!("Saved {}", target.display()) } else { format!("Saved {pages} PNG files next to {}", target.display()) })
        }
    }
}

/// Sends the PDF to the printer; when nothing can print it, opens it instead.
fn print_file(path: &Path) -> Result<(), String> {
    let quoted = path.to_string_lossy().replace('\'', "''");
    let run = |verb: &str| {
        let mut command = std::process::Command::new("powershell");
        command.args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &format!("Start-Process -FilePath '{quoted}' -Verb {verb}")]);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
        command.status().map(|status| status.success()).unwrap_or(false)
    };
    if run("Print") || run("Open") { Ok(()) } else { Err("No program could print or open the PDF".into()) }
}

impl QrStudioView {
    pub(super) fn export_to_file(&mut self, kind: Export, window: &mut Window, cx: &mut Context<Self>) {
        let extension = if kind == Export::Pdf { "pdf" } else { "png" };
        let suggested = format!("{}.{extension}", file_stem(&self.design_name));
        let picked = cx.prompt_for_new_path(&export_folder(), Some(&suggested));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(target))) = picked.await else { return };
            let Ok(document) = this.update(cx, |this, _| this.document.clone()) else { return };
            let outcome = cx.background_executor().spawn(async move { write_export(&document, kind, &target) }).await;
            let _ = this.update_in(cx, |_, window, cx| window.push_notification(outcome.unwrap_or_else(|error| format!("Export failed: {error}")), cx));
        })
        .detach();
    }

    pub(super) fn print_document(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let document = self.document.clone();
        let target = std::env::temp_dir().join(format!("{}-print.pdf", file_stem(&self.design_name)));
        cx.spawn_in(window, async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move {
                    let bytes = qr_studio::export::export_pdf(&document)?;
                    std::fs::write(&target, bytes).map_err(|error| error.to_string())?;
                    print_file(&target)
                })
                .await;
            let message = match outcome {
                Ok(()) => "Sent to the printer".to_string(),
                Err(error) => format!("Print failed: {error}"),
            };
            let _ = this.update_in(cx, |_, window, cx| window.push_notification(message, cx));
        })
        .detach();
    }

    /// "Save design": overwrite when it already has a name, else ask.
    pub(super) fn save_design(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.design_id.clone() {
            Some(id) => self.write_saved(Kind::Design, &self.design_name.clone(), Some(id), window, cx),
            None => self.ask_name(Kind::Design, window, cx),
        }
    }

    pub(super) fn ask_name(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity();
        let start = if kind == Kind::Design && self.design_name != "Untitled" { self.design_name.clone() } else { String::new() };
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Name").default_value(start));
        let (title, button) = if kind == Kind::Design { ("Save design", "Save") } else { ("Save as template", "Save template") };
        window.open_dialog(cx, move |dialog, _, _| {
            let (name, view) = (name.clone(), view.clone());
            dialog
                .title(title)
                .w(px(420.))
                .child(v_flex().gap_2().child(Input::new(&name)))
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().child(Button::new("qr-name-cancel").label("Cancel").outline()))
                        .child(DialogAction::new().child(Button::new("qr-name-save").label(button).primary())),
                )
                .on_ok(move |_, window, cx| {
                    let typed = name.read(cx).value().trim().to_string();
                    if typed.is_empty() {
                        window.push_notification("Type a name first.", cx);
                        return false;
                    }
                    view.update(cx, |this, cx| this.write_saved(kind, &typed, None, window, cx));
                    true
                })
        });
    }

    fn write_saved(&mut self, kind: Kind, name: &str, existing: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        match self.store.save(kind, name, &self.document, existing.as_deref()) {
            Ok(id) => {
                if kind == Kind::Design {
                    self.design_id = Some(id);
                    self.design_name = name.to_string();
                }
                let what = if kind == Kind::Design { "Design" } else { "Template" };
                window.push_notification(format!("{what} saved: {name}"), cx);
                cx.notify();
            }
            Err(error) => window.push_notification(format!("Could not save: {error}"), cx),
        }
    }

    pub(super) fn open_saved(&mut self, kind: Kind, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((name, document)) = self.store.load(kind, id) else {
            window.push_notification("That file could not be opened.", cx);
            return;
        };
        self.load_document(document, window, cx);
        if kind == Kind::Design {
            self.design_id = Some(id.to_string());
            self.design_name = name;
        } else {
            self.design_id = None;
            self.design_name = name;
        }
        self.sync_fields(window, cx);
    }

    pub(super) fn start_from(&mut self, name: &str, document: qr_studio::document::Document, window: &mut Window, cx: &mut Context<Self>) {
        self.load_document(document, window, cx);
        self.design_id = None;
        self.design_name = name.to_string();
        self.sync_fields(window, cx);
    }

    /// Copies a picked picture into the studio folder, then hands the new path on.
    pub(super) fn pick_picture(&mut self, window: &mut Window, cx: &mut Context<Self>, then: impl FnOnce(&mut Self, String, &mut Window, &mut Context<Self>) + 'static) {
        let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(files))) = picked.await else { return };
            let Some(source) = files.into_iter().next() else { return };
            let _ = this.update_in(cx, |this, window, cx| match this.store.import_asset(&source) {
                Ok(path) => then(this, path, window, cx),
                Err(error) => window.push_notification(format!("Could not use that picture: {error}"), cx),
            });
        })
        .detach();
    }
}

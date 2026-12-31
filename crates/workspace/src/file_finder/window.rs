use super::*;

impl MiraiWindow {
    pub(crate) fn on_open_file_finder(&mut self, _: &OpenFileFinder, window: &mut Window, cx: &mut Context<Self>) {
        self.open_quick_open("", window, cx);
    }

    pub(crate) fn on_open_command_palette(&mut self, _: &OpenCommandPalette, window: &mut Window, cx: &mut Context<Self>) {
        self.open_quick_open(">", window, cx);
    }

    pub(crate) fn on_show_shortcuts(&mut self, _: &ShowShortcuts, window: &mut Window, cx: &mut Context<Self>) {
        self.open_quick_open("?", window, cx);
    }

    pub(crate) fn on_go_to_symbol(&mut self, _: &GoToSymbol, window: &mut Window, cx: &mut Context<Self>) {
        self.open_quick_open("@", window, cx);
    }

    pub(crate) fn on_go_to_workspace_symbol(&mut self, _: &GoToWorkspaceSymbol, window: &mut Window, cx: &mut Context<Self>) {
        self.open_quick_open("#", window, cx);
    }

    pub(crate) fn on_go_to_line(&mut self, _: &GoToLine, window: &mut Window, cx: &mut Context<Self>) {
        self.open_quick_open(":", window, cx);
    }

    /// "Run task…": the quick open box over the project's tasks.json tasks and the tasks extensions provide (asked
    /// for again now; the box lists what they gave last time).
    pub(crate) fn open_task_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh_extension_tasks(cx);
        self.open_quick_open(TASK_PREFIX, window, cx);
    }

    fn open_quick_open(&mut self, prefix: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let root = self.project_panel.read(cx).root().map(Path::to_path_buf);
        let editor_name = self.showing_file(cx).then(|| self.editor_pane.read(cx).active_file_path().and_then(|path| path.file_name()).map(|name| name.to_string_lossy().into_owned())).flatten();
        let symbol_job = if editor_name.is_some() { self.editor_pane.read(cx).symbol_job(cx) } else { None };
        let workspace_context = root.is_some().then(|| Arc::new(self.editor_pane.read(cx).workspace_symbol_context()));
        let mirai = cx.entity().downgrade();
        let callbacks = Callbacks {
            open_file: Rc::new({
                let mirai = mirai.clone();
                move |path, window, cx| {
                    let _ = mirai.update(cx, |this, cx| this.open_found_file(path, window, cx));
                }
            }),
            open_file_at: Rc::new({
                let mirai = mirai.clone();
                move |path, line, window, cx| {
                    let _ = mirai.update(cx, |this, cx| this.open_file_at(path, line, window, cx));
                }
            }),
            go_to_line: Rc::new({
                let mirai = mirai.clone();
                move |line, column, window, cx| {
                    let _ = mirai.update(cx, |this, cx| this.editor_pane.update(cx, |pane, cx| pane.go_to_line(line, column, window, cx)));
                }
            }),
            run_task: Rc::new(move |label, window, cx| {
                let _ = mirai.update(cx, |this, cx| this.run_task_labelled(&label, window, cx));
            }),
        };
        let finder = cx.new(|cx| FileFinder::new(root, editor_name, symbol_job, workspace_context, prefix, callbacks, window, cx));
        let focus_finder = finder.clone();
        window.defer(cx, move |window, cx| focus_finder.read(cx).input_focus(cx).focus(window, cx));
        agent::sounds::play(agent::sounds::Sound::DialogOpen);
        window.open_dialog(cx, move |dialog, _, _| {
            let finder = finder.clone();
            dialog.close_button(false).p_0().content(move |content, _, _| content.child(finder.clone()))
        });
    }

    fn open_found_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.open_file(path.clone(), window, cx);
        self.project_panel.update(cx, |panel, cx| panel.reveal_now(&path, cx));
    }
}

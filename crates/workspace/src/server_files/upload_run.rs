use super::*;

impl MiraiWindow {
    /// Same as `upload_list`; `observer` hears each file's result and the final counts (the deploy drawer uses it).
    pub(crate) fn upload_list_observed(&mut self, paths: Vec<PathBuf>, force: bool, observer: Option<UploadObserver>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(connection) = paths.first().and_then(|path| office::connection_for(&path.to_string_lossy())) else { return };
        self.project_panel.update(cx, |panel, cx| panel.start_upload_progress(&paths, cx));
        for path in &paths {
            self.thread_uploads.progress.insert(path.clone(), UploadProgress::Waiting);
        }
        self.show_notice(format!("Uploading {} file(s)...", paths.len()), cx);
        
        // Track in transfers panel
        let title = if paths.len() == 1 { 
            paths[0].file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".to_string()) 
        } else { 
            format!("{} files", paths.len()) 
        };
        let transfer_id = self.transfers.start_tracking_upload(title, &paths);
        
        let files: Vec<String> = paths.iter().map(|path| path.to_string_lossy().into_owned()).collect();
        let (sender, receiver) = std::sync::mpsc::channel::<UploadEvent>();
        std::thread::spawn(move || {
            let outcome = office::remote::upload_files_each(&connection, &files, force, |result| {
                let _ = sender.send(UploadEvent::File(result));
            });
            if let Err(error) = outcome {
                let _ = sender.send(UploadEvent::Failed(format!("{error:#}")));
            }
        });
        let receiver = std::sync::Arc::new(std::sync::Mutex::new(receiver));
        cx.spawn_in(window, async move |this, cx| {
            let (mut uploaded, mut problems) = (0usize, 0usize);
            loop {
                let receiver = receiver.clone();
                let next = cx.background_executor().spawn(async move { receiver.lock().ok().and_then(|receiver| receiver.recv().ok()) }).await;
                let Some(event) = next else { break };
                let _ = this.update(cx, |this, cx| {
                    // Update transfer progress
                    match &event {
                        UploadEvent::File(result) => {
                            this.transfers.update_upload(transfer_id, result);
                        }
                        UploadEvent::Failed(message) => {
                            this.transfers.set_upload_error(transfer_id, message.clone());
                        }
                    }
                    
                    match event {
                        UploadEvent::File(result) => {
                            let progress = if result.uploaded { UploadProgress::Done } else { UploadProgress::Failed(result.note.clone()) };
                            if result.uploaded {
                                uploaded += 1;
                                crate::live_server::forget_live_note(Path::new(&result.file));
                            } else {
                                problems += 1;
                            }
                            this.thread_uploads.progress.insert(PathBuf::from(&result.file), progress.clone());
                            this.project_panel.update(cx, |panel, cx| panel.set_upload_progress(PathBuf::from(&result.file), progress, cx));
                            if let Some(observer) = &observer {
                                observer(UploadObserved::File { path: PathBuf::from(&result.file), uploaded: result.uploaded, note: result.note.clone() }, cx);
                            }
                        }
                        UploadEvent::Failed(message) => this.show_notice(format!("Upload failed: {message}"), cx),
                    }
                });
            }
            let _ = this.update(cx, |this, cx| {
                // Mark transfer as finished
                this.transfers.finish_upload(transfer_id);
                crate::editor_split_upload::finish_upload_status(problems == 0);

                crate::editor_header::invalidate_server_state();
                this.thread_uploads.mark_stale();
                let message = if problems == 0 { format!("Uploaded {uploaded} file(s), verified") } else { format!("Uploaded {uploaded}; {problems} not uploaded (hover the red mark for why)") };
                agent::sounds::play(if problems == 0 { agent::sounds::Sound::UploadDone } else { agent::sounds::Sound::Error });
                this.show_notice(message, cx);
                if let Some(observer) = &observer {
                    observer(UploadObserved::Finished { uploaded, problems }, cx);
                    let summary = format!("Deploy finished: {uploaded} uploaded, {problems} skipped or failed");
                    this.record_notice(if problems == 0 { NoticeTopic::Upload } else { NoticeTopic::Error }, summary, None, cx);
                }
            });
        })
        .detach();
    }

    /// Looks up the project link, runs `job` on a background thread, then `done` on the UI thread.
    pub(super) fn run_server_job<T: Send + 'static>(
        &mut self,
        path: PathBuf,
        working: &'static str,
        job: impl FnOnce(&Connection, &str) -> anyhow::Result<T> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let file = path.to_string_lossy().into_owned();
        let Some(connection) = office::connection_for(&file) else {
            self.show_notice("This folder is not linked to a server".to_string(), cx);
            return;
        };
        self.show_notice(format!("{working} {}...", file_name(&path)), cx);
        let work = cx.background_executor().spawn(async move { job(&connection, &file) });
        cx.spawn_in(window, async move |this, cx| {
            let outcome = work.await;
            let _ = this.update_in(cx, |this, window, cx| match outcome {
                Ok(value) => done(this, value, window, cx),
                Err(error) => this.show_notice(format!("{working} failed: {error:#}"), cx),
            });
        })
        .detach();
    }
}

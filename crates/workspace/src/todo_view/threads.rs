use super::*;

impl TodoView {
    /// Rows in the order they show, leaving out folded groups.
    pub(crate) fn visible_ids(&self) -> Vec<u64> {
        self.store.grouped(&self.filter).into_iter().filter(|(status, _)| !self.collapsed.contains(status)).flat_map(|(_, todos)| todos.into_iter().map(|todo| todo.id)).collect()
    }

    pub(crate) fn thread_state(&self, todo: &Todo) -> Option<ThreadState> {
        let thread_id = todo.thread_id.as_ref()?;
        self.hub.read().thread(thread_id).map(|thread| thread.state)
    }

    pub(crate) fn open_thread(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(thread_id) = self.store.get(id).and_then(|todo| todo.thread_id.clone()) {
            cx.emit(TodoEvent::OpenThread(thread_id));
        }
    }

    pub(super) fn todo_prompt(&self, todo: &Todo) -> String {
        format!(
            "Todo {} in this project: {}\n\n{}\n\nWhen it is done, mark it done with the todo_update tool (id {}).",
            self.store.display_id(todo),
            todo.title,
            todo.description,
            self.store.display_id(todo)
        )
    }

    pub(crate) fn race_todo(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(todo) = self.store.get(id).cloned() else { return };
        cx.emit(TodoEvent::Race { folder: self.folder.clone(), prompt: self.todo_prompt(&todo), todo_id: id });
    }

    pub(crate) fn set_race_todos(&mut self, todo_ids: Vec<u64>, cx: &mut Context<Self>) {
        self.race_todo_ids = todo_ids;
        cx.notify();
    }

    pub(crate) fn open_race(&mut self, id: u64, cx: &mut Context<Self>) {
        cx.emit(TodoEvent::OpenRace { todo_id: id });
    }

    /// The race winner's thread becomes this todo's thread.
    pub(crate) fn attach_thread(&mut self, id: u64, thread_id: String, cx: &mut Context<Self>) {
        if let Some(todo) = self.store.get_mut(id) {
            todo.thread_id = Some(thread_id);
            todo.status = Status::InProgress;
        }
        self.persist();
        cx.notify();
    }

    pub(crate) fn send_to_agent(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(todo) = self.store.get(id).cloned() else { return };
        let prompt = self.todo_prompt(&todo);
        let (hub, folder) = (self.hub.clone(), self.folder.clone());
        let agent_id = if self.agent_choice.agent_id.is_empty() { "auto".to_string() } else { self.agent_choice.agent_id.clone() };
        let model = Some(self.agent_choice.model.clone()).filter(|model| !model.is_empty());
        self.message = Some("Starting an agent…".to_string());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let call = HubCall::StartTask { agent_id, prompt, cwd: Some(folder), model, owns: Vec::new(), template: None, parent_thread_id: None };
            let answer = hub.call(call).await;
            let thread_id = answer.as_ref().ok().and_then(|answer| answer.get("threadId")).and_then(|value| value.as_str()).map(String::from);
            let error = match &answer {
                Ok(answer) => answer.get("error").and_then(|error| error.as_str()).unwrap_or("could not start").to_string(),
                Err(error) => error.to_string(),
            };
            let _ = this.update(cx, |this, cx| match thread_id {
                Some(thread_id) => this.link_thread(id, thread_id, cx),
                None => {
                    this.message = Some(format!("No agent started: {error}"));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn link_thread(&mut self, id: u64, thread_id: String, cx: &mut Context<Self>) {
        if let Some(todo) = self.store.get_mut(id) {
            todo.thread_id = Some(thread_id.clone());
            todo.status = Status::InProgress;
        }
        self.persist();
        self.message = None;
        cx.emit(TodoEvent::OpenThread(thread_id));
        cx.notify();
    }

    pub(super) fn set_project(&mut self, folder: String, cx: &mut Context<Self>) {
        self.picked_project = true;
        self.load_project(folder, cx);
    }

    pub(super) fn project_choices(&self) -> Vec<(String, String)> {
        let list = self.hub.read().project_list();
        let text = |project: &serde_json::Value, key: &str| project.get(key).and_then(|value| value.as_str()).unwrap_or_default().to_string();
        list.get("projects")
            .and_then(|projects| projects.as_array())
            .map(|projects| {
                projects
                    .iter()
                    .filter(|project| !project.get("archived").and_then(|archived| archived.as_bool()).unwrap_or(false))
                    .map(|project| (text(project, "folder"), text(project, "name")))
                    .filter(|(folder, _)| !folder.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    }
}

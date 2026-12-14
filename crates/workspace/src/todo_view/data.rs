use super::*;

impl TodoView {
    /// Called when the page is opened: follows the project the window works in, unless one was picked here.
    pub(crate) fn shown(&mut self, cx: &mut Context<Self>) {
        self.wants_focus = true;
        let working = self.hub.read().working_folder.clone();
        if !self.picked_project && !working.is_empty() && working != self.folder {
            self.load_project(working, cx);
        }
        cx.notify();
    }

    pub(super) fn load_project(&mut self, folder: String, cx: &mut Context<Self>) {
        self.store = TodoStore::load(&folder);
        self.stamp = file_stamp(&folder);
        self.agent_choice = crate::todo_agent::saved_choice(&folder);
        self.folder = folder;
        self.cursor = None;
        self.selected.clear();
        self.detail = None;
        self.note = None;
        cx.notify();
    }

    pub(super) fn reload_if_changed(&mut self, cx: &mut Context<Self>) {
        let stamp = file_stamp(&self.folder);
        if stamp == self.stamp {
            return;
        }
        self.store = TodoStore::load(&self.folder);
        self.stamp = stamp;
        if self.detail.as_ref().is_some_and(|detail| self.store.get(detail.id).is_none()) {
            self.detail = None;
        }
        if self.note.as_ref().is_some_and(|note| self.store.note(note.id).is_none()) {
            self.note = None;
        }
        cx.notify();
    }

    pub(crate) fn persist(&mut self) {
        self.store.save();
        self.stamp = file_stamp(&self.folder);
    }

    pub(crate) fn add_from_quick_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.quick_add.read(cx).value().trim().to_string();
        if title.is_empty() {
            return;
        }
        let id = self.store.add(&title);
        if let Some(status) = self.filter.status {
            self.set_status_quiet(id, status);
        }
        if let Some(priority) = self.filter.priority {
            if let Some(todo) = self.store.get_mut(id) {
                todo.priority = priority;
            }
        }
        self.persist();
        self.cursor = Some(id);
        self.quick_add.update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    pub(super) fn set_status_quiet(&mut self, id: u64, status: Status) {
        if let Some(todo) = self.store.get_mut(id) {
            todo.status = status;
        }
    }

    pub(crate) fn set_status(&mut self, id: u64, status: Status, cx: &mut Context<Self>) {
        self.set_status_quiet(id, status);
        self.persist();
        cx.notify();
    }

    pub(crate) fn set_priority(&mut self, id: u64, priority: Priority, cx: &mut Context<Self>) {
        if let Some(todo) = self.store.get_mut(id) {
            todo.priority = priority;
        }
        self.persist();
        cx.notify();
    }

    pub(crate) fn delete_todo(&mut self, id: u64, cx: &mut Context<Self>) {
        self.store.remove(id);
        self.selected.remove(&id);
        if self.cursor == Some(id) {
            self.cursor = None;
        }
        if self.detail.as_ref().is_some_and(|detail| detail.id == id) {
            self.detail = None;
        }
        self.persist();
        cx.notify();
    }

    pub(crate) fn toggle_done(&mut self, id: u64, cx: &mut Context<Self>) {
        let done = self.store.get(id).is_some_and(|todo| todo.status == Status::Done);
        self.set_status(id, if done { Status::Todo } else { Status::Done }, cx);
    }

    pub(crate) fn toggle_group(&mut self, status: Status, cx: &mut Context<Self>) {
        if !self.collapsed.remove(&status) {
            self.collapsed.insert(status);
        }
        cx.notify();
    }
}

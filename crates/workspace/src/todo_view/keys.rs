use super::*;

impl TodoView {
    pub(super) fn typing(&self, window: &Window, cx: &App) -> bool {
        let mut handles = vec![self.search.read(cx).focus_handle(cx), self.quick_add.read(cx).focus_handle(cx)];
        if let Some(detail) = &self.detail {
            handles.extend(detail.focus_handles(cx));
        }
        if let Some(note) = &self.note {
            handles.extend(note.focus_handles(cx));
        }
        handles.iter().any(|handle| handle.is_focused(window))
    }

    pub(super) fn move_cursor(&mut self, step: isize, cx: &mut Context<Self>) {
        let ids = self.visible_ids();
        if ids.is_empty() {
            return;
        }
        let position = self.cursor.and_then(|cursor| ids.iter().position(|id| *id == cursor));
        let next = match position {
            Some(position) => (position as isize + step).clamp(0, ids.len() as isize - 1) as usize,
            None => 0,
        };
        self.cursor = Some(ids[next]);
        cx.notify();
    }

    /// The rows an action applies to: the ticked ones, or the one under the cursor.
    pub(super) fn target_ids(&self) -> Vec<u64> {
        if !self.selected.is_empty() {
            return self.visible_ids().into_iter().filter(|id| self.selected.contains(id)).collect();
        }
        self.cursor.into_iter().collect()
    }

    pub(super) fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform || self.typing(window, cx) {
            return;
        }
        let key = event.keystroke.key.as_str();
        if self.tab == Tab::Notes {
            if key == "c" {
                self.new_note(window, cx);
                cx.stop_propagation();
            }
            return;
        }
        match key {
            "j" | "down" => self.move_cursor(1, cx),
            "k" | "up" => self.move_cursor(-1, cx),
            "enter" => {
                if let Some(id) = self.cursor {
                    self.open_detail(id, window, cx);
                }
            }
            "x" => {
                if let Some(id) = self.cursor {
                    if !self.selected.remove(&id) {
                        self.selected.insert(id);
                    }
                    cx.notify();
                }
            }
            "s" => self.cycle_for_targets(true, cx),
            "p" => self.cycle_for_targets(false, cx),
            "delete" | "backspace" => {
                for id in self.target_ids() {
                    self.delete_todo(id, cx);
                }
                self.selected.clear();
            }
            "c" => self.focus_quick_add(window, cx),
            "escape" => {
                if self.detail.is_some() {
                    self.detail = None;
                } else {
                    self.selected.clear();
                }
                cx.notify();
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    pub(super) fn cycle_for_targets(&mut self, status: bool, cx: &mut Context<Self>) {
        for id in self.target_ids() {
            let Some(todo) = self.store.get(id) else { continue };
            if status {
                self.set_status(id, todo.status.next(), cx);
            } else {
                self.set_priority(id, todo.priority.next(), cx);
            }
        }
    }

    pub(crate) fn focus_quick_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = Tab::Issues;
        let handle = self.quick_add.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
        cx.notify();
    }

    pub(super) fn start_resize(&mut self) {
        self.resizing = true;
    }

    pub(super) fn stop_resize(&mut self) {
        if self.resizing {
            self.resizing = false;
            save_detail_width();
        }
    }

    pub(super) fn resize_detail(&mut self, mouse_x: Pixels, cx: &mut Context<Self>) {
        if !self.resizing {
            return;
        }
        let (left, width) = (f32::from_bits(ROOT_LEFT.load(Ordering::Relaxed)), root_width());
        let wanted = (left + width - f32::from(mouse_x)).clamp(MIN_DETAIL_WIDTH, (width * MAX_DETAIL_SHARE).max(MIN_DETAIL_WIDTH));
        DETAIL_WIDTH.store(wanted.to_bits(), Ordering::Relaxed);
        cx.notify();
    }
}

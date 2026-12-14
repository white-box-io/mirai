//! UI test hooks. GPUI keeps no public list of painted elements, so an element that tests must find adds
//! `.probe(id, kind, label)`: while it paints it records its id and window bounds here.
//! Recording is off until Dev MCP is switched on (Settings → Advanced); off costs one bool check per probe.

mod agent_busy;
mod registry;

use gpui::ParentElement;

pub use agent_busy::{AgentAim, BUSY_FOR, agent_aim, agent_busy, note_agent_action, note_agent_aim};

pub use registry::{ProbeEntry, entries_since, is_recording, set_recording, set_state_provider, state_snapshot};

pub trait ProbeExt: ParentElement + Sized {
    /// Records this element (kind: "button", "row", "panel", "input", ...) while it paints.
    fn probe(self, id: impl Into<String>, kind: &'static str, label: impl Into<String>) -> Self;

    /// Like `probe`, and also reports whether `focus_handle` has focus.
    fn probe_focus(self, id: impl Into<String>, kind: &'static str, label: impl Into<String>, focus_handle: &gpui::FocusHandle) -> Self;
}

impl<Element: ParentElement> ProbeExt for Element {
    fn probe(self, id: impl Into<String>, kind: &'static str, label: impl Into<String>) -> Self {
        self.child(registry::probe_canvas(id.into(), kind, label.into(), None))
    }

    fn probe_focus(self, id: impl Into<String>, kind: &'static str, label: impl Into<String>, focus_handle: &gpui::FocusHandle) -> Self {
        self.child(registry::probe_canvas(id.into(), kind, label.into(), Some(focus_handle.clone())))
    }
}

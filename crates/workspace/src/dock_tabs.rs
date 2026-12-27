//! The work area's pane kinds and dock tabs. The tab row itself is drawn in `editor_tabs`.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum DockPane {
    Explorer,
    Terminal,
    Git,
    Search,
    Browser,
}

impl DockPane {
    /// Every pane, in the order of the "+" menu.
    pub(crate) const ALL: [DockPane; 5] = [DockPane::Explorer, DockPane::Terminal, DockPane::Git, DockPane::Search, DockPane::Browser];

    pub(crate) fn label(self) -> &'static str {
        match self {
            DockPane::Explorer => "Editor",
            DockPane::Terminal => "Terminal",
            DockPane::Git => "Git",
            DockPane::Search => "Search",
            DockPane::Browser => "Browser",
        }
    }

    /// The name saved in preferences.
    pub(crate) fn key(self) -> &'static str {
        match self {
            DockPane::Explorer => "explorer",
            DockPane::Terminal => "terminal",
            DockPane::Git => "git",
            DockPane::Search => "search",
            DockPane::Browser => "browser",
        }
    }

    pub(crate) fn from_key(key: &str) -> Option<DockPane> {
        DockPane::ALL.into_iter().find(|pane| pane.key() == key)
    }

    /// Terminal and Browser can be added again; the others switch to the open tab.
    pub(crate) fn allows_many(self) -> bool {
        matches!(self, DockPane::Terminal | DockPane::Browser)
    }
}

/// One tab in the dock. `id` ties it to its terminal panel or browser; `number` is the "2" in "Browser 2".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct DockTab {
    pub pane: DockPane,
    pub id: u32,
    pub number: u32,
    /// Pinned browser tabs sit first in the strip and show only their icon.
    pub pinned: bool,
}

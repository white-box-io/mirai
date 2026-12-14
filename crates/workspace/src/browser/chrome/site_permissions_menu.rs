//! More menu → Site permissions: each permission of the current site with its saved answer, and Reset.

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::*;

use crate::MiraiWindow;
use crate::browser::site_permissions::{self, Decision, SitePermission};

fn permission_row(permission: SitePermission, decision: Option<Decision>) -> String {
    match decision {
        Some(decision) => format!("{}: {}  ·  Reset", permission.label(), decision.label()),
        None => format!("{}: Ask", permission.label()),
    }
}

pub(super) fn site_permissions_item(menu: PopupMenu, view: &Entity<MiraiWindow>, host: Option<String>, window: &mut Window, cx: &mut Context<PopupMenu>) -> PopupMenu {
    let Some(host) = host else { return menu.item(PopupMenuItem::new("Site permissions").disabled(true)) };
    let view = view.clone();
    menu.submenu("Site permissions", window, cx, move |mut submenu, _, _| {
        let states = site_permissions::site_states(&host);
        let any_saved = states.iter().any(|(_, decision)| decision.is_some());
        for (permission, decision) in states {
            let (view, host) = (view.clone(), host.clone());
            submenu = submenu.item(PopupMenuItem::new(permission_row(permission, decision)).disabled(decision.is_none()).on_click(move |_, _, cx| view.update(cx, |this, cx| this.reset_site_permission(&host, permission, cx))));
        }
        let (view, host) = (view.clone(), host.clone());
        submenu.separator().item(PopupMenuItem::new("Reset all for this site").disabled(!any_saved).on_click(move |_, _, cx| view.update(cx, |this, cx| this.reset_all_site_permissions(&host, cx))))
    })
}

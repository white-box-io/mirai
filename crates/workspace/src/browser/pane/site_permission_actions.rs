//! More menu → Site permissions: forget what the person answered for the current site.

use super::*;
use crate::browser::site_permissions::{self, SitePermission};

impl MiraiWindow {
    pub(crate) fn reset_site_permission(&mut self, host: &str, permission: SitePermission, cx: &mut Context<Self>) {
        site_permissions::reset(host, permission);
        cx.notify();
    }

    pub(crate) fn reset_all_site_permissions(&mut self, host: &str, cx: &mut Context<Self>) {
        site_permissions::reset_site(host);
        cx.notify();
    }
}

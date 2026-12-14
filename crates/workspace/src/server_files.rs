//! What the project panel's server items do: back up, download, diff and (confirmed) upload one file.
//! Every call runs off the UI thread. Upload only ever starts from the confirm dialog.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::{ActiveTheme as _, WindowExt as _, v_flex};
use gpui_kit::*;
use office::Connection;
use project_panel::{ProjectPanelEvent, UploadGroup, UploadMode, UploadProgress};
use std::path::{Path, PathBuf};

use crate::diff_view::{self, DiffState, DiffView};
use crate::notifications::{NoticeTarget, NoticeTopic};
use crate::{MiraiWindow, NoticeExt as _};

mod project_events;
mod downloads;
mod uploads;
mod upload_run;
mod upload_types;
pub(crate) use upload_types::*;

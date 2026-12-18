//! "Open WSL folder…": lists installed WSL distros off the UI thread, opens the folder picker at
//! `\\wsl.localhost\<distro>\home`, then adds and selects the selected folder as a project.

use gpui_kit::*;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::MiraiWindow;

impl MiraiWindow {
    pub(crate) fn pick_wsl_project_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let owner = window_hwnd(window);
        let hub = self.hub.clone();
        let work = cx.background_executor().spawn(async move { pick_wsl_folder(owner) });
        cx.spawn(async move |this, cx| match work.await {
            Ok(Some(folder)) => {
                let _ = this.update(cx, |this, cx| this.add_project_folder(folder, cx));
            }
            Ok(None) => {}
            Err(error) => {
                hub.read().notice.replace(format!("Could not open a WSL folder: {error}"));
                this.update(cx, |_, cx| cx.notify()).ok();
            }
        })
        .detach();
    }
}

fn window_hwnd(window: &Window) -> isize {
    match HasWindowHandle::window_handle(window).map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Win32(win32)) => win32.hwnd.get(),
        _ => 0,
    }
}

fn pick_wsl_folder(owner: isize) -> Result<Option<String>, String> {
    let distros = remote_wsl::list_distros();
    let distro = distros.iter().find(|distro| distro.is_default).or_else(|| distros.first()).ok_or_else(|| "No WSL distribution found".to_string())?;
    let start = remote_wsl::WslPath::new(distro.name.as_str(), "/home").to_windows_path(remote_wsl::WslPathStyle::Localhost);
    open_folder_picker(&start, owner)
}

#[cfg(windows)]
fn open_folder_picker(start: &str, owner: isize) -> Result<Option<String>, String> {
    use windows::core::{HRESULT, HSTRING};
    use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, SIGDN_FILESYSPATH};

    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok().map_err(|error| format!("COM failed: {error}"))?;
    struct ComGuard;
    impl Drop for ComGuard {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }
    let _com = ComGuard;

    let dialog: IFileOpenDialog = unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL) }.map_err(|error| format!("Could not open the folder picker: {error}"))?;
    unsafe {
        dialog
            .SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)
            .map_err(|error| format!("Could not open the folder picker: {error}"))?;
        let _ = dialog.SetTitle(&HSTRING::from("Open WSL folder"));
        let _ = dialog.SetOkButtonLabel(&HSTRING::from("Open"));
        if let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(start), None) {
            let _ = dialog.SetFolder(&folder);
        }
        let owner = (owner != 0).then(|| HWND(owner as *mut core::ffi::c_void));
        if let Err(error) = dialog.Show(owner) {
            if error.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
                return Ok(None);
            }
            return Err(format!("Could not open the folder picker: {error}"));
        }
        let item = dialog.GetResult().map_err(|error| format!("Could not read the picked folder: {error}"))?;
        let name = item.GetDisplayName(SIGDN_FILESYSPATH).map_err(|error| format!("Could not read the picked folder: {error}"))?;
        let path = name.to_string().map_err(|error| format!("Could not read the picked folder: {error}"));
        // The shell allocates the name with CoTaskMemAlloc; free it once copied.
        windows::Win32::System::Com::CoTaskMemFree(Some(name.0 as *const core::ffi::c_void));
        Ok(Some(path?))
    }
}

#[cfg(not(windows))]
fn open_folder_picker(_start: &str, _owner: isize) -> Result<Option<String>, String> {
    Err("WSL folders are only available on Windows".to_string())
}

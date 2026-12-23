//! Windows WebView2 child host for PDF and HTML5 video previews with popup hole-cutting.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Once;

use gpui_kit::{Bounds, Pixels, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_COLOR, COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_ALLOW, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
    CreateCoreWebView2EnvironmentWithOptions, GetAvailableCoreWebView2BrowserVersionString, ICoreWebView2, ICoreWebView2_3,
    ICoreWebView2Controller, ICoreWebView2Controller2, ICoreWebView2Environment, ICoreWebView2EnvironmentOptions,
    ICoreWebView2Settings3,
};
use webview2_com::{
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    NewWindowRequestedEventHandler, WebResourceRequestedEventHandler, take_pwstr,
};
use windows::Win32::Foundation::{E_POINTER, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, HGDIOBJ, RGN_DIFF, SetWindowRgn};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GWL_STYLE, GetWindowLongW, IsChild, RegisterClassW, SW_HIDE,
    SW_SHOWNA, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WNDCLASSW, WS_CHILD,
    WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_VISIBLE,
};
use windows::core::{HSTRING, Interface, PCWSTR, PWSTR, w};

pub const VIRTUAL_HOST: &str = "media.mirai.local";
pub const VIDEO_PAGE_URL: &str = "https://media.mirai.local/__video_player.html";

pub fn supported() -> bool {
    thread_local! {
        static SUPPORTED: std::cell::OnceCell<bool> = const { std::cell::OnceCell::new() };
    }
    SUPPORTED.with(|supported| *supported.get_or_init(runtime_installed))
}

fn runtime_installed() -> bool {
    let mut version = PWSTR::null();
    let found = unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut version) }.is_ok() && !version.is_null();
    if !version.is_null() {
        take_pwstr(version);
    }
    found
}

pub(crate) struct VirtualMapping {
    pub folder: PathBuf,
    pub player_html: String,
}

struct Host {
    hwnd: HWND,
    controller: RefCell<Option<ICoreWebView2Controller>>,
    webview: RefCell<Option<ICoreWebView2>>,
    frame: Cell<Option<RECT>>,
    closed: Cell<bool>,
    region: RefCell<Option<(RECT, Vec<RECT>)>>,
}

impl Host {
    fn move_to(&self, frame: RECT) {
        if self.frame.get() == Some(frame) {
            return;
        }
        self.frame.set(Some(frame));
        let _ = unsafe {
            SetWindowPos(
                self.hwnd,
                None,
                frame.left,
                frame.top,
                frame.right - frame.left,
                frame.bottom - frame.top,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )
        };
        if let Some(controller) = &*self.controller.borrow() {
            fit(controller, frame);
        }
    }

    fn requested_visible(&self) -> bool {
        unsafe { GetWindowLongW(self.hwnd, GWL_STYLE) & WS_VISIBLE.0 as i32 != 0 }
    }

    fn set_holes(&self, holes: Vec<RECT>) {
        let Some(frame) = self.frame.get() else { return };
        let key = (!holes.is_empty()).then(|| (frame, holes));
        if *self.region.borrow() == key {
            return;
        }
        unsafe {
            match &key {
                None => {
                    let _ = SetWindowRgn(self.hwnd, None, true);
                }
                Some((frame, holes)) => {
                    let region = CreateRectRgn(0, 0, frame.right - frame.left, frame.bottom - frame.top);
                    for hole in holes {
                        let cut = CreateRectRgn(hole.left, hole.top, hole.right, hole.bottom);
                        let _ = CombineRgn(Some(region), Some(region), Some(cut), RGN_DIFF);
                        let _ = DeleteObject(HGDIOBJ(cut.0));
                    }
                    let _ = SetWindowRgn(self.hwnd, Some(region), true);
                }
            }
        }
        *self.region.borrow_mut() = key;
    }

    fn set_visible(&self, visible: bool) {
        unsafe {
            if self.requested_visible() == visible {
                return;
            }
            let _ = ShowWindow(self.hwnd, if visible { SW_SHOWNA } else { SW_HIDE });
        }
        if let Some(controller) = &*self.controller.borrow() {
            let _ = unsafe { controller.SetIsVisible(visible) };
        }
    }
}

fn fit(controller: &ICoreWebView2Controller, frame: RECT) {
    unsafe {
        let _ = controller.SetBounds(RECT { left: 0, top: 0, right: frame.right - frame.left, bottom: frame.bottom - frame.top });
        let _ = controller.NotifyParentWindowPositionChanged();
    }
}

pub(crate) struct Native {
    host: Rc<Host>,
    parent: HWND,
    url: String,
}

impl Native {
    pub(crate) fn new(window: &Window, url: String, mapping: Option<VirtualMapping>) -> Self {
        let parent = gpui_hwnd(window);
        let host = Rc::new(Host {
            hwnd: child_window(parent),
            controller: RefCell::default(),
            webview: RefCell::default(),
            frame: Cell::default(),
            closed: Cell::default(),
            region: RefCell::default(),
        });
        create(host.clone(), url.clone(), mapping);
        Self { host, parent, url }
    }

    pub(crate) fn place(&self, window: &Window, bounds: Bounds<Pixels>, covers: &[Bounds<Pixels>]) {
        let frame = physical(window, bounds);
        self.host.move_to(frame);
        let holes: Vec<RECT> = covers
            .iter()
            .map(|cover| physical(window, *cover))
            .filter_map(|cover| {
                let hole = RECT {
                    left: cover.left.max(frame.left),
                    top: cover.top.max(frame.top),
                    right: cover.right.min(frame.right),
                    bottom: cover.bottom.min(frame.bottom),
                };
                (hole.left < hole.right && hole.top < hole.bottom).then(|| RECT {
                    left: hole.left - frame.left,
                    top: hole.top - frame.top,
                    right: hole.right - frame.left,
                    bottom: hole.bottom - frame.top,
                })
            })
            .collect();
        self.host.set_holes(holes);
        self.host.set_visible(true);
    }

    pub(crate) fn hide(&self) {
        self.release_keyboard();
        self.host.set_visible(false);
    }

    pub(crate) fn reload(&self) {
        if let Some(webview) = &*self.host.webview.borrow() {
            let _ = unsafe { webview.Navigate(&HSTRING::from(self.url.as_str())) };
        }
    }

    fn release_keyboard(&self) {
        if self.has_keyboard() {
            let _ = unsafe { SetFocus(Some(self.parent)) };
        }
    }

    fn has_keyboard(&self) -> bool {
        unsafe {
            let focused = GetFocus();
            !focused.is_invalid() && (focused == self.host.hwnd || IsChild(self.host.hwnd, focused).as_bool())
        }
    }
}

impl Drop for Native {
    fn drop(&mut self) {
        self.release_keyboard();
        self.host.closed.set(true);
        self.host.webview.take();
        if let Some(controller) = self.host.controller.take() {
            let _ = unsafe { controller.Close() };
        }
        let _ = unsafe { DestroyWindow(self.host.hwnd) };
    }
}

fn create(host: Rc<Host>, url: String, mapping: Option<VirtualMapping>) {
    let folder = data_folder();
    let mapping = Rc::new(mapping);
    let created = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |result, environment| {
        result?;
        let environment = environment.ok_or_else(|| windows::core::Error::from(E_POINTER))?;
        if host.closed.get() {
            return Ok(());
        }
        let hwnd = host.hwnd;
        let env_clone = environment.clone();
        let host_clone = host.clone();
        let url_clone = url.clone();
        let map_clone = mapping.clone();
        let made = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |result, controller| {
            result?;
            let controller = controller.ok_or_else(|| windows::core::Error::from(E_POINTER))?;
            attach(&host_clone, &env_clone, controller, &url_clone, map_clone.as_ref().as_ref())
        }));
        unsafe { environment.CreateCoreWebView2Controller(hwnd, &made) }
    }));
    let _ = unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &folder, None::<&ICoreWebView2EnvironmentOptions>, &created) };
}

fn data_folder() -> HSTRING {
    match std::env::var_os("LOCALAPPDATA") {
        Some(local) => HSTRING::from(PathBuf::from(local).join("Mirai").join("MediaWebviews").as_os_str()),
        None => HSTRING::new(),
    }
}

fn attach(
    host: &Host,
    environment: &ICoreWebView2Environment,
    controller: ICoreWebView2Controller,
    url: &str,
    mapping: Option<&VirtualMapping>,
) -> windows::core::Result<()> {
    unsafe {
        if host.closed.get() {
            return controller.Close();
        }
        controller.cast::<ICoreWebView2Controller2>()?.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 255, R: 20, G: 20, B: 22 })?;
        let webview = controller.CoreWebView2()?;
        let settings = webview.Settings()?;
        settings.SetIsStatusBarEnabled(false)?;
        settings.cast::<ICoreWebView2Settings3>()?.SetAreBrowserAcceleratorKeysEnabled(false)?;

        let mut token = 0;
        webview.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(|_, args| match args {
                Some(args) => args.SetHandled(true),
                None => Ok(()),
            })),
            &mut token,
        )?;

        if let Some(mapping) = mapping {
            if let Ok(webview3) = webview.cast::<ICoreWebView2_3>() {
                webview3.SetVirtualHostNameToFolderMapping(
                    &HSTRING::from(VIRTUAL_HOST),
                    &HSTRING::from(mapping.folder.as_os_str()),
                    COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_ALLOW,
                )?;
            }
            webview.AddWebResourceRequestedFilter(&HSTRING::from(VIDEO_PAGE_URL), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT)?;
            let html_bytes = mapping.player_html.as_bytes().to_vec();
            let env_for_resp = environment.clone();
            webview.add_WebResourceRequested(
                &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let request = args.Request()?;
                    let mut uri = PWSTR::null();
                    request.Uri(&mut uri)?;
                    if take_pwstr(uri) != VIDEO_PAGE_URL {
                        return Ok(());
                    }
                    let stream = SHCreateMemStream(Some(&html_bytes));
                    let response = env_for_resp.CreateWebResourceResponse(
                        stream.as_ref(),
                        200,
                        w!("OK"),
                        w!("Content-Type: text/html; charset=utf-8\n"),
                    )?;
                    args.SetResponse(&response)
                })),
                &mut token,
            )?;
        }

        if let Some(frame) = host.frame.get() {
            fit(&controller, frame);
        }
        controller.SetIsVisible(host.requested_visible())?;
        webview.Navigate(&HSTRING::from(url))?;
        *host.webview.borrow_mut() = Some(webview);
        *host.controller.borrow_mut() = Some(controller);
    }
    Ok(())
}

fn physical(window: &Window, bounds: Bounds<Pixels>) -> RECT {
    let scale = window.scale_factor();
    let value = |pixels: Pixels| (f32::from(pixels) * scale).round() as i32;
    let (left, top) = (value(bounds.origin.x), value(bounds.origin.y));
    RECT {
        left,
        top,
        right: left + value(bounds.size.width).max(1),
        bottom: top + value(bounds.size.height).max(1),
    }
}

fn child_window(parent: HWND) -> HWND {
    static REGISTER: Once = Once::new();
    let class = w!("MiraiMediaWebviewHost");
    unsafe {
        let instance = GetModuleHandleW(None).expect("the executable's module").into();
        REGISTER.call_once(|| {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: instance, lpszClassName: class, ..Default::default() });
        });
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            PCWSTR::null(),
            WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
            0,
            0,
            0,
            0,
            Some(parent),
            None,
            Some(instance),
            None,
        )
        .expect("a media child window")
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

fn gpui_hwnd(window: &Window) -> HWND {
    let handle = HasWindowHandle::window_handle(window).expect("an open window has a handle");
    let RawWindowHandle::Win32(handle) = handle.as_raw() else { unreachable!("GPUI on Windows has Win32 handles") };
    HWND(handle.hwnd.get() as *mut std::ffi::c_void)
}

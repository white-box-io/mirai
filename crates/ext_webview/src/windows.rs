//! The webview on Windows: a WebView2 in a child window of Mirai's HWND, loading VS Code's host page. A
//! WebResourceRequested handler answers what VS Code's service worker answers (the host page files and
//! `https://*.vscode-resource.vscode-cdn.net` resources); `chrome.webview.postMessage` carries the page's messages.
//! Ported from rscode's app/src/webview/windows.rs (Apache-2.0), cut down for Mirai.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Once;

use gpui_kit::{Bounds, Pixels, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_COLOR, COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC, COREWEBVIEW2_WEB_RESOURCE_CONTEXT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT, ICoreWebView2WebResourceRequest, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL, CreateCoreWebView2EnvironmentWithOptions,
    GetAvailableCoreWebView2BrowserVersionString, ICoreWebView2, ICoreWebView2_22, ICoreWebView2Controller, ICoreWebView2Controller2, ICoreWebView2Environment, ICoreWebView2EnvironmentOptions,
    ICoreWebView2ExecuteScriptCompletedHandler, ICoreWebView2Settings3, ICoreWebView2WebResourceRequestedEventArgs,
};
use webview2_com::{AddScriptToExecuteOnDocumentCreatedCompletedHandler, CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler, NavigationCompletedEventHandler, NewWindowRequestedEventHandler, WebMessageReceivedEventHandler, WebResourceRequestedEventHandler, take_pwstr};
use windows::Win32::Foundation::{E_POINTER, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, HGDIOBJ, RGN_DIFF, SetWindowRgn};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GWL_STYLE, GetWindowLongW, IsChild, RegisterClassW, SW_HIDE, SW_SHOWNA, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WNDCLASSW, WS_CHILD, WS_CLIPCHILDREN,
    WS_CLIPSIBLINGS, WS_VISIBLE,
};
use windows::core::{HSTRING, Interface, PCWSTR, PWSTR, w};

use crate::bridge::BRIDGE_SCRIPT;
use crate::resources::{Resources, Response, https_url_parts, is_subdomain, reason};
use crate::{HOST_SITE, MESSAGE_HANDLER, RESOURCE_AUTHORITY};

/// Whether this Windows has the WebView2 runtime (Windows 10 and 11 ship it; a stripped install may not).
pub fn supported() -> bool {
    thread_local! {
        static SUPPORTED: std::cell::OnceCell<bool> = const { std::cell::OnceCell::new() };
    }
    SUPPORTED.with(|supported| *supported.get_or_init(runtime_installed))
}

fn runtime_installed() -> bool {
    let mut version = PWSTR::null();
    // SAFETY: the loader writes a CoTaskMem string or nothing; `take_pwstr` frees it.
    let found = unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut version) }.is_ok() && !version.is_null();
    if !version.is_null() {
        take_pwstr(version);
    }
    found
}

/// The child window a WebView2 controller fills, and the controller once WebView2 made it.
pub(crate) struct Host {
    hwnd: HWND,
    controller: RefCell<Option<ICoreWebView2Controller>>,
    webview: RefCell<Option<ICoreWebView2>>,
    frame: Cell<Option<RECT>>,
    closed: Cell<bool>,
    /// The frame and holes of the window region last set (holes in the frame's own coordinates).
    region: RefCell<Option<(RECT, Vec<RECT>)>>,
}

impl Host {
    fn move_to(&self, frame: RECT) {
        if self.frame.get() == Some(frame) {
            return;
        }
        self.frame.set(Some(frame));
        // SAFETY: the child window is this host's, alive until the webview drops.
        let _ = unsafe { SetWindowPos(self.hwnd, None, frame.left, frame.top, frame.right - frame.left, frame.bottom - frame.top, SWP_NOACTIVATE | SWP_NOZORDER) };
        if let Some(controller) = &*self.controller.borrow() {
            fit(controller, frame);
        }
    }

    fn requested_visible(&self) -> bool {
        // SAFETY: the HWND is owned by this live host.
        unsafe { GetWindowLongW(self.hwnd, GWL_STYLE) & WS_VISIBLE.0 as i32 != 0 }
    }

    /// Cuts `holes` out of the child window, so Mirai's own popups and tooltips under them show through.
    fn set_holes(&self, holes: Vec<RECT>) {
        let Some(frame) = self.frame.get() else { return };
        let key = (!holes.is_empty()).then(|| (frame, holes));
        if *self.region.borrow() == key {
            return;
        }
        // SAFETY: the child window is this host's; the system owns a region once SetWindowRgn takes it.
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

    pub(crate) fn set_visible(&self, visible: bool) {
        // SAFETY: as in `move_to`.
        unsafe {
            if self.requested_visible() == visible {
                return;
            }
            let _ = ShowWindow(self.hwnd, if visible { SW_SHOWNA } else { SW_HIDE });
        }
        if let Some(controller) = &*self.controller.borrow() {
            // SAFETY: a controller of this host, on its thread.
            let _ = unsafe { controller.SetIsVisible(visible) };
        }
    }
}

fn fit(controller: &ICoreWebView2Controller, frame: RECT) {
    // SAFETY: a live controller on its thread.
    unsafe {
        let _ = controller.SetBounds(RECT { left: 0, top: 0, right: frame.right - frame.left, bottom: frame.bottom - frame.top });
        let _ = controller.NotifyParentWindowPositionChanged();
    }
}

pub(crate) struct Native {
    host: Rc<Host>,
    parent: HWND,
}

impl Native {
    pub(crate) fn new(window: &Window, resources: Rc<Resources>, url: String) -> Self {
        let parent = gpui_hwnd(window);
        let host = Rc::new(Host { hwnd: child_window(parent), controller: RefCell::default(), webview: RefCell::default(), frame: Cell::default(), closed: Cell::default(), region: RefCell::default() });
        create(host.clone(), resources, url);
        Native { host, parent }
    }

    pub(crate) fn place(&self, window: &Window, bounds: Bounds<Pixels>, covers: &[Bounds<Pixels>]) {
        let frame = physical(window, bounds);
        self.host.move_to(frame);
        let holes: Vec<RECT> = covers
            .iter()
            .map(|cover| physical(window, *cover))
            .filter_map(|cover| {
                let hole = RECT { left: cover.left.max(frame.left), top: cover.top.max(frame.top), right: cover.right.min(frame.right), bottom: cover.bottom.min(frame.bottom) };
                (hole.left < hole.right && hole.top < hole.bottom).then(|| RECT { left: hole.left - frame.left, top: hole.top - frame.top, right: hole.right - frame.left, bottom: hole.bottom - frame.top })
            })
            .collect();
        self.host.set_holes(holes);
        self.host.set_visible(true);
    }

    pub(crate) fn hide(&self) {
        self.release_keyboard();
        self.host.set_visible(false);
    }

    pub(crate) fn take_keyboard(&self) {
        if self.has_keyboard() {
            return;
        }
        if let Some(controller) = &*self.host.controller.borrow() {
            // SAFETY: a live controller on its thread.
            let _ = unsafe { controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
        }
    }

    pub(crate) fn release_keyboard(&self) {
        if self.has_keyboard() {
            // SAFETY: Mirai's window, alive while its webviews are.
            let _ = unsafe { SetFocus(Some(self.parent)) };
        }
    }

    pub(crate) fn has_keyboard(&self) -> bool {
        // SAFETY: plain window queries.
        unsafe {
            let focused = GetFocus();
            !focused.is_invalid() && (focused == self.host.hwnd || IsChild(self.host.hwnd, focused).as_bool())
        }
    }

    pub(crate) fn open_inspector(&self) {
        if let Some(webview) = &*self.host.webview.borrow() {
            // SAFETY: a live webview on its thread.
            let _ = unsafe { webview.OpenDevToolsWindow() };
        }
    }

    /// Runs `script` in the host page; before WebView2 made the webview there is no page to run it in.
    pub(crate) fn evaluate(&self, script: &str) {
        if let Some(webview) = &*self.host.webview.borrow() {
            // SAFETY: a live webview on its thread.
            let _ = unsafe { webview.ExecuteScript(&HSTRING::from(script), None::<&ICoreWebView2ExecuteScriptCompletedHandler>) };
        }
    }
}

impl Drop for Native {
    fn drop(&mut self) {
        self.release_keyboard();
        self.host.closed.set(true);
        self.host.webview.take();
        if let Some(controller) = self.host.controller.take() {
            // SAFETY: the controller is this webview's; Close releases its handlers.
            let _ = unsafe { controller.Close() };
        }
        // SAFETY: the host window is this webview's.
        let _ = unsafe { DestroyWindow(self.host.hwnd) };
    }
}

fn create(host: Rc<Host>, resources: Rc<Resources>, url: String) {
    let folder = data_folder();
    let created = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |result, environment| {
        result.inspect_err(|error| eprintln!("[ext-webview] WebView2: {error}"))?;
        let environment = environment.ok_or_else(|| windows::core::Error::from(E_POINTER))?;
        if host.closed.get() {
            return Ok(());
        }
        let hwnd = host.hwnd;
        let controller_environment = environment.clone();
        let made = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |result, controller| {
            result.inspect_err(|error| eprintln!("[ext-webview] WebView2: {error}"))?;
            let controller = controller.ok_or_else(|| windows::core::Error::from(E_POINTER))?;
            attach(&host, &controller_environment, controller, resources, url).inspect_err(|error| eprintln!("[ext-webview] WebView2: {error}"))
        }));
        // SAFETY: the host window is alive: `closed` is not set.
        unsafe { environment.CreateCoreWebView2Controller(hwnd, &made) }.inspect_err(|error| eprintln!("[ext-webview] WebView2: {error}"))
    }));
    // SAFETY: the completion handler runs on this thread from GPUI's message loop.
    if let Err(error) = unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &folder, None::<&ICoreWebView2EnvironmentOptions>, &created) } {
        eprintln!("[ext-webview] WebView2: {error}");
    }
}

/// `%LOCALAPPDATA%\Mirai\ExtensionWebviews`: apart from the Browser pane's profile.
fn data_folder() -> HSTRING {
    match std::env::var_os("LOCALAPPDATA") {
        Some(local) => HSTRING::from(PathBuf::from(local).join("Mirai").join("ExtensionWebviews").as_os_str()),
        None => HSTRING::new(),
    }
}

fn attach(host: &Host, environment: &ICoreWebView2Environment, controller: ICoreWebView2Controller, resources: Rc<Resources>, url: String) -> windows::core::Result<()> {
    // SAFETY: WebView2 calls on GPUI's main thread, the thread of every object here.
    unsafe {
        if host.closed.get() {
            return controller.Close();
        }
        controller.cast::<ICoreWebView2Controller2>()?.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR { A: 0, R: 0, G: 0, B: 0 })?;
        let webview = controller.CoreWebView2()?;
        let settings = webview.Settings()?;
        settings.SetIsStatusBarEnabled(false)?;
        settings.cast::<ICoreWebView2Settings3>()?.SetAreBrowserAcceleratorKeysEnabled(false)?;

        for filter in [format!("https://*.{HOST_SITE}/*"), format!("https://*.{RESOURCE_AUTHORITY}/*")] {
            match webview.cast::<ICoreWebView2_22>() {
                Ok(webview) => webview.AddWebResourceRequestedFilterWithRequestSourceKinds(&HSTRING::from(filter), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL)?,
                Err(_) => webview.AddWebResourceRequestedFilter(&HSTRING::from(filter), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?,
            }
        }
        // Pages an extension serves on this machine and frames (see `loopback.rs`): documents only.
        // All source kinds: a reload from inside the frame must come here too, not only the parent's navigation.
        for filter in ["http://127.0.0.1:*", "http://localhost:*"] {
            match webview.cast::<ICoreWebView2_22>() {
                Ok(webview) => webview.AddWebResourceRequestedFilterWithRequestSourceKinds(&HSTRING::from(filter), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL)?,
                Err(_) => webview.AddWebResourceRequestedFilter(&HSTRING::from(filter), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT)?,
            }
        }
        let mut token = 0;
        let requested_environment = environment.clone();
        let requested_resources = resources.clone();
        webview.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, args| match args {
                Some(args) => answer(&requested_environment, &requested_resources, args).inspect_err(|error| eprintln!("[ext-webview] WebView2: {error}")),
                None => Ok(()),
            })),
            &mut token,
        )?;
        webview.add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut source = PWSTR::null();
                args.Source(&mut source)?;
                // Only the host page talks to Mirai, not a site the top frame navigated to.
                if !https_url_parts(&take_pwstr(source)).is_some_and(|(host, ..)| is_subdomain(&host, HOST_SITE)) {
                    return Ok(());
                }
                let mut text = PWSTR::null();
                if args.TryGetWebMessageAsString(&mut text).is_err() {
                    return Ok(());
                }
                resources.receive(&take_pwstr(text));
                Ok(())
            })),
            &mut token,
        )?;
        // Links go through the host page's `did-click-link`; `window.open` gets no window.
        webview.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(|_, args| match args {
                Some(args) => args.SetHandled(true),
                None => Ok(()),
            })),
            &mut token,
        )?;
        webview.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(|_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut success = windows::core::BOOL::default();
                args.IsSuccess(&mut success)?;
                if !success.as_bool() {
                    let mut status = Default::default();
                    args.WebErrorStatus(&mut status)?;
                    eprintln!("[ext-webview] navigation failed, status {}", status.0);
                }
                Ok(())
            })),
            &mut token,
        )?;
        let loading = webview.clone();
        let added = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |result, _| {
            result?;
            loading.Navigate(&HSTRING::from(url)).inspect_err(|error| eprintln!("[ext-webview] WebView2: {error}"))
        }));
        webview.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(bridge_script()), &added)?;
        if let Some(frame) = host.frame.get() {
            fit(&controller, frame);
        }
        controller.SetIsVisible(host.requested_visible())?;
        *host.webview.borrow_mut() = Some(webview);
        *host.controller.borrow_mut() = Some(controller);
    }
    Ok(())
}

/// The bridge posts through a WebKit-style handler; WebView2 runs document-created scripts in every frame and only
/// the top one, the host page, gets `chrome.webview`.
fn bridge_script() -> String {
    format!("if (window === window.top) {{ window.webkit = {{ messageHandlers: {{ {MESSAGE_HANDLER}: {{ postMessage: message => window.chrome.webview.postMessage(message) }} }} }}; {BRIDGE_SCRIPT} }}")
}

unsafe fn answer(environment: &ICoreWebView2Environment, resources: &Resources, args: ICoreWebView2WebResourceRequestedEventArgs) -> windows::core::Result<()> {
    // SAFETY: the event's objects on WebView2's thread.
    unsafe {
        let request = args.Request()?;
        let mut uri = PWSTR::null();
        request.Uri(&mut uri)?;
        let uri = take_pwstr(uri);
        if let Some((authority, path)) = crate::loopback::loopback_parts(&uri) {
            return answer_loopback(environment, &args, &request, &authority, &path);
        }
        let Some((host, path, query)) = https_url_parts(&uri) else { return Ok(()) };
        if !is_subdomain(&host, HOST_SITE) && !is_subdomain(&host, RESOURCE_AUTHORITY) {
            return Ok(());
        }
        let mut range = PWSTR::null();
        let range = request.Headers()?.GetHeader(w!("Range"), &mut range).ok().map(|()| take_pwstr(range));
        let deferral = args.GetDeferral()?;
        let environment = environment.clone();
        resources.serve(&host, &path, &query, range, move |response| {
            let _ = respond(&environment, &args, response).inspect_err(|error| eprintln!("[ext-webview] WebView2: {error}"));
            let _ = deferral.Complete();
        });
        Ok(())
    }
}

/// A framed loopback document, fetched here so its `frame-ancestors` can name Mirai's webview origin.
unsafe fn answer_loopback(environment: &ICoreWebView2Environment, args: &ICoreWebView2WebResourceRequestedEventArgs, request: &ICoreWebView2WebResourceRequest, authority: &str, path: &str) -> windows::core::Result<()> {
    // SAFETY: the event's objects on WebView2's thread.
    unsafe {
        let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
        args.ResourceContext(&mut context)?;
        let mut method = PWSTR::null();
        request.Method(&mut method)?;
        if context != COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT || !take_pwstr(method).eq_ignore_ascii_case("GET") {
            return Ok(());
        }
        // A local server answers in milliseconds; on failure WebView2 loads it as usual.
        let Some((status, headers, body)) = crate::loopback::fetch_framed_document(authority, path) else { return Ok(()) };
        let headers: String = headers.iter().map(|(key, value)| format!("{key}: {value}\n")).collect();
        let stream = SHCreateMemStream(Some(&body));
        let response = environment.CreateWebResourceResponse(stream.as_ref(), status.into(), &HSTRING::from(if status < 400 { "OK" } else { "Error" }), &HSTRING::from(headers))?;
        args.SetResponse(&response)
    }
}

fn respond(environment: &ICoreWebView2Environment, args: &ICoreWebView2WebResourceRequestedEventArgs, (status, headers, body): Response) -> windows::core::Result<()> {
    let headers: String = headers.iter().map(|(key, value)| format!("{key}: {value}\n")).collect();
    // SAFETY: the event's objects on WebView2's thread; the stream copies `body`.
    unsafe {
        let stream = SHCreateMemStream(Some(&body));
        let response = environment.CreateWebResourceResponse(stream.as_ref(), status.into(), &HSTRING::from(reason(status)), &HSTRING::from(headers))?;
        args.SetResponse(&response)
    }
}

fn physical(window: &Window, bounds: Bounds<Pixels>) -> RECT {
    let scale = window.scale_factor();
    let value = |pixels: Pixels| (f32::from(pixels) * scale).round() as i32;
    let (left, top) = (value(bounds.origin.x), value(bounds.origin.y));
    RECT { left, top, right: left + value(bounds.size.width).max(1), bottom: top + value(bounds.size.height).max(1) }
}

fn child_window(parent: HWND) -> HWND {
    static REGISTER: Once = Once::new();
    let class = w!("MiraiExtensionWebviewHost");
    // SAFETY: this module's window class with DefWindowProcW; Mirai's window is alive.
    unsafe {
        let instance = GetModuleHandleW(None).expect("the executable's module").into();
        REGISTER.call_once(|| {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: instance, lpszClassName: class, ..Default::default() });
        });
        CreateWindowExW(WINDOW_EX_STYLE::default(), class, PCWSTR::null(), WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, 0, 0, 0, 0, Some(parent), None, Some(instance), None).expect("a child window")
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: the arguments Windows passed this window procedure.
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}

fn gpui_hwnd(window: &Window) -> HWND {
    let handle = HasWindowHandle::window_handle(window).expect("an open window has a handle");
    let RawWindowHandle::Win32(handle) = handle.as_raw() else { unreachable!("GPUI on Windows has Win32 handles") };
    HWND(handle.hwnd.get() as *mut std::ffi::c_void)
}

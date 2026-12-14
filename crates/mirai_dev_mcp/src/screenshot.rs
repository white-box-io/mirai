//! ui_screenshot: PNG of the Mirai window's client area (Windows PrintWindow, then a screen copy if that came back black).

use serde_json::{Value, json};

pub async fn take(args: &Value) -> Result<Value, String> {
    let path = match args.get("path").and_then(Value::as_str) {
        Some(path) => std::path::PathBuf::from(path),
        None => std::env::temp_dir().join(format!("mirai-ui-{}.png", std::process::id())),
    };
    let target = path.clone();
    let (width, height) = tokio::task::spawn_blocking(move || capture_to_png(&target)).await.map_err(|error| error.to_string())??;
    Ok(json!({ "path": path.to_string_lossy(), "width": width, "height": height }))
}

#[cfg(not(windows))]
fn capture_to_png(_path: &std::path::Path) -> Result<(u32, u32), String> {
    Err("screenshots need Windows".into())
}

#[cfg(windows)]
fn capture_to_png(path: &std::path::Path) -> Result<(u32, u32), String> {
    let window = windows_capture::find_own_window().ok_or("no visible Mirai window")?;
    let image = windows_capture::capture_client(window)?;
    write_png(path, image.width, image.height, &image.rgba)?;
    Ok((image.width, image.height))
}

#[cfg(windows)]
fn write_png(path: &std::path::Path, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|error| error.to_string())?;
    writer.write_image_data(rgba).map_err(|error| error.to_string())
}

#[cfg(windows)]
mod windows_capture {
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits,
        ReleaseDC, SRCCOPY, SelectObject,
    };
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::Storage::Xps::PrintWindow;
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClientRect, GetWindowThreadProcessId, IsWindowVisible};

    pub struct Image {
        pub width: u32,
        pub height: u32,
        pub rgba: Vec<u8>,
    }

    unsafe extern "system" fn collect_own_window(window: HWND, found: LPARAM) -> BOOL {
        let mut process_id = 0u32;
        unsafe { GetWindowThreadProcessId(window, &mut process_id) };
        let is_own_visible = process_id == unsafe { GetCurrentProcessId() } && unsafe { IsWindowVisible(window) } != 0;
        if is_own_visible {
            let slot = found as *mut HWND;
            let mut client = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            unsafe { GetClientRect(window, &mut client) };
            if client.right > 100 && unsafe { *slot }.is_null() {
                unsafe { *slot = window };
            }
        }
        1
    }

    pub fn find_own_window() -> Option<HWND> {
        let mut found: HWND = std::ptr::null_mut();
        unsafe { EnumWindows(Some(collect_own_window), &mut found as *mut HWND as LPARAM) };
        (!found.is_null()).then_some(found)
    }

    pub fn capture_client(window: HWND) -> Result<Image, String> {
        let mut client = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        unsafe { GetClientRect(window, &mut client) };
        let (width, height) = (client.right - client.left, client.bottom - client.top);
        if width <= 0 || height <= 0 {
            return Err("window has no size (minimized?)".into());
        }
        unsafe {
            let window_dc = GetDC(window);
            let memory_dc = CreateCompatibleDC(window_dc);
            let bitmap = CreateCompatibleBitmap(window_dc, width, height);
            let previous = SelectObject(memory_dc, bitmap as *mut c_void);
            // PW_CLIENTONLY | PW_RENDERFULLCONTENT
            let printed = PrintWindow(window, memory_dc, 1 | 2) != 0;
            let mut pixels = read_pixels(memory_dc, bitmap as *mut c_void, width, height);
            if !printed || is_black(&pixels) {
                let mut origin = POINT { x: 0, y: 0 };
                ClientToScreen(window, &mut origin);
                let screen_dc = GetDC(std::ptr::null_mut());
                BitBlt(memory_dc, 0, 0, width, height, screen_dc, origin.x, origin.y, SRCCOPY);
                ReleaseDC(std::ptr::null_mut(), screen_dc);
                pixels = read_pixels(memory_dc, bitmap as *mut c_void, width, height);
            }
            SelectObject(memory_dc, previous);
            DeleteObject(bitmap as *mut c_void);
            DeleteDC(memory_dc);
            ReleaseDC(window, window_dc);
            Ok(Image { width: width as u32, height: height as u32, rgba: bgra_to_rgba(pixels) })
        }
    }

    unsafe fn read_pixels(memory_dc: *mut c_void, bitmap: *mut c_void, width: i32, height: i32) -> Vec<u8> {
        let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // top-down rows
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        unsafe { GetDIBits(memory_dc, bitmap, 0, height as u32, pixels.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS) };
        pixels
    }

    fn is_black(pixels: &[u8]) -> bool {
        pixels.chunks_exact(4).step_by(97).all(|pixel| pixel[0] == 0 && pixel[1] == 0 && pixel[2] == 0)
    }

    fn bgra_to_rgba(mut pixels: Vec<u8>) -> Vec<u8> {
        for pixel in pixels.chunks_exact_mut(4) {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        pixels
    }
}

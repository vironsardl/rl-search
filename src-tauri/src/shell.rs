//! Windows shell helpers: installed apps, icons, open, reveal, paste.

use std::os::windows::process::CommandExt;
use std::process::Command;

use base64::Engine;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, IBindCtx, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Safe to call repeatedly on any thread.
pub fn init_com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

pub struct App {
    pub name: String,
    /// Application user model id, valid under `shell:AppsFolder`.
    pub id: String,
}

unsafe fn item_name(item: &IShellItem, kind: SIGDN) -> Option<String> {
    let raw = item.GetDisplayName(kind).ok()?;
    let s = raw.to_string().ok();
    CoTaskMemFree(Some(raw.0 as _));
    s
}

/// Every app in the Start menu, including Store apps.
pub fn list_apps() -> Vec<App> {
    init_com();
    let mut apps = Vec::new();
    unsafe {
        let Ok(folder) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) else {
            return apps;
        };
        let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None::<&IBindCtx>, &BHID_EnumItems) else {
            return apps;
        };
        loop {
            let mut slot = [None];
            let mut fetched = 0;
            if items.Next(&mut slot, Some(&mut fetched)).is_err() || fetched != 1 {
                break;
            }
            let Some(item) = slot[0].take() else { break };
            let (Some(name), Some(id)) = (
                item_name(&item, SIGDN_NORMALDISPLAY),
                item_name(&item, SIGDN_PARENTRELATIVEPARSING),
            ) else {
                continue;
            };
            let lower = name.to_lowercase();
            if !lower.starts_with("uninstall") && !id.starts_with("http") {
                apps.push(App { name, id });
            }
        }
    }
    apps
}

/// Icon or thumbnail of a path as a `data:` URL.
pub fn icon(path: &str, size: i32, thumbnail: bool) -> Option<String> {
    let bytes = icon_png(path, size, thumbnail)?;
    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:image/png;base64,{data}"))
}

pub fn icon_png(path: &str, size: i32, thumbnail: bool) -> Option<Vec<u8>> {
    init_com();
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(path), None::<&IBindCtx>).ok()?;
        let flags = if thumbnail { SIIGBF_RESIZETOFIT } else { SIIGBF_ICONONLY };
        let bitmap = factory.GetImage(SIZE { cx: size, cy: size }, flags).ok()?;
        let png = bitmap_to_png(bitmap);
        let _ = DeleteObject(bitmap.into());
        png
    }
}

unsafe fn bitmap_to_png(bitmap: HBITMAP) -> Option<Vec<u8>> {
    let mut info = BITMAP::default();
    let size = std::mem::size_of::<BITMAP>() as i32;
    if GetObjectW(bitmap.into(), size, Some(&mut info as *mut _ as _)) == 0 {
        return None;
    }
    let (w, h) = (info.bmWidth, info.bmHeight.abs());
    if w <= 0 || h <= 0 || w > 2048 || h > 2048 {
        return None;
    }
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down rows
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    let dc = GetDC(None);
    let lines = GetDIBits(dc, bitmap, 0, h as u32, Some(pixels.as_mut_ptr() as _), &mut header, DIB_RGB_COLORS);
    ReleaseDC(None, dc);
    if lines == 0 {
        return None;
    }
    let opaque = pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 0);
    for p in pixels.as_chunks_mut::<4>().0 {
        p.swap(0, 2); // BGRA to RGBA
        if opaque {
            p[3] = 255;
        } else if p[3] > 0 && p[3] < 255 {
            // The shell returns premultiplied alpha.
            let a = u16::from(p[3]);
            for c in &mut p[..3] {
                *c = (u16::from(*c) * 255 / a).min(255) as u8;
            }
        }
    }
    encode_png(&pixels, w as u32, h as u32)
}

pub fn encode_png(rgba: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().ok()?.write_image_data(rgba).ok()?;
    Some(out)
}

/// Open a file, folder, URL or `shell:` / `ms-settings:` address.
pub fn open(target: &str) -> Result<(), String> {
    init_com();
    let target_w = HSTRING::from(target);
    let verb = HSTRING::from("open");
    let code = unsafe {
        ShellExecuteW(None, &verb, &target_w, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL)
    };
    // Values above 32 mean success.
    if code.0 as usize > 32 {
        Ok(())
    } else {
        // Some types only have a default verb.
        let code = unsafe {
            ShellExecuteW(None, PCWSTR::null(), &target_w, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL)
        };
        (code.0 as usize > 32).then_some(()).ok_or_else(|| format!("Could not open {target}"))
    }
}

/// Executable behind a desktop app in `shell:AppsFolder`, if it has one.
fn app_exe(app_path: &str) -> Option<String> {
    use windows::core::GUID;
    use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
    use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreFromParsingName, GPS_DEFAULT};
    use windows::Win32::Foundation::PROPERTYKEY;
    init_com();
    // System.Link.TargetParsingPath
    let key = PROPERTYKEY { fmtid: GUID::from_u128(0xB9B4B3FC_2B51_4A42_B5D8_324146AFCF25), pid: 2 };
    unsafe {
        let store: IPropertyStore =
            SHGetPropertyStoreFromParsingName(&HSTRING::from(app_path), None::<&IBindCtx>, GPS_DEFAULT).ok()?;
        let value = store.GetValue(&key).ok()?;
        let raw = PropVariantToStringAlloc(&value).ok()?;
        let s = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0 as _));
        s.filter(|s| s.to_lowercase().ends_with(".exe"))
    }
}

fn window_exe(hwnd: HWND) -> Option<String> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::*;
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        ok.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// Bring the window of an already running desktop app to the front.
/// Returns false when the app is not running, so the caller can start it.
pub fn focus_running(app_path: &str) -> bool {
    use windows::core::BOOL;
    use windows::Win32::Foundation::LPARAM;
    let Some(exe) = app_exe(app_path) else { return false };
    struct Search {
        exe: String,
        found: Option<HWND>,
    }
    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let search = &mut *(lparam.0 as *mut Search);
        let main_window = IsWindowVisible(hwnd).as_bool()
            && GetWindow(hwnd, GW_OWNER).map_or(true, |o| o.0.is_null())
            && GetWindowTextLengthW(hwnd) > 0
            && GetWindowLongW(hwnd, GWL_EXSTYLE) & WS_EX_TOOLWINDOW.0 as i32 == 0;
        if main_window && window_exe(hwnd).is_some_and(|e| e.eq_ignore_ascii_case(&search.exe)) {
            search.found = Some(hwnd);
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut search = Search { exe, found: None };
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut search as *mut _ as isize));
        let Some(hwnd) = search.found else { return false };
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd).as_bool() || GetForegroundWindow() == hwnd
    }
}

/// Show the file selected in Explorer.
pub fn reveal(path: &str) -> Result<(), String> {
    Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", path.replace('"', "")))
        .spawn()
        .map(drop)
        .map_err(|e| e.to_string())
}

pub fn foreground_window() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

/// Give focus back to `window` and press Ctrl+V there.
pub fn paste_into(window: isize) {
    if window == 0 {
        return;
    }
    unsafe {
        let _ = SetForegroundWindow(HWND(window as _));
    }
    std::thread::sleep(std::time::Duration::from_millis(120));
    if foreground_window() != window {
        return; // Never type into a window we did not mean to.
    }
    let key = |vk: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                ..Default::default()
            },
        },
    };
    let inputs = [key(VK_CONTROL, false), key(VK_V, false), key(VK_V, true), key(VK_CONTROL, true)];
    unsafe {
        SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn press_key(vk: u16) {
    for flags in [KEYBD_EVENT_FLAGS(0), KEYEVENTF_KEYUP] {
        let input = INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), dwFlags: flags, ..Default::default() },
            },
        };
        unsafe {
            SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_and_icons() {
        // A bare CI runner has too few apps and no icons to check.
        if std::env::var_os("CI").is_some() {
            return;
        }
        let apps = list_apps();
        assert!(apps.len() > 10, "only {} apps", apps.len());
        assert!(icon(r"C:\Windows\explorer.exe", 32, false).is_some_and(|s| s.len() > 200));
        let with_icon = apps.iter().take(10).filter(|a| icon(&format!("shell:AppsFolder\\{}", a.id), 32, false).is_some());
        assert!(with_icon.count() > 5);
    }
}

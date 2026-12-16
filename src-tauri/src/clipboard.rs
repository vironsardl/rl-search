//! Clipboard history. Off until the user turns it on.

use std::borrow::Cow;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use windows::core::{HSTRING, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HGLOBAL};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

use crate::store::{Clip, Store};

const MAX_TEXT: usize = 500_000;
const MAX_PIXELS: usize = 40_000_000;

fn format_id(name: &str) -> u32 {
    unsafe { RegisterClipboardFormatW(&HSTRING::from(name)) }
}

fn present(format: u32) -> bool {
    unsafe { IsClipboardFormatAvailable(format).is_ok() }
}

/// Programs such as password managers mark copies that must not be recorded.
fn marked_private() -> bool {
    if present(format_id("ExcludeClipboardContentFromMonitorProcessing"))
        || present(format_id("Clipboard Viewer Ignore"))
    {
        return true;
    }
    let format = format_id("CanIncludeInClipboardHistory");
    if !present(format) {
        return false;
    }
    unsafe {
        if OpenClipboard(None).is_err() {
            return true; // Cannot check, so do not record.
        }
        let mut private = true;
        if let Ok(handle) = GetClipboardData(format) {
            let memory = HGLOBAL(handle.0);
            let data = GlobalLock(memory) as *const u32;
            if !data.is_null() {
                if GlobalSize(memory) >= 4 {
                    private = data.read_unaligned() == 0;
                }
                let _ = GlobalUnlock(memory);
            }
        }
        let _ = CloseClipboard();
        private
    }
}

/// File name of the program that put the data on the clipboard.
fn owner_program() -> Option<String> {
    unsafe {
        let window = GetClipboardOwner().ok()?;
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 1024];
        let mut length = buffer.len() as u32;
        let result = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut length);
        let _ = CloseHandle(process);
        result.ok()?;
        let path = String::from_utf16_lossy(&buffer[..length as usize]);
        Path::new(&path).file_name().map(|n| n.to_string_lossy().to_lowercase())
    }
}

fn capture(store: &Store, images: &Path) {
    let settings = store.settings();
    if marked_private() {
        return;
    }
    if let Some(owner) = owner_program() {
        if settings.clipboard_excluded_apps.iter().any(|a| a.trim().eq_ignore_ascii_case(&owner)) {
            return;
        }
    }
    let Ok(mut board) = arboard::Clipboard::new() else { return };
    if let Ok(files) = board.get().file_list() {
        let list: Vec<String> = files.iter().map(|f| f.to_string_lossy().into_owned()).collect();
        if !list.is_empty() {
            store.add_clip("files", &list.join("\n"));
            return;
        }
    }
    if let Ok(text) = board.get_text() {
        if !text.trim().is_empty() && text.len() <= MAX_TEXT {
            store.add_clip("text", &text);
        }
        return;
    }
    if let Ok(image) = board.get_image() {
        if image.width * image.height > MAX_PIXELS {
            return;
        }
        let mut hash = DefaultHasher::new();
        image.bytes.hash(&mut hash);
        let file = images.join(format!("{:016x}-{}x{}.png", hash.finish(), image.width, image.height));
        if let Some(png) = crate::shell::encode_png(&image.bytes, image.width as u32, image.height as u32) {
            if std::fs::write(&file, png).is_ok() {
                store.add_clip("image", &file.to_string_lossy());
            }
        }
    }
}

/// Poll the clipboard sequence number and record changes.
pub fn start(store: Arc<Store>, images: PathBuf) {
    let _ = std::fs::create_dir_all(&images);
    std::thread::spawn(move || {
        let mut last = unsafe { GetClipboardSequenceNumber() };
        let mut ticks = 0u32;
        loop {
            std::thread::sleep(Duration::from_millis(400));
            let current = unsafe { GetClipboardSequenceNumber() };
            if current != last {
                last = current;
                // Read only when needed: this loop runs all day.
                if store.settings().clipboard_enabled {
                    capture(&store, &images);
                }
            }
            ticks += 1;
            if ticks.is_multiple_of(150) {
                store.expire_clips(store.settings().clipboard_minutes);
            }
        }
    });
}

fn load_png(path: &str) -> Option<arboard::ImageData<'static>> {
    let file = std::io::BufReader::new(std::fs::File::open(path).ok()?);
    let mut reader = png::Decoder::new(file).read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buffer).ok()?;
    buffer.truncate(info.buffer_size());
    Some(arboard::ImageData {
        width: info.width as usize,
        height: info.height as usize,
        bytes: Cow::Owned(buffer),
    })
}

/// Put a history item back on the clipboard. Text is pasted without formatting.
pub fn restore(clip: &Clip) -> Result<(), String> {
    let mut board = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    match clip.kind.as_str() {
        "files" => {
            let files: Vec<PathBuf> = clip.content.lines().map(PathBuf::from).collect();
            board.set().file_list(&files)
        }
        "image" => board.set_image(load_png(&clip.content).ok_or("The saved image is gone")?),
        _ => board.set_text(clip.content.clone()),
    }
    .map_err(|e| e.to_string())
}

pub fn set_text(text: &str) -> Result<(), String> {
    arboard::Clipboard::new()
        .and_then(|mut b| b.set_text(text.to_string()))
        .map_err(|e| e.to_string())
}

pub fn get_text() -> Result<String, String> {
    arboard::Clipboard::new()
        .and_then(|mut b| b.get_text())
        .map_err(|_| "The clipboard has no text".to_string())
}

//! Built-in actions, Windows settings pages, and user plugins.

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use serde::Deserialize;

use crate::{clipboard, shell};

const NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy)]
pub struct Action {
    pub id: &'static str,
    pub title: &'static str,
    pub hint: &'static str,
    pub glyph: &'static str,
    /// Accepts text typed after the name or quick key.
    pub takes_input: bool,
    /// Asks for a second Enter before running.
    pub confirm: bool,
}

const fn action(id: &'static str, title: &'static str, glyph: &'static str, hint: &'static str) -> Action {
    Action { id, title, hint, glyph, takes_input: false, confirm: false }
}

const fn with_input(a: Action) -> Action {
    Action { takes_input: true, ..a }
}

const fn confirmed(a: Action) -> Action {
    Action { confirm: true, ..a }
}

pub const ACTIONS: &[Action] = &[
    with_input(action("timer", "Start Timer", "timer", "Minutes, or 90s, 5m, 1h")),
    with_input(action("email", "New Email", "mail", "Recipient address")),
    with_input(action("event", "New Calendar Event", "calendar", "Event title")),
    with_input(action("note", "New Note", "note", "Note text, saved in Documents")),
    with_input(action("websearch", "Search the Web", "globe", "Search words")),
    with_input(action("translate", "Translate", "translate", "Text, opens a web translator")),
    with_input(action("random", "Random Number", "dice", "Upper limit, default 100")),
    action("upper", "Change Case: UPPERCASE", "case", "Converts clipboard text"),
    action("lower", "Change Case: lowercase", "case", "Converts clipboard text"),
    action("title", "Change Case: Title Case", "case", "Converts clipboard text"),
    action("screenshot", "Take Screenshot", "crop", "Select part of the screen"),
    action("mute", "Mute or Unmute", "mute", "System sound"),
    action("volumeup", "Volume Up", "volume-up", "System sound"),
    action("volumedown", "Volume Down", "volume-down", "System sound"),
    action("playpause", "Play or Pause", "play", "Media playback"),
    action("darkmode", "Toggle Dark Mode", "contrast", "Apps and system"),
    action("lock", "Lock Screen", "lock", "Lock this PC"),
    confirmed(action("sleep", "Sleep", "moon", "Suspend this PC")),
    confirmed(action("signout", "Sign Out", "signout", "End your session")),
    confirmed(action("restart", "Restart", "restart", "Restart this PC")),
    confirmed(action("shutdown", "Shut Down", "power", "Turn off this PC")),
    confirmed(action("emptybin", "Empty Recycle Bin", "trash", "Permanently deletes its contents")),
];

pub const SETTINGS_PAGES: &[(&str, &str)] = &[
    ("Display", "ms-settings:display"),
    ("Night Light", "ms-settings:nightlight"),
    ("Sound", "ms-settings:sound"),
    ("Notifications", "ms-settings:notifications"),
    ("Focus", "ms-settings:quiethours"),
    ("Power and Battery", "ms-settings:powersleep"),
    ("Storage", "ms-settings:storagesense"),
    ("Multitasking", "ms-settings:multitasking"),
    ("Clipboard", "ms-settings:clipboard"),
    ("About This PC", "ms-settings:about"),
    ("Bluetooth and Devices", "ms-settings:bluetooth"),
    ("Printers and Scanners", "ms-settings:printers"),
    ("Mouse", "ms-settings:mousetouchpad"),
    ("Touchpad", "ms-settings:devices-touchpad"),
    ("Network and Internet", "ms-settings:network-status"),
    ("Wi-Fi", "ms-settings:network-wifi"),
    ("VPN", "ms-settings:network-vpn"),
    ("Proxy", "ms-settings:network-proxy"),
    ("Mobile Hotspot", "ms-settings:network-mobilehotspot"),
    ("Background and Wallpaper", "ms-settings:personalization-background"),
    ("Colors", "ms-settings:colors"),
    ("Themes", "ms-settings:themes"),
    ("Lock Screen", "ms-settings:lockscreen"),
    ("Taskbar", "ms-settings:taskbar"),
    ("Start Menu", "ms-settings:personalization-start"),
    ("Fonts", "ms-settings:fonts"),
    ("Installed Apps", "ms-settings:appsfeatures"),
    ("Default Apps", "ms-settings:defaultapps"),
    ("Startup Apps", "ms-settings:startupapps"),
    ("Accounts", "ms-settings:yourinfo"),
    ("Sign-in Options", "ms-settings:signinoptions"),
    ("Date and Time", "ms-settings:dateandtime"),
    ("Language and Region", "ms-settings:regionlanguage"),
    ("Typing", "ms-settings:typing"),
    ("Accessibility", "ms-settings:easeofaccess"),
    ("Privacy and Security", "ms-settings:privacy"),
    ("Windows Security", "windowsdefender:"),
    ("Windows Update", "ms-settings:windowsupdate"),
    ("Control Panel", "control.exe"),
    ("Task Manager", "taskmgr.exe"),
    ("Device Manager", "devmgmt.msc"),
    ("Disk Management", "diskmgmt.msc"),
    ("Services", "services.msc"),
    ("Environment Variables", "sysdm.cpl"),
];

pub fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// `5`, `5m`, `90s`, `1h` or `1h30m` in seconds.
pub fn parse_duration(s: &str) -> Option<u64> {
    let s = s.trim().to_lowercase().replace(' ', "");
    if let Ok(minutes) = s.parse::<u64>() {
        return (1..=1440).contains(&minutes).then_some(minutes * 60);
    }
    let mut total = 0u64;
    let mut number = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            number.push(c);
            continue;
        }
        let unit = match c {
            'h' => 3600,
            'm' => 60,
            's' => 1,
            _ => return None,
        };
        // Allow `min`, `sec`, `hr`.
        while chars.peek().is_some_and(|c| c.is_alphabetic() && !matches!(c, 'h' | 'm' | 's')) {
            chars.next();
        }
        total = total.checked_add(number.parse::<u64>().ok()?.checked_mul(unit)?)?;
        number.clear();
    }
    (number.is_empty() && (1..=86_400).contains(&total)).then_some(total)
}

fn title_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut start = true;
    for c in s.chars() {
        if start {
            out.extend(c.to_uppercase());
        } else {
            out.extend(c.to_lowercase());
        }
        start = c.is_whitespace() || c == '-';
    }
    out
}

fn run_hidden(program: &str, args: &[&str]) -> Result<(), String> {
    Command::new(program)
        .args(args)
        .creation_flags(NO_WINDOW)
        .spawn()
        .map(drop)
        .map_err(|e| e.to_string())
}

fn toggle_dark_mode() -> Result<(), String> {
    use winreg::{enums::*, RegKey};
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .map_err(|e| e.to_string())?;
    let light: u32 = key.get_value("AppsUseLightTheme").unwrap_or(1);
    let next: u32 = if light == 0 { 1 } else { 0 };
    for name in ["AppsUseLightTheme", "SystemUsesLightTheme"] {
        key.set_value(name, &next).map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub enum Outcome {
    /// Close the search window.
    Done,
    /// Keep it open and show a message.
    Message(String),
    Timer(u64),
}

/// Run a built-in action. `documents` is where new notes go.
pub fn run(id: &str, input: &str, documents: &Path) -> Result<Outcome, String> {
    let input = input.trim();
    let stamp = chrono::Local::now().format("%Y-%m-%d %H-%M-%S").to_string();
    match id {
        "timer" => {
            let secs = parse_duration(if input.is_empty() { "5" } else { input })
                .ok_or("Type a time such as 5m, 90s or 1h")?;
            return Ok(Outcome::Timer(secs));
        }
        "email" => shell::open(&format!("mailto:{}", url_encode(input).replace("%40", "@")))?,
        "event" => {
            let escape = |s: &str| s.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace(['\r', '\n'], " ");
            let now = chrono::Local::now();
            let start = now + chrono::Duration::hours(1);
            let format = "%Y%m%dT%H0000";
            let title = if input.is_empty() { "New event" } else { input };
            let ics = format!(
                "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//rl_search//EN\r\nBEGIN:VEVENT\r\nUID:{}@rl_search\r\nDTSTAMP:{}\r\nDTSTART:{}\r\nDTEND:{}\r\nSUMMARY:{}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
                now.timestamp(),
                chrono::Utc::now().format("%Y%m%dT%H%M%SZ"),
                start.format(format),
                (start + chrono::Duration::hours(1)).format(format),
                escape(title),
            );
            let path = std::env::temp_dir().join(format!("rl_search event {stamp}.ics"));
            std::fs::write(&path, ics).map_err(|e| e.to_string())?;
            shell::open(&path.to_string_lossy())?;
        }
        "note" => {
            let path = documents.join(format!("Note {stamp}.txt"));
            std::fs::write(&path, input).map_err(|e| e.to_string())?;
            shell::open(&path.to_string_lossy())?;
        }
        "websearch" => shell::open(&format!("https://www.google.com/search?q={}", url_encode(input)))?,
        "translate" => shell::open(&format!(
            "https://translate.google.com/?sl=auto&tl=en&text={}",
            url_encode(input)
        ))?,
        "random" => {
            let max: u64 = input.parse().ok().filter(|m| *m > 0).unwrap_or(100);
            let seed = std::hash::BuildHasher::hash_one(&std::collections::hash_map::RandomState::new(), 0u8);
            let n = seed % max + 1;
            clipboard::set_text(&n.to_string())?;
            return Ok(Outcome::Message(format!("{n} (copied)")));
        }
        "upper" | "lower" | "title" => {
            let text = clipboard::get_text()?;
            let changed = match id {
                "upper" => text.to_uppercase(),
                "lower" => text.to_lowercase(),
                _ => title_case(&text),
            };
            clipboard::set_text(&changed)?;
            return Ok(Outcome::Message("Clipboard text changed".into()));
        }
        "screenshot" => shell::open("ms-screenclip:")?,
        "mute" => shell::press_key(0xAD),
        "volumedown" => shell::press_key(0xAE),
        "volumeup" => shell::press_key(0xAF),
        "playpause" => shell::press_key(0xB3),
        "darkmode" => toggle_dark_mode()?,
        "lock" => run_hidden("rundll32.exe", &["user32.dll,LockWorkStation"])?,
        "sleep" => unsafe {
            if !windows::Win32::System::Power::SetSuspendState(false, false, false) {
                return Err("Windows refused to sleep".into());
            }
        },
        "signout" => run_hidden("shutdown.exe", &["/l"])?,
        "restart" => run_hidden("shutdown.exe", &["/r", "/t", "0"])?,
        "shutdown" => run_hidden("shutdown.exe", &["/s", "/t", "0"])?,
        "emptybin" => unsafe {
            use windows::Win32::UI::Shell::*;
            SHEmptyRecycleBinW(None, None, SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI)
                .map_err(|_| "The Recycle Bin is already empty".to_string())?;
        },
        _ => return Err(format!("Unknown action {id}")),
    }
    Ok(Outcome::Done)
}

/// `plugin.json` in a folder under the plugins directory.
#[derive(Deserialize, Clone)]
pub struct Plugin {
    #[serde(skip)]
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Program to start.
    pub command: String,
    /// `{query}` is replaced with the typed text.
    #[serde(default)]
    pub args: Vec<String>,
}

pub fn load_plugins(dir: &Path) -> Vec<Plugin> {
    let Ok(folders) = std::fs::read_dir(dir) else { return Vec::new() };
    folders
        .flatten()
        .filter_map(|folder| {
            let json = std::fs::read_to_string(folder.path().join("plugin.json")).ok()?;
            let mut plugin: Plugin = serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
            plugin.id = format!("plugin:{}", folder.file_name().to_string_lossy());
            Some(plugin)
        })
        .collect()
}

/// Some programs read an argument as code, so typed text must not reach them
/// that way. PowerShell may receive it only as a parameter of a `-File` script.
fn safe_for_text(program: &Path, args: &[String]) -> bool {
    let Some(first) = args.iter().position(|a| a.contains("{query}")) else { return true };
    let name = program.file_stem().map(|n| n.to_string_lossy().trim().to_lowercase()).unwrap_or_default();
    let before: Vec<String> = args[..first].iter().map(|a| a.to_lowercase()).collect();
    match name.as_str() {
        "cmd" | "wscript" | "cscript" | "mshta" | "bash" | "sh" | "wsl" | "conhost" => false,
        "powershell" | "pwsh" => {
            let code = |a: &String| a.len() > 1 && (a == "-ec" || "-command".starts_with(a.as_str()) || "-encodedcommand".starts_with(a.as_str()));
            // The script's own name must sit between `-File` and the text.
            before.iter().position(|a| a == "-file").is_some_and(|f| f + 1 < before.len() && !before[..f].iter().any(code))
        }
        "python" | "pythonw" | "py" | "node" => !before.iter().any(|a| matches!(a.as_str(), "-c" | "-e" | "-p" | "--eval" | "--print")),
        _ => true,
    }
}

/// Arguments are passed directly to the program, never through a shell.
pub fn run_plugin(plugin: &Plugin, dir: &Path, input: &str) -> Result<(), String> {
    let folder = dir.join(plugin.id.trim_start_matches("plugin:"));
    let local = folder.join(&plugin.command);
    let program = if local.is_file() { local.into_os_string() } else { plugin.command.clone().into() };
    let is_script = Path::new(&program)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("bat") || e.eq_ignore_ascii_case("cmd"));
    if is_script {
        return Err("Batch files cannot receive text safely. Use a program or PowerShell.".into());
    }
    if !safe_for_text(Path::new(&program), &plugin.args) {
        return Err("This plugin would run typed text as code. Use a PowerShell script with -File.".into());
    }
    Command::new(program)
        .args(plugin.args.iter().map(|a| a.replace("{query}", input.trim())))
        .current_dir(folder)
        .spawn()
        .map(drop)
        .map_err(|e| format!("{}: {e}", plugin.name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        assert_eq!(parse_duration("5"), Some(300));
        assert_eq!(parse_duration("90s"), Some(90));
        assert_eq!(parse_duration("1h 30min"), Some(5400));
        assert_eq!(parse_duration("abc"), None);
        assert_eq!(parse_duration("0"), None);
        assert_eq!(url_encode("a b&c"), "a%20b%26c");
        assert_eq!(title_case("hELLO wORLD"), "Hello World");
    }

    #[test]
    fn plugins_cannot_run_typed_text() {
        let safe = |program: &str, args: &[&str]| {
            safe_for_text(Path::new(program), &args.iter().map(|a| a.to_string()).collect::<Vec<_>>())
        };
        assert!(safe("ping.exe", &["-t", "{query}"]));
        assert!(safe("powershell.exe", &["-ExecutionPolicy", "Bypass", "-File", "a.ps1", "{query}"]));
        assert!(!safe("powershell.exe", &["-Command", "Get-Item {query}"]));
        assert!(!safe("pwsh", &["-c", "{query}"]));
        assert!(!safe("powershell", &["-File", "{query}"]));
        assert!(!safe(r"C:\Windows\System32\cmd.exe", &["/c", "echo", "{query}"]));
        assert!(!safe("python", &["-c", "{query}"]));
        assert!(safe("python", &["tool.py", "{query}"]));
    }
}

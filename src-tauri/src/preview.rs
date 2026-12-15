//! What Quick Look shows for the selected result.

use std::path::Path;

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::search::Item;
use crate::{shell, Shared};

#[derive(Serialize)]
pub struct Preview {
    /// `text`, `image`, `media`, `pdf` or `none`.
    kind: &'static str,
    content: String,
    info: String,
}

#[tauri::command]
pub async fn preview(app: AppHandle, core: Shared<'_>, item: Item) -> Result<Preview, String> {
    let make = |kind: &'static str, content: String, info: String| Preview { kind, content, info };
    if !core.issued.allows(&item) {
        return Err("No preview".into());
    }
    if item.kind == "clip" {
        let clip = item.data.parse().ok().and_then(|id| core.sources.store.clip(id)).ok_or("Gone")?;
        return Ok(match clip.kind.as_str() {
            "image" => {
                let _ = app.asset_protocol_scope().allow_file(&clip.content);
                make("image", clip.content, String::new())
            }
            _ => make("text", clip.content.chars().take(20_000).collect(), String::new()),
        });
    }
    let path = item.path.ok_or("No preview")?;
    if path.starts_with("shell:") {
        let large = shell::icon(&path, 256, false).unwrap_or_default();
        return Ok(make("image", large, "Application".into()));
    }
    let p = Path::new(&path);
    let meta = std::fs::metadata(p).map_err(|e| e.to_string())?;
    let modified = meta
        .modified()
        .map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%e %b %Y %H:%M").to_string())
        .unwrap_or_default();
    if meta.is_dir() {
        let names: Vec<String> = std::fs::read_dir(p)
            .map_err(|e| e.to_string())?
            .flatten()
            .take(100)
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        return Ok(make("text", names.join("\n"), format!("Folder · changed {modified}")));
    }
    let size = match meta.len() {
        n if n < 1024 => format!("{n} B"),
        n if n < 1 << 20 => format!("{:.1} KB", n as f64 / 1024.0),
        n if n < 1 << 30 => format!("{:.1} MB", n as f64 / f64::from(1 << 20)),
        n => format!("{:.2} GB", n as f64 / f64::from(1 << 30)),
    };
    let info = format!("{size} · changed {modified}");
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let shown = match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "svg" | "ico" => Some("image"),
        "mp3" | "wav" | "m4a" | "ogg" | "flac" | "mp4" | "webm" | "mov" => Some("media"),
        "pdf" if is_pdf(p) => Some("pdf"),
        _ => None,
    };
    if let Some(kind) = shown {
        app.asset_protocol_scope().allow_file(p).map_err(|e| e.to_string())?;
        return Ok(make(kind, path, info));
    }
    const TEXT: &[&str] = &[
        "txt", "md", "log", "csv", "json", "xml", "yaml", "yml", "toml", "ini", "rs", "js", "ts", "py", "java", "c", "h", "cpp",
        "cs", "go", "rb", "php", "html", "css", "sql", "sh", "ps1", "bat", "kt", "swift", "dart", "vue", "jsx", "tsx",
    ];
    if TEXT.contains(&ext.as_str()) {
        use std::io::Read;
        let mut bytes = Vec::new();
        std::fs::File::open(p)
            .and_then(|f| f.take(32_768).read_to_end(&mut bytes))
            .map_err(|e| e.to_string())?;
        return Ok(make("text", String::from_utf8_lossy(&bytes).into_owned(), info));
    }
    // Office documents and others: whatever thumbnail Windows has.
    match shell::icon(&path, 512, true).or_else(|| shell::icon(&path, 256, false)) {
        Some(data) => Ok(make("image", data, info)),
        None => Ok(make("none", String::new(), info)),
    }
}

fn is_pdf(path: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 5];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut head)).is_ok() && &head == b"%PDF-"
}

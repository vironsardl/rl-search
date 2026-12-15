//! SQLite storage: settings, usage ranking, search history, quick keys, clipboard.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub hotkey: String,
    /// Result categories turned off by the user.
    pub disabled: Vec<String>,
    /// Folders to index. Empty means the usual user folders.
    pub roots: Vec<String>,
    pub excluded: Vec<String>,
    /// Also index hidden files, app data and tool folders.
    pub include_hidden: bool,
    pub clipboard_enabled: bool,
    pub clipboard_minutes: i64,
    /// Program names (`keepass.exe`) whose copies are never recorded.
    pub clipboard_excluded_apps: Vec<String>,
    pub autostart: bool,
    pub currency_online: bool,
    /// Look for a new version at start and once a day.
    pub auto_update: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            hotkey: "Alt+Space".into(),
            disabled: Vec::new(),
            roots: Vec::new(),
            excluded: Vec::new(),
            include_hidden: true,
            clipboard_enabled: false,
            clipboard_minutes: 480,
            clipboard_excluded_apps: vec!["keepass.exe".into(), "keepassxc.exe".into(), "1password.exe".into(), "bitwarden.exe".into()],
            autostart: true,
            currency_online: true,
            auto_update: true,
        }
    }
}

impl Settings {
    pub fn enabled(&self, category: &str) -> bool {
        !self.disabled.iter().any(|d| d == category)
    }
}

#[derive(Debug, Clone)]
pub struct Clip {
    pub id: i64,
    /// `text`, `image` or `files`.
    pub kind: String,
    /// The text, the image file path, or newline separated file paths.
    pub content: String,
    pub created: i64,
}

pub struct Store(Mutex<Connection>);

impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let db = Connection::open(path)?;
        // Overwrite deleted history and clips instead of leaving them in the file.
        db.pragma_update(None, "secure_delete", true)?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS kv(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS usage(key TEXT PRIMARY KEY, count INTEGER NOT NULL, last INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS history(query TEXT PRIMARY KEY, used INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS quickkeys(keys TEXT PRIMARY KEY, action TEXT NOT NULL UNIQUE);
             CREATE TABLE IF NOT EXISTS clips(id INTEGER PRIMARY KEY, kind TEXT NOT NULL,
                 content TEXT NOT NULL, created INTEGER NOT NULL, UNIQUE(kind, content));",
        )?;
        // Clears what was deleted before this setting existed.
        let _ = db.execute_batch("VACUUM");
        Ok(Store(Mutex::new(db)))
    }

    fn db(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.db()
            .query_row("SELECT value FROM kv WHERE key=?1", [key], |r| r.get(0))
            .optional()
            .ok()
            .flatten()
    }

    pub fn set(&self, key: &str, value: &str) {
        let _ = self.db().execute("INSERT OR REPLACE INTO kv VALUES(?1, ?2)", [key, value]);
    }

    pub fn settings(&self) -> Settings {
        self.get("settings").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn save_settings(&self, s: &Settings) {
        if let Ok(json) = serde_json::to_string(s) {
            self.set("settings", &json);
        }
    }

    pub fn record_use(&self, key: &str) {
        let _ = self.db().execute(
            "INSERT INTO usage VALUES(?1, 1, ?2)
             ON CONFLICT(key) DO UPDATE SET count=count+1, last=?2",
            params![key, now()],
        );
    }

    /// key -> ranking boost
    pub fn boosts(&self) -> HashMap<String, u32> {
        let db = self.db();
        let Ok(mut q) = db.prepare("SELECT key, count, last FROM usage") else {
            return HashMap::new();
        };
        let now = now();
        q.query_map([], |r| {
            let (key, count, last): (String, u32, i64) = (r.get(0)?, r.get(1)?, r.get(2)?);
            Ok((key, rl_search_core::rank::frecency(count, now - last)))
        })
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default()
    }

    pub fn add_history(&self, query: &str) {
        let db = self.db();
        let _ = db.execute("INSERT OR REPLACE INTO history VALUES(?1, ?2)", params![query, now()]);
        let _ = db.execute(
            "DELETE FROM history WHERE query NOT IN (SELECT query FROM history ORDER BY used DESC LIMIT 100)",
            [],
        );
    }

    pub fn history(&self) -> Vec<String> {
        let db = self.db();
        let Ok(mut q) = db.prepare("SELECT query FROM history ORDER BY used DESC, rowid DESC") else {
            return Vec::new();
        };
        q.query_map([], |r| r.get(0)).map(|rows| rows.flatten().collect()).unwrap_or_default()
    }

    pub fn clear_history(&self) {
        let _ = self.db().execute_batch("DELETE FROM history; DELETE FROM usage;");
    }

    /// action id -> quick keys
    pub fn quick_keys(&self) -> HashMap<String, String> {
        let db = self.db();
        let Ok(mut q) = db.prepare("SELECT action, keys FROM quickkeys") else {
            return HashMap::new();
        };
        q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    }

    /// Empty `keys` removes the quick key of that action.
    pub fn set_quick_key(&self, action: &str, keys: &str) {
        let db = self.db();
        let _ = db.execute("DELETE FROM quickkeys WHERE action=?1", [action]);
        if !keys.is_empty() {
            let _ = db.execute("INSERT OR REPLACE INTO quickkeys VALUES(?1, ?2)", [keys, action]);
        }
    }

    pub fn reset_quick_keys(&self) {
        let _ = self.db().execute("DELETE FROM quickkeys", []);
    }

    pub fn add_clip(&self, kind: &str, content: &str) {
        let _ = self.db().execute(
            "INSERT INTO clips(kind, content, created) VALUES(?1, ?2, ?3)
             ON CONFLICT(kind, content) DO UPDATE SET created=?3",
            params![kind, content, now()],
        );
    }

    pub fn clips(&self) -> Vec<Clip> {
        let db = self.db();
        let Ok(mut q) = db.prepare("SELECT id, kind, content, created FROM clips ORDER BY created DESC, id DESC LIMIT 500") else {
            return Vec::new();
        };
        q.query_map([], |r| Ok(Clip { id: r.get(0)?, kind: r.get(1)?, content: r.get(2)?, created: r.get(3)? }))
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default()
    }

    pub fn clip(&self, id: i64) -> Option<Clip> {
        self.clips().into_iter().find(|c| c.id == id)
    }

    /// Delete clips that match, and their image files.
    fn remove_clips(&self, condition: &str, arg: i64) {
        let db = self.db();
        let images: Vec<String> = db
            .prepare(&format!("SELECT content FROM clips WHERE kind='image' AND {condition}"))
            .and_then(|mut q| q.query_map([arg], |r| r.get(0)).map(|rows| rows.flatten().collect()))
            .unwrap_or_default();
        let _ = db.execute(&format!("DELETE FROM clips WHERE {condition}"), [arg]);
        for path in images {
            let _ = std::fs::remove_file(path);
        }
    }

    pub fn delete_clip(&self, id: i64) {
        self.remove_clips("id = ?1", id);
    }

    pub fn expire_clips(&self, minutes: i64) {
        self.remove_clips("created < ?1", now() - minutes * 60);
    }

    pub fn clear_clips(&self) {
        self.remove_clips("id >= ?1", 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let s = Store::open(Path::new(":memory:")).unwrap();
        assert_eq!(s.settings().hotkey, "Alt+Space");
        s.record_use("a");
        assert!(s.boosts()["a"] > 0);
        s.add_history("one");
        s.add_history("two");
        assert_eq!(s.history(), ["two", "one"]);
        s.set_quick_key("timer", "st");
        s.set_quick_key("lock", "st");
        assert_eq!(s.quick_keys().get("lock").map(String::as_str), Some("st"));
        assert!(!s.quick_keys().contains_key("timer"));
        s.add_clip("text", "hi");
        s.add_clip("text", "hi");
        assert_eq!(s.clips().len(), 1);
        s.expire_clips(60);
        assert_eq!(s.clips().len(), 1);
        s.expire_clips(-1);
        assert!(s.clips().is_empty());
    }
}

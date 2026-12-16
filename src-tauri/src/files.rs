//! In-memory index of file and folder names, kept current by a watcher.
//!
//! Everything under the roots is indexed. Hidden files, app data and developer
//! tool folders are marked as background so they rank below the user's own files.

use std::collections::{BTreeMap, HashSet};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant, SystemTime};

use chrono::{DateTime, Local, NaiveDate};
use notify::{RecursiveMode, Watcher};

/// Folder names whose contents are machine made.
const MACHINE: &[&str] = &["appdata", "node_modules", "target", "venv", "__pycache__", "$recycle.bin", "system volume information"];
const MAX_ENTRIES: usize = 2_000_000;
const BATCH: usize = 2_000;
/// A full rescan after lost change events happens at most this often.
const RESCAN_GAP: Duration = Duration::from_secs(600);

#[derive(Clone)]
pub struct Entry {
    pub lower: String,
    pub is_dir: bool,
    /// Hidden, app data or tool folder content.
    pub background: bool,
    /// Seconds since 1970, for "recent files".
    pub mtime: u64,
    pub modified: Option<NaiveDate>,
    pub created: Option<NaiveDate>,
}

#[derive(Default)]
pub struct Index {
    /// Ordered by path, so everything below a folder is one range.
    pub entries: RwLock<BTreeMap<PathBuf, Entry>>,
    pub scanning: AtomicBool,
    /// Raised by each `start`; older indexer threads then stop.
    generation: AtomicU64,
}

#[derive(Clone, Default)]
pub struct Options {
    pub roots: Vec<PathBuf>,
    pub excluded: Vec<String>,
    /// Include hidden files, app data and tool folders.
    pub background: bool,
    /// Where the last index is kept, so search works at once after a restart.
    pub snapshot: Option<PathBuf>,
    /// Wait before the first scan, used when the snapshot already serves searches.
    pub delay: Duration,
}

impl Options {
    /// Identifies the settings a snapshot was made with.
    fn signature(&self) -> String {
        let roots: Vec<_> = self.roots.iter().map(|r| r.to_string_lossy().into_owned()).collect();
        format!("v1|{}|{}|{}", roots.join(";"), self.excluded.join(";"), self.background)
    }

    fn is_excluded(&self, path: &Path) -> bool {
        if self.excluded.iter().all(|e| e.trim().is_empty()) {
            return false;
        }
        let p = path.to_string_lossy().to_lowercase();
        self.excluded.iter().filter(|e| !e.trim().is_empty()).any(|e| {
            let e = e.trim().trim_end_matches('\\').to_lowercase();
            p == e || p.starts_with(&format!("{e}\\"))
        })
    }
}

fn machine_name(name: &str) -> bool {
    name.starts_with('.') || name.starts_with("~$") || MACHINE.iter().any(|s| name.eq_ignore_ascii_case(s))
}

fn hidden(meta: &std::fs::Metadata) -> bool {
    const HIDDEN_OR_SYSTEM: u32 = 0x2 | 0x4;
    meta.file_attributes() & HIDDEN_OR_SYSTEM != 0
}

fn day(t: std::io::Result<SystemTime>) -> Option<NaiveDate> {
    t.ok().map(|t| DateTime::<Local>::from(t).date_naive())
}

fn entry(name: &str, meta: &std::fs::Metadata, parent_background: bool) -> Entry {
    Entry {
        lower: name.to_lowercase(),
        is_dir: meta.is_dir(),
        background: parent_background || machine_name(name) || hidden(meta),
        mtime: meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs()),
        modified: day(meta.modified()),
        created: day(meta.created()),
    }
}

/// Visit everything below `start`, the user's own folders before background ones.
/// Links and junctions are not followed. Returns early when `sink` returns false.
fn walk(start: &[(PathBuf, bool)], options: &Options, sink: &mut dyn FnMut(PathBuf, Entry) -> bool) {
    let mut own: Vec<(PathBuf, bool)> = start.iter().filter(|s| !s.1).cloned().collect();
    let mut later: Vec<(PathBuf, bool)> = start.iter().filter(|s| s.1).cloned().collect();
    while let Some((dir, background)) = own.pop().or_else(|| later.pop()) {
        let Ok(children) = std::fs::read_dir(&dir) else { continue };
        for child in children.flatten() {
            let Ok(meta) = child.metadata() else { continue };
            if meta.file_type().is_symlink() {
                continue;
            }
            let path = child.path();
            let found = entry(&child.file_name().to_string_lossy(), &meta, background);
            if (found.background && !options.background) || options.is_excluded(&path) {
                continue;
            }
            if found.is_dir {
                let queue = if found.background { &mut later } else { &mut own };
                queue.push((path.clone(), found.background));
            }
            if !sink(path, found) {
                return;
            }
        }
    }
}

impl Index {
    pub fn len(&self) -> usize {
        self.entries.read().map(|e| e.len()).unwrap_or(0)
    }

    /// Write the index to `path` (atomically), headed by `signature`.
    fn save(&self, path: &Path, signature: &str) {
        use std::fmt::Write as _;
        let Ok(entries) = self.entries.read() else { return };
        let mut out = String::with_capacity(entries.len() * 80);
        out.push_str(signature);
        out.push('\n');
        for (p, e) in entries.iter() {
            let Some(p) = p.to_str() else { continue };
            let date = |d: Option<NaiveDate>| d.map_or("-".to_string(), |d| d.to_string());
            let _ = writeln!(out, "{p}\t{}\t{}\t{}\t{}", u8::from(e.is_dir) | (u8::from(e.background) << 1), e.mtime, date(e.modified), date(e.created));
        }
        drop(entries);
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, out).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }

    /// Fill the index from a snapshot made with the same `signature`.
    /// Returns how many entries were loaded.
    fn load(&self, path: &Path, signature: &str) -> usize {
        let Ok(text) = std::fs::read_to_string(path) else { return 0 };
        let mut lines = text.lines();
        if lines.next() != Some(signature) {
            return 0;
        }
        let date = |s: &str| s.parse::<NaiveDate>().ok();
        let mut loaded = BTreeMap::new();
        for line in lines {
            let mut f = line.split('\t');
            let (Some(p), Some(flags), Some(mtime), Some(m), Some(c)) = (f.next(), f.next(), f.next(), f.next(), f.next()) else {
                continue;
            };
            let (Ok(flags), Ok(mtime)) = (flags.parse::<u8>(), mtime.parse::<u64>()) else { continue };
            let path = PathBuf::from(p);
            let Some(name) = path.file_name().map(|n| n.to_string_lossy().to_lowercase()) else { continue };
            loaded.insert(path, Entry { lower: name, is_dir: flags & 1 != 0, background: flags & 2 != 0, mtime, modified: date(m), created: date(c) });
        }
        let n = loaded.len();
        if let Ok(mut entries) = self.entries.write() {
            if entries.is_empty() {
                *entries = loaded;
            }
        }
        n
    }

    fn current(&self, generation: u64) -> bool {
        self.generation.load(Ordering::SeqCst) == generation
    }

    /// Scan all roots. A `live` scan publishes results as they are found, so
    /// search works at once; otherwise the old list stays until the new is done.
    fn scan(&self, options: &Options, generation: u64, live: bool) {
        self.scanning.store(true, Ordering::SeqCst);
        if live {
            if let Ok(mut entries) = self.entries.write() {
                entries.clear();
            }
        }
        let start: Vec<(PathBuf, bool)> = options.roots.iter().map(|r| (r.clone(), false)).collect();
        let mut fresh = BTreeMap::new();
        let mut batch = Vec::with_capacity(BATCH);
        let mut count = 0;
        walk(&start, options, &mut |path, found| {
            batch.push((path, found));
            count += 1;
            if batch.len() == BATCH {
                if !self.current(generation) {
                    return false;
                }
                if live {
                    if let Ok(mut entries) = self.entries.write() {
                        entries.extend(batch.drain(..));
                    }
                } else {
                    fresh.extend(batch.drain(..));
                }
            }
            count < MAX_ENTRIES
        });
        if !self.current(generation) {
            return;
        }
        let mut old = None;
        if let Ok(mut entries) = self.entries.write() {
            if live {
                entries.extend(batch);
            } else {
                fresh.extend(batch);
                old = Some(std::mem::replace(&mut *entries, fresh));
            }
        }
        drop(old);
        self.scanning.store(false, Ordering::SeqCst);
    }

    /// Re-read one changed path.
    fn refresh(&self, path: &Path, options: &Options) {
        let Some(root) = options.roots.iter().find(|r| path.starts_with(r)) else { return };
        let Ok(relative) = path.strip_prefix(root) else { return };
        let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else { return };
        if options.is_excluded(path) {
            return;
        }
        let meta = std::fs::symlink_metadata(path).ok().filter(|m| !m.file_type().is_symlink());
        let Some(meta) = meta else {
            self.remove(path);
            return;
        };
        let (known, parent) = match self.entries.read() {
            Ok(entries) => (
                entries.contains_key(path),
                path.parent().and_then(|p| entries.get(p)).map(|e| e.background),
            ),
            Err(_) => return,
        };
        let parent_background = parent.unwrap_or_else(|| {
            relative.parent().into_iter().flat_map(Path::components).any(|c| machine_name(&c.as_os_str().to_string_lossy()))
        });
        let found = entry(&name, &meta, parent_background);
        if found.background && !options.background {
            return;
        }
        let mut added = Vec::new();
        if found.is_dir && !known {
            // A folder moved in brings its contents without further events.
            walk(&[(path.to_path_buf(), found.background)], options, &mut |p, e| {
                added.push((p, e));
                added.len() < MAX_ENTRIES
            });
        }
        added.push((path.to_path_buf(), found));
        if let Ok(mut entries) = self.entries.write() {
            entries.extend(added);
        }
    }

    fn remove(&self, path: &Path) {
        let Ok(mut entries) = self.entries.write() else { return };
        if entries.remove(path).is_some_and(|e| e.is_dir) {
            let below: Vec<PathBuf> = entries
                .range(path.to_path_buf()..)
                .take_while(|(p, _)| p.starts_with(path))
                .map(|(p, _)| p.clone())
                .collect();
            for p in below {
                entries.remove(&p);
            }
        }
    }
}

/// Keep the indexer from competing with the user's programs, e.g. right after login.
fn lower_priority() {
    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
    // SAFETY: acts on the calling thread only.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
    }
}

/// Index on a background thread and follow changes until the next `start`.
pub fn start(index: Arc<Index>, options: Options) {
    let generation = index.generation.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut watcher = notify::recommended_watcher(tx).ok();
        if let Some(w) = watcher.as_mut() {
            for root in &options.roots {
                let _ = w.watch(root, RecursiveMode::Recursive);
            }
        }
        lower_priority();
        let signature = options.signature();
        let restored = options.snapshot.as_ref().map_or(0, |p| index.load(p, &signature));
        if restored > 0 && !options.delay.is_zero() {
            std::thread::sleep(options.delay);
        }
        if !index.current(generation) {
            return;
        }
        // With a restored index, results stay visible until the fresh scan replaces them.
        index.scan(&options, generation, restored == 0);
        if let (Some(p), true) = (&options.snapshot, index.current(generation)) {
            index.save(p, &signature);
        }
        let mut scanned = Instant::now();
        let mut rescan = false;
        while index.current(generation) {
            // Busy folders report the same path many times; handle each once.
            let mut changed = HashSet::new();
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(first) => {
                    std::thread::sleep(Duration::from_secs(1));
                    for event in std::iter::once(first).chain(rx.try_iter()) {
                        match event {
                            Ok(event) => {
                                rescan |= event.need_rescan();
                                changed.extend(event.paths);
                            }
                            Err(_) => rescan = true,
                        }
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    // No watcher available: rescan now and then.
                    std::thread::sleep(Duration::from_secs(1));
                    rescan = true;
                }
            }
            for path in &changed {
                index.refresh(path, &options);
            }
            if rescan && scanned.elapsed() >= RESCAN_GAP {
                index.scan(&options, generation, false);
                if let (Some(p), true) = (&options.snapshot, index.current(generation)) {
                    index.save(p, &signature);
                }
                scanned = Instant::now();
                rescan = false;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait_for(f: impl Fn() -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(8) {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }

    fn options(root: &Path, background: bool) -> Options {
        Options { roots: vec![root.to_path_buf()], excluded: vec![root.join("skip").to_string_lossy().into_owned()], background, ..Options::default() }
    }

    #[test]
    fn follows_changes() {
        let root = std::env::temp_dir().join(format!("rl_search-test-{}", std::process::id()));
        for dir in ["node_modules", ".tool", "skip"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        std::fs::write(root.join("first.txt"), "x").unwrap();
        std::fs::write(root.join("node_modules/dep.js"), "x").unwrap();
        std::fs::write(root.join(".tool/cache.bin"), "x").unwrap();
        std::fs::write(root.join("skip/no.txt"), "x").unwrap();

        let index = Arc::new(Index::default());
        start(index.clone(), options(&root, true));
        let get = |p: &str| index.entries.read().unwrap().get(&root.join(p)).map(|e| e.background);
        assert!(wait_for(|| get("first.txt").is_some() && !index.scanning.load(Ordering::SeqCst)));
        assert_eq!(get("first.txt"), Some(false));
        assert_eq!(get("node_modules\\dep.js"), Some(true));
        assert_eq!(get(".tool\\cache.bin"), Some(true));
        assert_eq!(get("skip\\no.txt"), None);

        std::fs::write(root.join(".tool").join("late.bin"), "x").unwrap();
        assert!(wait_for(|| get(".tool\\late.bin") == Some(true)));

        std::fs::create_dir(root.join("sub")).unwrap();
        std::fs::write(root.join("sub").join("second.txt"), "x").unwrap();
        assert!(wait_for(|| get("sub\\second.txt") == Some(false)));

        std::fs::rename(root.join("sub"), root.join("moved")).unwrap();
        assert!(wait_for(|| get("moved\\second.txt").is_some() && get("sub\\second.txt").is_none()));

        std::fs::remove_file(root.join("first.txt")).unwrap();
        assert!(wait_for(|| get("first.txt").is_none()));

        // Turning background content off drops it.
        start(index.clone(), options(&root, false));
        assert!(wait_for(|| get("moved\\second.txt").is_some() && get(".tool\\cache.bin").is_none()));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn snapshot_restores_before_scan() {
        let root = std::env::temp_dir().join(format!("rl_search-snap-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("Kept.txt"), "x").unwrap();
        let snap = root.join("index.snap");
        let mut opts = options(&root, true);
        opts.snapshot = Some(snap.clone());

        let first = Arc::new(Index::default());
        start(first.clone(), opts.clone());
        assert!(wait_for(|| snap.exists() && !first.scanning.load(Ordering::SeqCst)));

        // A second index loads the snapshot without scanning.
        let second = Index::default();
        assert!(second.load(&snap, &opts.signature()) > 0);
        let e = second.entries.read().unwrap().get(&root.join("Kept.txt")).cloned().unwrap();
        assert_eq!(e.lower, "kept.txt");
        assert!(!e.is_dir);
        // Different settings invalidate it.
        assert_eq!(Index::default().load(&snap, "other"), 0);
        let _ = std::fs::remove_dir_all(&root);
    }
}

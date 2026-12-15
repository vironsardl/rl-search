//! Combine every result source into one ranked list.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use serde::{Deserialize, Serialize};
use rl_search_core::query::{Query, Target};
use rl_search_core::rank::Ranker;
use rl_search_core::{calc, clock, convert};

use crate::actions::{self, Plugin, ACTIONS, SETTINGS_PAGES};
use crate::files::{Entry, Index};
use crate::shell;
use crate::store::{Clip, Store};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    /// Unique id, also used to learn what the user picks.
    pub key: String,
    /// `answer`, `app`, `file`, `folder`, `setting`, `action`, `clip` or `web`.
    pub kind: String,
    pub title: String,
    pub subtitle: String,
    pub glyph: String,
    /// Shell path, used for icons, preview, reveal and drag.
    pub path: Option<String>,
    /// Value to open, copy or run.
    pub data: String,
    /// Text passed to an action.
    pub input: String,
    pub confirm: bool,
    pub quick: Option<String>,
    pub score: u32,
}

/// What the page was shown, so that it cannot ask to open anything else.
#[derive(Default)]
pub struct Issued(Mutex<(HashSet<String>, HashSet<String>)>);

impl Issued {
    /// The parts of a result that decide what happens to it.
    fn mark(i: &Item) -> String {
        format!("{:?}", (&i.kind, &i.key, &i.data, &i.path, &i.input))
    }

    pub fn record(&self, items: &[Item]) {
        let Ok(mut seen) = self.0.lock() else { return };
        for i in items {
            seen.0.insert(Self::mark(i));
            seen.1.extend(i.path.clone());
        }
    }

    pub fn allows(&self, item: &Item) -> bool {
        self.0.lock().is_ok_and(|seen| seen.0.contains(&Self::mark(item)))
    }

    pub fn allows_path(&self, path: &str) -> bool {
        self.0.lock().is_ok_and(|seen| seen.1.contains(path))
    }

    pub fn clear(&self) {
        if let Ok(mut seen) = self.0.lock() {
            seen.0.clear();
            seen.1.clear();
        }
    }
}

/// Programs and scripts in Downloads need a second Enter.
fn risky_download(path: &Path) -> bool {
    const RUNS: &[&str] = &[
        "exe", "msi", "msix", "bat", "cmd", "com", "scr", "ps1", "vbs", "vbe", "js", "jse", "wsf", "hta", "jar", "reg",
        "lnk", "url", "cpl", "msc",
    ];
    let runs = path.extension().is_some_and(|e| RUNS.iter().any(|r| e.eq_ignore_ascii_case(r)));
    runs && path.components().any(|c| c.as_os_str().eq_ignore_ascii_case("downloads"))
}

/// Whether a result really is what was typed, not just a loose fuzzy match.
fn real_match(item: &Item, words: &str) -> bool {
    if matches!(item.kind.as_str(), "answer" | "clip") || !item.input.is_empty() {
        return true;
    }
    let title = item.title.to_lowercase();
    if item.quick.as_deref().is_some_and(|q| q.eq_ignore_ascii_case(words)) {
        return true;
    }
    let initials: String = title.split(|c: char| !c.is_alphanumeric()).filter_map(|w| w.chars().next()).collect();
    initials.starts_with(words) || words.split_whitespace().all(|w| title.contains(w))
}

pub struct Sources {
    pub store: Arc<Store>,
    pub apps: RwLock<Vec<shell::App>>,
    pub index: Arc<Index>,
    pub plugins_dir: PathBuf,
    /// Saved file index, loaded at start.
    pub snapshot: Option<PathBuf>,
}

pub fn rates(store: &Store) -> HashMap<String, f64> {
    store.get("rates").and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn item(kind: &str, key: String, title: impl Into<String>, subtitle: impl Into<String>, score: u32) -> Item {
    Item {
        kind: kind.into(),
        key,
        title: title.into(),
        subtitle: subtitle.into(),
        score,
        ..Default::default()
    }
}

fn answer(glyph: &str, title: String, subtitle: String) -> Item {
    Item {
        glyph: glyph.into(),
        data: title.clone(),
        ..item("answer", format!("answer:{glyph}"), title, subtitle, 5000)
    }
}

pub fn file_item(path: &Path, is_dir: bool, score: u32) -> Item {
    let full = path.to_string_lossy().into_owned();
    let kind = if is_dir { "folder" } else { "file" };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| full.clone());
    let parent = path.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    Item {
        path: Some(full.clone()),
        data: full.clone(),
        glyph: if is_dir { "folder" } else { "file" }.into(),
        confirm: !is_dir && risky_download(path),
        ..item(kind, format!("file:{full}"), name, parent, score)
    }
}

/// Calculator, conversions and world clock.
fn answers(s: &Sources, text: &str, out: &mut Vec<Item>) {
    if let Some(v) = calc::evaluate(text) {
        out.push(answer("calc", calc::format(v), format!("{text} · Enter to copy")));
    }
    let rates = rates(&s.store);
    if let Some(v) = convert::convert(text, &rates) {
        let note = if convert::wants_currency(text) { " · rates from open.er-api.com" } else { "" };
        out.push(answer("convert", v, format!("{text}{note} · Enter to copy")));
    } else if rates.is_empty() && convert::wants_currency(text) {
        let mut a = answer("convert", "Currency rates not loaded".into(), "Needs an internet connection".into());
        a.data.clear();
        out.push(a);
    }
    let offset = chrono::Local::now().offset().local_minus_utc();
    if let Some((time, description)) = clock::lookup(text, chrono::Utc::now(), offset) {
        out.push(answer("clock", time, description));
    }
}

/// Run `f` once per `OR` group with a matching ranker.
struct Matcher {
    groups: Vec<(Query, Ranker)>,
}

impl Matcher {
    fn new(query: &Query) -> Self {
        let mut groups: Vec<(Query, Ranker)> = query
            .groups
            .iter()
            .zip(query.alternatives())
            .map(|(g, words)| (Query { groups: vec![g.clone()] }, Ranker::new(&words)))
            .collect();
        if groups.is_empty() {
            groups.push((Query::default(), Ranker::new("")));
        }
        Matcher { groups }
    }

    fn score(&mut self, target: &Target) -> Option<u32> {
        self.groups
            .iter_mut()
            .filter(|(q, _)| q.accepts(target))
            .filter_map(|(_, r)| r.score(target.name))
            .max()
    }
}

fn apps(s: &Sources, matcher: &mut Matcher, boosts: &HashMap<String, u32>, out: &mut Vec<Item>) {
    let Ok(apps) = s.apps.read() else { return };
    for app in apps.iter() {
        let name = app.name.to_lowercase();
        let target = Target { name: &name, is_dir: false, is_app: true, modified: None, created: None };
        let Some(score) = matcher.score(&target) else { continue };
        let key = format!("app:{}", app.id);
        let path = format!("shell:AppsFolder\\{}", app.id);
        let score = score + 150 + boosts.get(&key).copied().unwrap_or(0);
        out.push(Item {
            path: Some(path.clone()),
            data: path,
            glyph: "app".into(),
            ..item("app", key, app.name.clone(), "Application", score)
        });
    }
}

type Found<'a> = (u32, &'a PathBuf, &'a Entry);

/// Best first: score, then the user's own files, then the newest.
fn order(a: &Found, b: &Found) -> std::cmp::Ordering {
    (b.0, !b.2.background, b.2.mtime).cmp(&(a.0, !a.2.background, a.2.mtime))
}

fn keep_best(found: &mut Vec<Found>, limit: usize) {
    if found.len() > limit {
        found.select_nth_unstable_by(limit, order);
        found.truncate(limit);
    }
}

/// Score one slice of the index and keep its best entries.
fn score_part<'a>(part: &[(&'a PathBuf, &'a Entry)], query: &Query, boosts: &HashMap<&Path, u32>, limit: usize) -> Vec<Found<'a>> {
    let mut matcher = Matcher::new(query);
    let mut found = Vec::new();
    for &(path, e) in part {
        let target = Target { name: &e.lower, is_dir: e.is_dir, is_app: false, modified: e.modified, created: e.created };
        let Some(mut score) = matcher.score(&target) else { continue };
        if e.background {
            score /= 3;
        }
        score += boosts.get(path.as_path()).copied().unwrap_or(0);
        found.push((score, path, e));
    }
    keep_best(&mut found, limit);
    found
}

fn files(s: &Sources, query: &Query, scope: Option<&Path>, boosts: &HashMap<String, u32>, limit: usize, out: &mut Vec<Item>) {
    let settings = s.store.settings();
    let (want_files, want_folders) = (settings.enabled("files"), settings.enabled("folders"));
    let boosts: HashMap<&Path, u32> = boosts
        .iter()
        .filter_map(|(key, boost)| Some((Path::new(key.strip_prefix("file:")?), *boost)))
        .collect();
    let Ok(entries) = s.index.entries.read() else { return };
    let wanted = |(_, e): &(&PathBuf, &Entry)| if e.is_dir { want_folders } else { want_files };
    let candidates: Vec<(&PathBuf, &Entry)> = match scope {
        Some(dir) => entries
            .range(dir.to_path_buf()..)
            .take_while(|(path, _)| path.starts_with(dir))
            .filter(|(path, _)| path.as_path() != dir)
            .filter(wanted)
            .collect(),
        None => entries.iter().filter(wanted).collect(),
    };

    // The whole user folder can hold hundreds of thousands of names, so split the work.
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    let size = candidates.len().div_ceil(threads).max(5_000);
    let mut best: Vec<Found> = if candidates.len() <= size {
        score_part(&candidates, query, &boosts, limit)
    } else {
        std::thread::scope(|scope| {
            let workers: Vec<_> = candidates.chunks(size).map(|part| scope.spawn(|| score_part(part, query, &boosts, limit))).collect();
            workers.into_iter().flat_map(|w| w.join().unwrap_or_default()).collect()
        })
    };
    keep_best(&mut best, limit);
    best.sort_by(order);
    out.extend(best.into_iter().map(|(score, path, e)| file_item(path, e.is_dir, score)));
}

fn settings_pages(ranker: &mut Ranker, boosts: &HashMap<String, u32>, out: &mut Vec<Item>) {
    for (name, uri) in SETTINGS_PAGES {
        let Some(score) = ranker.score(&name.to_lowercase()) else { continue };
        let key = format!("setting:{uri}");
        let score = score + boosts.get(&key).copied().unwrap_or(0);
        out.push(Item {
            data: (*uri).into(),
            glyph: "gear".into(),
            ..item("setting", key, *name, "Windows Settings", score)
        });
    }
}

fn action_item(id: &str, title: &str, hint: &str, glyph: &str, score: u32, quick: &HashMap<String, String>) -> Item {
    Item {
        data: id.into(),
        glyph: glyph.into(),
        quick: quick.get(id).cloned(),
        ..item("action", format!("action:{id}"), title, hint, score)
    }
}

/// Every action and plugin as (id, title, hint, glyph, takes input, confirm).
fn catalogue(plugins: &[Plugin]) -> impl Iterator<Item = (&str, &str, &str, &str, bool, bool)> {
    ACTIONS
        .iter()
        .map(|a| (a.id, a.title, a.hint, a.glyph, a.takes_input, a.confirm))
        .chain(plugins.iter().map(|p| {
            let hint = if p.description.is_empty() { "Plugin" } else { p.description.as_str() };
            (p.id.as_str(), p.name.as_str(), hint, "puzzle", true, false)
        }))
}

fn action_results(s: &Sources, text: &str, boosts: &HashMap<String, u32>, out: &mut Vec<Item>) {
    let plugins = actions::load_plugins(&s.plugins_dir);
    let quick = s.store.quick_keys();
    let lower = text.to_lowercase();
    let (first, rest) = text.split_once(' ').unwrap_or((text, ""));
    let mut ranker = Ranker::new(&lower);
    for (id, title, hint, glyph, takes_input, confirm) in catalogue(&plugins) {
        let boost = boosts.get(&format!("action:{id}")).copied().unwrap_or(0);
        let quick_hit = quick.get(id).is_some_and(|k| k.eq_ignore_ascii_case(first));
        // `start timer 5m` passes `5m` to the action.
        let prefix = format!("{} ", title.to_lowercase());
        let typed = (takes_input && lower.starts_with(&prefix)).then(|| text.get(prefix.len()..).unwrap_or(""));
        let found = if quick_hit && (takes_input || rest.is_empty()) {
            Some((4000, rest))
        } else if let Some(input) = typed {
            Some((3000, input))
        } else if takes_input && !rest.is_empty() && first.eq_ignore_ascii_case(id) {
            // `timer 5m`, `note buy milk`
            Some((1100, rest))
        } else {
            ranker.score(&title.to_lowercase()).map(|score| (score + boost, ""))
        };
        if let Some((score, input)) = found {
            let mut a = action_item(id, title, hint, glyph, score, &quick);
            a.input = input.to_string();
            a.confirm = confirm;
            if !a.input.is_empty() {
                a.subtitle = format!("{} · {}", a.input, a.subtitle);
            }
            out.push(a);
        }
    }
}

pub fn clip_item(clip: &Clip, score: u32) -> Item {
    let age = crate::store::now() - clip.created;
    let when = match age {
        a if a < 60 => "just now".to_string(),
        a if a < 3600 => format!("{} min ago", a / 60),
        a if a < 86_400 => format!("{} h ago", a / 3600),
        a => format!("{} days ago", a / 86_400),
    };
    let (title, what, glyph) = match clip.kind.as_str() {
        "image" => ("Image".to_string(), "Image", "image"),
        "files" => {
            let names: Vec<String> = clip
                .content
                .lines()
                .map(|p| Path::new(p).file_name().map_or_else(|| p.to_string(), |n| n.to_string_lossy().into_owned()))
                .collect();
            (names.join(", "), "Files", "files")
        }
        _ => {
            let flat: Vec<&str> = clip.content.split_whitespace().take(40).collect();
            let is_link = clip.content.starts_with("http://") || clip.content.starts_with("https://");
            (flat.join(" "), if is_link { "Link" } else { "Text" }, if is_link { "link" } else { "clipboard" })
        }
    };
    Item {
        data: clip.id.to_string(),
        glyph: glyph.into(),
        path: (clip.kind == "image").then(|| clip.content.clone()),
        ..item("clip", format!("clip:{}", clip.id), title, format!("{what} · {when}"), score)
    }
}

fn clips(s: &Sources, text: &str, limit: usize, score: u32, out: &mut Vec<Item>) {
    let needle = text.to_lowercase();
    s.store.expire_clips(s.store.settings().clipboard_minutes);
    out.extend(
        s.store
            .clips()
            .iter()
            .filter(|c| needle.is_empty() || (c.kind != "image" && c.content.to_lowercase().contains(&needle)))
            .take(limit)
            .map(|c| clip_item(c, score)),
    );
}

fn web_item(text: &str) -> Item {
    let (title, url) = match text.strip_prefix("define ") {
        Some(word) if !word.trim().is_empty() => (
            format!("Define “{}” on the web", word.trim()),
            format!("https://www.google.com/search?q={}", actions::url_encode(&format!("define {}", word.trim()))),
        ),
        _ => (
            format!("Search the web for “{text}”"),
            format!("https://www.google.com/search?q={}", actions::url_encode(text)),
        ),
    };
    let score = u32::from(text.starts_with("define ")) * 4500;
    Item {
        data: url,
        glyph: "globe".into(),
        ..item("web", "web".into(), title, "Opens your browser", score)
    }
}

/// `mode` is `all`, `apps`, `files`, `actions` or `clipboard`.
pub fn search(s: &Sources, text: &str, mode: &str, scope: Option<&str>) -> Vec<Item> {
    let text = text.trim();
    let settings = s.store.settings();
    let boosts = s.store.boosts();
    let query = Query::parse(text, chrono::Local::now().date_naive());
    let words = query.words();
    let mut matcher = Matcher::new(&query);
    let scope = scope.map(Path::new);
    let mut out = Vec::new();

    match mode {
        "apps" => {
            apps(s, &mut matcher, &boosts, &mut out);
            out.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())));
            if text.is_empty() {
                out.sort_by_key(|i| i.title.to_lowercase());
            }
            return out;
        }
        "files" => {
            files(s, &query, scope, &boosts, 60, &mut out);
            return out;
        }
        "actions" => {
            action_results(s, text, &boosts, &mut out);
        }
        "clipboard" => {
            clips(s, text, 200, 0, &mut out);
            return out;
        }
        _ if scope.is_some() => {
            files(s, &query, scope, &boosts, 60, &mut out);
            return out;
        }
        _ => {
            if text.is_empty() {
                return out;
            }
            answers(s, text, &mut out);
            let filtered = query.has_filters();
            if !query.is_empty() {
                if settings.enabled("apps") {
                    apps(s, &mut matcher, &boosts, &mut out);
                }
                files(s, &query, None, &boosts, 20, &mut out);
            }
            if !filtered {
                if settings.enabled("settings") {
                    settings_pages(&mut Ranker::new(&words), &boosts, &mut out);
                }
                if settings.enabled("actions") {
                    action_results(s, text, &boosts, &mut out);
                }
                if settings.clipboard_enabled && settings.enabled("clipboard") && text.chars().count() >= 3 {
                    clips(s, text, 3, 60, &mut out);
                }
                if settings.enabled("web") {
                    out.push(web_item(text));
                }
            }
        }
    }

    // With nothing typed (the Actions list) keep the declared order.
    let length = |i: &Item| if text.is_empty() { 0 } else { i.title.len() };
    out.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| length(a).cmp(&length(b))));
    // When nothing on this PC matches, searching the web comes first. The web
    // row is also kept when the list is cut.
    let web = out.iter().position(|i| i.kind == "web").map(|p| out.remove(p));
    let nothing_here = !out.iter().any(|i| real_match(i, &words));
    out.truncate(30);
    if let Some(web) = web {
        // `define word` already ranks the web first.
        let at = if nothing_here || web.score > 0 { 0 } else { out.len() };
        out.insert(at, web);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sources(dir: &Path) -> Sources {
        Sources {
            store: Arc::new(Store::open(Path::new(":memory:")).unwrap()),
            apps: RwLock::new(vec![
                shell::App { name: "Google Chrome".into(), id: "chrome".into() },
                shell::App { name: "Calculator".into(), id: "calc".into() },
            ]),
            index: Arc::new(Index::default()),
            plugins_dir: dir.to_path_buf(),
            snapshot: None,
        }
    }

    fn add(s: &Sources, path: &str, is_dir: bool) {
        let p = PathBuf::from(path);
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        let today = chrono::Local::now().date_naive();
        s.index.entries.write().unwrap().insert(
            p,
            Entry { lower: name.to_lowercase(), is_dir, background: path.contains("AppData"), mtime: 1, modified: Some(today), created: Some(today) },
        );
    }

    fn titles(s: &Sources, q: &str, mode: &str) -> Vec<String> {
        search(s, q, mode, None).into_iter().map(|i| i.title).collect()
    }

    #[test]
    fn combines_sources() {
        let s = sources(Path::new("no-such-dir"));
        add(&s, r"C:\u\report.pdf", false);
        add(&s, r"C:\u\report.png", false);
        add(&s, r"C:\u\reports", true);

        assert_eq!(titles(&s, "chr", "all")[0], "Google Chrome");
        assert_eq!(titles(&s, "2+2", "all")[0], "4");
        assert_eq!(titles(&s, "/pdf report", "all"), ["report.pdf"]);
        assert_eq!(titles(&s, "kind:folder", "all"), ["reports"]);
        assert_eq!(titles(&s, "kind:image date:today", "files"), ["report.png"]);
        assert_eq!(titles(&s, "", "apps"), ["Calculator", "Google Chrome"]);
        assert!(titles(&s, "", "all").is_empty());
        assert!(titles(&s, "wifi", "all").iter().any(|t| t == "Wi-Fi") || titles(&s, "wi-fi", "all")[0] == "Wi-Fi");
        assert_eq!(search(&s, "", "all", Some(r"C:\u")).len(), 3);
    }

    #[test]
    fn quick_keys_and_input() {
        let s = sources(Path::new("no-such-dir"));
        s.store.set_quick_key("timer", "st");
        let top = &search(&s, "st 10", "all", None)[0];
        assert_eq!((top.data.as_str(), top.input.as_str()), ("timer", "10"));
        let top = &search(&s, "timer 90s", "all", None)[0];
        assert_eq!((top.data.as_str(), top.input.as_str()), ("timer", "90s"));
        let top = &search(&s, "start timer 5m", "all", None)[0];
        assert_eq!((top.data.as_str(), top.input.as_str()), ("timer", "5m"));
    }

    #[test]
    fn own_files_rank_above_app_data() {
        let s = sources(Path::new("no-such-dir"));
        add(&s, r"C:\u\AppData\budget", true);
        add(&s, r"C:\u\my budget.xlsx", false);
        assert_eq!(titles(&s, "budget", "files"), ["my budget.xlsx", "budget"]);
        s.store.record_use(r"file:C:\u\AppData\budget");
        s.store.record_use(r"file:C:\u\AppData\budget");
        s.store.record_use(r"file:C:\u\AppData\budget");
        s.store.record_use(r"file:C:\u\AppData\budget");
        // Picking it often lets it rise.
        assert!(titles(&s, "budget", "files").contains(&"budget".to_string()));
    }

    /// cargo test --release -p rl_search big_index -- --ignored --nocapture
    #[test]
    #[ignore = "reads the real user folder"]
    fn big_index() {
        let s = sources(Path::new("no-such-dir"));
        let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
        let started = std::time::Instant::now();
        crate::files::start(s.index.clone(), crate::files::Options { roots: vec![home], excluded: Vec::new(), background: true, ..Default::default() });
        std::thread::sleep(std::time::Duration::from_millis(500));
        while s.index.scanning.load(std::sync::atomic::Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        println!("{} entries in {:?}", s.index.len(), started.elapsed());
        for q in ["a", "re", "report", "zzqxv", "kind:image", "date:today", ""] {
            let t = std::time::Instant::now();
            let n = search(&s, q, if q.is_empty() { "files" } else { "all" }, None).len();
            println!("{q:?}: {n} results in {:?}", t.elapsed());
        }
    }

    #[test]
    fn web_is_first_only_when_nothing_matches() {
        let s = sources(Path::new("no-such-dir"));
        add(&s, r"C:\u\report.pdf", false);
        let kinds = |q: &str| search(&s, q, "all", None).into_iter().map(|i| i.kind).collect::<Vec<_>>();
        assert_eq!(kinds("zzqxv")[0], "web");
        // Letters scattered through a name are not a real match.
        assert_eq!(kinds("rpf")[0], "web");
        assert_eq!(kinds("report")[0], "file");
        assert_eq!(kinds("gc")[0], "app");
        assert_eq!(kinds("2+2")[0], "answer");
    }

    #[test]
    fn only_issued_results_are_allowed() {
        let issued = Issued::default();
        let shown = file_item(Path::new(r"C:\u\a.txt"), false, 1);
        issued.record(std::slice::from_ref(&shown));
        assert!(issued.allows(&shown) && issued.allows_path(r"C:\u\a.txt"));
        let forged = Item { data: r"C:\Windows\System32\cmd.exe".into(), ..shown.clone() };
        assert!(!issued.allows(&forged));
        assert!(!issued.allows_path(r"\\server\share\x"));
        issued.clear();
        assert!(!issued.allows(&shown));
    }

    #[test]
    fn downloaded_programs_need_confirming() {
        let confirm = |p: &str| file_item(Path::new(p), false, 1).confirm;
        assert!(confirm(r"C:\u\Downloads\setup.EXE"));
        assert!(confirm(r"C:\u\Downloads\x\run.ps1"));
        assert!(!confirm(r"C:\u\Downloads\photo.png"));
        assert!(!confirm(r"C:\u\Tools\setup.exe"));
    }

    #[test]
    fn learns_choices() {
        let s = sources(Path::new("no-such-dir"));
        add(&s, r"C:\u\notes-a.txt", false);
        add(&s, r"C:\u\notes-b.txt", false);
        for _ in 0..3 {
            s.store.record_use(r"file:C:\u\notes-b.txt");
        }
        assert_eq!(titles(&s, "notes", "files")[0], "notes-b.txt");
    }
}

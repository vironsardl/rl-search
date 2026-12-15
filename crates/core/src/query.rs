//! Query language: words, `"phrases"`, `kind:` `ext:` `name:` `date:` `created:`,
//! `AND` `OR` `NOT`, `-word`, and `/pdf`.

use chrono::{Datelike, Duration, NaiveDate};

#[derive(Debug, Clone, PartialEq)]
pub enum Term {
    Word(String),
    Name(String),
    Kind(Kind),
    Modified(NaiveDate, NaiveDate),
    Created(NaiveDate, NaiveDate),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Folder,
    App,
    Extensions(Vec<&'static str>),
    Extension(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Clause {
    pub term: Term,
    pub negated: bool,
}

/// Alternatives (`OR`), each a list of clauses that must all match.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Query {
    pub groups: Vec<Vec<Clause>>,
}

/// The facts about a candidate that a query can test.
pub struct Target<'a> {
    /// Lower case file or app name.
    pub name: &'a str,
    pub is_dir: bool,
    pub is_app: bool,
    pub modified: Option<NaiveDate>,
    pub created: Option<NaiveDate>,
}

pub fn parse_kind(value: &str) -> Kind {
    let v = value.trim_start_matches('.').to_lowercase();
    let exts: &[&str] = match v.as_str() {
        "folder" | "folders" | "dir" => return Kind::Folder,
        "app" | "apps" | "application" => return Kind::App,
        "image" | "images" | "photo" | "picture" => {
            &["png", "jpg", "jpeg", "gif", "bmp", "webp", "heic", "svg", "tif", "tiff"]
        }
        "audio" | "music" => &["mp3", "wav", "flac", "m4a", "aac", "ogg", "wma"],
        "video" | "movie" | "movies" => &["mp4", "mkv", "mov", "avi", "webm", "wmv", "m4v"],
        "document" | "documents" | "doc" => &["doc", "docx", "odt", "rtf", "pdf", "txt", "md", "pages"],
        "presentation" | "slides" => &["ppt", "pptx", "odp", "key"],
        "spreadsheet" | "sheet" => &["xls", "xlsx", "ods", "csv", "numbers"],
        "text" => &["txt", "md", "log", "ini", "toml", "yaml", "yml", "json", "xml"],
        "archive" | "zip" => &["zip", "rar", "7z", "tar", "gz"],
        "email" | "mail" => &["eml", "msg"],
        _ => return Kind::Extension(v),
    };
    Kind::Extensions(exts.to_vec())
}

fn parse_day(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .or_else(|_| NaiveDate::parse_from_str(s, "%d/%m/%Y"))
        .ok()
}

/// Inclusive date range for `today`, `this week`, `>2026-01-01`, `a..b` and so on.
pub fn parse_range(value: &str, today: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
    let v = value.to_lowercase();
    let week = today - Duration::days(i64::from(today.weekday().num_days_from_monday()));
    let month = today.with_day(1)?;
    let year = NaiveDate::from_ymd_opt(today.year(), 1, 1)?;
    let range = match v.as_str() {
        "today" => (today, today),
        "yesterday" => (today - Duration::days(1), today - Duration::days(1)),
        "this week" => (week, today),
        "last week" => (week - Duration::days(7), week - Duration::days(1)),
        "this month" => (month, today),
        "last month" => {
            let end = month - Duration::days(1);
            (end.with_day(1)?, end)
        }
        "this year" => (year, today),
        _ => {
            if let Some(d) = v.strip_prefix('>') {
                (parse_day(d)? + Duration::days(1), NaiveDate::MAX)
            } else if let Some(d) = v.strip_prefix('<') {
                (NaiveDate::MIN, parse_day(d)? - Duration::days(1))
            } else if let Some((a, b)) = v.split_once("..") {
                (parse_day(a)?, parse_day(b)?)
            } else {
                let d = parse_day(&v)?;
                (d, d)
            }
        }
    };
    Some(range)
}

/// Split on spaces, keeping `"quoted text"` together. The flag marks a quoted token.
fn tokens(s: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let (mut quoted, mut was_quoted) = (false, false);
    for c in s.chars() {
        if c == '"' {
            quoted = !quoted;
            was_quoted |= cur.is_empty();
        } else if c.is_whitespace() && !quoted {
            if !cur.is_empty() {
                out.push((std::mem::take(&mut cur), was_quoted));
            }
            was_quoted = false;
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        out.push((cur, was_quoted));
    }
    out
}

impl Query {
    pub fn parse(input: &str, today: NaiveDate) -> Self {
        let toks = tokens(input);
        let mut groups: Vec<Vec<Clause>> = vec![Vec::new()];
        let mut negate = false;
        let mut i = 0;
        while i < toks.len() {
            let (tok, quoted) = (&toks[i].0, toks[i].1);
            i += 1;
            if !quoted {
                match tok.as_str() {
                    "AND" => continue,
                    "NOT" => {
                        negate = true;
                        continue;
                    }
                    "OR" => {
                        if groups.last().is_some_and(|g| !g.is_empty()) {
                            groups.push(Vec::new());
                        }
                        continue;
                    }
                    _ => {}
                }
            }
            let mut text = tok.as_str();
            let mut negated = negate;
            negate = false;
            if !quoted && text.len() > 1 && text.starts_with('-') {
                text = &text[1..];
                negated = true;
            }
            let term = match text.split_once(':').filter(|_| !quoted) {
                Some(("kind" | "ext" | "type", v)) if !v.is_empty() => Term::Kind(parse_kind(v)),
                Some(("name", v)) if !v.is_empty() => Term::Name(v.to_lowercase()),
                Some((key @ ("date" | "modified" | "created"), v)) if !v.is_empty() => {
                    let mut value = v.to_string();
                    // `date:this week` spans two words.
                    if matches!(v.to_lowercase().as_str(), "this" | "last") && i < toks.len() {
                        value = format!("{v} {}", toks[i].0);
                        i += 1;
                    }
                    match parse_range(&value, today) {
                        Some((a, b)) if key == "created" => Term::Created(a, b),
                        Some((a, b)) => Term::Modified(a, b),
                        // Unfinished dates are ignored while typing.
                        None => continue,
                    }
                }
                _ if !quoted && text.len() > 1 && text.starts_with('/') => {
                    Term::Kind(parse_kind(&text[1..]))
                }
                _ => Term::Word(text.to_lowercase()),
            };
            if let Some(g) = groups.last_mut() {
                g.push(Clause { term, negated });
            }
        }
        groups.retain(|g| !g.is_empty());
        Query { groups }
    }

    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// True if any filter such as `kind:` or `date:` is present.
    pub fn has_filters(&self) -> bool {
        self.groups.iter().flatten().any(|c| !matches!(c.term, Term::Word(_)) || c.negated)
    }

    /// The plain words of the first group, used for ranking and content search.
    pub fn words(&self) -> String {
        let words: Vec<&str> = self
            .groups
            .first()
            .into_iter()
            .flatten()
            .filter(|c| !c.negated)
            .filter_map(|c| match &c.term {
                Term::Word(w) | Term::Name(w) => Some(w.as_str()),
                _ => None,
            })
            .collect();
        words.join(" ")
    }

    /// Check every filter. Positive plain words are left to the fuzzy ranker.
    pub fn accepts(&self, t: &Target) -> bool {
        self.groups.is_empty()
            || self.groups.iter().any(|g| {
                g.iter().all(|c| match (&c.term, c.negated) {
                    (Term::Word(_), false) => true,
                    (term, negated) => matches(term, t) != negated,
                })
            })
    }

    /// The words to rank against, one string per `OR` alternative.
    pub fn alternatives(&self) -> Vec<String> {
        self.groups
            .iter()
            .map(|g| {
                let words: Vec<&str> = g
                    .iter()
                    .filter(|c| !c.negated)
                    .filter_map(|c| match &c.term {
                        Term::Word(w) => Some(w.as_str()),
                        _ => None,
                    })
                    .collect();
                words.join(" ")
            })
            .collect()
    }
}

fn matches(term: &Term, t: &Target) -> bool {
    let ext = || t.name.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    let within = |d: Option<NaiveDate>, a: &NaiveDate, b: &NaiveDate| d.is_some_and(|d| d >= *a && d <= *b);
    match term {
        Term::Word(w) | Term::Name(w) => t.name.contains(w.as_str()),
        Term::Kind(Kind::Folder) => t.is_dir,
        Term::Kind(Kind::App) => t.is_app,
        Term::Kind(Kind::Extensions(list)) => !t.is_dir && list.contains(&ext()),
        Term::Kind(Kind::Extension(e)) => !t.is_dir && ext() == e,
        Term::Modified(a, b) => within(t.modified, a, b),
        Term::Created(a, b) => within(t.created, a, b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn file(name: &str) -> Target<'_> {
        Target {
            name,
            is_dir: false,
            is_app: false,
            modified: Some(day(2026, 12, 15)),
            created: Some(day(2026, 1, 1)),
        }
    }

    fn q(s: &str) -> Query {
        Query::parse(s, day(2026, 12, 15))
    }

    #[test]
    fn filters() {
        assert!(q("kind:image date:today").accepts(&file("a.png")));
        assert!(!q("kind:image").accepts(&file("a.pdf")));
        assert!(q("/pdf report").accepts(&file("report.pdf")));
        assert!(q("date:this week").accepts(&file("a.png")));
        assert!(!q("date:yesterday").accepts(&file("a.png")));
        assert!(q("created:<2026-02-01").accepts(&file("a.png")));
        assert!(!q("report -draft").accepts(&file("report draft.doc")));
        assert!(!q("report NOT draft").accepts(&file("report draft.doc")));
        assert!(q("kind:pdf OR kind:image").accepts(&file("a.png")));
    }

    #[test]
    fn words_and_quotes() {
        assert_eq!(q("annual report kind:pdf").words(), "annual report");
        assert_eq!(q("\"kind:pdf\"").words(), "kind:pdf");
        assert_eq!(q("cat OR dog").alternatives(), vec!["cat", "dog"]);
        assert!(q("date:2026-").is_empty());
        assert!(!q("hello").has_filters());
    }
}

//! Name ranking: exact, prefix, word start, substring, initials, then fuzzy.

use nucleo_matcher::{
    pattern::{AtomKind, CaseMatching, Normalization, Pattern},
    Config, Matcher, Utf32Str,
};

pub struct Ranker {
    query: String,
    pattern: Pattern,
    matcher: Matcher,
    buf: Vec<char>,
}

impl Ranker {
    pub fn new(query: &str) -> Self {
        let query = query.trim().to_lowercase();
        let pattern = Pattern::new(&query, CaseMatching::Ignore, Normalization::Smart, AtomKind::Fuzzy);
        Ranker { query, pattern, matcher: Matcher::new(Config::DEFAULT), buf: Vec::new() }
    }

    /// Score a lower case name. `None` means no match.
    pub fn score(&mut self, name: &str) -> Option<u32> {
        let q = self.query.as_str();
        if q.is_empty() {
            return Some(0);
        }
        // Shorter names win within a tier.
        let brevity = 100u32.saturating_sub(name.len().min(100) as u32);
        if name == q {
            return Some(1200);
        }
        if name.starts_with(q) {
            return Some(900 + brevity);
        }
        let is_break = |c: char| !c.is_alphanumeric();
        if let Some(at) = name.find(q) {
            let word_start = name[..at].chars().next_back().is_some_and(is_break);
            return Some(if word_start { 700 } else { 500 } + brevity);
        }
        // All words present in any order.
        if q.contains(' ') && q.split_whitespace().all(|w| name.contains(w)) {
            return Some(450 + brevity);
        }
        // No allocation here: this runs for hundreds of thousands of names.
        let mut initials = name.split(is_break).filter_map(|w| w.chars().next());
        if q.chars().count() > 1 && q.chars().all(|c| initials.next() == Some(c)) {
            return Some(600 + brevity);
        }
        if q.chars().count() < 3 {
            return None;
        }
        let score = self.pattern.score(Utf32Str::new(name, &mut self.buf), &mut self.matcher)?;
        // Reject scattered matches: require a minimum score per character.
        let per_char = score / q.chars().count() as u32;
        (per_char >= 18).then(|| 100 + per_char + brevity)
    }
}

/// Extra score for things the user picks often and recently.
pub fn frecency(count: u32, age_secs: i64) -> u32 {
    let recency = match age_secs {
        a if a < 3_600 => 4,
        a if a < 86_400 => 3,
        a if a < 604_800 => 2,
        _ => 1,
    };
    (count.min(25) * recency * 6).min(500)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers() {
        let mut r = Ranker::new("code");
        let exact = r.score("code").unwrap();
        let prefix = r.score("codecs").unwrap();
        let word = r.score("visual studio code").unwrap();
        let inner = r.score("barcode").unwrap();
        assert!(exact > prefix && prefix > word && word > inner);
        assert!(r.score("calculator").is_none());
        assert!(Ranker::new("vsc").score("visual studio code").is_some());
        assert!(Ranker::new("chrme").score("google chrome").is_some());
    }
}

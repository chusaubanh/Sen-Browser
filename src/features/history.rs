use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_HISTORY_ITEMS: usize = 500;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    pub visited_at: u64,
    pub visit_count: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HistoryStore {
    pub entries: Vec<HistoryEntry>,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl HistoryStore {
    pub fn history_path() -> PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let dir = PathBuf::from(appdata).join("SenBrowser");
            let _ = std::fs::create_dir_all(&dir);
            return dir.join("history.json");
        }
        PathBuf::from("sen-history.json")
    }

    pub fn load() -> Self {
        Self::load_from(&Self::history_path())
    }

    pub fn load_from(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        self.save_to(&Self::history_path());
    }

    pub fn save_to(&self, path: &Path) {
        if let Ok(json) = serde_json::to_string(self) {
            let _ = std::fs::write(path, json);
        }
    }

    pub fn record(&mut self, url: &str, title: &str) {
        if !url.starts_with("http://") && !url.starts_with("https://") {
            return;
        }
        let clean_title = if title.trim().is_empty() {
            url.to_string()
        } else {
            title.trim().to_string()
        };
        let ts = now_secs();
        if let Some(pos) = self.entries.iter().position(|e| e.url == url) {
            let mut item = self.entries.remove(pos);
            item.title = clean_title;
            item.visited_at = ts;
            item.visit_count += 1;
            self.entries.insert(0, item);
        } else {
            self.entries.insert(
                0,
                HistoryEntry {
                    url: url.to_string(),
                    title: clean_title,
                    visited_at: ts,
                    visit_count: 1,
                },
            );
            if self.entries.len() > MAX_HISTORY_ITEMS {
                self.entries.truncate(MAX_HISTORY_ITEMS);
            }
        }
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<HistoryEntry> {
        let q = query.trim().to_ascii_lowercase();
        self.entries
            .iter()
            .filter(|e| {
                q.is_empty()
                    || e.title.to_ascii_lowercase().contains(&q)
                    || e.url.to_ascii_lowercase().contains(&q)
            })
            .take(limit)
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_deduplicates_and_searches_history() {
        let mut store = HistoryStore::default();
        store.record("https://rust-lang.org", "Rust");
        store.record("https://github.com", "GitHub");
        store.record("https://rust-lang.org", "Rust Programming");
        assert_eq!(store.entries.len(), 2);
        assert_eq!(store.entries[0].url, "https://rust-lang.org");
        assert_eq!(store.entries[0].visit_count, 2);
        assert_eq!(store.entries[0].title, "Rust Programming");
        assert_eq!(store.search("git", 5).len(), 1);
    }

    #[test]
    fn prop_history_invariants_hold_under_arbitrary_sequences() {
        let mut store = HistoryStore::default();
        let mut last_valid = String::new();
        for i in 0..1600usize {
            match i % 5 {
                0 => store.record("sen://settings", "Settings"),
                1 => store.record("javascript:alert(1)", "XSS"),
                2 => {
                    let url = format!("https://site-{}.example.com/p/{}", i % 420, i);
                    store.record(&url, if i % 10 == 2 { "   " } else { "Title" });
                    last_valid = url;
                }
                _ => {
                    let url = format!("http://local-{}.test", i % 650);
                    store.record(&url, "Local");
                    last_valid = url;
                }
            }
            assert!(store.entries.len() <= MAX_HISTORY_ITEMS);
        }
        assert_eq!(store.entries.len(), MAX_HISTORY_ITEMS);
        assert_eq!(store.entries[0].url, last_valid);
        let mut seen = std::collections::HashSet::new();
        for e in &store.entries {
            assert!(e.url.starts_with("http://") || e.url.starts_with("https://"));
            assert!(!e.title.trim().is_empty());
            assert!(e.visit_count >= 1);
            assert!(seen.insert(e.url.clone()), "duplicate history URL: {}", e.url);
        }
    }
}

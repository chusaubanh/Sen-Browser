use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SearchEngine {
    DuckDuckGo,
    Google,
    Bing,
    Brave,
}

impl Default for SearchEngine {
    fn default() -> Self {
        Self::DuckDuckGo
    }
}

impl SearchEngine {
    pub fn search_url(&self, encoded_query: &str) -> String {
        match self {
            Self::DuckDuckGo => format!("https://duckduckgo.com/?q={encoded_query}"),
            Self::Google => format!("https://www.google.com/search?q={encoded_query}"),
            Self::Bing => format!("https://www.bing.com/search?q={encoded_query}"),
            Self::Brave => format!("https://search.brave.com/search?q={encoded_query}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowserSettings {
    pub dark_mode: bool,
    pub adblock_enabled: bool,
    pub auto_sleep_tabs: bool,
    pub sleep_timeout_secs: u64,
    pub background_cpu_limit: f64,
    pub search_engine: SearchEngine,
    pub home_url: String,
    pub dismiss_default_prompt: bool,
}

impl Default for BrowserSettings {
    fn default() -> Self {
        Self {
            dark_mode: true,
            adblock_enabled: true,
            auto_sleep_tabs: true,
            sleep_timeout_secs: 300,
            background_cpu_limit: 0.25,
            search_engine: SearchEngine::DuckDuckGo,
            home_url: "sen://newtab".to_string(),
            dismiss_default_prompt: false,
        }
    }
}

impl BrowserSettings {
    pub fn config_path() -> PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let dir = PathBuf::from(appdata).join("SenBrowser");
            let _ = std::fs::create_dir_all(&dir);
            return dir.join("settings.json");
        }
        PathBuf::from("sen-settings.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(parsed) = serde_json::from_str::<Self>(&raw) {
                return parsed;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(Self::config_path(), json).map_err(|e| format!("Cannot save settings: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_search_engine_urls() {
        assert_eq!(
            SearchEngine::DuckDuckGo.search_url("rust"),
            "https://duckduckgo.com/?q=rust"
        );
        assert_eq!(
            SearchEngine::Google.search_url("rust"),
            "https://www.google.com/search?q=rust"
        );
        assert_eq!(
            SearchEngine::Brave.search_url("rust"),
            "https://search.brave.com/search?q=rust"
        );
    }
}

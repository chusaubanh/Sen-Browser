use crate::features::vault::{Bookmark, SavedCredential};
use serde_json::Value;
use std::path::PathBuf;

/// Detects local Chromium-based browser bookmark files (Chrome / Edge / Brave).
pub fn detect_local_chromium_bookmarks() -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    let Ok(local) = std::env::var("LOCALAPPDATA") else {
        return found;
    };
    let base = PathBuf::from(local);
    let candidates = [
        ("Google Chrome", base.join(r"Google\Chrome\User Data\Default\Bookmarks")),
        ("Microsoft Edge", base.join(r"Microsoft\Edge\User Data\Default\Bookmarks")),
        ("Brave", base.join(r"BraveSoftware\Brave-Browser\User Data\Default\Bookmarks")),
    ];
    for (name, path) in candidates {
        if path.exists() {
            found.push((name.to_string(), path));
        }
    }
    found
}

/// Parses Chrome / Edge / Brave `Bookmarks` JSON file.
pub fn parse_chromium_bookmarks_json(raw: &str) -> Vec<Bookmark> {
    let Ok(val) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(roots) = val.get("roots").and_then(|r| r.as_object()) {
        for (folder_name, node) in roots {
            collect_chromium_node(node, folder_name, &mut out);
        }
    }
    out
}

fn collect_chromium_node(node: &Value, folder: &str, out: &mut Vec<Bookmark>) {
    let kind = node.get("type").and_then(|t| t.as_str()).unwrap_or("");
    if kind == "url" {
        if let Some(url) = node.get("url").and_then(|u| u.as_str()) {
            let title = node
                .get("name")
                .and_then(|n| n.as_str())
                .unwrap_or(url)
                .to_string();
            out.push(Bookmark {
                title,
                url: url.to_string(),
                folder: folder.to_string(),
            });
        }
    } else if let Some(children) = node.get("children").and_then(|c| c.as_array()) {
        let next_folder = node
            .get("name")
            .and_then(|n| n.as_str())
            .unwrap_or(folder);
        for child in children {
            collect_chromium_node(child, next_folder, out);
        }
    }
}

/// Parses standard Netscape/Chrome/Firefox/Safari HTML bookmark exports.
pub fn parse_bookmarks_html(html: &str) -> Vec<Bookmark> {
    let mut out = Vec::new();
    for line in html.lines() {
        let lower = line.to_ascii_lowercase();
        if let Some(href_pos) = lower.find("href=\"") {
            let after_href = &line[href_pos + 6..];
            if let Some(end_quote) = after_href.find('"') {
                let url = &after_href[..end_quote];
                let title = if let Some(gt) = after_href.find('>') {
                    let rest = &after_href[gt + 1..];
                    rest.split('<').next().unwrap_or(url).trim()
                } else {
                    url
                };
                if url.starts_with("http://") || url.starts_with("https://") {
                    out.push(Bookmark {
                        title: title.to_string(),
                        url: url.to_string(),
                        folder: "Imported".to_string(),
                    });
                }
            }
        }
    }
    out
}

/// Parses standard browser password CSV exports (`name,url,username,password`).
pub fn parse_passwords_csv(csv_raw: &str) -> Vec<SavedCredential> {
    let mut out = Vec::new();
    let mut lines = csv_raw.lines();
    let Some(header_line) = lines.next() else {
        return out;
    };
    let headers: Vec<String> = split_csv_row(header_line)
        .into_iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .collect();

    let idx_name = headers.iter().position(|h| h == "name" || h == "title");
    let idx_url = headers.iter().position(|h| h == "url" || h == "origin");
    let idx_user = headers.iter().position(|h| h == "username" || h == "user");
    let idx_pass = headers.iter().position(|h| h == "password" || h == "pass");

    let (Some(iu), Some(in_user), Some(ip)) = (idx_url, idx_user, idx_pass) else {
        return out;
    };

    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        let cols = split_csv_row(line);
        let url = cols.get(iu).cloned().unwrap_or_default();
        let username = cols.get(in_user).cloned().unwrap_or_default();
        let password = cols.get(ip).cloned().unwrap_or_default();
        let name = idx_name
            .and_then(|i| cols.get(i).cloned())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| url.clone());
        if !url.is_empty() && !password.is_empty() {
            out.push(SavedCredential {
                name,
                url,
                username,
                password,
            });
        }
    }
    out
}

fn split_csv_row(line: &str) -> Vec<String> {
    let mut cols = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => {
                if in_quotes && chars.peek() == Some(&'"') {
                    cur.push('"');
                    chars.next();
                } else {
                    in_quotes = !in_quotes;
                }
            }
            ',' if !in_quotes => {
                cols.push(std::mem::take(&mut cur));
            }
            _ => cur.push(ch),
        }
    }
    cols.push(cur);
    cols
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_passwords_csv() {
        let csv = "name,url,username,password\nGitHub,https://github.com,alice,\"p@ss,123\"\n";
        let creds = parse_passwords_csv(csv);
        assert_eq!(creds.len(), 1);
        assert_eq!(creds[0].name, "GitHub");
        assert_eq!(creds[0].password, "p@ss,123");
    }

    #[test]
    fn test_parse_bookmarks_html() {
        let html = r#"<DT><A HREF="https://rust-lang.org">Rust Lang</A>"#;
        let bm = parse_bookmarks_html(html);
        assert_eq!(bm.len(), 1);
        assert_eq!(bm[0].title, "Rust Lang");
    }
}

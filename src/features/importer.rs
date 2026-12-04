use crate::features::vault::{Bookmark, SavedCredential, VaultData};
use scraper::{Html, Selector};
use serde_json::Value;
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

const MAX_EXPORT_BYTES: u64 = 32 * 1024 * 1024;

pub fn read_export(path: &Path) -> Result<String, String> {
    let file =
        File::open(path).map_err(|error| format!("Cannot open the selected file: {error}"))?;
    read_text(file)
}

fn read_text(source: impl Read) -> Result<String, String> {
    let mut bytes = Vec::new();
    source
        .take(MAX_EXPORT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Cannot read the selected file: {error}"))?;
    if bytes.len() as u64 > MAX_EXPORT_BYTES {
        return Err("The export exceeds the 32 MB import limit".into());
    }
    let error = "Choose a UTF-8 or UTF-16 browser export";
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        let chunks = bytes[2..].chunks_exact(2);
        if !chunks.remainder().is_empty() {
            return Err(error.into());
        }
        let big_endian = bytes[0] == 0xfe;
        let units: Vec<u16> = chunks
            .map(|c| {
                if big_endian {
                    u16::from_be_bytes([c[0], c[1]])
                } else {
                    u16::from_le_bytes([c[0], c[1]])
                }
            })
            .collect();
        return String::from_utf16(&units).map_err(|_| error.to_string());
    }
    let text = String::from_utf8(bytes).map_err(|_| error.to_string())?;
    Ok(text.trim_start_matches('\u{feff}').to_string())
}

pub fn read_safari_export(path: &Path) -> Result<VaultData, String> {
    let file =
        File::open(path).map_err(|error| format!("Cannot open the Safari export: {error}"))?;
    let size = file
        .metadata()
        .map_err(|error| format!("Cannot read the Safari export: {error}"))?
        .len();
    if size > MAX_EXPORT_BYTES {
        return Err("The Safari export exceeds the 32 MB import limit".into());
    }
    let mut zip =
        zip::ZipArchive::new(file).map_err(|_| "Choose a valid Safari export ZIP".to_string())?;
    if zip.len() > 256 {
        return Err("The Safari export contains too many files".into());
    }
    let mut data = VaultData::default();
    let mut seen_html = false;
    let mut seen_csv = false;
    for index in 0..zip.len() {
        let entry = zip
            .by_index_raw(index)
            .map_err(|_| "Cannot inspect the Safari export".to_string())?;
        // Inspect archive labels only. Entry names never become filesystem paths.
        let name = entry
            .name()
            .map_err(|_| "Invalid filename in the Safari export".to_string())?;
        if !entry.is_file()
            || name
                .split(['/', '\\'])
                .any(|part| part == ".." || part == "__MACOSX" || part.starts_with("._"))
        {
            continue;
        }
        let Some((_, ext)) = name.rsplit_once('.') else {
            continue;
        };
        if ext.eq_ignore_ascii_case("csv") {
            if seen_csv {
                return Err(
                    "Multiple password CSV files were found. Import the intended file separately."
                        .into(),
                );
            }
            seen_csv = true;
            drop(entry);
            let entry = zip
                .by_index(index)
                .map_err(|_| "Cannot open the password CSV in the Safari export".to_string())?;
            data.credentials = parse_passwords_csv(&read_text(entry)?)?;
        } else if ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm") {
            if seen_html {
                return Err(
                    "Multiple bookmark HTML files were found. Import the intended file separately."
                        .into(),
                );
            }
            seen_html = true;
            drop(entry);
            let entry = zip
                .by_index(index)
                .map_err(|_| "Cannot open the bookmark HTML in the Safari export".to_string())?;
            data.bookmarks = parse_bookmarks_html(&read_text(entry)?);
        }
    }
    if !seen_html && !seen_csv {
        return Err("The Safari ZIP has no bookmark HTML or password CSV export".into());
    }
    Ok(data)
}

pub fn detect_local_chromium_bookmarks() -> Vec<(String, PathBuf)> {
    let Some(base) = std::env::var_os("LOCALAPPDATA") else {
        return Vec::new();
    };
    find_chromium_bookmarks(Path::new(&base))
}

fn find_chromium_bookmarks(base: &Path) -> Vec<(String, PathBuf)> {
    let browsers = [
        ("Google Chrome", r"Google\Chrome\User Data"),
        ("Microsoft Edge", r"Microsoft\Edge\User Data"),
        ("Brave", r"BraveSoftware\Brave-Browser\User Data"),
    ];
    let mut found = Vec::new();
    for (browser, data_dir) in browsers {
        let Ok(profiles) = fs::read_dir(base.join(data_dir)) else {
            continue;
        };
        for profile in profiles.flatten() {
            let name = profile.file_name();
            let name = name.to_string_lossy();
            if name != "Default" && !name.starts_with("Profile ") {
                continue;
            }
            let path = profile.path().join("Bookmarks");
            if path.is_file() {
                found.push((browser.to_string(), path));
            }
        }
    }
    found.sort();
    found
}

fn web_bookmark(raw: &str) -> bool {
    url::Url::parse(raw).is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
}

/// Parses Chrome / Edge / Brave `Bookmarks` JSON file.
pub fn parse_chromium_bookmarks_json(raw: &str) -> Result<Vec<Bookmark>, String> {
    let val: Value = serde_json::from_str(raw).map_err(|_| "Invalid bookmarks JSON".to_string())?;
    let mut out = Vec::new();
    let roots = val
        .get("roots")
        .and_then(Value::as_object)
        .ok_or("This file is not a Chromium bookmarks export")?;
    for (folder_name, node) in roots {
        collect_chromium_node(node, folder_name, &mut out);
    }
    Ok(out)
}

fn collect_chromium_node(node: &Value, folder: &str, out: &mut Vec<Bookmark>) {
    let kind = node.get("type").and_then(|t| t.as_str()).unwrap_or("");
    if kind == "url" {
        if let Some(url) = node
            .get("url")
            .and_then(Value::as_str)
            .filter(|url| web_bookmark(url))
        {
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
        let next_folder = node.get("name").and_then(|n| n.as_str()).unwrap_or(folder);
        for child in children {
            collect_chromium_node(child, next_folder, out);
        }
    }
}

/// Parses standard Netscape/Chrome/Firefox/Safari HTML bookmark exports.
pub fn parse_bookmarks_html(html: &str) -> Vec<Bookmark> {
    let document = Html::parse_document(html);
    let links = Selector::parse("a[href]").expect("static anchor selector");
    document
        .select(&links)
        .filter_map(|anchor| {
            let url = anchor.attr("href")?.trim();
            if !web_bookmark(url) {
                return None;
            }
            let title = anchor.text().collect::<String>();
            let title = title.trim();
            let folder = anchor
                .ancestors()
                .filter_map(scraper::ElementRef::wrap)
                .filter(|ancestor| ancestor.value().name() == "dl")
                .find_map(|list| {
                    let previous = list
                        .prev_siblings()
                        .filter_map(scraper::ElementRef::wrap)
                        .find(|element| element.value().name() != "p")?;
                    match previous.value().name() {
                        "h3" => Some(previous),
                        "dt" => previous
                            .child_elements()
                            .find(|element| element.value().name() == "h3"),
                        _ => None,
                    }
                })
                .map(|heading| heading.text().collect::<String>())
                .filter(|heading| !heading.trim().is_empty())
                .unwrap_or_else(|| "Imported".to_string());
            Some(Bookmark {
                title: if title.is_empty() { url } else { title }.to_string(),
                url: url.to_string(),
                folder,
            })
        })
        .collect()
}

pub fn parse_passwords_csv(raw: &str) -> Result<Vec<SavedCredential>, String> {
    let mut reader = csv::Reader::from_reader(raw.as_bytes());
    let headers = reader
        .headers()
        .map_err(|_| "Cannot read the CSV headers".to_string())?;
    let column = |names: &[&str]| {
        headers.iter().position(|header| {
            names
                .iter()
                .any(|name| header.trim().eq_ignore_ascii_case(name))
        })
    };
    let title = column(&["name", "title"]);
    let url = column(&["url", "origin", "website", "login_uri"]);
    let user = column(&["username", "user", "login_username"]);
    let password = column(&["password", "pass", "login_password"]);
    let (Some(url), Some(user), Some(password)) = (url, user, password) else {
        return Err("CSV must include URL, Username and Password columns".into());
    };
    let mut out = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|error| {
            error.position().map_or_else(
                || "Invalid password CSV".to_string(),
                |pos| format!("Invalid password CSV near line {}", pos.line()),
            )
        })?;
        let address = record[url].trim();
        if address.is_empty() || record[password].is_empty() {
            continue;
        }
        out.push(SavedCredential::new(
            title
                .and_then(|i| record.get(i))
                .filter(|s| !s.is_empty())
                .unwrap_or(address)
                .to_string(),
            address.to_string(),
            record[user].to_string(),
            record[password].to_string(),
        ));
    }
    Ok(out)
}

pub fn export_passwords_csv(creds: &[SavedCredential]) -> String {
    fn csv_cell(s: &str) -> String {
        if s.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s.to_string()
        }
    }
    let mut out = String::from("name,url,username,password\r\n");
    for c in creds.iter().filter(|c| !c.deleted) {
        out.push_str(&format!(
            "{},{},{},{}\r\n",
            csv_cell(&c.name),
            csv_cell(&c.url),
            csv_cell(&c.username),
            csv_cell(&c.password),
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_passwords_csv() {
        let csv = "name,url,username,password\nGitHub,https://github.com,alice,\"p@ss,123\"\n";
        let creds = parse_passwords_csv(csv).unwrap();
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

    #[test]
    fn imports_safari_csv_with_multiline_quoted_fields_and_bom() {
        let csv = "\u{feff}Title,URL,Username,Password,Notes\r\nExample,https://example.test,user,\"a,b\r\nsecond \"\"line\"\"\",note\r\n";
        let credentials = parse_passwords_csv(csv).unwrap();
        assert_eq!(credentials[0].password, "a,b\r\nsecond \"line\"");
        assert_eq!(credentials[0].url, "https://example.test");
        assert!(parse_passwords_csv("Title,URL\nExample,https://example.test").is_err());
    }

    #[test]
    fn html_accepts_multiline_anchors_and_decodes_bookmark_text_and_urls() {
        let html = "<DL><p><DT><H3>Work &amp; Study</H3><DL><p><DT><A\nHREF='https://example.test/?a=1&amp;b=2'><b>A &amp; B</b></A><DT><A HREF='javascript:void(0)'>skip</A></DL><p></DL>";
        let bookmarks = parse_bookmarks_html(html);
        assert_eq!(bookmarks.len(), 1);
        assert_eq!(bookmarks[0].title, "A & B");
        assert_eq!(bookmarks[0].url, "https://example.test/?a=1&b=2");
        assert_eq!(bookmarks[0].folder, "Work & Study");
    }

    #[test]
    fn finds_non_default_chromium_profile_and_reads_utf16_export() {
        let root =
            std::env::temp_dir().join(format!("sen-import-test-{:032x}", rand::random::<u128>()));
        let profile = root.join(r"Microsoft\Edge\User Data\Profile 2");
        fs::create_dir_all(&profile).unwrap();
        let path = profile.join("Bookmarks");
        let raw = r#"{"roots":{"bookmark_bar":{"name":"Work","children":[{"type":"url","name":"Tài liệu","url":"https://example.test"}]}}}"#;
        let utf16: Vec<_> = [0xff, 0xfe]
            .into_iter()
            .chain(raw.encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        fs::write(&path, utf16).unwrap();
        assert_eq!(
            find_chromium_bookmarks(&root),
            vec![("Microsoft Edge".into(), path.clone())]
        );
        let bookmarks = parse_chromium_bookmarks_json(&read_export(&path).unwrap()).unwrap();
        assert_eq!(bookmarks[0].title, "Tài liệu");
        assert_eq!(bookmarks[0].folder, "Work");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn safari_zip_imports_localized_bookmarks_and_passwords_only() {
        use std::io::Write;
        use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

        let path =
            std::env::temp_dir().join(format!("sen-safari-{:032x}.zip", rand::random::<u128>()));
        let mut zip = ZipWriter::new(File::create(&path).unwrap());
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, content) in [
            ("Đánh dấu.html", "<A HREF='https://example.test'>Example</A>"),
            ("Mật khẩu.csv", "Title,URL,Username,Password,Notes,OTPAuth\nExample,https://example.test,user,dummy,,\n"),
            ("History.json", "{}"),
            ("Extensions.json", "{}"),
            ("PaymentCards.json", "{}"),
        ] {
            zip.start_file(name, options).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        drop(zip.finish().unwrap());
        let data = read_safari_export(&path).unwrap();
        assert_eq!(data.bookmarks.len(), 1);
        assert_eq!(data.credentials.len(), 1);
        assert_eq!(data.credentials[0].password, "dummy");
        fs::remove_file(path).unwrap();
    }
}

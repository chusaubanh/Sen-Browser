//! User agents sent to web pages. Embedded-WebKit defaults trip Google's "this browser may not be secure" check.

/// Safari release matching the bundled WebKit (Playwright revision 2388, WebKit 27.2).
#[cfg(test)]
const SAFARI: &str = "27.2";

pub const WINDOWS_UA: &str = concat!(
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/27.2 Safari/605.1.15"
);
/// Google only accepts sign-in from browsers it recognises; real Safari's macOS string passes (WebKit's own quirk).
pub const MACOS_UA: &str = concat!(
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/27.2 Safari/605.1.15"
);

/// True for hosts that run Google's browser check.
pub fn needs_safari_ua(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    host == "accounts.youtube.com"
        || host.strip_prefix("accounts.google.").is_some_and(|tld| !tld.is_empty())
}

/// UA for a navigation to `url`.
pub fn for_url(url: &str) -> &'static str {
    match url::Url::parse(url).ok().and_then(|u| u.host_str().map(|h| needs_safari_ua(h))) {
        Some(true) => MACOS_UA,
        _ => WINDOWS_UA,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn google_sign_in_hosts_get_the_safari_ua() {
        for url in [
            "https://accounts.google.com/v3/signin/identifier",
            "https://accounts.google.com./o/oauth2/auth",
            "https://accounts.google.co.uk/ServiceLogin",
            "https://accounts.youtube.com/accounts/SetSID",
        ] {
            assert_eq!(for_url(url), MACOS_UA, "{url}");
        }
        for url in [
            "https://www.youtube.com/",
            "https://www.google.com/search?q=x",
            "https://evilaccounts.google.com.example.org/",
            "https://example.com/accounts.google.com",
            "about:blank",
            "not a url",
        ] {
            assert_eq!(for_url(url), WINDOWS_UA, "{url}");
        }
    }

    #[test]
    fn uas_carry_the_current_safari_version() {
        for ua in [WINDOWS_UA, MACOS_UA] {
            assert!(ua.contains(&format!("Version/{SAFARI} Safari/605.1.15")));
            assert!(ua.starts_with("Mozilla/5.0 (") && ua.contains("AppleWebKit/605.1.15 (KHTML, like Gecko)"));
        }
        assert!(WINDOWS_UA.contains("Windows NT 10.0; Win64; x64"));
    }
}

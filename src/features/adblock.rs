/// Lightweight, zero-regex ad & tracker blocker using sorted binary search.
/// Consumes virtually 0 KB of extra heap memory.

const BLOCKED_DOMAINS_SORTED: &[&str] = &[
    "adnxs.com",
    "adroll.com",
    "ads-twitter.com",
    "ads.yahoo.com",
    "adservice.google.com",
    "advertising.com",
    "amazon-adsystem.com",
    "amplitude.com",
    "analytics.tiktok.com",
    "bidswitch.net",
    "casalemedia.com",
    "clarity.ms",
    "connect.facebook.net",
    "criteo.com",
    "criteo.net",
    "doubleclick.net",
    "google-analytics.com",
    "googleadservices.com",
    "googlesyndication.com",
    "googletagmanager.com",
    "hotjar.com",
    "media.net",
    "mgid.com",
    "mixpanel.com",
    "moatads.com",
    "openx.net",
    "outbrain.com",
    "pagead2.googlesyndication.com",
    "pixel.facebook.com",
    "popads.net",
    "propellerads.com",
    "pubmatic.com",
    "quantserve.com",
    "revcontent.com",
    "rubiconproject.com",
    "scorecardresearch.com",
    "segment.com",
    "segment.io",
    "smartadserver.com",
    "static.ads-twitter.com",
    "taboola.com",
    "zedo.com",
];

/// Returns true if `raw_url` belongs to a known ad or tracker domain.
pub fn is_blocked_url(raw_url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(raw_url) else {
        return false;
    };
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let host_lower = host.to_ascii_lowercase();
    let mut slice: &str = &host_lower;
    loop {
        if BLOCKED_DOMAINS_SORTED.binary_search(&slice).is_ok() {
            return true;
        }
        match slice.find('.') {
            Some(idx) => slice = &slice[idx + 1..],
            None => return false,
        }
    }
}

/// Initialization script injected into WebKit content tabs:
/// 1. Intercepts fetch/XHR to blocked ad/tracker hosts when adblock is active.
/// 2. Hides common ad containers via lightweight CSS.
/// 3. Forwards core browser keyboard shortcuts to Rust via WebKit's native message handler.
pub const TAB_INIT_SCRIPT: &str = r#"
(() => {
  if (window.__senInitialized) return;
  window.__senInitialized = true;

  let __senIpcFrame = null;
  const post = (obj) => {
    try {
      if (!__senIpcFrame) {
        __senIpcFrame = document.createElement('iframe');
        __senIpcFrame.style.display = 'none';
        (document.body || document.documentElement).appendChild(__senIpcFrame);
      }
      __senIpcFrame.src = 'https://sen-ipc.local/?token=__SEN_IPC_TOKEN__&msg=' + encodeURIComponent(JSON.stringify(obj));
    } catch {}
  };

  // --- Report URL, Title, Favicon, Loading, and target=_blank links to Sen Browser ---
  const getFavicon = () => {
    const link = document.querySelector('link[rel~="icon"], link[rel="shortcut icon"], link[rel="apple-touch-icon"]');
    if (link && link.href) return link.href;
    if (location.protocol === 'http:' || location.protocol === 'https:') {
      return `${location.origin}/favicon.ico`;
    }
    return '';
  };
  const syncMeta = (loading) => {
    if (!location.href || location.href === 'about:blank' || location.href.startsWith('data:')) return;
    post({
      type: 'page_meta',
      title: document.title || location.hostname || location.href,
      favicon: getFavicon(),
      loading: !!loading
    });
  };

  if (document.readyState === 'loading') {
    syncMeta(true);
    document.addEventListener('DOMContentLoaded', () => syncMeta(true), { once: true });
    window.addEventListener('load', () => syncMeta(false), { once: true });
  } else {
    syncMeta(false);
  }

  window.addEventListener('beforeunload', () => syncMeta(true));

  const titleObs = new MutationObserver(() => syncMeta(document.readyState !== 'complete'));
  const attachTitleObs = () => {
    const t = document.querySelector('title');
    if (t) titleObs.observe(t, { childList: true, characterData: true, subtree: true });
  };
  if (document.head) attachTitleObs();
  else document.addEventListener('DOMContentLoaded', attachTitleObs, { once: true });

  document.addEventListener('click', (e) => {
    if (!e.isTrusted) return;
    const a = e.target?.closest?.('a[href]');
    if (!a || !a.href || !a.href.startsWith('http')) return;
    if (e.altKey) {
      e.preventDefault();
      post({ type: 'open_glance', url: a.href });
      return;
    }
    if (a.target === '_blank') {
      e.preventDefault();
      post({ type: 'open_new_tab', url: a.href });
    }
  }, true);

  // --- Keyboard shortcuts forwarding ---
  window.addEventListener('keydown', (e) => {
    if (!e.isTrusted) return;
    if (e.key === 'Escape') {
      post({ type: 'close_overlays' });
      return;
    }
    const mod = e.ctrlKey || e.metaKey;
    if (mod && !e.shiftKey && !e.altKey) {
      const k = e.key.toLowerCase();
      if (k === 't' || k === 'w' || k === 'l' || k === 'r' || k === 'k' || k === ',') {
        e.preventDefault();
        post({ type: 'shortcut', key: k });
        return;
      }
      if (e.key === 'Tab') {
        e.preventDefault();
        post({ type: 'shortcut', key: 'next_tab' });
        return;
      }
    }
    if (mod && e.shiftKey && e.key.toLowerCase() === 's') {
      e.preventDefault();
      post({ type: 'shortcut', key: 'sleep_tab' });
      return;
    }
    if (mod && e.shiftKey && e.key.toLowerCase() === 'v') {
      e.preventDefault();
      post({ type: 'shortcut', key: 'toggle_split' });
      return;
    }
    if (mod && e.shiftKey && e.key.toLowerCase() === 'c') {
      e.preventDefault();
      post({ type: 'shortcut', key: 'toggle_compact' });
      return;
    }
    if (e.altKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) {
      e.preventDefault();
      post({ type: 'shortcut', key: e.key });
      return;
    }
    if (e.key === 'F5') {
      e.preventDefault();
      post({ type: 'shortcut', key: 'r' });
    }
  }, true);

  // --- Lightweight Ad & Tracker Blocker ---
  const BLOCKED = [
    'doubleclick.net', 'googlesyndication.com', 'googleadservices.com',
    'googletagmanager.com', 'google-analytics.com', 'adnxs.com',
    'criteo.com', 'outbrain.com', 'taboola.com', 'pubmatic.com',
    'hotjar.com', 'mixpanel.com', 'amplitude.com', 'clarity.ms',
    'scorecardresearch.com', 'amazon-adsystem.com', 'popads.net',
    'analytics.tiktok.com', 'ads-twitter.com', 'connect.facebook.net'
  ];

  const isBlocked = (u) => {
    if (!window.__senAdblockEnabled) return false;
    try {
      const host = new URL(u, location.href).hostname.toLowerCase();
      return BLOCKED.some(d => host === d || host.endsWith('.' + d));
    } catch {
      return false;
    }
  };

  window.__senAdblockEnabled = true;

  const origFetch = window.fetch;
  window.fetch = function(input, init) {
    const u = typeof input === 'string' ? input : (input && input.url) || '';
    if (isBlocked(u)) {
      post({ type: 'ad_blocked' });
      return Promise.resolve(new Response('', { status: 204 }));
    }
    return origFetch.apply(this, arguments);
  };

  const origOpen = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function(method, url) {
    this.__senBlocked = isBlocked(url);
    if (this.__senBlocked) {
      post({ type: 'ad_blocked' });
      return;
    }
    return origOpen.apply(this, arguments);
  };

  const origSend = XMLHttpRequest.prototype.send;
  XMLHttpRequest.prototype.send = function() {
    if (this.__senBlocked) return;
    return origSend.apply(this, arguments);
  };

  const injectCosmeticCss = () => {
    if (!window.__senAdblockEnabled) return;
    if (document.getElementById('__sen-adblock-css')) return;
    const style = document.createElement('style');
    style.id = '__sen-adblock-css';
    style.textContent = `
      ins.adsbygoogle,
      [id^="google_ads_iframe"],
      [id^="div-gpt-ad"],
      [data-ad-slot],
      .ad-banner, .adsbox, .sponsored-ad {
        display: none !important;
      }
    `;
    (document.head || document.documentElement)?.appendChild(style);
  };

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', injectCosmeticCss, { once: true });
  } else {
    injectCosmeticCss();
  }
})();
"#;

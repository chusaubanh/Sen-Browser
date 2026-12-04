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

  // Web pages talk to Rust through the script message handler (works under any CSP);
  // our own sen:// pages have no handler and keep the token-protected iframe route.
  const __senHandler = window.webkit?.messageHandlers?.sen;
  let __senIpcFrame = null;
  const post = (obj) => {
    if (__senHandler) {
      try { __senHandler.postMessage(JSON.stringify(obj)).catch?.(() => {}); } catch {}
      return;
    }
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

  // --- Report unsaved typed input so the tab is not auto-slept (posts only when the state flips) ---
  const __senDirty = new Set();
  let __senDirtyState = false;
  let __senDirtyTimer = 0;
  const __senTyped = (el) => ((el.isContentEditable ? el.textContent : el.value) || '').length > 0;
  const __senDirtyReport = () => {
    __senDirtyTimer = 0;
    for (const el of __senDirty) if (!el.isConnected || !__senTyped(el)) __senDirty.delete(el);
    const now = __senDirty.size > 0;
    if (now !== __senDirtyState) { __senDirtyState = now; post({ type: 'form_dirty', dirty: now }); }
    // Re-check while dirty: scripts can clear a field (sent chat message) without an input event.
    if (now && !__senDirtyTimer) __senDirtyTimer = setTimeout(__senDirtyReport, 10000);
  };
  document.addEventListener('input', (e) => {
    if (!e.isTrusted) return;
    const el = e.target;
    if (!el || (el.tagName !== 'INPUT' && el.tagName !== 'TEXTAREA' && !el.isContentEditable)) return;
    if (el.tagName === 'INPUT' && !['text', 'search', 'email', 'url', 'tel', 'password', 'number'].includes((el.type || 'text').toLowerCase())) return;
    __senDirty.add(el);
    if (__senDirtyTimer) clearTimeout(__senDirtyTimer);
    __senDirtyTimer = setTimeout(__senDirtyReport, 300);
  }, true);
  document.addEventListener('submit', (e) => {
    if (!e.isTrusted) return;
    for (const el of __senDirty) if (el.form === e.target) __senDirty.delete(el);
    __senDirtyReport();
  }, true);
  window.addEventListener('pagehide', () => { __senDirty.clear(); __senDirtyReport(); });

  // --- Auto-request password autofill / account picker when a login form is focused or loaded ---
  const isLoginField = (el) => {
    if (!el || el.tagName !== 'INPUT' || el.disabled || el.readOnly) return false;
    const t = (el.type || 'text').toLowerCase();
    if (t === 'password') return true;
    if (!['text', 'email', 'tel', 'search'].includes(t)) return false;
    const form = el.form || el.closest('form') || document;
    const hasPw = !!form.querySelector('input[type="password"]');
    const hint = ((el.name || '') + ' ' + (el.id || '') + ' ' + (el.autocomplete || '') + ' ' + (el.placeholder || '')).toLowerCase();
    return hasPw || /user|mail|login|account|phone|username/.test(hint);
  };
  let __senLastAutofillReqAt = 0;
  const requestAutofillPopup = (targetEl) => {
    if (location.protocol !== 'https:' && location.hostname !== 'localhost' && location.hostname !== '127.0.0.1') return;
    const now = Date.now();
    if (now - __senLastAutofillReqAt < 350) return;
    __senLastAutofillReqAt = now;
    if (targetEl) window.__senAutofillTarget = targetEl;
    post({ type: 'request_autofill' });
  };
  window.addEventListener('load', () => {
    setTimeout(() => {
      const pw = Array.from(document.querySelectorAll('input[type="password"]')).find(e => e.offsetParent !== null && !e.value);
      if (pw) requestAutofillPopup(pw);
    }, 200);
  });
  document.addEventListener('focusin', (e) => {
    if (!e.isTrusted) return;
    if (isLoginField(e.target)) requestAutofillPopup(e.target);
  }, true);
  document.addEventListener('click', (e) => {
    if (!e.isTrusted) return;
    if (isLoginField(e.target)) requestAutofillPopup(e.target);
  }, true);

  const titleObs = new MutationObserver(() => syncMeta(document.readyState !== 'complete'));
  const attachTitleObs = () => {
    const t = document.querySelector('title');
    if (t) titleObs.observe(t, { childList: true, characterData: true, subtree: true });
  };
  if (document.head) attachTitleObs();
  else document.addEventListener('DOMContentLoaded', attachTitleObs, { once: true });

  // --- Links: Alt = glance, Ctrl/middle = background tab, Shift/Ctrl+Shift/_blank = foreground tab ---
  const linkOf = (e) => {
    const a = e.target?.closest?.('a[href]');
    return a && a.href && a.href.startsWith('http') ? a : null;
  };
  const openTab = (url, background) => post({ type: 'open_new_tab', url, background });
  document.addEventListener('click', (e) => {
    if (!e.isTrusted) return;
    const a = linkOf(e);
    if (!a) return;
    if (e.altKey) {
      e.preventDefault();
      post({ type: 'open_glance', url: a.href });
    } else if (e.ctrlKey || e.metaKey) {
      e.preventDefault();
      openTab(a.href, !e.shiftKey);
    } else if (e.shiftKey || a.target === '_blank') {
      e.preventDefault();
      openTab(a.href, false);
    }
  }, true);
  // Middle button: stop autoscroll on press, open the link in the background on release.
  document.addEventListener('mousedown', (e) => {
    if (e.isTrusted && e.button === 1 && linkOf(e)) e.preventDefault();
  }, true);
  document.addEventListener('auxclick', (e) => {
    if (!e.isTrusted || e.button !== 1) return;
    const a = linkOf(e);
    if (!a) return;
    e.preventDefault();
    openTab(a.href, true);
  }, true);
  // Mouse side buttons: 3 = back, 4 = forward.
  document.addEventListener('mouseup', (e) => {
    if (!e.isTrusted || (e.button !== 3 && e.button !== 4)) return;
    e.preventDefault();
    post({ type: 'shortcut', key: e.button === 3 ? 'ArrowLeft' : 'ArrowRight' });
  }, true);

  // --- Keyboard shortcuts forwarding (Chrome/Edge layout) ---
  const SHIFT_KEYS = { t: 'reopen_tab', s: 'sleep_tab', v: 'toggle_split', c: 'toggle_compact', f: 'autofill', tab: 'prev_tab' };
  window.addEventListener('keydown', (e) => {
    if (!e.isTrusted) return;
    if (e.key === 'Escape') {
      post({ type: 'close_overlays' });
      return;
    }
    const mod = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    let key = null;
    if (mod && !e.altKey) {
      if (e.shiftKey) {
        const mapped = SHIFT_KEYS[k];
        if (typeof mapped === 'string') key = mapped;
      } else if (k.length === 1 && 'twnlrkh,'.includes(k)) key = k;
      else if (k === 'tab' || k === 'pagedown') key = 'next_tab';
      else if (k === 'pageup') key = 'prev_tab';
      else if (k.length === 1 && k >= '1' && k <= '9') key = 'tab_' + k;
    } else if (e.altKey && !mod && !e.shiftKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) key = e.key;
    else if (e.key === 'F5') key = 'r';
    else if (e.key === 'F6') key = 'l';
    if (key === null) return;
    e.preventDefault();
    post({ type: 'shortcut', key });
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

  // Default only; Rust overwrites it with the current setting on each page_meta message.
  if (window.__senAdblockEnabled === undefined) window.__senAdblockEnabled = true;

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
    if (window.__senCosmeticSheet) return;
    // A constructable stylesheet is not an inline <style>, so style-src CSP cannot refuse it.
    try {
      const sheet = new CSSStyleSheet();
      sheet.replaceSync(`
        ins.adsbygoogle,
        [id^="google_ads_iframe"],
        [id^="div-gpt-ad"],
        [data-ad-slot],
        .ad-banner, .adsbox, .sponsored-ad {
          display: none !important;
        }
      `);
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
      window.__senCosmeticSheet = sheet;
    } catch {}
  };

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', injectCosmeticCss, { once: true });
  } else {
    injectCosmeticCss();
  }
})();
"#;

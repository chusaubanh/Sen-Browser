use serde::Serialize;

use crate::features::vault::{self, SavedCredential, VaultData};

pub fn is_secure_autofill_url(url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(url) else {
        return false;
    };
    parsed.scheme() == "https"
        || (parsed.scheme() == "http" && matches!(parsed.host_str(), Some("localhost" | "127.0.0.1")))
}

#[derive(Serialize)]
struct PickerItem<'a> {
    id: &'a str,
    username: &'a str,
    url: &'a str,
}

pub fn build_popup_script(url: &str, passphrase: Option<&str>) -> Option<String> {
    if !is_secure_autofill_url(url) {
        return None;
    }

    let (locked, items_json) = if let Some(pass) = passphrase {
        let data = VaultData::open(pass).ok()?;
        let matches: Vec<SavedCredential> =
            vault::find_matching_credentials(&data.credentials, url)
                .into_iter()
                .cloned()
                .collect();
        let items: Vec<PickerItem<'_>> = matches
            .iter()
            // Legacy credentials without an id cannot be picked safely; they stay reachable via direct fill.
            .filter(|c| !c.id.is_empty())
            .take(8)
            .map(|c| PickerItem {
                id: &c.id,
                username: &c.username,
                url: &c.url,
            })
            .collect();
        if items.is_empty() {
            return None;
        }
        (
            false,
            serde_json::to_string(&items).unwrap_or_else(|_| "[]".into()),
        )
    } else {
        (true, "[]".to_string())
    };

    let host_json = serde_json::to_string(
        url::Url::parse(url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .as_deref()
            .unwrap_or(""),
    )
    .unwrap_or_else(|_| "\"\"".into());

    Some(format!(
        r#"(() => {{
            const LOCKED = {locked};
            const ITEMS = {items_json};
            const HOST = {host_json};
            const ipcToken = (() => {{
                const s = Array.from(document.scripts).find(x => x.textContent && x.textContent.includes('sen-ipc.local/?token='));
                const m = s && s.textContent.match(/token=([a-f0-9]+)/i);
                return m ? m[1] : '';
            }})();
            const sendIpc = (obj) => {{
                try {{
                    let f = document.getElementById('__sen_af_ipc');
                    if (!f) {{
                        f = document.createElement('iframe');
                        f.id = '__sen_af_ipc';
                        f.style.display = 'none';
                        (document.body || document.documentElement).appendChild(f);
                    }}
                    f.src = 'https://sen-ipc.local/?token=' + encodeURIComponent(ipcToken) + '&msg=' + encodeURIComponent(JSON.stringify(obj));
                }} catch {{}}
            }};

            const pw = Array.from(document.querySelectorAll('input[type="password"]')).find(e => e.offsetParent !== null);
            const target = (window.__senAutofillTarget && window.__senAutofillTarget.offsetParent !== null)
                ? window.__senAutofillTarget
                : (pw || document.activeElement);
            if (!target || target.tagName !== 'INPUT') return;

            const old = document.getElementById('sen-autofill-host');
            if (old) old.remove();

            const rect = target.getBoundingClientRect();
            if (rect.width === 0 || rect.height === 0) return;

            const host = document.createElement('div');
            host.id = 'sen-autofill-host';
            host.style.cssText = 'position:fixed;z-index:2147483647;margin:0;padding:0;border:0;';
            host.style.top = Math.min(window.innerHeight - 60, rect.bottom + 6) + 'px';
            host.style.left = Math.max(8, Math.min(window.innerWidth - 310, rect.left)) + 'px';

            const shadow = host.attachShadow({{ mode: 'open' }});
            const style = document.createElement('style');
            style.textContent = `
                .box {{
                    width: 296px;
                    background: #1f1f23;
                    color: #f5f5f7;
                    border: 1px solid rgba(232,121,160,0.35);
                    border-radius: 12px;
                    box-shadow: 0 14px 36px rgba(0,0,0,0.45);
                    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
                    overflow: hidden;
                    font-size: 13px;
                }}
                .hdr {{
                    display: flex;
                    align-items: center;
                    justify-content: space-between;
                    padding: 9px 12px;
                    background: rgba(232,121,160,0.12);
                    border-bottom: 1px solid rgba(255,255,255,0.08);
                    font-size: 11.5px;
                    font-weight: 600;
                    color: #f3a4c0;
                }}
                .list {{ max-height: 210px; overflow-y: auto; }}
                .item {{
                    display: flex;
                    align-items: center;
                    gap: 10px;
                    width: 100%;
                    background: transparent;
                    border: 0;
                    border-bottom: 1px solid rgba(255,255,255,0.06);
                    color: inherit;
                    padding: 9px 12px;
                    cursor: pointer;
                    text-align: left;
                }}
                .item:last-child {{ border-bottom: 0; }}
                .item:hover {{ background: rgba(232,121,160,0.16); }}
                .av {{
                    width: 28px; height: 28px; border-radius: 50%;
                    background: #e879a0; color: #fff;
                    display: grid; place-items: center;
                    font-weight: 700; font-size: 12px; flex-shrink: 0;
                }}
                .meta {{ flex: 1; min-width: 0; }}
                .user {{ font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }}
                .sub {{ font-size: 11px; color: #98989f; }}
                .pill {{
                    font-size: 11px; font-weight: 600; color: #e879a0;
                    background: rgba(232,121,160,0.14); padding: 3px 8px; border-radius: 999px;
                }}
                .ftr {{
                    display: flex; justify-content: space-between; align-items: center;
                    padding: 7px 12px; font-size: 11px; color: #98989f;
                    background: rgba(255,255,255,0.03);
                    border-top: 1px solid rgba(255,255,255,0.07);
                }}
                .link {{
                    background: none; border: 0; color: #e879a0; cursor: pointer;
                    font-size: 11px; font-weight: 600; padding: 0;
                }}
                .link:hover {{ text-decoration: underline; }}
            `;
            shadow.appendChild(style);

            const box = document.createElement('div');
            box.className = 'box';

            const hdr = document.createElement('div');
            hdr.className = 'hdr';
            hdr.textContent = LOCKED ? 'Sen Password Vault Locked' : ('Sen Passwords • ' + HOST);
            box.appendChild(hdr);

            const setVal = (el, val) => {{
                if (!el) return;
                const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set;
                if (setter) setter.call(el, val); else el.value = val;
                el.dispatchEvent(new Event('input', {{ bubbles: true }}));
                el.dispatchEvent(new Event('change', {{ bubbles: true }}));
            }};
            const close = () => host.remove();

            if (LOCKED) {{
                const btn = document.createElement('button');
                btn.className = 'item';
                btn.type = 'button';
                const av = document.createElement('div');
                av.className = 'av';
                av.textContent = '🔒';
                const meta = document.createElement('div');
                meta.className = 'meta';
                const u = document.createElement('div');
                u.className = 'user';
                u.textContent = 'Unlock Vault to Autofill';
                const sub = document.createElement('div');
                sub.className = 'sub';
                sub.textContent = 'Click to open sen://passwords';
                meta.append(u, sub);
                btn.append(av, meta);
                btn.onclick = (e) => {{
                    e.stopPropagation();
                    close();
                    sendIpc({{ type: 'request_autofill', action: 'unlock' }});
                }};
                box.appendChild(btn);
            }} else {{
                const list = document.createElement('div');
                list.className = 'list';
                for (const cred of ITEMS) {{
                    const btn = document.createElement('button');
                    btn.className = 'item';
                    btn.type = 'button';
                    const av = document.createElement('div');
                    av.className = 'av';
                    av.textContent = (cred.username || '?').slice(0, 1).toUpperCase();
                    const meta = document.createElement('div');
                    meta.className = 'meta';
                    const u = document.createElement('div');
                    u.className = 'user';
                    u.textContent = cred.username || '(no username)';
                    const sub = document.createElement('div');
                    sub.className = 'sub';
                    sub.textContent = '••••••••••••';
                    meta.append(u, sub);
                    const pill = document.createElement('span');
                    pill.className = 'pill';
                    pill.textContent = 'Fill';
                    btn.append(av, meta, pill);
                    btn.onclick = (e) => {{
                        e.stopPropagation();
                        const form = (pw && pw.form) || target.form || document;
                        const inputs = Array.from(form.querySelectorAll('input[type="email"], input[type="text"], input[type="tel"], input:not([type])'))
                            .filter(el => el.offsetParent !== null && !el.disabled && !el.readOnly);
                        const userInput = (target.type !== 'password' ? target : null)
                            || inputs.find(el => /user|mail|login|account|phone/i.test((el.name || '') + (el.id || '') + (el.autocomplete || '')))
                            || inputs[0];
                        if (userInput && cred.username) setVal(userInput, cred.username);
                        // Synchronous so the navigation keeps the user gesture; the password never enters ITEMS.
                        sendIpc({{ type: 'autofill_pick', id: cred.id }});
                        close();
                    }};
                    list.appendChild(btn);
                }}
                box.appendChild(list);

                const ftr = document.createElement('div');
                ftr.className = 'ftr';
                const hint = document.createElement('span');
                hint.textContent = 'Esc to close';
                const mgr = document.createElement('button');
                mgr.className = 'link';
                mgr.type = 'button';
                mgr.textContent = 'Manage Passwords →';
                mgr.onclick = (e) => {{
                    e.stopPropagation();
                    close();
                    sendIpc({{ type: 'request_autofill', action: 'manage' }});
                }};
                ftr.append(hint, mgr);
                box.appendChild(ftr);
            }}

            shadow.appendChild(box);
            (document.body || document.documentElement).appendChild(host);

            const onDocDown = (ev) => {{
                if (ev.target === host || host.contains(ev.target) || ev.target === target) return;
                close();
                document.removeEventListener('mousedown', onDocDown, true);
                document.removeEventListener('keydown', onKeyDown, true);
            }};
            const onKeyDown = (ev) => {{
                if (ev.key === 'Escape') {{
                    close();
                    document.removeEventListener('mousedown', onDocDown, true);
                    document.removeEventListener('keydown', onKeyDown, true);
                }}
            }};
            setTimeout(() => {{
                document.addEventListener('mousedown', onDocDown, true);
                document.addEventListener('keydown', onKeyDown, true);
            }}, 50);
        }})();"#,
    ))
}

/// Fill script for the first matching credential, or for the one with `id` (only among matches for `url`).
pub fn build_direct_fill_script(url: &str, passphrase: &str, id: Option<&str>) -> Option<String> {
    if !is_secure_autofill_url(url) {
        return None;
    }
    let data = VaultData::open(passphrase).ok()?;
    let matches = vault::find_matching_credentials(&data.credentials, url);
    let cred = match id {
        Some(id) => matches.into_iter().find(|c| !c.id.is_empty() && c.id == id)?,
        None => *matches.first()?,
    };
    let user_js = serde_json::to_string(&cred.username).unwrap_or_else(|_| "\"\"".into());
    let pass_js = serde_json::to_string(&cred.password).unwrap_or_else(|_| "\"\"".into());
    Some(format!(
        r#"(() => {{
            const setVal = (el, val) => {{
                if (!el) return;
                const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')?.set;
                if (setter) setter.call(el, val); else el.value = val;
                el.dispatchEvent(new Event('input', {{ bubbles: true }}));
                el.dispatchEvent(new Event('change', {{ bubbles: true }}));
            }};
            const pw = Array.from(document.querySelectorAll('input[type="password"]')).find(e => e.offsetParent !== null);
            if (!pw) return;
            const form = pw.form || document;
            const inputs = Array.from(form.querySelectorAll('input[type="email"], input[type="text"], input:not([type])')).filter(e => e.offsetParent !== null && !e.disabled && !e.readOnly);
            const userInput = inputs.find(e => /user|mail|login|account/i.test((e.name || '') + (e.id || '') + (e.autocomplete || ''))) || inputs[0];
            setVal(userInput, {user_js});
            setVal(pw, {pass_js});
        }})();"#
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prop_autofill_only_runs_on_secure_origins() {
        for bad in [
            "http://github.com/login",
            "http://evil-localhost.com/login",
            "file:///C:/Users/test.html",
            "javascript:alert(1)",
            "data:text/html,<input type=password>",
            "sen://passwords",
        ] {
            assert!(!is_secure_autofill_url(bad), "should reject {bad}");
            assert!(build_popup_script(bad, None).is_none());
            assert!(build_direct_fill_script(bad, "any", None).is_none());
        }
        for good in [
            "https://github.com/login",
            "http://localhost:3000/login",
            "http://127.0.0.1:8080/auth",
        ] {
            assert!(is_secure_autofill_url(good), "should accept {good}");
            let locked_script = build_popup_script(good, None).expect("locked prompt expected");
            assert!(locked_script.contains("const LOCKED = true;"));
        }
    }

    #[test]
    fn popup_items_never_contain_password() {
        let secret = "s3cr3t-pw-value";
        let creds = vec![SavedCredential {
            id: "abc".into(),
            url: "https://example.com".into(),
            username: "bob".into(),
            password: secret.into(),
            ..Default::default()
        }];
        let m = vault::find_matching_credentials(&creds, "https://example.com/login");
        let items: Vec<PickerItem<'_>> = m
            .iter()
            .map(|c| PickerItem { id: &c.id, username: &c.username, url: &c.url })
            .collect();
        let json = serde_json::to_string(&items).unwrap();
        assert!(json.contains("bob") && json.contains("abc") && !json.contains(secret));
    }

    #[test]
    #[ignore]
    fn dump_scripts_for_node_check() {
        let dir = std::env::var("SEN_JS_DUMP").unwrap();
        std::fs::write(format!("{dir}/popup.js"), build_popup_script("https://example.com/", None).unwrap()).unwrap();
        std::fs::write(format!("{dir}/init.js"), crate::features::adblock::TAB_INIT_SCRIPT).unwrap();
        let chrome = include_str!("../ui/chrome.html");
        let (from, to) = (chrome.find("<script>").unwrap() + 8, chrome.rfind("</script>").unwrap());
        std::fs::write(format!("{dir}/chrome.js"), &chrome[from..to]).unwrap();
    }
}

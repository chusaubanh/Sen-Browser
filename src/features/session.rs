use crate::features::{sync::SyncAccount, vault::write_atomic};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

pub const MAX_WORKSPACES: usize = 64;
pub const MAX_WORKSPACE_NAME: usize = 64;
pub const MAX_DEVICES: usize = 16;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub active_workspace: String,
    pub workspaces: Vec<Workspace>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    pub name: String,
    pub tabs: Vec<SessionTab>,
    pub active_tab: Option<usize>,
    pub split_tab: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionTab {
    pub url: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceSession {
    pub id: String,
    pub name: String,
    pub saved_at: u64,
    pub session: Session,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LocalSession {
    pub device_id: String,
    pub session: Session,
    #[serde(default)]
    pub restored_workspaces: Vec<String>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub workspace_sources: HashMap<String, WorkspaceSource>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceSource {
    pub device_id: String,
    pub workspace: String,
}

impl Default for LocalSession {
    fn default() -> Self {
        Self {
            device_id: format!("{:032x}", rand::random::<u128>()),
            session: Session::default(),
            restored_workspaces: Vec::new(),
            workspace_sources: HashMap::new(),
        }
    }
}

impl LocalSession {
    fn path() -> PathBuf {
        SyncAccount::app_dir().join("workspace-session.json")
    }

    pub fn load() -> Self {
        Self::load_from(&Self::path())
    }

    fn load_from(path: &Path) -> Self {
        let mut loaded = [path.to_path_buf(), path.with_extension("previous.json")]
            .iter().find_map(|path| serde_json::from_slice::<Self>(&fs::read(path).ok()?).ok())
            .unwrap_or_default();
        if !valid_device_id(&loaded.device_id) {
            loaded.device_id = Self::default().device_id;
        }
        loaded.session.clean();
        loaded
            .restored_workspaces
            .retain(|name| loaded.session.workspaces.iter().any(|ws| &ws.name == name));
        loaded.workspace_sources.retain(|name, source| {
            valid_device_id(&source.device_id)
                && valid_workspace_name(&source.workspace)
                && loaded.session.workspaces.iter().any(|ws| &ws.name == name)
        });
        loaded
    }

    pub fn source_copy(&self, device_id: &str, workspace: &str) -> Option<&str> {
        self.workspace_sources.iter().find_map(|(name, source)| {
            (source.device_id == device_id && source.workspace == workspace)
                .then_some(name.as_str())
        })
    }

    pub fn is_restored(&self, name: &str) -> bool {
        self.workspace_sources.contains_key(name)
            || self.restored_workspaces.iter().any(|old| old == name)
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(&Self::path())
    }

    fn save_to(&self, path: &Path) -> Result<(), String> {
        let data = serde_json::to_vec(self).map_err(|err| err.to_string())?;
        if let Ok(previous) = fs::read(path) {
            if serde_json::from_slice::<Self>(&previous).is_ok() {
                write_atomic(&path.with_extension("previous.json"), &previous)?;
            }
        }
        write_atomic(path, &data)
    }
}

pub fn valid_device_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|c| c.is_ascii_hexdigit())
}

pub fn allowed_tab_url(raw: &str) -> bool {
    raw == "sen://newtab"
        || (raw.len() <= 8192
            && url::Url::parse(raw).is_ok_and(|url| {
                matches!(url.scheme(), "http" | "https")
                    && url.has_host()
                    && url.username().is_empty()
                    && url.password().is_none()
            }))
}

pub fn valid_workspace_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= MAX_WORKSPACE_NAME
        && !name.chars().any(char::is_control)
}

impl Session {
    pub fn clean(&mut self) {
        let mut names = HashSet::new();
        self.workspaces.retain(|workspace| {
            valid_workspace_name(&workspace.name) && names.insert(workspace.name.to_lowercase())
        });
        self.workspaces.truncate(MAX_WORKSPACES);
        for workspace in &mut self.workspaces {
            let mut active = None;
            let mut split = None;
            let mut original = 0;
            let mut count = 0;
            let mut bytes = 0;
            workspace.tabs.retain_mut(|tab| {
                let index = original;
                original += 1;
                if count >= 256 || bytes + tab.url.len() > 256 * 1024 || !allowed_tab_url(&tab.url)
                {
                    return false;
                }
                if workspace.active_tab == Some(index) {
                    active = Some(count);
                }
                if workspace.split_tab == Some(index) {
                    split = Some(count);
                }
                bytes += tab.url.len();
                tab.title = tab
                    .title
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(300)
                    .collect();
                count += 1;
                true
            });
            workspace.active_tab = active.or_else(|| (!workspace.tabs.is_empty()).then_some(0));
            workspace.split_tab = split.filter(|idx| Some(*idx) != workspace.active_tab);
        }
        if !self
            .workspaces
            .iter()
            .any(|workspace| workspace.name == self.active_workspace)
        {
            self.active_workspace = self
                .workspaces
                .first()
                .map(|ws| ws.name.clone())
                .unwrap_or_default();
        }
    }
}

impl Workspace {
    pub fn retain_new_web_tabs(&mut self, mut existing: HashSet<String>) {
        self.tabs
            .retain(|tab| tab.url != "sen://newtab" && existing.insert(tab.url.clone()));
        self.active_tab = None;
        self.split_tab = None;
    }
}

pub fn clean_devices(devices: &mut Vec<DeviceSession>) {
    devices.retain_mut(|device| {
        if !valid_device_id(&device.id) {
            return false;
        }
        device.name = device
            .name
            .chars()
            .filter(|c| !c.is_control())
            .take(64)
            .collect();
        device.session.clean();
        !device.session.workspaces.is_empty()
    });
    devices.sort_by(|a, b| b.saved_at.cmp(&a.saved_at).then_with(|| a.id.cmp(&b.id)));
    let mut seen = HashSet::new();
    devices.retain(|device| seen.insert(device.id.clone()));
    devices.truncate(MAX_DEVICES);
}

pub fn publish_device(devices: &mut Vec<DeviceSession>, device: DeviceSession) {
    devices.retain(|existing| existing.id != device.id);
    clean_devices(devices);
    devices.truncate(MAX_DEVICES - 1);
    if !device.session.workspaces.is_empty() {
        devices.insert(0, device);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovers_previous_session_when_current_file_is_incomplete() {
        let dir = std::env::temp_dir().join(format!("sen-recovery-{:x}", rand::random::<u128>()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("workspace-session.json");
        let mut saved = LocalSession::default();
        saved.session = session("Work");
        saved.save_to(&path).unwrap();
        saved.session = session("Home");
        saved.save_to(&path).unwrap();
        assert_eq!(LocalSession::load_from(&path).session.active_workspace, "Home");
        fs::write(&path, b"{").unwrap();
        let recovered = LocalSession::load_from(&path);
        assert_eq!(recovered.session.active_workspace, "Work");
        assert_eq!(saved.device_id, recovered.device_id);
        recovered.save_to(&path).unwrap();
        fs::remove_file(&path).unwrap();
        assert_eq!(LocalSession::load_from(&path).session.active_workspace, "Work");
        fs::remove_file(path.with_extension("previous.json")).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    fn session(name: &str) -> Session {
        Session {
            active_workspace: name.to_owned(),
            workspaces: vec![Workspace {
                name: name.to_owned(),
                tabs: vec![SessionTab {
                    url: "sen://newtab".into(),
                    title: "New Tab".into(),
                }],
                active_tab: Some(0),
                split_tab: None,
            }],
        }
    }

    #[test]
    fn repeated_sync_opens_the_same_copy_and_only_adds_new_urls() {
        let mut local = LocalSession::default();
        let office = "00000000000000000000000000000001";
        let home = "00000000000000000000000000000002";
        local.workspace_sources.insert(
            "Work · Office".into(),
            WorkspaceSource {
                device_id: office.into(),
                workspace: "Work".into(),
            },
        );
        let saved = serde_json::to_string(&local).unwrap();
        let local: LocalSession = serde_json::from_str(&saved).unwrap();
        assert_eq!(local.source_copy(office, "Work"), Some("Work · Office"));
        assert_eq!(local.source_copy(home, "Work"), None);
        assert!(local.is_restored("Work · Office"));

        let mut copy = session("Work").workspaces.remove(0);
        for url in [
            "https://example.test/old",
            "https://example.test/new",
            "https://example.test/new",
        ] {
            copy.tabs.push(SessionTab {
                url: url.into(),
                title: String::new(),
            });
        }
        copy.retain_new_web_tabs(HashSet::from(["https://example.test/old".into()]));
        assert_eq!(copy.tabs.len(), 1);
        assert_eq!(copy.tabs[0].url, "https://example.test/new");
    }

    #[test]
    fn restores_the_selected_tabs_after_removing_unsupported_urls() {
        let mut saved = session("Work");
        saved.workspaces.push(session("work").workspaces.remove(0));
        let work = &mut saved.workspaces[0];
        work.tabs.extend([
            SessionTab {
                url: "file:///C:/local.txt".into(),
                title: "Local".into(),
            },
            SessionTab {
                url: "https://example.test/docs".into(),
                title: "My\n Docs".into(),
            },
            SessionTab {
                url: "https://user:pass@example.test/".into(),
                title: "Private".into(),
            },
            SessionTab {
                url: "https://example.test/news".into(),
                title: "News".into(),
            },
        ]);
        work.active_tab = Some(2);
        work.split_tab = Some(4);
        saved.clean();
        assert_eq!(saved.workspaces.len(), 1);
        let work = &saved.workspaces[0];
        assert_eq!(work.tabs.len(), 3);
        assert_eq!(work.active_tab, Some(1));
        assert_eq!(work.split_tab, Some(2));
        assert_eq!(work.tabs[1].title, "My Docs");
    }

    #[test]
    fn encrypted_sync_keeps_the_other_devices_when_updating_one() {
        use crate::features::vault::{decrypt_vault, encrypt_vault, VaultData};

        let mut vault: VaultData =
            serde_json::from_str(r#"{"credentials":[],"bookmarks":[],"settings":null}"#).unwrap();
        assert!(vault.tab_sessions.is_empty());
        let device = |id: u128, name: &str, saved_at, workspace| DeviceSession {
            id: format!("{id:032x}"),
            name: name.into(),
            saved_at,
            session: session(workspace),
        };
        let home = device(2, "Home", 2, "Personal");
        let office = device(1, "Office", 3, "Project");
        publish_device(&mut vault.tab_sessions, device(1, "Office", 1, "Old"));
        publish_device(&mut vault.tab_sessions, home.clone());
        publish_device(&mut vault.tab_sessions, office.clone());
        let blob = encrypt_vault(&vault, "example test passphrase").unwrap();
        let decoded = decrypt_vault(&blob, "example test passphrase").unwrap();
        assert_eq!(decoded.tab_sessions, vec![office, home]);
    }
}

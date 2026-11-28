use super::webkit_ffi::{api, to_wk_string, WKWebsiteDataStoreRef};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

pub struct WorkspaceStores {
    root: PathBuf,
    stores: HashMap<String, WebsiteDataStore>,
}

struct WebsiteDataStore {
    handle: WKWebsiteDataStoreRef,
    persistent: bool,
}

impl Drop for WebsiteDataStore {
    fn drop(&mut self) {
        unsafe { (api().wk_release)(self.handle) };
    }
}

impl WorkspaceStores {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            stores: HashMap::new(),
        }
    }

    pub fn store(&mut self, workspace: &str) -> WKWebsiteDataStoreRef {
        if workspace == "Main" {
            return std::ptr::null();
        }
        self.stores
            .entry(workspace.to_owned())
            .or_insert_with(|| create_store(&self.root, workspace))
            .handle
    }

    pub fn is_ephemeral(&self, workspace: &str) -> bool {
        self.stores
            .get(workspace)
            .is_some_and(|store| !store.persistent)
    }
}

fn directory_key(workspace: &str) -> String {
    format!("{:x}", Sha256::digest(workspace.as_bytes()))
}

fn create_store(root: &Path, workspace: &str) -> WebsiteDataStore {
    let root = root.join(directory_key(workspace));
    let a = api();
    if root.to_str().is_some() && fs::create_dir_all(&root).is_ok() {
        unsafe {
            let configuration = (a.wk_website_data_store_configuration_create)();
            for &(set_path, part) in &a.website_data_paths {
                let path = root.join(part);
                let value = to_wk_string(path.to_str().unwrap());
                set_path(configuration, value);
                (a.wk_release)(value);
            }
            let handle = (a.wk_website_data_store_create)(configuration);
            (a.wk_release)(configuration);
            if !handle.is_null() {
                return WebsiteDataStore {
                    handle,
                    persistent: true,
                };
            }
        }
    }
    let handle = unsafe { (a.wk_website_data_store_create_ephemeral)() };
    assert!(
        !handle.is_null(),
        "WebKit could not create an isolated website data store"
    );
    WebsiteDataStore {
        handle,
        persistent: false,
    }
}

#[cfg(test)]
mod tests {
    use super::directory_key;

    #[test]
    fn store_directory_names_are_stable_and_do_not_use_user_path_components() {
        let work = directory_key("Công việc / A");
        assert_eq!(work, directory_key("Công việc / A"));
        assert_ne!(work, directory_key("Công việc / B"));
        assert_eq!(work.len(), 64);
        assert!(work.bytes().all(|b| b.is_ascii_hexdigit()));
    }
}

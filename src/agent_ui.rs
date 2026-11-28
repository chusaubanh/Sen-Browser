use crate::{
    agent, api, create_tab, switch_tab, webkit_ffi, BrowserState, EventLoopProxy, UserEvent,
    ViewRole, Window, EVENT_PROXY,
};
use serde_json::{json, Value};
use std::ffi::c_void;

const PAGE_READ_BYTES: usize = 128 * 1024;

pub fn adapter_path() -> String {
    let installed = std::env::current_exe()
        .ok()
        .and_then(|exe| {
            exe.parent()
                .map(|parent| parent.join("scripts/agent-mcp.mjs"))
        })
        .filter(|script| script.is_file());
    let developer = cfg!(debug_assertions)
        .then(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/agent-mcp.mjs"));
    installed
        .or(developer)
        .and_then(|path| path.into_os_string().into_string().ok())
        .unwrap_or_else(|| "scripts/agent-mcp.mjs".to_owned())
}

#[derive(Debug)]
pub struct PageRead {
    request: agent::Request,
    view_id: u64,
    url: String,
}

fn authorized(state: &BrowserState, request: &agent::Request) -> bool {
    state
        .agent_connection
        .as_ref()
        .is_some_and(|connection| connection.permits(request, &state.active_workspace))
}

fn current_tab_url(page: webkit_ffi::WKPageRef) -> Option<String> {
    unsafe {
        let committed = (api().wk_page_copy_committed_url)(page);
        let url = webkit_ffi::from_wk_url(committed);
        if !committed.is_null() {
            (api().wk_release)(committed);
        }
        (agent::shareable_url(&url).is_some() && crate::active_page_url(page) == url).then_some(url)
    }
}

fn active_web_view(state: &BrowserState) -> Option<&crate::WebKitViewHandle> {
    let tab = state.tabs.get(&state.active_id)?;
    let view = tab.wk.as_ref()?;
    (tab.workspace == state.active_workspace && view.client.role == ViewRole::Web).then_some(view)
}

pub fn start(
    workspace: String,
    proxy: EventLoopProxy<UserEvent>,
) -> std::io::Result<agent::Connection> {
    agent::Connection::start(workspace, move |request| {
        let _ = proxy.send_event(UserEvent::AgentAction(request));
    })
}

pub fn handle(window: &Window, state: &mut BrowserState, request: agent::Request) -> bool {
    if !authorized(state, &request) {
        let _ = request
            .reply
            .send(Err("Select the workspace you shared with the agent".into()));
        return false;
    }
    let (result, changed) = match &request.action {
        agent::Action::ListTabs => {
            let tabs: Vec<Value> = state.order.iter().filter_map(|id| {
                let tab = state.tabs.get(id).filter(|tab| tab.workspace == state.active_workspace)?;
                let url = agent::shareable_url(&tab.url)?;
                let title = tab.title.chars().take(300).collect::<String>();
                Some(json!({"id":id,"title":title,"url":url.as_str(),"active":*id == state.active_id}))
            }).take(100).collect();
            (
                Ok(json!({"workspace":state.active_workspace,"tabs":tabs})),
                false,
            )
        }
        agent::Action::FocusTab { id } => {
            if state.tabs.get(id).is_some_and(|tab| {
                tab.workspace == state.active_workspace && agent::shareable_url(&tab.url).is_some()
            }) {
                switch_tab(window, state, *id);
                (Ok(json!({"id":id})), true)
            } else {
                (Err("Tab is unavailable in this workspace".into()), false)
            }
        }
        agent::Action::OpenTab { url } => {
            if let Some(url) = agent::openable_url(url) {
                let duplicate = state.order.iter().copied().find(|id| {
                    let tab = &state.tabs[id];
                    tab.workspace == state.active_workspace
                        && url::Url::parse(&tab.url).as_ref() == Ok(&url)
                });
                if let Some(id) = duplicate {
                    switch_tab(window, state, id);
                } else {
                    create_tab(window, state, Some(url.as_str()));
                }
                (Ok(json!({"id":state.active_id})), true)
            } else {
                (
                    Err("Enter a valid HTTPS URL without embedded credentials".into()),
                    false,
                )
            }
        }
        agent::Action::ReadCurrentPage => {
            if let Some((view, url)) = active_web_view(state)
                .and_then(|view| current_tab_url(view.page).map(|url| (view, url)))
            {
                let read = Box::new(PageRead {
                    request,
                    view_id: view.client.id,
                    url,
                });
                unsafe {
                    (api().wk_page_get_contents_as_string)(
                        view.page,
                        Box::into_raw(read).cast(),
                        receive_page,
                    )
                };
                return false;
            }
            (
                Err("Select a loaded web page in the shared workspace".into()),
                false,
            )
        }
    };
    let _ = request.reply.send(result);
    changed
}

unsafe extern "C" fn receive_page(
    text: webkit_ffi::WKStringRef,
    error: webkit_ffi::WKTypeRef,
    context: *mut c_void,
) {
    let read = *Box::from_raw(context.cast::<PageRead>());
    let value = if !error.is_null() || text.is_null() {
        Err("WebKit could not read this page".into())
    } else if (api().wk_string_get_maximum_utf8_cstring_size)(text) > PAGE_READ_BYTES {
        Err("This page is too large to share".into())
    } else {
        let text = webkit_ffi::from_wk_string(text)
            .chars()
            .take(16_000)
            .collect::<String>();
        Ok(text)
    };
    if let Some(proxy) = EVENT_PROXY.get() {
        let _ = proxy.send_event(UserEvent::AgentPage(read, value));
    }
}

pub fn finish_read(state: &BrowserState, read: PageRead, text: Result<String, String>) {
    let current = authorized(state, &read.request)
        && active_web_view(state).is_some_and(|view| {
            view.client.id == read.view_id
                && current_tab_url(view.page).as_deref() == Some(&read.url)
        });
    let result = if current {
        text.map(|text| json!({"url":agent::shareable_url(&read.url).map(|url|url.to_string()),"text":text}))
    } else {
        Err("Page, workspace or agent permissions changed during the read".into())
    };
    let _ = read.request.reply.send(result);
}

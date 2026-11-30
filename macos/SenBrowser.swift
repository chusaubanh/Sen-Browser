import AppKit
import WebKit

@MainActor
private final class BrowserTab {
    let item = NSTabViewItem(identifier: UUID())
    let container = NSView()
    var page: WKWebView?
    var url: URL?

    init(url: URL?) {
        self.url = url
        item.view = container
        item.label = url?.host ?? "New Tab"
    }
}

@MainActor
final class BrowserWindow: NSWindowController, NSTabViewDelegate, WKNavigationDelegate {
    private let tabs = NSTabView()
    private let address = NSTextField()
    private var entries: [BrowserTab] = []
    private var restoring = false
    private let defaults: UserDefaults?

    private var active: BrowserTab? {
        entries.first { $0.item === tabs.selectedTabViewItem }
    }

    init(defaults: UserDefaults? = .standard) {
        self.defaults = defaults
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 1120, height: 740),
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered,
            defer: false
        )
        super.init(window: window)
        window.title = "Sen Browser"
        window.isReleasedWhenClosed = false
        window.minSize = NSSize(width: 520, height: 340)
        window.center()

        let root = NSView()
        window.contentView = root
        address.placeholderString = "Search or enter a website"
        address.target = self
        address.action = #selector(navigate)
        address.setContentHuggingPriority(.defaultLow, for: .horizontal)
        address.setAccessibilityLabel("Search or enter a website")
        let toolbar = NSStackView(views: [
            button("chevron.left", "Back", #selector(back)),
            button("chevron.right", "Forward", #selector(forward)),
            button("arrow.clockwise", "Reload", #selector(reload)),
            address,
            button("moon.zzz", "Sleep Background Tabs", #selector(sleepBackgroundTabs)),
            button("plus", "New Tab", #selector(newTab)),
        ])
        toolbar.orientation = .horizontal
        toolbar.alignment = .centerY
        toolbar.spacing = 8
        toolbar.translatesAutoresizingMaskIntoConstraints = false
        tabs.delegate = self
        tabs.translatesAutoresizingMaskIntoConstraints = false
        root.addSubview(toolbar)
        root.addSubview(tabs)
        NSLayoutConstraint.activate([
            toolbar.topAnchor.constraint(equalTo: root.topAnchor, constant: 10),
            toolbar.leadingAnchor.constraint(equalTo: root.leadingAnchor, constant: 12),
            toolbar.trailingAnchor.constraint(equalTo: root.trailingAnchor, constant: -12),
            tabs.topAnchor.constraint(equalTo: toolbar.bottomAnchor, constant: 8),
            tabs.leadingAnchor.constraint(equalTo: root.leadingAnchor, constant: 6),
            tabs.trailingAnchor.constraint(equalTo: root.trailingAnchor, constant: -6),
            tabs.bottomAnchor.constraint(equalTo: root.bottomAnchor, constant: -6),
        ])
        window.initialFirstResponder = address
        restoreSession()
    }

    required init?(coder: NSCoder) { nil }

    private func button(_ symbol: String, _ label: String, _ action: Selector) -> NSButton {
        let control = NSButton(
            image: NSImage(systemSymbolName: symbol, accessibilityDescription: label) ?? NSImage(),
            target: self,
            action: action
        )
        control.bezelStyle = .texturedRounded
        control.toolTip = label
        return control
    }

    private func restoreSession() {
        restoring = true
        let saved = defaults?.stringArray(forKey: "sessionURLs") ?? []
        for url in saved {
            appendTab(url: URL(string: url).flatMap { Self.isWebURL($0) ? $0 : nil })
        }
        if entries.isEmpty { appendTab(url: nil) }
        let index = max(0, min(defaults?.integer(forKey: "sessionSelection") ?? 0, entries.count - 1))
        tabs.selectTabViewItem(at: index)
        restoring = false
        activateTab()
    }

    private func saveSession() {
        guard !restoring, let active else { return }
        defaults?.set(entries.map { $0.url?.absoluteString ?? "" }, forKey: "sessionURLs")
        defaults?.set(tabs.indexOfTabViewItem(active.item), forKey: "sessionSelection")
    }

    private func appendTab(url: URL?) {
        let tab = BrowserTab(url: url)
        entries.append(tab)
        tabs.addTabViewItem(tab.item)
    }

    private func activateTab() {
        guard let tab = active, !restoring else { return }
        address.stringValue = tab.url?.absoluteString ?? ""
        if tab.page == nil {
            let page = WKWebView(frame: .zero, configuration: WKWebViewConfiguration())
            page.navigationDelegate = self
            page.translatesAutoresizingMaskIntoConstraints = false
            tab.container.addSubview(page)
            NSLayoutConstraint.activate([
                page.topAnchor.constraint(equalTo: tab.container.topAnchor),
                page.bottomAnchor.constraint(equalTo: tab.container.bottomAnchor),
                page.leadingAnchor.constraint(equalTo: tab.container.leadingAnchor),
                page.trailingAnchor.constraint(equalTo: tab.container.trailingAnchor),
            ])
            tab.page = page
            if let url = tab.url {
                page.load(URLRequest(url: url))
            } else if let start = Bundle.main.url(forResource: "start", withExtension: "html") {
                page.loadFileURL(start, allowingReadAccessTo: start.deletingLastPathComponent())
            }
        }
        saveSession()
    }

    @objc func newTab() {
        appendTab(url: nil)
        tabs.selectTabViewItem(at: entries.count - 1)
        focusAddress()
    }

    @objc func closeTab() {
        guard let tab = active else { return }
        if entries.count == 1 {
            window?.performClose(nil)
            return
        }
        entries.removeAll { $0 === tab }
        tabs.removeTabViewItem(tab.item)
        saveSession()
    }

    @objc func focusAddress() {
        window?.makeFirstResponder(address)
        address.selectText(nil)
    }

    @objc func back() { _ = active?.page?.goBack() }
    @objc func forward() { _ = active?.page?.goForward() }
    @objc func reload() { _ = active?.page?.reload() }

    @objc func sleepBackgroundTabs() {
        for tab in entries where tab !== active {
            tab.page?.stopLoading()
            tab.page?.removeFromSuperview()
            tab.page = nil
        }
    }

    @objc private func navigate() {
        let input = address.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !input.isEmpty, let page = active?.page else { return }
        window?.makeFirstResponder(page)
        if let url = URL(string: input), Self.isWebURL(url) {
            page.load(URLRequest(url: url))
        } else if !input.contains(where: \.isWhitespace), !input.contains("://"),
                  let url = URL(string: "https://" + input),
                  let host = url.host, host.contains(".") || host == "localhost" {
            page.load(URLRequest(url: url))
        } else {
            var search = URLComponents(string: "https://duckduckgo.com/")!
            search.queryItems = [URLQueryItem(name: "q", value: input)]
            if let url = search.url { page.load(URLRequest(url: url)) }
        }
    }

    static func isWebURL(_ url: URL) -> Bool {
        guard let scheme = url.scheme?.lowercased(), let host = url.host else { return false }
        return (scheme == "http" || scheme == "https") && !host.isEmpty
    }

    func tabView(_ tabView: NSTabView, didSelect tabViewItem: NSTabViewItem?) {
        activateTab()
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        guard let url = action.request.url else { decisionHandler(.cancel); return }
        let startPage = Bundle.main.url(forResource: "start", withExtension: "html")
        if url == startPage || (url.absoluteString == "about:blank" && action.targetFrame?.isMainFrame == false) {
            decisionHandler(.allow)
        } else if Self.isWebURL(url), action.targetFrame != nil {
            decisionHandler(.allow)
        } else {
            decisionHandler(.cancel)
            if Self.isWebURL(url), action.targetFrame == nil, action.navigationType == .linkActivated {
                webView.load(action.request)
            }
        }
    }

    func webView(_ webView: WKWebView, didCommit navigation: WKNavigation!) { updateTab(webView) }
    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) { updateTab(webView) }

    private func updateTab(_ page: WKWebView) {
        guard let tab = entries.first(where: { $0.page === page }) else { return }
        tab.url = page.url.flatMap { Self.isWebURL($0) ? $0 : nil }
        tab.item.label = tab.url == nil ? "New Tab" : (page.title ?? tab.url?.host ?? "Tab")
        if tab === active, address.currentEditor() == nil {
            address.stringValue = tab.url?.absoluteString ?? ""
        }
        saveSession()
    }
}

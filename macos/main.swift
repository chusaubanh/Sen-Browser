import AppKit
import WebKit

@MainActor
final class SenApplication: NSObject, NSApplicationDelegate, WKNavigationDelegate {
    private var browser: BrowserWindow?
    private var smokePage: WKWebView?

    func applicationDidFinishLaunching(_ notification: Notification) {
        if CommandLine.arguments.contains("--smoke-test") {
            runSmokeTest()
            return
        }
        showBrowser()
        NSApp.activate(ignoringOtherApps: true)
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        if !flag { showBrowser() }
        return true
    }

    private func showBrowser() {
        if browser == nil { browser = BrowserWindow() }
        guard let browser else { return }
        let menu = NSMenu()
        let appMenu = addMenu("Sen Browser", to: menu)
        appMenu.addItem(withTitle: "Quit Sen Browser", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        let file = addMenu("File", to: menu)
        file.addItem(withTitle: "New Tab", action: #selector(BrowserWindow.newTab), keyEquivalent: "t").target = browser
        file.addItem(withTitle: "Close Tab", action: #selector(BrowserWindow.closeTab), keyEquivalent: "w").target = browser
        let edit = addMenu("Edit", to: menu)
        edit.addItem(withTitle: "Cut", action: #selector(NSText.cut(_:)), keyEquivalent: "x")
        edit.addItem(withTitle: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: "Paste", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        edit.addItem(withTitle: "Select All", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
        let view = addMenu("View", to: menu)
        view.addItem(withTitle: "Focus Address Bar", action: #selector(BrowserWindow.focusAddress), keyEquivalent: "l").target = browser
        view.addItem(withTitle: "Reload", action: #selector(BrowserWindow.reload), keyEquivalent: "r").target = browser
        view.addItem(withTitle: "Sleep Background Tabs", action: #selector(BrowserWindow.sleepBackgroundTabs), keyEquivalent: "").target = browser
        NSApp.mainMenu = menu
        browser.showWindow(nil)
    }

    private func addMenu(_ title: String, to menu: NSMenu) -> NSMenu {
        let item = NSMenuItem()
        let submenu = NSMenu(title: title)
        item.submenu = submenu
        menu.addItem(item)
        return submenu
    }

    private func runSmokeTest() {
        guard let start = Bundle.main.url(forResource: "start", withExtension: "html") else {
            NSLog("Missing Sen start page")
            exit(EXIT_FAILURE)
        }
        browser = BrowserWindow(defaults: nil)
        guard browser?.window != nil else { exit(EXIT_FAILURE) }
        let page = WKWebView(
            frame: CGRect(x: 0, y: 0, width: 800, height: 600),
            configuration: WKWebViewConfiguration()
        )
        smokePage = page
        page.navigationDelegate = self
        page.loadFileURL(start, allowingReadAccessTo: start.deletingLastPathComponent())
        DispatchQueue.main.asyncAfter(deadline: .now() + 25) {
            NSLog("Timed out waiting for system WebKit")
            exit(EXIT_FAILURE)
        }
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        webView.evaluateJavaScript("document.title + '|' + document.images[0].naturalWidth") { value, error in
            guard error == nil, let result = value as? String,
                  result.hasPrefix("Sen Browser|"), !result.hasSuffix("|0") else {
                NSLog("Sen start page failed to render: %@", String(describing: error))
                exit(EXIT_FAILURE)
            }
            NSLog("System WebKit rendered the packaged Sen start page and lotus")
            exit(EXIT_SUCCESS)
        }
    }

    func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!,
                 withError error: Error) {
        NSLog("System WebKit failed to load the start page: %@", error.localizedDescription)
        exit(EXIT_FAILURE)
    }
}

@main
enum SenEntryPoint {
    @MainActor
    static func main() {
        let application = NSApplication.shared
        let delegate = SenApplication()
        application.delegate = delegate
        application.setActivationPolicy(CommandLine.arguments.contains("--smoke-test") ? .prohibited : .regular)
        withExtendedLifetime(delegate) { application.run() }
    }
}

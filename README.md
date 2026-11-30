<div align="center">
  <img src="assets/sen.svg" alt="Sen Browser lotus" width="80" height="80" />
  <h1>Sen Browser</h1>
  <p>A lean Windows browser with a compact toolbar and sleeping tabs.</p>
  <p><a href="https://sen-browser.vercel.app">Website</a> · <strong><a href="https://github.com/chusaubanh/Sen-Browser/releases/download/v0.1.0-preview.3/SenBrowser-Setup-Windows-x64.exe">Download for Windows</a></strong> · <a href="README.vi.md">Tiếng Việt</a></p>
</div>

## Why Sen?

Even a handful of forgotten tabs can keep pages loaded in memory. Sen is a WebKit browser for Windows that puts idle tabs to sleep and brings them back when you need them. It restores your tabs when you reopen the browser.

- Use Compact Mode to give the page more room.
- Put two pages side by side when you need to read from one and work in the other.
- Bring bookmarks and passwords from a browser export into an encrypted vault on your PC.

## Try the Windows preview

Run the installer on Windows 10 or 11 (64-bit), then open **Sen Browser** from the Start menu. Setup needs an internet connection to download and verify WebKit. Once setup finishes, Sen opens directly. The portable ZIP and self-hosted sync server are also available. [GitHub Releases](https://github.com/chusaubanh/Sen-Browser/releases)

Found a bug? Include your Windows version and the steps to reproduce it. [Report an issue](https://github.com/chusaubanh/Sen-Browser/issues)

## macOS development preview

The macOS app uses the system WebKit and is built separately from the Rust/WinCairo app in the same repository. It supports basic browsing, tabs, session restore and manually sleeping background tabs. Windows features such as workspace isolation, ad blocking, the encrypted vault and sync are not implemented in the macOS preview.

On a Mac with Xcode command-line tools, run `bash scripts/package-macos.sh`. The script builds a universal DMG for macOS 13 and later, signs the app ad hoc and tests the start page with the installed WebKit. This is a test build. Public distribution requires Developer ID signing and notarization. [macOS builds](https://github.com/chusaubanh/Sen-Browser/actions/workflows/macos-build.yml)

Sen’s own source code is available under the [MIT License](LICENSE). Third-party components retain their licenses.

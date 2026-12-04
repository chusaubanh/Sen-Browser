<div align="center">
  <img src="assets/sen.svg" alt="Sen Browser lotus" width="80" height="80" />
  <h1>Sen Browser</h1>
  <p>A lean WebKit browser for Windows and Mac.</p>
  <p><strong><a href="https://sen-browser.vercel.app/">Download Sen</a></strong> · <a href="https://github.com/chusaubanh/Sen-Browser/releases">Releases</a> · <a href="README.vi.md">Tiếng Việt</a></p>
</div>

## Why Sen?

Sen started with a work PC running three AI agents, several apps, and more browser tabs than its 32 GB of RAM could comfortably handle. The idea was to keep tabs easy to return to while freeing memory from pages running in the background. Sen can put tabs to sleep and reload them when you return. It also restores your tabs when you reopen the browser.

## Try Sen

- **Windows 10 and 11 (x64).** Preview 3 includes automatic tab sleep, Split View, separate workspaces, and an encrypted vault for imported bookmarks and passwords. Setup needs an internet connection to download and verify WebKit. Smart App Control may block the unsigned installer. [Windows release](https://github.com/chusaubanh/Sen-Browser/releases/tag/v0.1.0-preview.3)
- **macOS 13 or later.** Preview 1 is a universal DMG for Apple Silicon and Intel. It uses the WebKit built into macOS and supports basic browsing, session restore, and manual tab sleep. Gatekeeper may block this test build because Apple has not notarized it. [macOS release](https://github.com/chusaubanh/Sen-Browser/releases/tag/v0.1.0-macos-preview.1)

The website picks a download for your device and lets you choose either build. The Windows portable ZIP and self-hosted sync server are available separately. [All downloads](https://sen-browser.vercel.app/#install) · [Portable ZIP and sync server](https://github.com/chusaubanh/Sen-Browser/releases/tag/v0.1.0-preview.2)

## Help improve Sen

Try opening your usual tabs. Tell us if waking a tab takes too long, a site renders incorrectly, or a setting is unclear. For a bug report, include your OS, Sen version, and the steps to reproduce it. [Report an issue](https://github.com/chusaubanh/Sen-Browser/issues) · [macOS development branch](https://github.com/chusaubanh/Sen-Browser/tree/codex/macos-preview)

## macOS development preview

The macOS app uses the system WebKit and is built separately from the Rust/WinCairo app in the same repository. It supports basic browsing, tabs, session restore and manually sleeping background tabs. Windows features such as workspace isolation, ad blocking, the encrypted vault and sync are not implemented in the macOS preview.

On a Mac with Xcode command-line tools, run `bash scripts/package-macos.sh`. The script builds a universal DMG for macOS 13 and later, signs the app ad hoc and tests the start page with the installed WebKit. This is a test build. Public distribution requires Developer ID signing and notarization. [macOS builds](https://github.com/chusaubanh/Sen-Browser/actions/workflows/macos-build.yml)

Sen’s own source code is available under the [MIT License](LICENSE). Third-party components retain their licenses.

use std::fs;
use std::path::{Path, PathBuf};
use std::os::windows::process::CommandExt;
use std::process::Command;

use crate::win32::{reg_add_dword, reg_add_sz, run_hidden};

pub const UNINSTALL_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\SenBrowser";
const PAYLOAD_ZIP: &[u8] = include_bytes!("../../dist/SenBrowser.zip");

pub fn default_install_dir() -> PathBuf {
    let local = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| r"C:\Users\Public".to_string());
    PathBuf::from(local).join("Programs").join("SenBrowser")
}

const MANIFEST: &str = ".sen-install-manifest";
// Fallback for installs made before the manifest existed (keep in sync with uninstall.ps1).
const KNOWN_ITEMS: [&str; 4] = [
    "sen-browser.exe",
    "sen-browser-preview.exe",
    "sen-browser-data-preview.exe",
    "runtime",
];

/// A typed path behaves like Browse: always end in a `SenBrowser` folder so we never own a shared folder.
pub fn normalize_install_dir(p: &Path) -> PathBuf {
    let named = p
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("SenBrowser"));
    if named || p.as_os_str().is_empty() {
        p.to_path_buf()
    } else {
        p.join("SenBrowser")
    }
}

/// Top-level names in `tar -t` output (or manifest text), one per line, deduplicated.
fn top_level_entries(listing: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for l in listing.lines() {
        let n = l.trim().split(['/', '\\']).find(|c| !c.is_empty()).unwrap_or("");
        if n.is_empty() || n == "." || n == ".." || v.iter().any(|x| x == n) {
            continue;
        }
        v.push(n.to_string());
    }
    v
}

/// Remove only what the installer put there, then the folder itself if now empty.
fn remove_installed(dir: &Path) -> Result<(), String> {
    let listed = fs::read_to_string(dir.join(MANIFEST))
        .map(|t| top_level_entries(&t))
        .unwrap_or_else(|_| KNOWN_ITEMS.iter().map(|s| s.to_string()).collect());
    for name in listed.iter().map(String::as_str).chain(["uninstall.ps1", MANIFEST]) {
        let p = dir.join(name);
        let r = if p.is_dir() { fs::remove_dir_all(&p) } else { fs::remove_file(&p) };
        if let Err(e) = r {
            if e.kind() != std::io::ErrorKind::NotFound {
                return Err(format!("Could not remove {}: {e}", p.display()));
            }
        }
    }
    let _ = fs::remove_dir(dir); // fails (ignored) if unrelated files remain
    Ok(())
}

pub fn is_installed_at(dir: &Path) -> bool {
    dir.join("sen-browser.exe").exists()
}

pub fn write_uninstall_script(install_dir: &Path) -> Result<PathBuf, String> {
    let uninstall_ps1_path = install_dir.join("uninstall.ps1");
    let uninstall_ps1 = r#"Add-Type -AssemblyName System.Windows.Forms
$ans = [System.Windows.Forms.MessageBox]::Show(
    "Ban co muon go cai dat Sen Browser khoi may tinh khong?`n(Du lieu mat khau & lich su trong AppData\SenBrowser van duoc giu lai)",
    "Uninstall Sen Browser",
    [System.Windows.Forms.MessageBoxButtons]::YesNo,
    [System.Windows.Forms.MessageBoxIcon]::Question
)
if ($ans -ne [System.Windows.Forms.DialogResult]::Yes) { exit 0 }

taskkill /IM sen-browser.exe /F 2>$null | Out-Null
Start-Sleep -Milliseconds 300

$desk = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Sen Browser.lnk'
$start = Join-Path ([Environment]::GetFolderPath('Programs')) 'Sen Browser.lnk'
Remove-Item -LiteralPath $desk, $start -Force -ErrorAction SilentlyContinue

Remove-Item -Path 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\SenBrowser' -Recurse -Force -ErrorAction SilentlyContinue

$dir = $PSScriptRoot
$mf = Join-Path $dir '.sen-install-manifest'
if (Test-Path -LiteralPath $mf) { $items = Get-Content -LiteralPath $mf } else { $items = 'sen-browser.exe','sen-browser-preview.exe','sen-browser-data-preview.exe','runtime' }
foreach ($n in $items) {
    if ($n -and $n -ne '.' -and $n -ne '..' -and $n -notmatch '[\\/]') {
        Remove-Item -LiteralPath (Join-Path $dir $n) -Recurse -Force -ErrorAction SilentlyContinue
    }
}
[System.Windows.Forms.MessageBox]::Show(
    "Da go cai dat Sen Browser thanh cong.",
    "Uninstall Sen Browser",
    [System.Windows.Forms.MessageBoxButtons]::OK,
    [System.Windows.Forms.MessageBoxIcon]::Information
) | Out-Null

Start-Process -FilePath 'cmd.exe' -ArgumentList "/c ping -n 2 127.0.0.1 >nul & del /f /q `"$dir\uninstall.ps1`" `"$mf`" & rmdir `"$dir`"" -WindowStyle Hidden
"#;
    fs::write(&uninstall_ps1_path, uninstall_ps1)
        .map_err(|e| format!("Cannot write uninstall.ps1: {e}"))?;
    Ok(uninstall_ps1_path)
}

pub fn perform_install<F: Fn(usize, &str)>(
    install_dir: PathBuf,
    make_desktop: bool,
    make_start: bool,
    launch_after: bool,
    on_progress: F,
) -> Result<String, String> {
    on_progress(
        12,
        "Step 1/5: Preparing folder & closing running Sen Browser...",
    );
    fs::create_dir_all(&install_dir)
        .map_err(|e| format!("Cannot create install folder: {e}"))?;
    let _ = run_hidden("taskkill", &["/IM", "sen-browser.exe", "/F"]);
    std::thread::sleep(std::time::Duration::from_millis(250));

    on_progress(30, "Step 2/5: Writing embedded setup archive...");
    let temp_zip = std::env::temp_dir().join("SenBrowser-payload.zip");
    fs::write(&temp_zip, PAYLOAD_ZIP).map_err(|e| format!("Cannot write temp archive: {e}"))?;

    // Record the archive's top-level entries so uninstall removes only what we put here.
    let listing = Command::new("tar")
        .args(["-tf", &temp_zip.to_string_lossy()])
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| format!("tar failed: {e}"))?;
    let entries = top_level_entries(&String::from_utf8_lossy(&listing.stdout));
    if !listing.status.success() || entries.is_empty() {
        let _ = fs::remove_file(&temp_zip);
        return Err("Cannot read setup archive".to_string());
    }
    fs::write(install_dir.join(MANIFEST), entries.join("\n"))
        .map_err(|e| format!("Cannot write install manifest: {e}"))?;

    on_progress(
        50,
        "Step 3/5: Installing Sen Browser & WebKit WinCairo runtime...",
    );
    let extract_res = run_hidden(
        "tar",
        &[
            "-xf",
            &temp_zip.to_string_lossy(),
            "-C",
            &install_dir.to_string_lossy(),
        ],
    );
    let _ = fs::remove_file(&temp_zip);
    extract_res?;

    let exe_path = install_dir.join("sen-browser.exe");
    if !exe_path.exists() {
        return Err("sen-browser.exe missing after extraction".to_string());
    }
    if !install_dir.join("runtime").join("webkit").join("WebKit2.dll").exists() {
        return Err("WebKit2.dll runtime missing after extraction".to_string());
    }

    on_progress(78, "Step 4/5: Creating Desktop & Start Menu shortcuts...");
    let exe_str = exe_path.to_string_lossy().replace('\'', "''");
    let dir_str = install_dir.to_string_lossy().replace('\'', "''");
    let mut shortcut_targets = Vec::new();
    if make_desktop {
        shortcut_targets
            .push("(Join-Path ([Environment]::GetFolderPath('Desktop')) 'Sen Browser.lnk')");
    }
    if make_start {
        shortcut_targets
            .push("(Join-Path ([Environment]::GetFolderPath('Programs')) 'Sen Browser.lnk')");
    }
    if !shortcut_targets.is_empty() {
        let arr = shortcut_targets.join(", ");
        let ps_shortcuts = format!(
            "$ws = New-Object -ComObject WScript.Shell; \
             foreach ($lnkPath in @({arr})) {{ \
               $s = $ws.CreateShortcut($lnkPath); \
               $s.TargetPath = '{exe_str}'; \
               $s.WorkingDirectory = '{dir_str}'; \
               $s.IconLocation = '{exe_str},0'; \
               $s.Save(); \
             }}"
        );
        let _ = run_hidden("powershell", &["-NoProfile", "-Command", &ps_shortcuts]);
    }

    on_progress(90, "Step 5/5: Registering in Windows Installed Apps...");
    let uninstall_ps1 = write_uninstall_script(&install_dir)?;
    let uninstall_cmd = format!(
        "powershell.exe -NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File \"{}\"",
        uninstall_ps1.display()
    );
    let icon_val = format!("{},0", exe_path.display());
    for (name, val) in [
        ("DisplayName", "Sen Browser"),
        ("DisplayVersion", "0.1.0"),
        ("Publisher", "Sen Browser"),
        ("DisplayIcon", icon_val.as_str()),
        ("InstallLocation", &install_dir.to_string_lossy()),
        ("UninstallString", uninstall_cmd.as_str()),
    ] {
        reg_add_sz(UNINSTALL_KEY, name, val);
    }
    reg_add_dword(UNINSTALL_KEY, "NoModify", "1");
    reg_add_dword(UNINSTALL_KEY, "NoRepair", "1");

    if launch_after {
        on_progress(96, "Launching Sen Browser...");
        let _ = Command::new(&exe_path).current_dir(&install_dir).spawn();
    }

    on_progress(100, "Installation completed!");
    Ok(format!(
        "Sen Browser has been installed successfully to:\n{}",
        install_dir.display()
    ))
}

pub fn perform_uninstall<F: Fn(usize, &str)>(
    install_dir: PathBuf,
    on_progress: F,
) -> Result<String, String> {
    on_progress(20, "Closing running Sen Browser instances...");
    let _ = run_hidden("taskkill", &["/IM", "sen-browser.exe", "/F"]);
    std::thread::sleep(std::time::Duration::from_millis(300));

    on_progress(50, "Removing shortcuts and Windows registration...");
    let ps_clean = r#"
        $desk = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Sen Browser.lnk'
        $start = Join-Path ([Environment]::GetFolderPath('Programs')) 'Sen Browser.lnk'
        Remove-Item -LiteralPath $desk, $start -Force -ErrorAction SilentlyContinue
    "#;
    let _ = run_hidden("powershell", &["-NoProfile", "-Command", ps_clean]);
    let _ = run_hidden("reg", &["delete", UNINSTALL_KEY, "/f"]);

    on_progress(80, "Removing installed program files...");
    if install_dir.exists() {
        remove_installed(&install_dir)?;
    }

    on_progress(100, "Sen Browser has been uninstalled.");
    Ok(
        "Sen Browser has been uninstalled from your computer.\n(Your saved passwords and history in %APPDATA%\\SenBrowser were preserved.)"
            .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_appends_unless_senbrowser() {
        assert_eq!(normalize_install_dir(Path::new(r"C:\Tools")), PathBuf::from(r"C:\Tools\SenBrowser"));
        assert_eq!(normalize_install_dir(Path::new(r"C:\Tools\")), PathBuf::from(r"C:\Tools\SenBrowser"));
        assert_eq!(normalize_install_dir(Path::new(r"C:\")), PathBuf::from(r"C:\SenBrowser"));
        assert_eq!(normalize_install_dir(Path::new(r"C:\x\senbrowser")), PathBuf::from(r"C:\x\senbrowser"));
        assert_eq!(normalize_install_dir(Path::new(r"C:\x\SenBrowser\")), PathBuf::from(r"C:\x\SenBrowser\"));
        assert_eq!(normalize_install_dir(Path::new("")), PathBuf::new());
    }

    #[test]
    fn top_level_entries_dedup_and_skip_unsafe() {
        let l = "runtime/\nruntime/webkit/a.dll\nsen-browser.exe\n./x\n..\\evil\n";
        assert_eq!(top_level_entries(l), ["runtime", "sen-browser.exe"]);
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sen-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("runtime")).unwrap();
        fs::write(d.join("runtime").join("a.dll"), "x").unwrap();
        fs::write(d.join("sen-browser.exe"), "x").unwrap();
        fs::write(d.join("uninstall.ps1"), "x").unwrap();
        d
    }

    #[test]
    fn manifest_removal_keeps_unrelated_files() {
        let d = tmp("manifest");
        fs::write(d.join(MANIFEST), "runtime\nsen-browser.exe\n").unwrap();
        fs::write(d.join("mine.txt"), "keep").unwrap();
        remove_installed(&d).unwrap();
        assert!(d.join("mine.txt").exists());
        assert!(!d.join("runtime").exists() && !d.join("sen-browser.exe").exists());
        assert!(!d.join(MANIFEST).exists() && !d.join("uninstall.ps1").exists());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn fallback_without_manifest_and_empty_dir_removed() {
        let d = tmp("fallback");
        remove_installed(&d).unwrap();
        assert!(!d.exists());
        let d = tmp("fallback2");
        fs::write(d.join("mine.txt"), "keep").unwrap();
        remove_installed(&d).unwrap();
        assert!(d.join("mine.txt").exists() && !d.join("sen-browser.exe").exists());
        fs::remove_dir_all(&d).unwrap();
    }
}

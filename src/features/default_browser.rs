use std::os::windows::process::CommandExt;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const PROG_ID: &str = "SenBrowserHTML";

/// Checks whether Sen Browser is currently set as the Windows default HTTPS handler.
pub fn is_default_browser() -> bool {
    let Ok(out) = Command::new("reg")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice",
            "/v",
            "ProgId",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    String::from_utf8_lossy(&out.stdout).contains(PROG_ID)
}

fn reg_add(key: &str, value_name: Option<&str>, data: &str) -> Result<(), String> {
    let mut cmd = Command::new("reg");
    cmd.args(["add", key]);
    match value_name {
        Some(name) => {
            cmd.args(["/v", name]);
        }
        None => {
            cmd.arg("/ve");
        }
    }
    cmd.args(["/t", "REG_SZ", "/d", data, "/f"])
        .creation_flags(CREATE_NO_WINDOW);
    let out = cmd.output().map_err(|e| format!("reg failed: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(())
}

/// Registers Sen Browser capabilities in HKCU so Windows Default Apps lists it.
pub fn register_as_browser() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe_str = exe.to_string_lossy();
    let open_cmd = format!("\"{exe_str}\" \"%1\"");
    let icon_str = format!("{exe_str},0");

    let prog_key = format!(r"HKCU\Software\Classes\{PROG_ID}");
    reg_add(&prog_key, None, "Sen Browser HTML Document")?;
    reg_add(&format!(r"{prog_key}\DefaultIcon"), None, &icon_str)?;
    reg_add(&format!(r"{prog_key}\shell\open\command"), None, &open_cmd)?;

    let client_key = r"HKCU\Software\Clients\StartMenuInternet\SenBrowser";
    reg_add(client_key, None, "Sen Browser")?;
    reg_add(&format!(r"{client_key}\DefaultIcon"), None, &icon_str)?;
    reg_add(&format!(r"{client_key}\shell\open\command"), None, &format!("\"{exe_str}\""))?;

    let cap_key = format!(r"{client_key}\Capabilities");
    reg_add(&cap_key, Some("ApplicationName"), "Sen Browser")?;
    reg_add(
        &cap_key,
        Some("ApplicationDescription"),
        "Lightweight, low-memory WebKit browser",
    )?;
    reg_add(&cap_key, Some("ApplicationIcon"), &icon_str)?;
    reg_add(&format!(r"{cap_key}\URLAssociations"), Some("http"), PROG_ID)?;
    reg_add(&format!(r"{cap_key}\URLAssociations"), Some("https"), PROG_ID)?;
    reg_add(&format!(r"{cap_key}\FileAssociations"), Some(".html"), PROG_ID)?;
    reg_add(&format!(r"{cap_key}\FileAssociations"), Some(".htm"), PROG_ID)?;

    reg_add(
        r"HKCU\Software\RegisteredApplications",
        Some("SenBrowser"),
        r"Software\Clients\StartMenuInternet\SenBrowser\Capabilities",
    )?;
    Ok(())
}

/// Registers Sen Browser and opens Windows Default Apps settings for user confirmation.
pub fn request_set_default_browser() -> Result<(), String> {
    register_as_browser()?;
    Command::new("cmd")
        .args(["/C", "start", "", "ms-settings:defaultapps"])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Cannot open Windows Default Apps settings: {e}"))?;
    Ok(())
}

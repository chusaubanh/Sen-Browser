use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, GetSaveFileNameW, OFN_DONTADDTORECENT, OFN_EXPLORER,
    OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};

pub fn open_file(owner: HWND, filter: &str) -> Result<Option<PathBuf>, String> {
    select_file(owner, filter, None, None)
}

pub fn save_download(owner: HWND, filename: &str) -> Result<Option<PathBuf>, String> {
    select_file(owner, "All files\0*.*\0\0", Some(filename), None)
}

pub fn save_backup(owner: HWND) -> Result<Option<PathBuf>, String> {
    select_file(
        owner,
        "Encrypted Sen backup\0*.sen-sync\0\0",
        Some("backup.sen-sync"),
        Some("sen-sync"),
    )
}

pub fn save_csv(owner: HWND) -> Result<Option<PathBuf>, String> {
    select_file(
        owner,
        "CSV files (*.csv)\0*.csv\0\0",
        Some("sen-passwords.csv"),
        Some("csv"),
    )
}

fn select_file(
    owner: HWND,
    filter: &str,
    filename: Option<&str>,
    default_extension: Option<&str>,
) -> Result<Option<PathBuf>, String> {
    let mut path = vec![0u16; 32_768];
    let filter: Vec<u16> = filter.encode_utf16().collect();
    let extension = default_extension.map(|s| s.encode_utf16().chain(Some(0)).collect::<Vec<_>>());
    let mut dialog: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    dialog.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    dialog.hwndOwner = owner;
    dialog.lpstrFile = path.as_mut_ptr();
    dialog.nMaxFile = path.len() as u32;
    dialog.lpstrFilter = filter.as_ptr();
    dialog.nFilterIndex = 1;
    dialog.Flags = OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_DONTADDTORECENT | OFN_EXPLORER;
    let selected = if let Some(filename) = filename {
        for (unit, ch) in path.iter_mut().zip(filename.encode_utf16()) {
            *unit = ch;
        }
        if let Some(extension) = &extension {
            dialog.lpstrDefExt = extension.as_ptr();
        }
        dialog.Flags |= OFN_OVERWRITEPROMPT;
        unsafe { GetSaveFileNameW(&mut dialog) }
    } else {
        dialog.Flags |= OFN_FILEMUSTEXIST;
        unsafe { GetOpenFileNameW(&mut dialog) }
    };

    if selected == 0 {
        let code = unsafe { CommDlgExtendedError() };
        return if code == 0 {
            Ok(None)
        } else {
            Err(format!("Cannot open the Windows file picker (0x{code:X})"))
        };
    }
    let len = path
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(path.len());
    Ok(Some(PathBuf::from(OsString::from_wide(&path[..len]))))
}

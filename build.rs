fn main() {
    #[cfg(target_os = "windows")]
    {
        println!("cargo:rerun-if-changed=assets/sen.ico");
        println!("cargo:rerun-if-env-changed=SEN_BUILD_PREVIEW");
        if std::path::Path::new("assets/sen.ico").exists() {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/sen.ico");
            res.set("ProductName", "Sen Browser");
            res.set("FileDescription", "Sen Browser");
            if let Ok(preview) = std::env::var("SEN_BUILD_PREVIEW") {
                let preview: u16 = preview.parse().expect("Invalid SEN_BUILD_PREVIEW");
                let major: u16 = env!("CARGO_PKG_VERSION_MAJOR").parse().unwrap();
                let minor: u16 = env!("CARGO_PKG_VERSION_MINOR").parse().unwrap();
                let patch: u16 = env!("CARGO_PKG_VERSION_PATCH").parse().unwrap();
                let version = format!("{major}.{minor}.{patch}.{preview}");
                let packed = (u64::from(major) << 48)
                    | (u64::from(minor) << 32)
                    | (u64::from(patch) << 16)
                    | u64::from(preview);
                res.set("FileVersion", &version)
                    .set("ProductVersion", &version)
                    .set_version_info(winresource::VersionInfo::FILEVERSION, packed)
                    .set_version_info(winresource::VersionInfo::PRODUCTVERSION, packed);
            }
            if let Err(e) = res.compile() {
                println!("cargo:warning=Could not embed Windows icon: {e}");
            }
        }
    }
}

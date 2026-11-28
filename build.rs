fn main() {
    #[cfg(target_os = "windows")]
    {
        if std::path::Path::new("assets/sen.ico").exists() {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("assets/sen.ico");
            if let Err(e) = res.compile() {
                println!("cargo:warning=Could not embed Windows icon: {e}");
            }
        }
    }
}

fn main() {
    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../assets/icon.ico");
        res.set("ProductName", "AudioSwitch");
        res.set("FileDescription", "AudioSwitch Settings");
        res.set("ProductVersion", env!("CARGO_PKG_VERSION"));
        res.set("FileVersion", env!("CARGO_PKG_VERSION"));
        res.set("LegalCopyright", "MIT OR Apache-2.0");
        res.compile().expect("failed to embed Windows resources");
    }
}

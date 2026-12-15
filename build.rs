fn main() {
    // Windows: the app icon and file details shown in Explorer and the taskbar.
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico").set("FileDescription", "The Squeeze").set("ProductName", "The Squeeze")
            .set("CompanyName", "The Squeeze, a Tang Gang project").set("LegalCopyright", "Tang Gang");
        if let Err(e) = res.compile() { println!("cargo:warning=no icon embedded: {e}"); }
    }
}

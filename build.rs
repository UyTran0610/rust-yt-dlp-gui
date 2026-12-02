//! Nhúng icon + thông tin phiên bản vào file exe trên Windows.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");

    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("ProductName", "Rust yt-dlp GUI");
        res.set("FileDescription", "Rust yt-dlp GUI - trình tải video/audio");
        res.set("CompanyName", "Rust yt-dlp GUI");
        res.set("LegalCopyright", "MIT License");
        res.set("ProductVersion", env!("CARGO_PKG_VERSION"));
        res.set("FileVersion", env!("CARGO_PKG_VERSION"));
        if let Err(e) = res.compile() {
            println!("cargo:warning=không nhúng được resource vào exe: {e}");
        }
    }
}

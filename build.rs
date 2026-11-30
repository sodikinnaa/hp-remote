// Tempel ikon + info versi ke hp-remote.exe (Windows saja).
fn main() {
    println!("cargo:rerun-if-changed=assets/hp-remote.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/hp-remote.ico");
        res.set("FileDescription", "HP Remote");
        res.set("ProductName", "HP Remote");
        res.compile().expect("gagal compile resource Windows");
    }
}

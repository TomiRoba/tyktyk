fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if !std::path::Path::new("assets/icon.ico").exists() {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon.ico");
    res.set("ProductName", "TykTyk");
    res.set("FileDescription", "TykTyk");
    // Machines without a resource compiler still get a working exe, just without the file icon.
    if let Err(e) = res.compile() {
        println!("cargo:warning=exe icon skipped: {e}");
    }
}

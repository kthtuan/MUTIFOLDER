//! Nhúng icon vào file .exe trên Windows (hiện trong Explorer, thanh tác vụ, Task Manager).

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set("FileDescription", "MUTIFOLDER");
        res.set("ProductName", "MUTIFOLDER");
        if let Err(e) = res.compile() {
            println!("cargo:warning=Không nhúng được icon: {e}");
        }
    }
}

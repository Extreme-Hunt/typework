fn main() {
    println!("cargo:rerun-if-changed=assets/typework.ico");
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/typework.ico").set("ProductName", "Typework");
        resource.set("FileDescription", "Typework");
        resource.compile().expect("could not embed the app icon");
    }
}

fn main() {
    if cfg!(target_os = "windows") {
        println!("cargo:rerun-if-changed=../build/icon.ico");
        tauri_winres::WindowsResource::new()
            .set_icon("../build/icon.ico")
            .set("ProductName", "Mando Play Music Native")
            .set("FileDescription", "Mando Play Music Native")
            .compile()
            .expect("Windows app resources");
    }
}

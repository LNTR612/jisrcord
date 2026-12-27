fn main() {
    println!("cargo:rerun-if-env-changed=JISR_REPO");
    println!("cargo:rerun-if-changed=assets/jisr.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new().set_icon("assets/jisr.ico").set("ProductName", "Jisr").set("FileDescription", "Jisr").compile().expect("the icon and version of the program");
}

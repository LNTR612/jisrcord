fn main() {
    println!("cargo:rerun-if-changed=../assets/installer.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new().set_icon("../assets/installer.ico").set("ProductName", "Jisr").set("FileDescription", "Jisr Installer").compile().expect("the icon and version of the program");
}

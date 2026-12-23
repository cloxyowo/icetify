//! Gives icetify.exe its icon, the name Windows shows for it, and the entry point of the equalizer.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/icetify.manifest");
    println!("cargo:rustc-link-arg-bins=/EXPORT:DllGetActivationFactory");
    let mut about = winresource::WindowsResource::new();
    about.set_manifest_file("assets/icetify.manifest").set_icon("assets/icon.ico").set("ProductName", "Icetify").set("FileDescription", "Icetify");
    about.compile().expect("the icon could not be added");
}

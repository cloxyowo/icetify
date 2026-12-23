//! Gives icetify.exe its icon and the name Windows shows for it.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let mut about = winresource::WindowsResource::new();
    about.set_icon("assets/icon.ico").set("ProductName", "Icetify").set("FileDescription", "Icetify");
    about.compile().expect("the icon could not be added");
}

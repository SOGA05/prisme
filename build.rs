fn main() {
    println!("cargo:rerun-if-changed=assets/prisme.ico");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("assets/prisme.ico");
    r.compile().expect("icône");
}

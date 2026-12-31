fn main() {
    println!("cargo:rerun-if-changed=assets/prisme.ico");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("assets/prisme.ico");
    // nom lu dans le Gestionnaire des tâches et dans les propriétés des fichiers
    r.set("FileDescription", "Prisme").set("ProductName", "Prisme").set("CompanyName", "Prisme");
    r.set("LegalCopyright", "Logiciel libre, GPL-3.0 ou ultérieure");
    r.compile().expect("icône");
}

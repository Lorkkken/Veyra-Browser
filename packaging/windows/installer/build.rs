fn main() {
    println!("cargo:rerun-if-env-changed=VEYRA_SETUP_PAYLOAD");
    if let Some(payload) = std::env::var_os("VEYRA_SETUP_PAYLOAD") {
        println!("cargo:rerun-if-changed={}", payload.to_string_lossy());
    }
    let icon = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets/veyra.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon(icon.to_string_lossy().as_ref())
        .set("FileDescription", "Veyra Browser Setup")
        .set("ProductName", "Veyra Browser")
        .set("CompanyName", "Veyra Browser")
        .set("LegalCopyright", "Axiom contributors");
    if let Err(error) = resource.compile() {
        panic!("Не удалось добавить ресурсы установщика: {error}");
    }
}

use std::{fs, path::Path};

#[test]
fn interface_scripts_are_bundled_locally() -> std::io::Result<()> {
    let html = fs::read_to_string("ui/index.html")?;
    for part in html.split("src=\"").skip(1) {
        let Some((source, _)) = part.split_once('"') else {
            continue;
        };
        assert!(!source.contains("://"), "external resource: {source}");
        assert!(
            Path::new("ui").join(source).is_file(),
            "missing resource: {source}"
        );
    }
    Ok(())
}

#[test]
fn packaging_assets_exist() {
    for asset in [
        "assets/veyra.ico",
        "assets/logo.svg",
        "packaging/linux/veyra.desktop",
        "packaging/windows/setup.rs",
        "packaging/windows/installer/Cargo.toml",
        "PRIVACY_AUDIT.md",
    ] {
        assert!(Path::new(asset).is_file(), "missing {asset}");
    }
}

#[cfg(windows)]
#[test]
fn browser_binary_is_a_windows_executable() -> std::io::Result<()> {
    use std::io::Read;
    let mut magic = [0; 2];
    fs::File::open(env!("CARGO_BIN_EXE_Veyra"))?.read_exact(&mut magic)?;
    assert_eq!(&magic, b"MZ");
    Ok(())
}

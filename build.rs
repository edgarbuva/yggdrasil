//! Pone el icono y los datos de versión en el ejecutable de Windows.
use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/brand/icon.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let root = env::var("CARGO_MANIFEST_DIR").unwrap();
    let icon = Path::new(&root).join("assets/brand/icon.ico");
    let icon = icon.to_str().unwrap().replace('\\', "/");
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let part = |name: &str| env::var(format!("CARGO_PKG_VERSION_{name}")).unwrap();
    let numbers = format!("{},{},{},0", part("MAJOR"), part("MINOR"), part("PATCH"));
    // GPUI busca el icono de las ventanas en el recurso 1.
    let resource = format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904b0"
        BEGIN
            VALUE "FileDescription", "Yggdrasil"
            VALUE "FileVersion", "{version}"
            VALUE "OriginalFilename", "yggdrasil.exe"
            VALUE "ProductName", "Yggdrasil"
            VALUE "ProductVersion", "{version}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#
    );
    let file = Path::new(&env::var("OUT_DIR").unwrap()).join("yggdrasil.rc");
    fs::write(&file, resource).unwrap();
    embed_resource::compile(&file, embed_resource::NONE)
        .manifest_optional()
        .unwrap();
}

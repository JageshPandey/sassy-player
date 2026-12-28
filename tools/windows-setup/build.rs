fn main() {
    println!("cargo:rerun-if-env-changed=SASSY_SETUP_ENGINE");
    println!("cargo:rustc-check-cfg=cfg(engine)");
    #[cfg(windows)]
    embed();
}

/// The icon, the version and, for a real setup, the NSIS file that does the work.
#[cfg(windows)]
fn embed() {
    use std::{env, fs, path::PathBuf};

    let here = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let native = here.join("../../apps/desktop/native");
    let path = |file: PathBuf| {
        println!("cargo:rerun-if-changed={}", file.display());
        file.to_string_lossy().replace('\\', "/")
    };
    let icon = path(native.join("icons/icon.ico"));
    let manifest = path(native.join("windows-player.manifest"));
    let engine = match env::var_os("SASSY_SETUP_ENGINE") {
        Some(file) => {
            println!("cargo:rustc-cfg=engine");
            format!("1 RCDATA \"{}\"\n", path(file.into()))
        }
        None => String::new(),
    };
    let version = env!("CARGO_PKG_VERSION");
    let numbers = format!("{},0", version.replace('.', ","));
    let resource = format!(
        r#"
1 ICON "{icon}"
{engine}1 24 "{manifest}"
1 VERSIONINFO
 FILEVERSION {numbers}
 PRODUCTVERSION {numbers}
 FILEOS 0x40004
 FILETYPE 1
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "FileDescription", "Sassy Player setup\0"
            VALUE "ProductName", "Sassy Player\0"
            VALUE "CompanyName", "Jagesh Pandey\0"
            VALUE "LegalCopyright", "Copyright (c) 2026 Jagesh Pandey and earlier contributors. GPL-3.0-only\0"
            VALUE "FileVersion", "{version}\0"
            VALUE "ProductVersion", "{version}\0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
"#
    );
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("setup.rc");
    fs::write(&output, resource).expect("write the setup resources");
    embed_resource::compile_for_everything(output, embed_resource::NONE)
        .manifest_required()
        .expect("embed the setup resources");
    // A setup file runs from the downloads folder. Never load a system library
    // that somebody else put next to it.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
}

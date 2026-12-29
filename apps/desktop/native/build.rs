fn main() {
    #[cfg(windows)]
    {
        embed_windows_resources();
        // The video engine is a very large DLL. Let the window open first; the
        // player loads it in the background (see `engine_library`).
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:libmpv-2.dll");
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
    }
}

#[cfg(windows)]
fn embed_windows_resources() {
    use std::{env, fs, path::PathBuf};

    let project = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("sassyplayer.rc");
    let icon = project.join("icons/icon.ico");
    let manifest = project.join("windows-player.manifest");
    let version = env!("CARGO_PKG_VERSION");
    let numbers = format!(
        "{},{},{},0",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR"),
        env!("CARGO_PKG_VERSION_PATCH")
    );
    println!("cargo:rerun-if-changed={}", icon.display());
    println!("cargo:rerun-if-changed={}", manifest.display());
    // One icon per media type, numbered in the order of the catalog. Keep the
    // first number in sync with `FIRST_FORMAT_ICON` and build-windows.ps1.
    let catalog = project.join("src/media_paths/extensions.rs");
    let formats = project.join("icons/formats");
    println!("cargo:rerun-if-changed={}", catalog.display());
    println!("cargo:rerun-if-changed={}", formats.display());
    let catalog = fs::read_to_string(catalog).expect("the media catalog");
    let list = catalog
        .split_once("SUPPORTED_MEDIA_EXTENSIONS: &[&str] = &[")
        .and_then(|(_, rest)| rest.split_once("];"))
        .expect("the list of media extensions")
        .0;
    let format_icons: String = list
        .split('"')
        .skip(1)
        .step_by(2)
        .enumerate()
        .map(|(index, extension)| {
            let path = formats.join(format!("{extension}.ico"));
            assert!(path.is_file(), "run make-icons.py: no icon for {extension}");
            let path = path.to_string_lossy().replace('\\', "/");
            format!("{} ICON \"{path}\"\n", 101 + index)
        })
        .collect();
    let icon = icon.to_string_lossy().replace('\\', "/");
    let manifest = manifest.to_string_lossy().replace('\\', "/");
    let resource = format!(
        r#"
1 ICON "{icon}"
{format_icons}1 24 "{manifest}"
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
            VALUE "FileDescription", "Sassy Player\0"
            VALUE "ProductName", "Sassy Player\0"
            VALUE "CompanyName", "Jagesh Pandey\0"
            VALUE "LegalCopyright", "Copyright (c) 2026 Jagesh Pandey. GPL-3.0-only. Credits are in NOTICE\0"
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
    fs::write(&output, resource).expect("failed to write Sassy Player Windows resources");
    // GPUI links Common Controls v6 even in the lib test harness. Its
    // activation context must be present before Windows resolves imports.
    embed_resource::compile_for_everything(output, embed_resource::NONE)
        .manifest_required()
        .expect("failed to embed Sassy Player Windows resources");
}

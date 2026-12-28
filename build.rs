//! Puts the icon and the version information into notepadp2.exe, so Windows shows the NotepadP2 icon
//! and the name "NotepadP2" in the taskbar, Explorer, and Task Manager.

fn main() {
    println!("cargo:rerun-if-changed=assets/notepadp2.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        let mut resource = winresource::WindowsResource::new();
        resource
            .set_icon("assets/notepadp2.ico")
            .set_language(0x0409) // English (United States)
            .set("FileDescription", "NotepadP2")
            .set("ProductName", "NotepadP2")
            .set("InternalName", "notepadp2")
            .set("OriginalFilename", "notepadp2.exe");
        if let Err(error) = resource.compile() {
            panic!("Could not add the icon and version information to notepadp2.exe: {error}");
        }
        // Windows loads WinHTTP only at an update check, not at every start. `update::net` loads it
        // from System32 before the first call.
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:winhttp.dll");
        println!("cargo:rustc-link-lib=delayimp");
    }
}

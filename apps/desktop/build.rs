//! Windows: embeds `assets/icon/icon.ico` as icon resource 1, which Explorer, shortcuts and
//! GPUI's window and taskbar icon all use. Other platforms need nothing here.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    {
        use std::{env, fs, path::Path};

        let icon = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/icon/icon.ico");
        println!("cargo:rerun-if-changed={}", icon.display());
        // An absolute path in the script, so the resource compiler's working folder never matters.
        let script = Path::new(&env::var("OUT_DIR").expect("Cargo sets OUT_DIR")).join("app.rc");
        let icon = icon.display().to_string().replace('\\', "\\\\");
        fs::write(&script, format!("1 ICON \"{icon}\"\n")).expect("write app.rc");
        embed_resource::compile(&script, embed_resource::NONE)
            .manifest_optional()
            .expect("compile the Windows icon resource");
    }
}

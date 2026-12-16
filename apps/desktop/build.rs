use std::{fs, path::Path};

fn main() {
    // Tauri puts these files into the program, so without them nothing compiles. `npm run build` in `ui` makes the real ones.
    let page = Path::new("../../ui/dist/index.html");
    if !page.exists() {
        let text = "<!doctype html><body style='background:#131416;color:#EDEEF0;font:14px Segoe UI'>Run npm run build in ui first.";
        let _ = fs::create_dir_all("../../ui/dist").and_then(|_| fs::write(page, text));
    }
    let windows = tauri_build::WindowsAttributes::new().app_manifest(include_str!("manifest.xml"));
    println!("cargo:rerun-if-changed=manifest.xml");
    if let Err(e) =
        tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
    {
        panic!("{e:#}");
    }
}

use std::{env, fs, path::Path};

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
    way_in();
}

/// Tauri's own script that sends commands, and that holds the key for them, but only for the page itself. WebView2 gives the start
/// scripts of a window to its frames too, and there it would hand that key to a web page or a PDF. Made from the files of the Tauri
/// that is built with, so it's never one of another version.
/// Every version that shows a page, a PDF or a drawing in a frame needs this. Take it along when you bring frames to an older branch.
fn way_in() {
    const FROM: &str = "DEP_TAURI_GLOBAL_API_SCRIPT_PATH";
    println!("cargo:rerun-if-env-changed={FROM}");
    let near = env::var(FROM).expect("Tauri says where its scripts are");
    let read = |name| {
        let file = Path::new(&near).with_file_name(name);
        fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()))
    };
    let system = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let text = read("ipc-protocol.js")
        .replace(
            "__RAW_process_ipc_message_fn__",
            &read("process-ipc-message-fn.js"),
        )
        .replace("__TEMPLATE_os_name__", &format!("\"{system}\""))
        .replace(
            "__TEMPLATE_fetch_channel_data_command__",
            "\"plugin:__TAURI_CHANNEL__|fetch\"",
        )
        .replace("__TEMPLATE_invoke_key__", "__INVOKE_KEY__");
    // Another version of Tauri can write it another way. Then it stops here, not in somebody's window.
    assert!(
        text.matches("__INVOKE_KEY__").count() == 1
            && !text.contains("__TEMPLATE_")
            && !text.contains("__RAW_"),
        "Tauri's ipc-protocol.js isn't what build.rs knows"
    );
    let to = Path::new(&env::var("OUT_DIR").expect("OUT_DIR")).join("ipc.js");
    fs::write(to, format!("if (window === window.top) {{\n{text}\n}}\n")).expect("ipc.js");
}

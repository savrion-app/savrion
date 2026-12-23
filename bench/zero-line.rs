//! The zero line on Windows: a window with nothing of Savrion in it, made by the same Tauri, so WebView2 gets the settings that our
//! window gives it. It isn't part of Savrion: speed.sh puts this file in apps/desktop/src/bin only while it builds on a machine of GitHub.
//! `SAVRION_DATA=<folder> METER_SIZE=<width>x<height> METER_HTML=<file>`
#![windows_subsystem = "windows"]

use std::path::Path;
use tauri::webview::Color;
use tauri::{PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

fn main() {
    let said = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is missing"));
    let (data, size, html) = (said("SAVRION_DATA"), said("METER_SIZE"), said("METER_HTML"));
    let (width, height) = size.split_once('x').expect("a size");
    let (width, height): (u32, u32) = (
        width.parse().expect("width"),
        height.parse().expect("height"),
    );
    let page = std::fs::read(html).expect("the page");
    tauri::Builder::default()
        .register_uri_scheme_protocol("zero", move |_, _| {
            tauri::http::Response::builder()
                .header("Content-Type", "text/html; charset=utf-8")
                .body(page.clone())
                .expect("an answer")
        })
        .setup(move |app| {
            let url = WebviewUrl::CustomProtocol("zero://localhost/".parse()?);
            let window = WebviewWindowBuilder::new(app, "main", url)
                .title("Savrion")
                .decorations(false)
                .browser_accelerator_keys(false)
                .background_color(Color(0x13, 0x14, 0x16, 255))
                .visible(false)
                .focused(false)
                .skip_taskbar(true)
                .data_directory(Path::new(&data).join("webview"))
                .build()?;
            window.set_position(PhysicalPosition::new(20, 20))?;
            window.set_size(PhysicalSize::new(width, height))?;
            window.show()?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("the window");
}

//! Only on a test branch, never merged: the real app writes a word at Quit, and says at the next start what is left of it.

use std::sync::mpsc::channel;
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewWindow};

const READY: &str =
    "document.readyState === 'complete' && !!document.getElementById('root')?.childElementCount";
const FOUND: &str =
    "[localStorage.getItem('last-words-1'), localStorage.getItem('last-words-2')].join(' ')";

fn ask(page: &WebviewWindow, code: &str) -> Option<serde_json::Value> {
    let (tx, rx) = channel();
    page.eval_with_callback(code, move |v| {
        let _ = tx.send(v);
    })
    .ok()?;
    serde_json::from_str(&rx.recv_timeout(Duration::from_secs(5)).ok()?).ok()
}

fn until(page: &WebviewWindow, code: &str) -> bool {
    (0..300).any(|_| {
        std::thread::sleep(Duration::from_millis(200));
        ask(page, code) == Some(true.into())
    })
}

pub fn begin(app: &AppHandle) {
    let Ok(word) = std::env::var("LAST_WORD") else {
        return;
    };
    let app = app.clone();
    std::thread::spawn(move || {
        let Some(page) = app.get_webview_window("main") else {
            return eprintln!("last-words no window");
        };
        if !until(&page, READY) {
            return eprintln!("last-words the page isn't there");
        }
        let found = ask(&page, FOUND).unwrap_or_default();
        eprintln!("last-words found {found}");
        // Written when Quit asks the windows whether all is saved, as a message box does it. Twice, because Quit asks twice.
        let code = format!(
            r"(() => {{
              const t = window.__TAURI_INTERNALS__; let n = 0; window.lastWords = false
              const heard = (e) => {{
                n++; if (n === 1) localStorage.setItem('last-words-1', '{word}')
                localStorage.setItem('last-words-2', '{word}:' + n)
                void t.invoke('updates', {{ what: {{ do: 'typed', probe: e.payload, any: false, now: false }} }})
              }}
              t.invoke('plugin:event|listen', {{ event: 'updates-typed', target: {{ kind: 'Window', label: 'main' }}, handler: t.transformCallback(heard) }})
                .then(() => {{ window.lastWords = true }})
              return true
            }})()"
        );
        ask(&page, &code);
        if !until(&page, "window.lastWords === true") {
            return eprintln!("last-words nothing listens");
        }
        // What the page writes at its start is on the disk by then.
        std::thread::sleep(Duration::from_millis(1500));
        eprintln!("last-words quit");
        crate::shell::act(&app, "quit|");
    });
}

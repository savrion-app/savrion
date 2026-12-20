# Linux task browser · private port checklist

**Keep the task browser unavailable on Linux for now.** WebKitGTK can host a separate view. The current desktop manifest has no direct GTK or WebKit binding for constructing that view, and the Linux adapter, permission handlers and native tests do not exist. This checklist changes no dependencies or code.

## Evidence from this copy

- [Cargo.lock](../../Cargo.lock) pins Tauri 2.13.1, tauri-runtime-wry 2.14.0, Wry 0.58.2, gtk 0.19.0, webkit2gtk and webkit2gtk-sys 3.1.0, javascriptcore-rs 2.1.0 and soup3 0.9.0. [Desktop dependencies](../../apps/desktop/Cargo.toml) enable Wry, compression, custom protocol and tray support. A transitive crate in the lock is insufficient for a direct Rust import. Exact-version Rust API docs could not be confirmed. Verify re-exports, feature flags and signatures against the locked source before proposing any manifest change.
- [browser.rs](../../apps/desktop/src/browser.rs) dispatches WebView2 only on Windows. Linux can read an existing `Last` after task lookup, but `run` returns the unsupported error, `home` and `out` do nothing, and `Who` ignores the project. [view.rs](../../apps/desktop/src/browser/view.rs) depends on Windows child handles, profiles and Chromium DevTools calls. [site.rs](../../apps/desktop/src/browser/site.rs) compiles file serving only on Windows or in tests.
- [Tauri’s Linux handle](https://docs.rs/tauri/latest/tauri/webview/struct.PlatformWebview.html#method.inner) refers to the **app** webview. Keep it on Savrion’s trusted UI. Do not load preview content there, in a privileged chat webview or in a related view sharing the app context. Preserve the [browser contract](../../docs/PARTS.md#the-browser-tab-of-a-task).

## First native proof, behind a disabled switch

- [ ] In a disposable Linux VM prepared with [NATIVE.md](NATIVE.md), inspect the build without adding packages. Run from this copy’s root with the locked sources cached.

```bash
pkg-config --modversion gtk+-3.0 webkit2gtk-4.1
cargo tree --offline --locked --target x86_64-unknown-linux-gnu -p savrion -e features -i webkit2gtk
cargo tree --offline --locked --target x86_64-unknown-linux-gnu -p savrion -e features -i gtk
cargo test --locked -p savrion browser::
```

  Shared Rust tests check routing and policy helpers. They do not prove a native view works. If no approved binding exposes the needed constructors and signals, stop here and request a Linux-only binding review. Do not bypass this with unchecked pointers.

- [ ] Create a fresh [ephemeral WebContext](https://webkitgtk.org/reference/webkit2gtk/stable/ctor.WebContext.new_ephemeral.html) per test task and a [new view in that context](https://webkitgtk.org/reference/webkit2gtk/stable/ctor.WebView.new_with_context.html). No app scripts, Tauri IPC, custom app schemes or shared user content manager. Verify [sandbox status](https://webkitgtk.org/reference/webkit2gtk/stable/method.WebContext.get_sandbox_enabled.html) before loading. Fail closed if absent. [Changing sandbox mode late can be fatal](https://webkitgtk.org/reference/webkit2gtk/stable/method.WebContext.set_sandbox_enabled.html). Ephemeral storage alone provides no network restriction.
- [ ] On the GTK main thread, test [GTK overlay placement](https://docs.gtk.org/gtk3/class.Overlay.html) in the [Tauri host](https://docs.rs/tauri/latest/tauri/webview/struct.WebviewWindow.html#method.gtk_window) on X11 and Wayland. Verify scale, clipping, focus and hiding during menus and dialogs. A hidden layer must receive no pointer or keyboard input.
- [ ] Start with a synthetic loopback server and blocked outbound networking. Install handlers **before loading**. Check the initial URL, [navigation, redirects, new windows and responses](https://webkitgtk.org/reference/webkit2gtk/stable/signal.WebView.decide-policy.html). Explicitly reject unresolved decisions because WebKit defaults to allowing them. Reuse `site::is_local` and reject all `site::is_any_file` hosts until file serving exists. Exclude app origins, credentials, file and custom schemes. Check subresources separately. Navigation filtering cannot prevent external requests.
- [ ] Deny [permissions](https://webkitgtk.org/reference/webkit2gtk/stable/signal.WebView.permission-request.html), popups, TLS exceptions, [downloads](https://webkitgtk.org/reference/webkit2gtk/stable/signal.WebContext.download-started.html), [file pickers](https://webkitgtk.org/reference/webkit2gtk/stable/signal.WebView.run-file-chooser.html), [authentication](https://webkitgtk.org/reference/webkit2gtk/stable/signal.WebView.authenticate.html) and [script dialogs](https://webkitgtk.org/reference/webkit2gtk/stable/signal.WebView.script-dialog.html) in this proof. WebKit defaults can show native dialogs. Do not open an external browser.
- [ ] Show the fixture only on a private virtual display, with a temporary profile, `SAVRION_DATA`, `SAVRION_POS=-6000,60` and `--fake`. Prove two tasks on the same origin cannot read each other’s cookies or storage. Verify no app commands, event listeners or picture protocol are reachable. Close, detach, reload and [crash](https://webkitgtk.org/reference/webkit2gtk/stable/signal.WebView.web-process-terminated.html) during a pending load. Discard stale callbacks and deliver one reply per request to the owning connection.

## Before parity or packaging

- [ ] Implement project-scoped profiles from authoritative task ownership, clear-data semantics, per-task file origins and [context-scoped file serving](https://webkitgtk.org/reference/webkit2gtk/stable/method.WebContext.register_uri_scheme.html). Preserve folder boundaries, hidden-file, link, type and range checks. Avoid opening a filesystem URL or a listening file server.
- [ ] Port [agent actions](../../apps/desktop/src/browser/agent.rs) with existing consent, request IDs, `Use`/`Rest` and disconnect rules. Verify [named-world evaluation](https://webkitgtk.org/reference/webkit2gtk/stable/method.WebView.evaluate_javascript.html) requires WebKitGTK 2.40+ and matching binding features. Check [snapshots](https://webkitgtk.org/reference/webkit2gtk/stable/method.WebView.get_snapshot.html), redaction, pointing, press/release, console errors, hidden-page expiry, restore and file/line matching. Reject unsupported actions explicitly.
- [ ] Verify desktop integration with the packaged engine, release dependencies and notices. Windows WebView2 automation and demo UI tests cannot cover this. No Linux build, browser launch or native validation was performed for this checklist.

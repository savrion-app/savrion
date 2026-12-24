//! Drawing the page where no graphics card can do it. WebKit then has its processor play the graphics card and shares every
//! picture with the window, which takes far more memory and processor time than when it simply paints. So there it paints.
//! Everything that isn't known counts as a card: then all stays as WebKit does it by itself.

use std::ffi::OsString;
use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd;
use std::path::Path;
use std::sync::LazyLock;
use tauri::WebviewWindow;
use webkit2gtk::{HardwareAccelerationPolicy, SettingsExt, WebViewExt};

/// How somebody tells WebKit to draw. Whoever set one of these, to whatever, has chosen.
const CHOSEN: [&str; 4] = [
    "WEBKIT_DISABLE_DMABUF_RENDERER",
    "WEBKIT_DMABUF_RENDERER_FORCE_SHM",
    "WEBKIT_DISABLE_COMPOSITING_MODE",
    "WEBKIT_FORCE_COMPOSITING_MODE",
];
/// Cards that work without a file in /dev/dri: NVIDIA's own driver, Windows below WSL, and those of ARM and Qualcomm.
const OTHERS: [&str; 4] = ["nvidiactl", "dxg", "mali0", "kgsl-3d0"];

static PAINTS: LazyLock<bool> =
    LazyLock::new(|| paints(Path::new("/dev"), |name| std::env::var_os(name), draws));

/// Only for this window. A variable would reach the agents, the terminals and every program started from them too.
pub fn ready(window: &WebviewWindow) {
    if !*PAINTS {
        return;
    }
    let _ = window.with_webview(|v| {
        if let Some(settings) = WebViewExt::settings(&v.inner()) {
            settings.set_hardware_acceleration_policy(HardwareAccelerationPolicy::Never);
        }
    });
}

fn paints(
    dev: &Path,
    var: impl Fn(&str) -> Option<OsString>,
    draws: impl Fn(&File) -> bool,
) -> bool {
    if CHOSEN.iter().any(|name| var(name).is_some()) {
        return false;
    }
    let says = |name, any: &[&str]| {
        var(name).is_some_and(|v| any.iter().any(|x| v.eq_ignore_ascii_case(x)))
    };
    // The names under which Mesa draws with the processor.
    let slow = ["llvmpipe", "softpipe", "swrast"];
    if says("LIBGL_ALWAYS_SOFTWARE", &["1", "true", "yes", "y", "t"])
        || says("GALLIUM_DRIVER", &slow)
        || says("MESA_LOADER_DRIVER_OVERRIDE", &slow)
    {
        return true;
    }
    if OTHERS.iter().any(|name| dev.join(name).exists()) {
        return false;
    }
    let files = match std::fs::read_dir(dev.join("dri")) {
        Ok(files) => files,
        Err(why) => return why.kind() == std::io::ErrorKind::NotFound,
    };
    !files
        .flatten()
        .filter(|f| f.file_name().to_string_lossy().starts_with("renderD"))
        .any(|f| {
            // The same way as Mesa opens it. What it can't open, it can't draw with.
            OpenOptions::new()
                .read(true)
                .write(true)
                .open(f.path())
                .is_ok_and(|f| draws(&f))
        })
}

/// `struct drm_version` of the kernel (drm.h), of which only the name of the driver is asked.
#[repr(C)]
struct Version {
    numbers: [libc::c_int; 3],
    name_len: usize,
    name: *mut u8,
    date_len: usize,
    date: *mut u8,
    about_len: usize,
    about: *mut u8,
}
/// `struct drm_virtgpu_getparam` (virtgpu_drm.h).
#[repr(C)]
struct Param {
    param: u64,
    value: u64,
}
const VIRTGPU_PARAM_3D_FEATURES: u64 = 1;

/// The number of a question to a graphics driver that is read and written: `_IOWR('d', nr, T)`.
const fn asks<T>(nr: u32) -> u32 {
    (3 << 30) | ((size_of::<T>() as u32) << 16) | ((b'd' as u32) << 8) | nr
}

/// Whether something draws behind this file. The card of a virtual machine can be there without it, and the kernel has one for tests.
fn draws(card: &File) -> bool {
    let mut name = [0u8; 32];
    let mut v = Version {
        numbers: [0; 3],
        name_len: name.len(),
        name: name.as_mut_ptr(),
        date_len: 0,
        date: std::ptr::null_mut(),
        about_len: 0,
        about: std::ptr::null_mut(),
    };
    // SAFETY: `v` has the layout of the kernel and `name` is as long as it says. Any other file only gives an error.
    if unsafe { libc::ioctl(card.as_raw_fd(), asks::<Version>(0) as _, &raw mut v) } != 0 {
        return true;
    }
    match &name[..v.name_len.min(name.len())] {
        b"vgem" | b"vkms" => false,
        b"virtio_gpu" => {
            let mut has: libc::c_int = 0;
            let mut p = Param {
                param: VIRTGPU_PARAM_3D_FEATURES,
                value: &raw mut has as u64,
            };
            // SAFETY: the kernel writes one int to `has`, which outlives the call.
            let asked =
                unsafe { libc::ioctl(card.as_raw_fd(), asks::<Param>(0x43) as _, &raw mut p) };
            asked != 0 || has != 0
        }
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn none(_: &str) -> Option<OsString> {
        None
    }
    fn dev(files: &[&str]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for f in files {
            let f = d.path().join(f);
            fs::create_dir_all(f.parent().unwrap()).unwrap();
            fs::write(f, "").unwrap();
        }
        d
    }

    #[test]
    fn paints_only_without_a_card() {
        for (files, expected) in [
            (&[][..], true),
            (&["dri/card0"], true), // a screen, but nothing that draws
            (&["dri/card0", "dri/renderD128"], false),
            (&["nvidiactl"], false),
            (&["dxg"], false),
        ] {
            assert_eq!(
                paints(dev(files).path(), none, |_| true),
                expected,
                "{files:?}"
            );
        }
        // There, but nothing behind it.
        assert!(paints(dev(&["dri/renderD128"]).path(), none, |_| false));
    }

    #[test]
    fn one_of_two_cards_is_enough() {
        let d = dev(&["dri/renderD128", "dri/renderD129"]);
        fs::write(d.path().join("dri/renderD129"), "x").unwrap();
        assert!(!paints(d.path(), none, |f| f.metadata().unwrap().len() > 0));
    }

    #[test]
    fn what_somebody_chose_stays() {
        for name in CHOSEN {
            for value in ["1", "0", ""] {
                let var = |n: &str| (n == name).then(|| value.into());
                assert!(!paints(dev(&[]).path(), var, |_| true), "{name}={value}");
            }
        }
    }

    #[test]
    fn a_card_that_is_told_to_rest() {
        let d = dev(&["dri/renderD128", "nvidiactl"]);
        for (name, value, expected) in [
            ("LIBGL_ALWAYS_SOFTWARE", "1", true),
            ("LIBGL_ALWAYS_SOFTWARE", "true", true),
            ("LIBGL_ALWAYS_SOFTWARE", "0", false),
            ("GALLIUM_DRIVER", "llvmpipe", true),
            ("GALLIUM_DRIVER", "radeonsi", false),
        ] {
            let var = |n: &str| (n == name).then(|| value.into());
            assert_eq!(paints(d.path(), var, |_| true), expected, "{name}={value}");
        }
    }

    /// An ordinary file is no graphics driver, so its answer is an error, and what isn't known counts as a card.
    #[test]
    fn a_file_that_gives_no_answer_counts_as_a_card() {
        assert!(draws(&File::open("/dev/null").unwrap()));
        #[cfg(target_pointer_width = "64")]
        assert_eq!(
            (asks::<Version>(0), asks::<Param>(0x43)),
            (0xC040_6400, 0xC010_6443)
        );
    }

    #[test]
    fn the_question_costs_next_to_nothing() {
        let t = std::time::Instant::now();
        let now = paints(Path::new("/dev"), |n| std::env::var_os(n), draws);
        let took = t.elapsed();
        println!("paints: {now}, found out in {took:?}");
        assert!(took.as_millis() < 100, "{took:?}");
    }
}

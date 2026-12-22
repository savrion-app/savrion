//! See lib.rs. Apart from it, so that the tests don't need the C++ of the recogniser.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    dictation::run();
}

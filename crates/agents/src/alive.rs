//! Whether a program still runs. For the hook of Codex: Codex ends it when it gives a step up, and says nothing about it.

#[cfg(windows)]
pub use windows::Alive;

#[cfg(windows)]
mod windows {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };

    /// Held open, so Windows can't give its number to another program in the meantime.
    pub struct Alive(HANDLE);

    // SAFETY: a handle of a program may be used from any thread.
    unsafe impl Send for Alive {}

    impl Alive {
        pub fn of(program: u32) -> Option<Alive> {
            // SAFETY: a plain call. `Alive` closes the handle.
            let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, program) };
            (!process.is_null()).then_some(Alive(process))
        }

        /// Waits until it has ended.
        pub fn wait(&self) {
            // SAFETY: the handle is open as long as this lives.
            unsafe { WaitForSingleObject(self.0, u32::MAX) };
        }

        pub fn ended(&self) -> bool {
            // SAFETY: the handle is open as long as this lives.
            unsafe { WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0 }
        }
    }

    impl Drop for Alive {
        fn drop(&mut self) {
            // SAFETY: it's ours, and closed once.
            unsafe { CloseHandle(self.0) };
        }
    }
}

/// Elsewhere nobody can tell yet. Then a question goes away at the end of the turn.
#[cfg(not(windows))]
pub struct Alive;

#[cfg(not(windows))]
impl Alive {
    pub fn of(_: u32) -> Option<Alive> {
        None
    }
    pub fn wait(&self) {}
    pub fn ended(&self) -> bool {
        false
    }
}

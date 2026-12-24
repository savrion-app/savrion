//! For tests: a pipe that has the name of a file. Nothing ever writes in it.

use std::path::Path;
use std::time::Duration;

pub fn make(path: &Path) {
    let name = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
}

/// Red instead of endless when it waits.
pub fn in_time<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let (done, ends) = std::sync::mpsc::channel();
    std::thread::spawn(move || drop(done.send(work())));
    ends.recv_timeout(Duration::from_secs(20))
        .expect("it waits for a pipe")
}

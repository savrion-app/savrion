//! One decision to quit at a time, for the tray, the menu, the Dock, the last window and an update.

use std::sync::atomic::{AtomicBool, Ordering};

// A second request while the first is waiting must not show a second prompt
// or let a timeout bypass the user's choice. Cancel opens the gate again.
#[derive(Default)]
pub struct Pending(AtomicBool, tokio::sync::Notify);
pub static QUITTING: Pending = Pending(AtomicBool::new(false), tokio::sync::Notify::const_new());

pub struct Claim<'a>(&'a Pending);

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

impl Pending {
    pub fn claim(&self) -> Option<Claim<'_>> {
        self.begin().then(|| Claim(self))
    }

    pub fn begin(&self) -> bool {
        !self.0.swap(true, Ordering::SeqCst)
    }

    pub fn taken(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    pub fn cancel(&self) {
        self.0.store(false, Ordering::SeqCst);
        self.1.notify_waiters();
    }

    pub async fn wait(&self) {
        loop {
            // Register before reading the flag so cancellation cannot be missed.
            let cancelled = self.1.notified();
            if !self.0.load(Ordering::SeqCst) {
                return;
            }
            cancelled.await;
        }
    }
}

#[test]
fn update_and_quit_share_one_decision() {
    let guard = Pending::default();
    let update = guard.claim().unwrap();
    assert!(!guard.begin());
    assert!(guard.claim().is_none());
    assert!(!guard.begin());
    drop(update);
    assert!(guard.begin());
    assert!(guard.claim().is_none());
}

#[test]
fn quit_blocks_reconnect_until_cancelled() {
    use std::task::{Context, Waker};
    let mut cx = Context::from_waker(Waker::noop());
    let quit = Pending::default();
    assert!(
        std::pin::pin!(quit.wait())
            .as_mut()
            .poll(&mut cx)
            .is_ready()
    );
    assert!(quit.begin());
    let mut reconnect = std::pin::pin!(quit.wait());
    assert!(reconnect.as_mut().poll(&mut cx).is_pending());
    quit.cancel();
    assert!(reconnect.as_mut().poll(&mut cx).is_ready());
}

#[test]
fn repeated_quit_waits_for_the_first_choice() {
    let quit = Pending::default();
    assert!(quit.begin());
    assert!(!quit.begin());
    quit.cancel();
    assert!(quit.begin());
    assert!(!quit.begin());
}

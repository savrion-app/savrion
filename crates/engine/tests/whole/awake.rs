//! Keeping the computer awake, only while there is work, and always letting go. Windows says itself what it does.

#![cfg(windows)]

use crate::autos::{Desk, plan, set};
use crate::window::*;
use protocol::*;

impl Window {
    async fn awake(&mut self, call: Call) -> Awake {
        match self.ask(call).await {
            Ok(Reply::Awake { awake }) => awake,
            other => panic!("{other:?}"),
        }
    }

    async fn is_now(&mut self, now: bool) {
        for _ in 0..100 {
            if self.awake(Call::AwakeRead {}).await.now == now {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        panic!("awake isn't {now}")
    }
}

/// Something of this computer keeps it awake now. Another program can do that too.
#[cfg(windows)]
fn windows_stays() -> bool {
    use windows_sys::Win32::System::Power::{CallNtPowerInformation, SystemExecutionState};
    let mut state = 0u32;
    // SAFETY: the system writes four bytes in a number of four bytes.
    unsafe {
        CallNtPowerInformation(
            SystemExecutionState,
            std::ptr::null(),
            0,
            (&raw mut state).cast(),
            4,
        )
    };
    state & 1 != 0
}

#[cfg(windows)]
#[tokio::test]
async fn it_stays_awake_while_an_agent_works_and_always_lets_go() {
    let mut d = Desk::new("2026-12-14T06:00:00Z");
    let power = d.file().with_extension("power");
    std::fs::write(&power, "power").unwrap();
    let start = |d: &Desk| {
        let mut c = d.p.command("50", &["--fake"]);
        Engine(
            c.env("SAVRION_FAKE_CLOCK", d.file())
                .env("SAVRION_FAKE_POWER", &power)
                .spawn()
                .unwrap(),
        )
    };
    let engine = start(&d);
    let mut w = d.p.window().await;
    let project = w.add_project(&d.p.project()).await;
    let before = windows_stays();
    let off = w.awake(Call::AwakeRead {}).await;
    assert_eq!(
        (off.on, off.battery, off.now, off.cannot),
        (false, false, false, false)
    );

    // An automation that starts in an hour doesn't count, and in ten minutes it does.
    let daily = Starts::Time {
        every: Every::Day { at: 8 * 60 },
    };
    let id = w.auto(set(None, plan(&project, daily), true)).await.id;
    w.awake(Call::AwakeSet {
        on: true,
        battery: false,
    })
    .await;
    w.is_now(false).await;
    d.clock("2026-12-14T06:51:00Z");
    w.is_now(true).await;
    assert!(windows_stays());
    // On the battery only when the user wants that.
    std::fs::write(&power, "battery").unwrap();
    w.is_now(false).await;
    assert!(before || !windows_stays(), "it let go");
    w.awake(Call::AwakeSet {
        on: true,
        battery: true,
    })
    .await;
    w.is_now(true).await;

    // It works, then it waits for the user: that can take all night.
    d.clock("2026-12-14T07:00:01Z");
    let task = w.its_task(&id).await;
    w.until("the question", |w| w.task(&task).question.is_some())
        .await;
    w.is_now(false).await;
    w.allow_all(&task, TaskState::Ready).await;
    w.over(&id, 1).await;
    w.is_now(false).await;

    // After a crash Windows lets go by itself, and the choice is still there.
    d.clock("2026-12-15T06:55:00Z");
    w.is_now(true).await;
    drop(engine);
    assert!(before || !windows_stays(), "a crash lets go");
    let _engine = start(&d);
    let mut w = d.p.window().await;
    w.is_now(true).await;
    w.awake(Call::AwakeSet {
        on: false,
        battery: true,
    })
    .await;
    w.is_now(false).await;
}

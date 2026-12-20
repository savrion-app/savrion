//! `savrion-engine --stop`, for setup. It asks the engine like a window does, with the same secret.

use crate::{frame, place};
use protocol::*;
use std::fs::{self, File};
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::time::{sleep, timeout};

/// Ok: no engine runs anymore. Err: why it goes on, in words for the user.
pub fn stop(data: &Path) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    runtime.block_on(async {
        let began = Instant::now();
        let mut agreed = false;
        while runs(data) {
            if !agreed {
                // Nothing listens yet while the engine starts, so a connection that fails is tried again.
                match timeout(Duration::from_secs(5), ask(data)).await {
                    Ok(Some(Ok(()))) => agreed = true,
                    Ok(Some(Err(p))) => return Err(p.text),
                    _ => {}
                }
            }
            if began.elapsed() > Duration::from_secs(20) {
                return Err("Savrion's engine doesn't answer.".into());
            }
            sleep(Duration::from_millis(50)).await;
        }
        Ok(())
    })
}

/// An engine holds this lock as long as it lives.
fn runs(data: &Path) -> bool {
    File::open(data.join("engine.lock")).is_ok_and(|f| f.try_lock().is_err())
}

/// None: there was no answer.
async fn ask(data: &Path) -> Option<Result<(), Problem>> {
    let address = fs::read_to_string(place::address(data)).ok()?;
    let (name, secret) = address.trim().split_once('\n')?;
    #[cfg(windows)]
    let mut pipe = tokio::net::windows::named_pipe::ClientOptions::new()
        .open(name)
        .ok()?;
    #[cfg(unix)]
    place::local_socket(data, name).ok()?;
    #[cfg(unix)]
    let mut pipe = tokio::net::UnixStream::connect(name).await.ok()?;
    let calls = [
        Call::Hello {
            v: VERSION,
            secret: secret.trim().into(),
        },
        Call::EngineStop {},
    ];
    for (i, call) in calls.into_iter().enumerate() {
        let id = i as u64 + 1;
        frame::write(&mut pipe, &serde_json::to_vec(&Request { id, call }).ok()?)
            .await
            .ok()?;
        loop {
            let json = frame::read(&mut pipe).await.ok()?;
            match serde_json::from_slice(&json) {
                Ok(Push::Reply {
                    id: of,
                    result: Outcome::Err(p),
                }) if of == id => return Some(Err(p)),
                Ok(Push::Reply { id: of, .. }) if of == id => break,
                _ => {}
            }
        }
    }
    Some(Ok(()))
}

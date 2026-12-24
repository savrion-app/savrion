//! What an update would disturb now. `engine.stop` has the last word on what works: this is only to say it, and to wait for a
//! better moment.

use crate::engine::Engine;
use protocol::*;

/// An automation that starts within this time has to find Savrion there.
const SOON: u64 = 5 * 60_000;

pub fn calm(e: &Engine) -> Calm {
    let mut calm = e.hub.calm();
    for task in [e.terms.working().map(|(t, _)| t), e.connect.is_making()]
        .into_iter()
        .flatten()
    {
        if let Some(t) = e.hub.task(&task)
            && !calm.works.contains(&t.title)
        {
            calm.works.push(t.title);
        }
    }
    calm.runs = crate::task::programs::names(&e.serving);
    calm.soon = e.auto.before(&crate::time::after(SOON));
    calm
}

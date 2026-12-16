//! The test agent uses the page in the browser tab: `page: {"do":"read"}`, and more after each other with `page: ` again.
//! It says what it heard.

use super::*;
use crate::page::{self, Page, Waits};

impl Fake {
    pub(super) async fn pages(&mut self, all: &str) -> Result<(), Halt> {
        let mut page = std::mem::replace(&mut self.page, Page::new(None));
        let done = self.use_pages(&mut page, all).await;
        page.stop();
        self.page = page;
        done
    }

    async fn use_pages(&mut self, page: &mut Page, all: &str) -> Result<(), Halt> {
        for one in all.split("page: ") {
            let input: serde_json::Value = serde_json::from_str(one.trim()).unwrap_or_default();
            let (step, place) = page.step(new_id(), &input);
            let ask = new_id();
            self.send(Out::Step {
                ask: ask.clone(),
                helper: None,
                step: step.clone(),
                place,
                also: vec![],
            });
            let no = |step, why| Body::StepDone {
                step,
                ok: false,
                ms: 0,
                output: Some(why),
                full: None,
                code: None,
            };
            if let In::Deny { why, .. } = self.answer(ask).await? {
                self.body(no(step, why));
                continue;
            }
            let what = match page::read(&input) {
                Ok(what) => what,
                Err(why) => {
                    self.body(no(step, why.into()));
                    continue;
                }
            };
            self.body(Body::StepStarted { step: step.clone() });
            let begun = Instant::now();
            self.running = Some((step.clone(), begun));
            let asked = page.ask(Waits::Codex(serde_json::Value::Null), &step, what);
            self.send(asked);
            let words = loop {
                let Some(got) = self.heard(None).await else {
                    continue;
                };
                if let Some(In::Page { id, said }) = self.take(got)?
                    && let Some((_, words)) = page.said(&id, &said)
                {
                    break words;
                }
            };
            self.running = None;
            let (ok, ms) = (words.ok, begun.elapsed().as_millis() as u64);
            self.body(Body::StepDone {
                step,
                ok,
                ms,
                output: Some(words.text.clone()),
                full: None,
                code: None,
            });
            let picture = words.picture.map_or(String::new(), |p| {
                format!(" and a picture of {} signs", p.len())
            });
            self.say(&format!("{}{picture}", words.text)).await?;
        }
        Ok(())
    }
}

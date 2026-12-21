//! The test agent uses the page in the browser tab: `page: {"do":"read"}`, and more after each other with `page: ` again.
//! It says what it heard. `make: {"prompt":"a fox"}` makes a picture and `make: {"text":"Hello"}` speaks, the same way.

use super::*;
use crate::makes;
use crate::page::{self, Page, Waits};

impl Fake {
    pub(super) async fn pages(&mut self, all: &str) -> Result<(), Halt> {
        let mut page = std::mem::replace(&mut self.page, Page::default());
        let done = self.use_pages(&mut page, all).await;
        page.stop();
        self.page = page;
        done
    }

    async fn use_pages(&mut self, page: &mut Page, all: &str) -> Result<(), Halt> {
        for one in all.split("page: ") {
            let input: serde_json::Value = serde_json::from_str(one.trim()).unwrap_or_default();
            let name = match (
                input["prompt"].is_string(),
                input["text"].is_string() && input["do"].is_null(),
            ) {
                (true, _) => makes::PICTURE,
                (_, true) => makes::SPEECH,
                _ => page::NAME,
            };
            if !page.has(name) {
                self.say(&format!("There is no {name} here.")).await?;
                continue;
            }
            let (step, place) = page.step(new_id(), name, &input);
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
            let what = match page.read(name, &input) {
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
                let words = match self.take(got)? {
                    Some(In::Page { id, said }) => page.said(&id, &said),
                    Some(In::Made { id, said }) => page.made(&id, &said),
                    _ => None,
                };
                if let Some((_, words)) = words {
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

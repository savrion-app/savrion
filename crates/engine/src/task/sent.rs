//! A message that comes again with the number that it had before (`send` in `task.send`): it's never sent twice.

use super::*;

/// A clock can be put back a little between two messages.
const CLOCK: u64 = 10 * 60_000;

impl Worker {
    /// What came of the message with this number before. None: no number, or it wasn't here yet. The worker takes one call
    /// after the other, so two of them can't pass here together.
    pub(super) fn sent_before(
        &mut self,
        send: Option<&Id>,
        text: &str,
        files: &[String],
    ) -> Option<Result<Reply, Problem>> {
        let id = send?;
        let made = time::made(id)?;
        let there = |same: bool, w: &Self| match same {
            true => Ok(Reply::Task {
                task: w.task.clone(),
            }),
            false => Err(problem(
                "This message was already sent, with other words. Savrion sent nothing new. Send these words as a new \
                 message.",
                None,
            )),
        };
        let waits = self.task.queue.iter().find(|q| q.id == *id);
        if let Some((said, with)) = waits.map(|q| (q.text.clone(), q.files.clone())) {
            let same = self.same(&said, &with, text, files);
            if same && self.lies_still(id) {
                self.auto.insert(id.clone());
                self.next();
            }
            return Some(there(same, self));
        }
        if self.extra.gone.contains(id) {
            return Some(Err(problem(
                "You took this message back, so Savrion didn't send it again.",
                None,
            )));
        }
        match self.in_chat(id, made) {
            Ok(None) => None,
            // The agent of this version never got it.
            Ok(Some((Body::User { .. }, true))) => Some(Err(problem(
                "This message is in an earlier version of this chat, so the agent didn't get it here. Send it as a new message.",
                None,
            ))),
            Ok(Some((
                Body::User {
                    text: said,
                    files: with,
                    ..
                },
                false,
            ))) => {
                let same = self.same(&said, &with, text, files);
                Some(there(same, self))
            }
            Ok(Some(_)) => Some(Err(problem(
                "The agent never read this message, and its words went back to the message box. Savrion didn't send it again.",
                None,
            ))),
            // It could be there, so it isn't sent.
            Err(p) => Some(Err(p)),
        }
    }

    /// Savrion was cut off after it saved this message and before it did anything with it, so it waits and nothing would send
    /// it. The window asks for it again, so it goes. Not when the agent could have it already.
    fn lies_still(&self, id: &Id) -> bool {
        let waits = |q: &Queued| q.id == *id && q.until.is_none() && q.schedule.is_none();
        !busy(self.task.state)
            && self.task.state != TaskState::Failed
            && self.extra.interrupted_chat.is_none()
            && self.task.queue.iter().any(waits)
            && !self.auto.contains(id)
            && !self.held.contains(id)
            && !self.sent.contains(id)
            && !self.recalled.contains(id)
            && !self.edits.contains_key(id)
            && !self.extra.removing.contains(id)
    }

    /// The same words and files. After a restart the list and the chat have them without the values of `.env` files.
    fn same(&mut self, said: &str, with: &[String], text: &str, files: &[String]) -> bool {
        if said == text && with == files {
            return true;
        }
        let _ = self.prepare_masks();
        let hidden = |t: &str| self.e.store.hidden(&self.task.chat, t);
        let one = |a: &str, b: &str| a == b || hidden(a) == hidden(b);
        one(said, text)
            && with.len() == files.len()
            && with.iter().zip(files).all(|(a, b)| one(a, b))
    }

    /// The message as it was read or given back. True: it's only in what the user went back from. From the newest line on, and
    /// never further than when its number was made. So first one line: when that is older already, nothing more is read.
    fn in_chat(&self, id: &Id, made: u64) -> Result<Option<(Body, bool)>, Problem> {
        let kept = self.task.kept.iter().rev().map(|k| (&k.id, true));
        for (chat, kept) in std::iter::once((&self.task.chat, false)).chain(kept) {
            let (mut before, mut lines) = (None, 1);
            loop {
                let (events, more) = match self.e.store.read(chat, before, lines) {
                    Ok(page) => page,
                    // The agent of this version never got what is in there, so nothing can go twice.
                    Err(_) if kept => break,
                    Err(p) => return Err(disk(p)),
                };
                let hit = events.iter().rev().find(|e| {
                    matches!(&e.body, Body::User { id: i, .. } | Body::Unsent { id: i, .. } if i == id)
                });
                if let Some(e) = hit {
                    return Ok(Some((e.body.clone(), kept)));
                }
                let Some(first) = events.first() else { break };
                let older = time::millis(&first.at).is_some_and(|at| at + CLOCK < made);
                if !more || older {
                    break;
                }
                (before, lines) = (Some(first.seq), 100);
            }
        }
        Ok(None)
    }
}

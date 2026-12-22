//! A scheduled first message is a draft with a separate, one-use delivery decision.
//! No real adapter currently binds a stable account to a later session.
use super::*;
use sha2::{Digest, Sha256};

pub(super) fn review() -> Problem {
    problem("Review the scheduled message or remove it first.", None)
}

fn unavailable() -> Problem {
    problem(
        "The scheduled destination changed or is unavailable. Check it before sending.",
        None,
    )
}

#[cfg(unix)]
fn folder_id(folder: &std::fs::File) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let m = folder.metadata().ok()?;
    Some((m.dev(), m.ino()))
}

#[cfg(windows)]
fn folder_id(folder: &std::fs::File) -> Option<(u64, u64)> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, GetFileInformationByHandle,
    };
    let mut info = std::mem::MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::uninit();
    // The open folder outlives the call. Only read the structure after success.
    let info = unsafe {
        if GetFileInformationByHandle(folder.as_raw_handle(), info.as_mut_ptr()) == 0 {
            return None;
        }
        info.assume_init()
    };
    Some((
        u64::from(info.dwVolumeSerialNumber),
        (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
    ))
}

fn automatic(e: &Engine, t: &Task, q: &Queued) -> bool {
    e.fake
        && t.agent == AgentKind::Fake
        && t.account.is_empty()
        && q.files.is_empty()
        && crate::setup::saved(&e.data, &t.project)
            .is_none_or(|setup| setup.list == SetupList::default())
}

fn after_plan(t: &Task, x: &Extra) -> Option<Setting> {
    (t.setting == Setting::PlanFirst).then(|| allowed::after_plan(x))
}

// A fresh nonce invalidates older confirmation dialogs, even if an edit is undone.
fn revision(e: &Engine, t: &Task, x: &Extra, nonce: &str) -> Result<String, Problem> {
    let q = t.queue.first().ok_or_else(review)?;
    let s = q.schedule.as_ref().ok_or_else(review)?;
    // The digest below binds both inputs. Also check the value shown to the user.
    if s.after_plan != after_plan(t, x) {
        return Err(review());
    }
    if let Some(p) = e.own.refuse(t.agent) {
        return Err(p);
    }
    if t.agent == AgentKind::Fake && !e.fake {
        return Err(unavailable());
    }
    e.accounts.find(t.agent, &t.account)?;
    crate::subagents::check_model(
        e.fake,
        t.agent,
        Some(&t.account),
        t.subagent_model.as_deref(),
    )?;
    // Keep existing confirmations valid when no helper model was selected.
    let models = match &t.subagent_model {
        None => serde_json::json!(t.model),
        Some(helper) => serde_json::json!([t.model, helper]),
    };
    // The same for a task that begins at the usual branch.
    let works = match &t.from {
        None => serde_json::json!(t.works),
        Some(from) => serde_json::json!([t.works, from]),
    };
    let folder = if t.works == WorksIn::Alone {
        None
    } else {
        let p = e.hub.project(&t.project).ok_or_else(unavailable)?;
        let dir = crate::dir::open(Path::new(&p.folder), "").ok_or_else(unavailable)?;
        Some((p.folder, folder_id(&dir).ok_or_else(unavailable)?))
    };
    let bytes = serde_json::to_vec(&(
        (
            "schedule-v1",
            &t.id,
            &t.chat,
            &q.id,
            &q.text,
            &q.files,
            q.when,
            s.at,
        ),
        (
            &t.project,
            folder,
            works,
            t.agent,
            &t.account,
            models,
            t.effort,
            t.setting,
            x.before_plan,
        ),
        (
            e.accounts.stamp(t.agent, &t.account),
            e.plugins.stamp(&t.project),
            e.allowed.all(),
            crate::setup::saved(&e.data, &t.project).unwrap_or_default(),
        ),
    ))
    .map_err(disk)?;
    let digest: String = Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok(format!("{nonce}.{digest}"))
}

#[cfg(test)]
#[tokio::test]
async fn scheduled_review_recovers_when_the_destination_returns() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut w, _orders, _says) = super::tests::worker(tmp.path());
    w.task.state = TaskState::Answered;
    w.extra.turn = 0;
    let q = message("test".into(), vec![], When::AfterStep).unwrap();
    let id = q.id.clone();
    w.task.queue.push(q);
    prepare(&w.e, &mut w.task, &w.extra, u64::MAX).unwrap();
    let old = w.pending_schedule().unwrap().revision.clone();
    let project = std::mem::take(&mut w.task.project);
    w.refresh_schedule();
    let invalid = w.pending_schedule().unwrap().revision.clone();
    assert!(!invalid.is_empty());
    w.task.project = project;
    assert!(!w.unchanged(&invalid));
    assert!(w.approve_schedule(id.clone(), old).is_err());
    assert!(w.approve_schedule(id.clone(), invalid).is_err());
    assert!(w.delivery.is_none() && w.pending_schedule().unwrap().review);
    let fresh = w.pending_schedule().unwrap().revision.clone();
    w.approve_schedule(id, fresh).unwrap();
}

#[cfg(test)]
#[tokio::test]
async fn scheduled_review_recovers_an_empty_saved_revision() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut w, _orders, _says) = super::tests::worker(tmp.path());
    w.task.works = WorksIn::Alone;
    w.task.state = TaskState::Answered;
    w.extra.turn = 0;
    w.task
        .queue
        .push(message("test".into(), vec![], When::AfterStep).unwrap());
    prepare(&w.e, &mut w.task, &w.extra, u64::MAX).unwrap();
    w.task.queue[0].schedule.as_mut().unwrap().revision.clear();
    w.e.store.put_task(&w.task, &w.extra).unwrap();
    let id = w.task.id.clone();
    drop(w);
    let e = Engine::open(tmp.path(), true).unwrap();
    let restored = e.hub.task(&id).unwrap();
    let s = restored.queue[0].schedule.as_ref().unwrap();
    assert!(!s.revision.is_empty());
    assert!(s.review);
    assert_eq!(e.store.tasks().unwrap()[0].0.queue, restored.queue);
}

#[cfg(test)]
#[tokio::test]
async fn scheduled_review_shows_and_binds_the_setting_after_plan_approval() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut w, _orders, _says) = super::tests::worker(tmp.path());
    w.task
        .queue
        .push(message("plan".into(), vec![], When::AfterStep).unwrap());
    w.task.setting = Setting::PlanFirst;
    prepare(&w.e, &mut w.task, &w.extra, u64::MAX).unwrap();
    let shown = |w: &Worker| serde_json::to_value(w.pending_schedule().unwrap()).unwrap();
    let old = shown(&w);
    assert_eq!(old["after_plan"], "on_its_own");
    w.extra.before_plan = Some(Setting::AskMe);
    assert!(!w.unchanged(old["revision"].as_str().unwrap()));
    w.refresh_schedule();
    let current = shown(&w);
    assert_eq!(current["after_plan"], "ask_me");
    let key = current["revision"].as_str().unwrap();
    assert!(w.unchanged(key));
    let mut stale = current.clone();
    stale["after_plan"] = serde_json::json!("automatic");
    w.task.queue[0].schedule = Some(serde_json::from_value(stale).unwrap());
    assert!(!w.unchanged(key));
    w.task.setting = Setting::Automatic;
    w.refresh_schedule();
    assert!(shown(&w)["after_plan"].is_null());
}

#[cfg(test)]
#[tokio::test]
async fn subagent_model_changes_invalidate_scheduled_delivery() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut w, _orders, _says) = super::tests::worker(tmp.path());
    w.task
        .queue
        .push(message("test".into(), vec![], When::AfterStep).unwrap());
    prepare(&w.e, &mut w.task, &w.extra, u64::MAX).unwrap();
    let key = w.pending_schedule().unwrap().revision.clone();
    assert!(w.unchanged(&key));
    let mut saved = serde_json::to_value(&w.task).unwrap();
    saved["subagent_model"] = serde_json::json!("fake");
    w.task = serde_json::from_value(saved.clone()).unwrap();
    assert!(!w.unchanged(&key));
    let first = revision(&w.e, &w.task, &w.extra, "same").unwrap();
    saved["subagent_model"] = serde_json::json!("fake-effort");
    w.task = serde_json::from_value(saved).unwrap();
    assert!(!w.unchanged(&first));
}

pub(crate) fn prepare(e: &Engine, t: &mut Task, x: &Extra, at: u64) -> Result<(), Problem> {
    let review = !automatic(e, t, &t.queue[0]);
    t.queue[0].schedule = Some(Schedule {
        at,
        review,
        after_plan: after_plan(t, x),
        revision: String::new(),
    });
    let key = revision(e, t, x, &time::new_id())?;
    t.queue[0].schedule.as_mut().unwrap().revision = key;
    if at <= time::millis(&time::now()).unwrap_or(u64::MAX) {
        return Err(problem("Choose a time in the future.", None));
    }
    Ok(())
}

// A nonce without a digest lets the window request a fresh review but can never
// authorize delivery, even if the missing folder or account later returns.
fn invalid_revision() -> String {
    format!("{}.", time::new_id())
}

// A dialog may outlive the worker, even after an agent received the message.
// Invalidate its approval without binding the draft to a new destination.
pub(crate) fn revoke(task: &mut Task) {
    for s in task.queue.iter_mut().filter_map(|q| q.schedule.as_mut()) {
        s.review = true;
        s.revision = match s.revision.split_once('.') {
            Some((_, digest)) => format!("{}.{digest}", time::new_id()),
            None => invalid_revision(),
        };
    }
}

pub(crate) fn repair_empty_revision(task: &mut Task) -> bool {
    let Some(s) = task.queue.first_mut().and_then(|q| q.schedule.as_mut()) else {
        return false;
    };
    if !s.revision.is_empty() {
        return false;
    }
    s.review = true;
    s.revision = invalid_revision();
    true
}

impl Worker {
    pub(super) fn pending_schedule(&self) -> Option<&Schedule> {
        self.task.queue.first()?.schedule.as_ref()
    }

    pub(super) fn refresh_schedule(&mut self) {
        self.delivery = None;
        let next = after_plan(&self.task, &self.extra);
        self.task.queue[0].schedule.as_mut().unwrap().after_plan = next;
        let key = revision(&self.e, &self.task, &self.extra, &time::new_id())
            .unwrap_or_else(|_| invalid_revision());
        let q = &mut self.task.queue[0];
        self.auto.remove(&q.id);
        let s = q.schedule.as_mut().unwrap();
        s.review = true;
        s.revision = key;
    }

    pub(super) fn edit_schedule(&mut self, i: usize, text: String) -> Result<Reply, Problem> {
        let old = self.task.queue[i].clone();
        // Edit and Remove carry the queue ID, so a stale window cannot change the new draft.
        self.task.queue[i].id = time::new_id();
        self.task.queue[i].text = text;
        self.refresh_schedule();
        self.publish_queue(None, |w| w.task.queue[i] = old)?;
        Ok(Reply::Done)
    }

    fn unchanged(&self, key: &str) -> bool {
        key.split_once('.').is_some_and(|(nonce, _)| {
            revision(&self.e, &self.task, &self.extra, nonce).is_ok_and(|current| current == key)
        })
    }

    pub(super) fn check_schedule(&mut self) {
        let Some(s) = self.pending_schedule() else {
            return;
        };
        if s.review || s.at > time::millis(&time::now()).unwrap_or(0) {
            return;
        }
        let q = &self.task.queue[0];
        if !automatic(&self.e, &self.task, q)
            || self.task.state != TaskState::Answered
            || self.task.deleted.is_some()
            || self.task.put.archived.is_some()
            || self.extra.removing.contains(&q.id)
        {
            self.refresh_schedule();
            let _ = self.publish();
            return;
        }
        let _ = self.approve_schedule(q.id.clone(), s.revision.clone());
    }

    pub(super) fn approve_schedule(&mut self, id: Id, key: String) -> Result<Reply, Problem> {
        let s = self.pending_schedule().ok_or_else(review)?;
        let q = &self.task.queue[0];
        if q.id != id
            || s.revision != key
            || self.delivery.is_some()
            || self.sent.contains(&id)
            || self.task.deleted.is_some()
            || self.task.put.archived.is_some()
            || self.extra.removing.contains(&id)
            || self.stopping.is_some()
            || self.task.state == TaskState::Merging
        {
            return Err(review());
        }
        if !q.files.is_empty() {
            return Err(problem(
                "Copy the message and attach the files again before sending.",
                None,
            ));
        }
        if self.job.is_some()
            || self.getter.is_some()
            || self.checker.is_some()
            || self.task.queue.len() != 1
        {
            self.refresh_schedule();
            self.publish()?;
            return Err(review());
        }
        if !self.unchanged(&key) {
            self.refresh_schedule();
            self.publish()?;
            return Err(unavailable());
        }
        // Save the review hold before starting setup or talking to the agent.
        // On restart there is no in-memory permit, so an interrupted send cannot repeat.
        let (_, digest) = key.split_once('.').ok_or_else(unavailable)?;
        let permit = format!("{}.{digest}", time::new_id());
        let s = self.task.queue[0].schedule.as_mut().unwrap();
        s.review = true;
        s.revision = permit.clone();
        self.publish()?;
        self.delivery = Some(permit);
        self.auto.insert(id);
        Ok(Reply::Done)
    }

    pub(super) fn confirm_handoff(&mut self, q: &Queued) -> bool {
        let Some(key) = self.delivery.take() else {
            return false;
        };
        self.auto.remove(&q.id);
        if q.schedule.as_ref().is_some_and(|s| s.revision == key)
            && q.files.is_empty()
            && self.unchanged(&key)
        {
            return true;
        }
        self.refresh_schedule();
        self.close();
        self.state(TaskState::Failed, Some(unavailable()));
        false
    }
}

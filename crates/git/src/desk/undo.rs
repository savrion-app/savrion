//! Takes out what one task changed, and leaves what anybody else did after that. The only file that writes in the user's own
//! folder for this.
//!
//! The bytes from before are in our store and the plan is in the log before the first file changes. After a crash every file
//! goes back to how it was just before, so an Undo happened or it didn't.

use super::book::{Has, Known, Line, One, Side, Why, nanos, now};
use super::homes::{KEPT, Pairs, TAKEN};
use super::look::outside;
use super::store::{From, with_returns};
use super::sum;
use super::worth::database;
use super::{CUT, CUT_ALONE, HELD, Net, Room};
use crate::merge::{Back, patient, put_back, remove_empty};
use crate::scan::is_env;
use crate::shift::without_returns;
use crate::{Desk, Git, other, sys};
use protocol::{FileState, Id, LeftAlone, Problem, Undo};
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{self, Read, Seek, Write};
use std::path::Path;
use std::time::SystemTime;

const CHANGED: &str = "It changed again afterwards, in the same lines.";
const JUST_NOW: &str = "It changed just now.";
const OPEN: &str = "It's open in another program, or it can't be changed.";
const EITHER: &str = "Savrion isn't sure that this task changed it. Undo it by itself if you are.";
const DATABASE: &str =
    "It's a database, and another program can have written in it. Undo it by itself if it was this task.";
const OTHER: &str = "The folder already has another version of it.";

const FULL: &str = "There is too little room on the disk, or it can't be written there.";

/// Why a file wasn't written.
enum Stays {
    /// It's exactly as it was.
    Whole(&'static str),
    /// It has parts of both versions, and the old one couldn't come back either.
    Broken(io::Error),
}

/// Files that came from somewhere else, such as the copy of a task.
pub struct Put {
    pub path: String,
    /// What the task began with, and what it made of it. None: no such file.
    pub before: Option<Vec<u8>>,
    pub after: Option<Vec<u8>>,
    /// It has the mark of a program there, on a Mac and Linux.
    pub program: bool,
}

impl Git {
    /// Takes out what this task changed since `from`, in `files` or in all of them. `look`: only says what would happen. Also
    /// gives the moment just before it: an Undo from there takes this one back.
    pub fn desk_undo(
        &self,
        desk: &Desk,
        task: &Id,
        from: Option<&str>,
        files: Option<&[String]>,
        look: bool,
    ) -> Result<(Undo, String), Problem> {
        let mut room = self.room(desk)?;
        let since = room.moment(task, from)?;
        let commit = room.look((!look).then_some(task))?;
        // First what was moved away. Then the files in it are there again, and only what else changed has to go back.
        let (came, stuck) = room.come_back(task, since, files, look)?;
        if !look && !came.is_empty() {
            room.look_at_ours()?;
        }
        let mut nets = room.nets(task, since);
        if look {
            nets.retain(|path, _| !came.iter().any(|c| path == c || path.starts_with(&format!("{c}/"))));
        }
        let wanted = match files {
            None => None,
            // A file with a new name is one change for the user, and two for us.
            Some(files) => {
                let mut all = files.to_vec();
                let renamed = room.did(task, from)?.files.into_iter().filter(|f| f.state == FileState::Renamed);
                all.extend(renamed.filter(|f| files.contains(&f.path)).filter_map(|f| f.from));
                Some(all)
            }
        };
        let mut undo = room.take_out(task, nets, wanted, files.is_some(), look)?;
        undo.back.extend(came.into_iter().filter(|c| !undo.back.contains(c)).collect::<Vec<_>>());
        undo.back.sort();
        undo.left.extend(stuck);
        Ok((undo, commit))
    }

    /// Takes out what this task did in these files from that time on. For an answer that the user takes back.
    pub fn desk_undo_since(&self, desk: &Desk, task: &Id, at: SystemTime, files: &[String]) -> Result<Undo, Problem> {
        let mut room = self.room(desk)?;
        room.look(Some(task))?;
        let at = nanos(at);
        let after = |l: &Option<Line>| match l {
            Some(Line::Look { at: t, .. } | Line::Undo { at: t, .. } | Line::Undone { at: t, .. }) => *t >= at,
            _ => false,
        };
        let since = room.book.lines().iter().position(after).unwrap_or(room.book.lines().len());
        let nets = room.nets(task, since);
        room.take_out(task, nets, Some(files.to_vec()), false, false)
    }

    /// Brings changes from somewhere else into the folder, as changes of this task. What the user has there stays. `all`:
    /// all of them or none. `look`: only says what would happen. Gives what came in and what didn't.
    pub fn desk_put(
        &self,
        desk: &Desk,
        task: &Id,
        files: Vec<Put>,
        all: bool,
        look: bool,
    ) -> Result<(Vec<String>, Vec<LeftAlone>), Problem> {
        let mut room = self.room(desk)?;
        room.look(None)?;
        let (mut bytes, mut paths) = (vec![], vec![]);
        for mut f in files {
            let full = room.top.join(&f.path);
            let has = |b: &Option<Vec<u8>>| b.as_ref().is_some_and(|b| b.contains(&b'\r'));
            // A copy has the line ends of Git, and on Windows the folder often has others.
            if f.before.is_some() && !has(&f.before) && has(&fs::read(&full).ok()) {
                let with = |b: Vec<u8>| with_returns(&without_returns(&b));
                (f.before, f.after) = (f.before.map(with), f.after.map(with));
            }
            paths.push((f.path, f.before.is_some(), f.after.is_some(), f.program));
            bytes.extend(f.before.into_iter().chain(f.after).map(From::Bytes));
        }
        let mut kept = room.keep(bytes)?.into_iter();
        let mut side = |there| match there {
            true => kept.next().map_or(Side::Gone, |k| k.has.map_or_else(Side::Not, Side::Blob)),
            false => Side::Gone,
        };
        let (mut plan, mut came, mut left) = (vec![], vec![], vec![]);
        let names: Vec<&str> = paths.iter().map(|p| p.0.as_str()).collect();
        let mut out = room.left_out(&names)?;
        out.extend(names.iter().filter(|n| is_env(n.rsplit('/').next().unwrap_or(n))).map(|n| n.to_string()));
        for (path, before, after, program) in paths {
            let (before, after) = (side(before), side(after));
            let is = room.now(&path);
            let taken = is == Side::Gone && fs::symlink_metadata(room.top.join(&path)).is_ok();
            // The same as an Undo, the other way around.
            match room.back(&[(after, before)], &is)? {
                _ if taken => left.push(LeftAlone { path, why: TAKEN.into() }),
                Err(_) if is != Side::Gone => left.push(LeftAlone { path, why: OTHER.into() }),
                Err(why) => left.push(LeftAlone { path, why: why.into() }),
                Ok((goal, _)) if goal == is => came.push(path),
                Ok((goal, _)) => {
                    let (tasks, out) = (vec![task.clone()], out.contains(&path));
                    plan.push(One { path, before: is, after: goal, tasks, out, program, ..One::default() });
                }
            }
        }
        if look || (all && !left.is_empty()) {
            came.extend(plan.into_iter().map(|o| o.path));
            return Ok((came, left));
        }
        let names: Vec<String> = plan.iter().map(|o| o.path.clone()).collect();
        let failed = if plan.is_empty() { BTreeMap::new() } else { room.write(plan, &vec![])? };
        came.extend(names.into_iter().filter(|n| !failed.contains_key(n)));
        left.extend(failed.into_iter().map(|(path, why)| LeftAlone { path, why: why.into() }));
        came.sort();
        Ok((came, left))
    }

    /// The bytes of what this task changed: as it began, and as it is. `out`: also what the project leaves out.
    pub fn desk_take(&self, desk: &Desk, task: &Id, out: bool) -> Result<(Vec<Put>, Vec<LeftAlone>), Problem> {
        let mut room = self.room(desk)?;
        room.look(None)?;
        let (mut puts, mut left) = (vec![], vec![]);
        let nets = room.nets(task, 0);
        room.check(nets.values().flat_map(Net::sides))?;
        for (path, net) in nets {
            if outside(&path) {
                left.push(LeftAlone { path, why: "It's outside the folder of this task, so it stays there.".into() });
                continue;
            }
            if net.out && !out {
                left.push(LeftAlone { path, why: "The project leaves it out (.gitignore), so it stays there.".into() });
                continue;
            }
            if let Some(why) = net.why().or_else(|| room.wrong_in(&net)) {
                left.push(LeftAlone { path, why: why.into() });
                continue;
            }
            let (before, after) = room.ends(&net)?;
            if before != after {
                puts.push(Put { path, before: room.read(&before)?, after: room.read(&after)?, program: net.program });
            }
        }
        Ok((puts, left))
    }
}

impl Room<'_> {
    /// Writes `nets` back to how it was before them. `wanted`: only these files. `named`: the user chose them one by one. A file
    /// of which our copy is damaged stays.
    fn take_out(
        &mut self,
        task: &Id,
        nets: BTreeMap<String, Net>,
        wanted: Option<Vec<String>>,
        named: bool,
        look: bool,
    ) -> Result<Undo, Problem> {
        let (mut undo, mut plan) = (Undo { back: vec![], part: vec![], left: vec![], maybe: vec![] }, vec![]);
        let mut left = |path: &String, why: &str| undo.left.push(LeftAlone { path: path.clone(), why: why.into() });
        let asked = |path: &String| wanted.as_ref().is_none_or(|w| w.contains(path));
        let is: BTreeMap<&String, Side> = nets.keys().filter(|p| asked(p)).map(|p| (p, self.now(p))).collect();
        self.check(is.iter().flat_map(|(p, now)| nets[*p].sides().chain([now])))?;
        for (path, before) in is {
            let (path, net) = (path.clone(), &nets[path]);
            if let Some(why) = net.why() {
                // The user chooses this one by name. Then it goes back to what it was before the task, when we still have that.
                // We have what is in it now too.
                let first = &net.parts[0].0;
                let good = |s: &Side| !matches!(s, Side::Not(_)) && self.wrong(s).is_none();
                let had = net.cut && matches!(first, Side::Blob(_)) && good(first);
                let stays = match had {
                    true if named && good(&before) => self.stuck(&path),
                    true => Some(CUT_ALONE),
                    false => Some(why),
                };
                if let Some(why) = stays {
                    left(&path, why);
                    continue;
                }
                let (after, tasks) = (first.clone(), vec![task.clone()]);
                let (out, program) = (net.out, net.program);
                plan.push((One { path, before, after, tasks, out, program, ..One::default() }, false));
                continue;
            }
            let done = net.parts.iter().all(|p| p.0 == before);
            if net.maybe && wanted.is_none() && !done {
                left(&path, EITHER);
                continue;
            }
            // A program of the user writes in its database all the time, also while a command runs. To bring back one that is
            // gone hurts nobody.
            if net.ran && net.out && wanted.is_none() && !done && before != Side::Gone && database(&path) {
                left(&path, DATABASE);
                continue;
            }
            match self.back(&net.parts, &before)? {
                Err(why) => left(&path, why),
                Ok((after, _)) if after == before => {}
                Ok((after, part)) => {
                    let wrong = self.wrong(&before).or_else(|| self.wrong(&after));
                    if let Some(why) = wrong.or_else(|| self.stuck(&path)) {
                        left(&path, why);
                        continue;
                    }
                    if net.ran {
                        undo.maybe.push(path.clone());
                    }
                    let (tasks, out, program) = (vec![task.clone()], net.out, net.program);
                    plan.push((One { path, before, after, tasks, out, program, ..One::default() }, part));
                }
            }
        }
        let (stays, pairs) = if plan.is_empty() { (vec![], vec![]) } else { self.settle(task, &nets, &mut plan)? };
        undo.maybe.retain(|p| !stays.iter().any(|s| s.path == *p));
        undo.left.extend(stays);
        if !look && !plan.is_empty() {
            let (ones, parts): (Vec<One>, Vec<bool>) = plan.into_iter().unzip();
            let failed = self.write(ones.clone(), &pairs)?;
            undo.maybe.retain(|p| !failed.contains_key(p));
            undo.left.extend(failed.iter().map(|(path, why)| LeftAlone { path: path.clone(), why: (*why).into() }));
            plan = ones.into_iter().zip(parts).filter(|(o, _)| !failed.contains_key(&o.path)).collect();
        }
        for (one, part) in plan {
            if part { undo.part.push(one.path) } else { undo.back.push(one.path) }
        }
        Ok(undo)
    }
}

impl Net {
    /// Every version of the file in it.
    pub fn sides(&self) -> impl Iterator<Item = &Side> {
        self.parts.iter().flat_map(|(a, b)| [a, b])
    }

    /// Why this file has no Undo.
    pub fn why(&self) -> Option<&'static str> {
        self.lost().map(|why| if self.cut { CUT } else { why.words() })
    }

    pub fn lost(&self) -> Option<Why> {
        self.sides().find_map(|s| match s {
            Side::Not(w) => Some(*w),
            _ => None,
        })
    }
}

impl Room<'_> {
    /// How a file was without this task, and how the task left it.
    pub fn ends(&self, net: &Net) -> Result<(Side, Side), Problem> {
        let after = net.parts.last().map_or(Side::Gone, |p| p.1.clone());
        let before = self.back(&net.parts, &after)?.map_or_else(|_| net.parts[0].0.clone(), |b| b.0);
        Ok((before, after))
    }

    /// What is in a file now, as the last look saw it.
    pub fn now(&self, path: &str) -> Side {
        match self.book.table().get(path) {
            None => Side::Gone,
            Some(Known { has: Has::Own(id), .. }) => Side::Blob(id.clone()),
            Some(Known { has: Has::Not(why), .. }) => Side::Not(*why),
            Some(Known { has: Has::Theirs(id), size, .. }) => {
                let kept = self.keep(vec![From::Theirs(id.clone(), *size)]).ok().and_then(|mut k| k.pop());
                kept.map_or(Side::Not(Why::Lost), |k| k.has.map_or_else(Side::Not, Side::Blob))
            }
        }
    }

    pub fn read(&self, side: &Side) -> Result<Option<Vec<u8>>, Problem> {
        match side {
            Side::Blob(id) => Ok(self.bytes(&[id])?.pop()),
            _ => Ok(None),
        }
    }

    /// What a file becomes when these changes go out of it, the last one first. True: something else in it stays. Err: that
    /// can't be, and why.
    #[allow(clippy::type_complexity)]
    pub fn back(&self, parts: &[(Side, Side)], is: &Side) -> Result<Result<(Side, bool), &'static str>, Problem> {
        let (mut at, mut part) = (is.clone(), false);
        if let Side::Not(why) = at {
            return Ok(Err(why.words()));
        }
        for (before, after) in parts.iter().rev() {
            if at == *after {
                at = before.clone();
            } else if at != *before {
                let (Side::Blob(now), Side::Blob(ours), Side::Blob(was)) = (&at, after, before) else {
                    return Ok(Err(match at {
                        Side::Gone => "It's gone by now.",
                        _ if *after == Side::Gone => TAKEN,
                        _ if *before == Side::Gone => "It changed again afterwards, so it stays.",
                        _ => CHANGED,
                    }));
                };
                if let Some(why) = [&at, after, before].into_iter().find_map(|s| self.wrong(s)) {
                    return Ok(Err(why));
                }
                match self.mix(now, ours, was)? {
                    Some(id) => (at, part) = (Side::Blob(id), true),
                    None => return Ok(Err(CHANGED)),
                }
            }
        }
        Ok(Ok((at, part)))
    }

    /// The change from `base` to `to`, put on `on`. None: not a text, or both changed the same lines.
    fn mix(&self, on: &str, base: &str, to: &str) -> Result<Option<String>, Problem> {
        let failed = |e| other("Savrion can't save in its own folder.", e);
        let bytes = self.bytes(&[on, base, to])?;
        if bytes.iter().any(|b| b.contains(&0)) {
            return Ok(None);
        }
        let names = ["mix.on", "mix.base", "mix.to"].map(|n| self.dir.join(n));
        for (path, b) in names.iter().zip(&bytes) {
            fs::write(path, b).map_err(failed)?;
        }
        let out = self.git.git.own(&self.dir).args(["merge-file", "-p", "-q"]).args(&names).run()?;
        names.iter().for_each(|n| drop(fs::remove_file(n)));
        if out.code != 0 {
            return Ok(None);
        }
        let kept = self.keep(vec![From::Bytes(out.out)])?.pop();
        Ok(kept.and_then(|k| k.has.ok()))
    }

    /// Writes these files: from what they are to what they become. A file that isn't what we think stays. Gives the ones that
    /// stayed, and why. What goes away only does that when one of its `pairs` came back.
    pub fn write(&mut self, mut plan: Vec<One>, pairs: &Pairs) -> Result<BTreeMap<String, &'static str>, Problem> {
        // First what comes where nothing is, then what changes, and then what goes. So the text of a file with another name is
        // in the folder all the time. The rest comes last: a folder can come in the place of a file, and on Windows `a.txt` and
        // `A.txt` are one.
        plan.sort_by_cached_key(|o| {
            let turn = match (&o.before, &o.after) {
                (Side::Gone, _) if self.is_free(&o.path) => 0,
                (Side::Gone, _) => 3,
                (_, Side::Gone) => 2,
                _ => 1,
            };
            (turn, o.path.clone())
        });
        let blob = |s: &Side| if let Side::Blob(id) = s { Some(id.clone()) } else { None };
        let ids: Vec<String> = plan.iter().flat_map(|o| [blob(&o.before), blob(&o.after)]).flatten().collect();
        let read = self.bytes(&ids.iter().map(String::as_str).collect::<Vec<_>>())?;
        let bytes: HashMap<String, Vec<u8>> = ids.into_iter().zip(read).collect();
        self.book.add(Line::Undo { at: now(), files: plan.clone() }, true)?;
        let get = |s: &Side| blob(s).and_then(|id| bytes.get(&id)).map(Vec::as_slice);
        let mut failed = BTreeMap::new();
        // The log still says that we are writing, so the next one who comes here puts every file back first.
        let half = |path: &str, e: String| {
            let text =
                format!("{path} could only be written halfway. Savrion puts it back as soon as that is possible.");
            crate::problem(protocol::ProblemKind::FolderBusy, &text, Some(e))
        };
        for one in &plan {
            #[cfg(test)]
            self.pretend.step()?;
            // Its text didn't get its old place, so this one stays.
            if pairs.iter().any(|(p, to)| *p == one.path && to.iter().all(|t| failed.contains_key(t))) {
                failed.insert(one.path.clone(), KEPT);
                continue;
            }
            match self.write_one(&one.path, get(&one.before), get(&one.after), one.program) {
                Ok(()) => {}
                Err(Stays::Whole(why)) => drop(failed.insert(one.path.clone(), why)),
                Err(Stays::Broken(e)) => return Err(half(&one.path, e.to_string())),
            }
        }
        #[cfg(test)]
        self.pretend.step()?;
        // The same for one that had to go first, such as when a program has the old name open. So this one comes back.
        for (path, to) in pairs {
            if failed.contains_key(path) || !to.iter().all(|t| failed.contains_key(t)) {
                continue;
            }
            let Some(one) = plan.iter().find(|o| o.path == *path) else { continue };
            match self.write_one(path, get(&one.after), get(&one.before), one.program) {
                Ok(()) => drop(failed.insert(path.clone(), KEPT)),
                Err(Stays::Whole(why)) => return Err(half(path, why.into())),
                Err(Stays::Broken(e)) => return Err(half(path, e.to_string())),
            }
        }
        let dids = plan.into_iter().filter(|o| !failed.contains_key(&o.path)).collect();
        self.book.add(Line::Undone { at: now(), dids }, true)?;
        Ok(failed)
    }

    /// If a file can come here without anything else going first.
    fn is_free(&self, path: &str) -> bool {
        fs::symlink_metadata(self.top.join(path)).is_err() && !self.is_under_file(path)
    }

    /// If there is a file where a folder has to be for this one.
    fn is_under_file(&self, path: &str) -> bool {
        path.match_indices('/').any(|(i, _)| i > 0 && self.top.join(&path[..i]).is_file())
    }

    /// Why this file can't be written now. Changes nothing.
    fn stuck(&self, path: &str) -> Option<&'static str> {
        let full = self.top.join(path);
        match fs::symlink_metadata(&full) {
            _ if !self.is_real(path) => Some(TAKEN),
            Ok(m) if m.is_file() => patient(|| sys::open_alone(&full)).is_err().then_some(OPEN),
            _ => None,
        }
    }

    /// `program`: it gets that mark. Without it, a file that is there keeps what it has.
    fn write_one(&self, path: &str, old: Option<&[u8]>, new: Option<&[u8]>, program: bool) -> Result<(), Stays> {
        let open = |_: io::Error| Stays::Whole(OPEN);
        if !self.is_real(path) {
            return Err(Stays::Whole(TAKEN));
        }
        let full = self.top.join(path);
        let Some(old) = old else {
            let Some(new) = new else { return Ok(()) };
            // Only an empty folder goes, and that is all that is left of one that came in the place of this file.
            let free = match fs::symlink_metadata(&full) {
                Ok(m) => m.is_dir() && fs::remove_dir(&full).is_ok(),
                Err(_) => true,
            };
            if !free {
                return Err(Stays::Whole(TAKEN));
            }
            fs::create_dir_all(full.parent().unwrap_or(&full)).map_err(|_| Stays::Whole(TAKEN))?;
            let mut f = File::create_new(&full).map_err(open)?;
            let mark = |f: &File| if program { sys::set_program(f, true) } else { Ok(()) };
            let done = f.write_all(new).and_then(|()| mark(&f)).and_then(|()| f.sync_all());
            drop(f);
            return done.map_err(|e| match fs::remove_file(&full) {
                Ok(()) => Stays::Whole(FULL),
                Err(_) => Stays::Broken(e),
            });
        };
        if !fs::symlink_metadata(&full).is_ok_and(|m| m.is_file()) {
            return Err(Stays::Whole(JUST_NOW));
        }
        // From here on no other program can write in it.
        let mut f = patient(|| sys::open_alone(&full)).map_err(open)?;
        let mut is = vec![];
        f.read_to_end(&mut is).map_err(open)?;
        if is != old {
            return Err(Stays::Whole(JUST_NOW));
        }
        match new {
            // Nothing changed yet when the file can't get its length: another program uses it, or the disk is full.
            Some(new) => f.set_len(new.len() as u64).map_err(|_| Stays::Whole(OPEN)).and_then(|()| {
                write_all(&mut f, new).map_err(|_| match write_all(&mut f, old) {
                    Ok(()) => Stays::Whole(OPEN),
                    Err(e) => Stays::Broken(e),
                })?;
                // What is in it counts more than its mark, so that alone is no reason to put it back.
                if program {
                    let _ = sys::set_program(&f, true);
                }
                Ok(())
            }),
            None => {
                fs::remove_file(&full).map_err(open)?;
                drop(f);
                self.remove_empty(path);
                Ok(())
            }
        }
    }

    fn remove_empty(&self, path: &str) {
        // Around a file somewhere else nothing is ours.
        if !outside(path) {
            remove_empty(&self.top, path);
        }
    }

    /// After a crash in the middle of writing: every file goes back to how it was just before. One that the user changed since
    /// is left alone.
    pub fn finish(&mut self) -> Result<(), Problem> {
        let open = self.book.lines().iter().flatten().rev().find_map(|l| match l {
            Line::Undo { files, at } => Some(Some((files.clone(), *at))),
            Line::Undone { .. } => Some(None),
            _ => None,
        });
        let Some(Some((files, at))) = open else { return Ok(()) };
        let sides = || files.iter().flat_map(|o| [&o.before, &o.after]);
        self.find_bad(sides())?;
        // After a day it isn't held for a moment, and nobody can work here in the meantime. Then it counts as damaged.
        const DAY: u64 = 24 * 3600 * 1_000_000_000;
        if now().saturating_sub(at) < DAY && sides().any(|s| self.wrong(s) == Some(HELD)) {
            let text = "Another program has Savrion's own copies of this folder open, and an Undo isn't finished.";
            return Err(crate::problem(protocol::ProblemKind::FolderBusy, text, None));
        }
        // When one of our copies is no good, a text in the folder can be the only one that is left. So look at all of them
        // before anything changes. In doubt a file stays, even when there is one too many then.
        let mut there: BTreeMap<&str, Side> = BTreeMap::new();
        if sides().any(|s| self.wrong(s).is_some()) {
            for one in files.iter().filter(|o| self.is_real(&o.path)) {
                there.insert(&one.path, self.in_file(&one.path).map_err(|e| unfinished(&one.path, e))?);
            }
        }
        let (mut dids, mut odd) = (vec![], vec![]);
        // The other way around, for the same reason.
        for one in files.iter().rev() {
            if !self.is_real(&one.path) {
                continue;
            }
            if let Some(is) = there.get(one.path.as_str()) {
                let (no_before, no_after) = (self.wrong(&one.before).is_some(), self.wrong(&one.after).is_some());
                // Its turn didn't come.
                if *is == one.before {
                    continue;
                }
                let written = *is == one.after;
                // It went away because its text would come somewhere else, and that didn't happen.
                let moved = files.iter().any(|o| o.after == one.before) && !there.values().any(|s| *s == one.before);
                let lost = written && no_before && *is == Side::Gone && moved;
                if lost || !written && (no_before || no_after) {
                    // Nobody can say if it's half of something or of the user. It's in the log, so it can be read later too.
                    odd.push(one.path.as_str());
                    dids.push(One { after: Side::Not(Why::Lost), cut: true, ..one.clone() });
                    continue;
                }
                // So for this file the Undo counts.
                if written && (no_before || no_after || one.before == Side::Gone) {
                    dids.push(one.clone());
                    continue;
                }
            }
            // A file stands where a folder would have to come. That one stays, so this one can't come back.
            if self.is_under_file(&one.path) {
                if one.after == Side::Gone {
                    dids.push(one.clone());
                }
                continue;
            }
            #[cfg(test)]
            self.pretend.step()?;
            let (old, new) = (self.read(&one.before)?, self.read(&one.after)?);
            let full = self.top.join(&one.path);
            // The folder for a file that would come there, and then it stopped. Only an empty one goes.
            if old.is_some() && full.is_dir() {
                let _ = fs::remove_dir(&full);
            }
            let back = match (&old, &new) {
                (Some(old), Some(new)) if is_mix(&full, old, new) => self.unmix(one, old),
                _ => put_back(&full, old.as_deref(), new.as_deref(), None, one.program, |bytes| {
                    self.save_uncertain(one, bytes.to_vec())
                }),
            };
            match back {
                Ok(Back::Done) if old.is_none() => self.remove_empty(&one.path),
                Ok(_) => {}
                Err(e) => return Err(unfinished(&one.path, e)),
            }
        }
        // The next edit can take away what is in the folder, so from here on we have it too.
        let paths: Vec<&str> = there.into_keys().collect();
        self.heal(&paths);
        self.book.add(Line::Undone { at: now(), dids }, true)?;
        if odd.is_empty() {
            return Ok(());
        }
        // Said once, because waiting doesn't make it better, and the next step can go on. The list of changes keeps saying it.
        let text = format!(
            "An Undo was cut off, and Savrion's own copy of {} is damaged. Look if it's still right: it can be written halfway or gone.",
            odd.join(", ")
        );
        Err(crate::problem(protocol::ProblemKind::Other, &text, None))
    }

    /// What is in a file at this moment, by the number that our store gives it. It isn't kept. Something else than a file is
    /// no version of it.
    fn in_file(&self, path: &str) -> io::Result<Side> {
        let full = self.top.join(path);
        match fs::symlink_metadata(&full) {
            Ok(m) if m.is_file() => Ok(Side::Blob(sum::of(&patient(|| fs::read(&full))?))),
            Ok(_) => Ok(Side::Not(Why::Lost)),
            Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => Ok(Side::Gone),
            Err(e) => Err(e),
        }
    }

    /// Writes the old version over a file that has parts of both. What it was like goes in our store first, for if it was
    /// somebody's own after all.
    fn unmix(&mut self, one: &One, old: &[u8]) -> io::Result<Back> {
        let full = self.top.join(&one.path);
        let mut f = patient(|| sys::open_alone(&full))?;
        let mut is = vec![];
        f.read_to_end(&mut is)?;
        self.save_uncertain(one, is)?;
        write_all(&mut f, old)?;
        Ok(Back::Done)
    }

    fn save_uncertain(&mut self, one: &One, bytes: Vec<u8>) -> io::Result<()> {
        let failed = |p: Problem| io::Error::other(p.text);
        let kept = self.keep(vec![From::Bytes(bytes)]).map_err(failed)?.pop();
        let Some(id) = kept.and_then(|k| k.has.ok()) else {
            return Err(io::Error::other("Savrion couldn't keep a copy of the file."));
        };
        let one = One { before: Side::Blob(id), after: one.before.clone(), tasks: vec![], ..one.clone() };
        self.book.add(Line::Look { at: now(), snap: None, full: false, dids: vec![one] }, true).map_err(failed)
    }
}

fn unfinished(path: &str, e: io::Error) -> Problem {
    let text = format!("{path} is open in another program, and an Undo in it isn't finished.");
    crate::problem(protocol::ProblemKind::FolderBusy, &text, Some(e.to_string()))
}

/// The length first. When that can't be, nothing in the file changed yet.
fn write_all(f: &mut File, bytes: &[u8]) -> io::Result<()> {
    f.set_len(bytes.len() as u64)?;
    f.rewind()?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// Windows writes a file in pieces of this size, or a multiple of it.
const PIECE: usize = 512;

/// If this file is what is left when writing `new` over `old` stopped somewhere: every piece is the old one, the new one or
/// zeros. In one piece the one can go over in the other.
fn is_mix(path: &Path, old: &[u8], new: &[u8]) -> bool {
    let there =
        fs::symlink_metadata(path).is_ok_and(|m| m.is_file() && [old.len(), new.len()].contains(&(m.len() as usize)));
    let Some(is) = there.then(|| fs::read(path).ok()).flatten() else { return false };
    if is == old || is == new {
        return false;
    }
    let mut broken = 0;
    for (n, piece) in is.chunks(PIECE).enumerate() {
        let of = |b: &[u8]| -> Vec<u8> {
            let mut b = b.iter().skip(n * PIECE).take(piece.len()).copied().collect::<Vec<u8>>();
            b.resize(piece.len(), 0);
            b
        };
        let all = [of(old), of(new), vec![0; piece.len()]];
        if all.iter().any(|b| b == piece) {
            continue;
        }
        let begins = |b: &Vec<u8>| b.iter().zip(piece).take_while(|(a, b)| a == b).count();
        let ends = |b: &Vec<u8>| b.iter().rev().zip(piece.iter().rev()).take_while(|(a, b)| a == b).count();
        let (first, last) = (all.iter().map(begins).max(), all.iter().map(ends).max());
        broken += 1;
        if broken > 1 || first.unwrap_or(0) + last.unwrap_or(0) < piece.len() {
            return false;
        }
    }
    true
}

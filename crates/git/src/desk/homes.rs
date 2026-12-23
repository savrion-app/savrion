//! Before an Undo writes: does every text that this task only moved still have a place afterwards? A file with a new name is
//! one change. When its old name is taken by something else now, the new one stays, because it's the only one there is.

use super::book::{Has, Known, One, Side};
use super::{Net, Room, from_tree};
use protocol::{FileState, Id, LeftAlone, Problem};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const TAKEN: &str = "There is something else with this name now.";
pub const KEPT: &str = "It had another name before. Something else has that name now, so this one stays as it is.";

/// How our store, that is always SHA-1, calls a file with nothing in it.
const EMPTY: &str = "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391";

/// Behind the name of a file, for what was in it before another one came over it.
const WAS: &str = ".before another came over it";

/// What goes away, and the files that get its text. Without one of those it has to stay.
pub type Pairs = Vec<(String, Vec<String>)>;

/// A name as the disk takes it. Windows doesn't mind large letters.
fn fold(path: &str) -> String {
    if cfg!(any(windows, target_os = "macos")) { path.to_lowercase() } else { path.to_string() }
}

/// Whether a new file at this place runs into one that stays, also one with the same name in other letters.
fn no_room(path: &str, names: &BTreeMap<String, i32>) -> bool {
    let name = fold(path);
    let up = name.match_indices('/').any(|(i, _)| i > 0 && names.contains_key(&name[..i]));
    let under = format!("{name}/");
    let down = names.range(under.clone()..).next().is_some_and(|(n, _)| n.starts_with(&under));
    up || down || names.get(&name).is_some_and(|n| *n > 1)
}

impl Room<'_> {
    /// Takes out of `plan` what can't come back, and what would be gone because of that. Gives those with the reason.
    pub fn settle(
        &self,
        task: &Id,
        nets: &BTreeMap<String, Net>,
        plan: &mut Vec<(One, bool)>,
    ) -> Result<(Vec<LeftAlone>, Pairs), Problem> {
        let mut left = vec![];
        let moved = self.moved(task);
        // What goes away in a plan, when this task only moved it there.
        let only_moved = |o: &One| match &o.before {
            Side::Blob(b) => moved.get(b).is_some_and(|from| from.iter().any(|p| *p != o.path)),
            _ => false,
        };
        let edited = self.edited(nets, plan)?;
        // Every name there is after the plan, and how often.
        let mut names: BTreeMap<String, i32> = BTreeMap::new();
        for p in self.book.table().keys() {
            *names.entry(fold(p)).or_default() += 1;
        }
        for (o, _) in plan.iter() {
            let more = i32::from(o.after != Side::Gone) - i32::from(o.before != Side::Gone);
            *names.entry(fold(&o.path)).or_default() += more;
        }
        loop {
            names.retain(|_, n| *n > 0);
            let blob = |s: &Side| if let Side::Blob(b) = s { Some(b.clone()) } else { None };
            let comes: HashSet<String> = plan.iter().filter_map(|(o, _)| blob(&o.after)).collect();
            let home = |o: &One| {
                blob(&o.before).is_some_and(|b| comes.contains(&b)) || self.elsewhere(&o.before, &o.path, plan)
            };
            let mut stays: Vec<(String, &str)> = vec![];
            for (o, part) in plan.iter() {
                if o.before == Side::Gone {
                    if no_room(&o.path, &names) {
                        stays.push((o.path.clone(), TAKEN));
                    }
                } else if !part && only_moved(o) && !home(o) {
                    stays.push((o.path.clone(), KEPT));
                } else if let Some(from) = edited.get(&o.path)
                    && !self.is_back(from, nets, plan)
                {
                    stays.push((o.path.clone(), KEPT));
                }
            }
            // One kind at a time: without the first, the second may fit.
            if stays.iter().any(|s| s.1 == KEPT) {
                stays.retain(|s| s.1 == KEPT);
            }
            if stays.is_empty() {
                break;
            }
            for (path, why) in stays {
                let Some(n) = plan.iter().position(|(o, _)| o.path == path) else { continue };
                let (o, _) = plan.remove(n);
                let more = i32::from(o.after != Side::Gone) - i32::from(o.before != Side::Gone);
                *names.entry(fold(&path)).or_default() -= more;
                left.push(LeftAlone { path, why: why.into() });
            }
        }
        let mut pairs = vec![];
        for (o, part) in plan.iter().filter(|(o, _)| o.before != Side::Gone) {
            let mut to: Vec<String> = vec![];
            if !part && only_moved(o) {
                to.extend(plan.iter().filter(|(p, _)| p.after == o.before).map(|(p, _)| p.path.clone()));
            } else if let Some(from) = edited.get(&o.path) {
                to.extend(plan.iter().filter(|(p, _)| p.path == *from).map(|(p, _)| p.path.clone()));
            }
            if !to.is_empty() {
                pairs.push((o.path.clone(), to));
            }
        }
        Ok((left, pairs))
    }

    /// The texts that this task took away somewhere and didn't make itself, with the names they had there.
    fn moved(&self, task: &Id) -> HashMap<String, HashSet<String>> {
        let mut made: HashMap<&str, &str> = HashMap::new();
        let mut all: HashMap<String, HashSet<String>> = HashMap::new();
        for o in self.book.ones(0) {
            let mine = o.tasks.contains(task);
            if let Side::Blob(b) = &o.before
                && mine
                && o.after != o.before
                && made.get(o.path.as_str()) != Some(&b.as_str())
            {
                all.entry(b.clone()).or_default().insert(o.path.clone());
            }
            match &o.after {
                // An Undo is of the task too, and it only puts back what was there.
                Side::Blob(b) if mine && !all.contains_key(b) => drop(made.insert(&o.path, b)),
                _ => drop(made.remove(o.path.as_str())),
            }
        }
        // Nothing is lost with an empty file.
        all.remove(EMPTY);
        all
    }

    /// A file that the plan doesn't touch has this text.
    fn elsewhere(&self, text: &Side, not: &str, plan: &[(One, bool)]) -> bool {
        let size = self.book.table().get(not).map_or(0, |k| k.size);
        let same = |path: &String, k: &Known| match &k.has {
            Has::Own(id) => matches!(text, Side::Blob(b) if b == id),
            Has::Theirs(_) => (k.size == size || k.size == 0 || size == 0) && self.now(path) == *text,
            Has::Not(_) => false,
        };
        let touched: HashSet<&str> = plan.iter().map(|(o, _)| o.path.as_str()).collect();
        self.book.table().iter().any(|(p, k)| p != not && !touched.contains(p.as_str()) && same(p, k))
    }

    fn is_back(&self, path: &str, nets: &BTreeMap<String, Net>, plan: &[(One, bool)]) -> bool {
        let was = nets.get(path).map(|n| &n.parts[0].0);
        plan.iter().any(|(o, _)| o.path == path) || was.is_some_and(|w| *w == self.now(path))
    }

    /// Files that got another name and other text as well, also over another file: what goes away, and how it was called.
    fn edited(&self, nets: &BTreeMap<String, Net>, plan: &[(One, bool)]) -> Result<HashMap<String, String>, Problem> {
        let goes: HashSet<&str> = plan.iter().filter(|(o, _)| o.before != Side::Gone).map(|(o, _)| &*o.path).collect();
        let goes = |p: &String| goes.contains(p.as_str());
        let took = nets.values().any(|n| n.parts.last().is_some_and(|p| p.1 == Side::Gone));
        if !took || !nets.keys().any(goes) {
            return Ok(HashMap::new());
        }
        self.check(nets.values().flat_map(Net::sides))?;
        let (mut was, mut now) = (vec![], vec![]);
        // One that went away, and nobody can say what was in it.
        let mut unknown = None;
        for (path, net) in nets.iter().filter(|(_, n)| n.lost().is_none()) {
            if self.wrong_in(net).is_some() {
                if net.parts.last().is_some_and(|p| p.1 == Side::Gone) {
                    unknown = Some(path);
                }
                continue;
            }
            let (before, after) = self.ends(net)?;
            if before != after {
                was.push((path, before));
                now.push((path, after));
            }
        }
        // What was in a file that another one came over is one of the choices too. If the new text looks more like that, it's
        // just an edit.
        let over = |s: &Side| matches!(s, Side::Blob(_));
        let under: Vec<String> = was.iter().map(|(p, _)| format!("{p}{WAS}")).collect();
        for (n, (_, after)) in now.iter().enumerate() {
            if over(&was[n].1) && over(after) {
                was[n].0 = &under[n];
            }
        }
        let files = self.tree().changes(&self.tree_of(&was)?, &self.tree_of(&now)?)?;
        let renamed = files.into_iter().filter(|f| f.state == FileState::Renamed);
        let pairs = renamed.filter_map(|f| Some((from_tree(&f.path), from_tree(&f.from?))));
        let mut pairs: HashMap<String, String> = pairs.filter(|(to, from)| goes(to) && !from.ends_with(WAS)).collect();
        // Then each new file can be that one with another name, and its text may not go away as well.
        if let Some(from) = unknown {
            for (to, _) in nets.iter().filter(|(p, n)| goes(p) && n.parts[0].0 == Side::Gone) {
                pairs.entry(to.clone()).or_insert(from.clone());
            }
        }
        Ok(pairs)
    }
}

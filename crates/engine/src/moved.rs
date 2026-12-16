//! The folder of a project got another name or place. The project stays the same one, with its tasks, chats and settings,
//! and only its folder is another one from then on.
//!
//! The number of a project is made from its folder, so that a project that was taken out gets its tasks back when you add
//! it again. `moved.json` has the folders for which that isn't so.

use crate::engine::{Engine, disk, nobody, project_id};
use crate::hub::busy;
use crate::{problem, time};
use git::Desk;
use protocol::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The number of the project by the number its folder would give.
type Moved = BTreeMap<Id, Id>;

fn file(e: &Engine) -> PathBuf {
    e.data.join("moved.json")
}

fn read(e: &Engine) -> Moved {
    computer::load(&file(e)).unwrap_or_default()
}

fn write(e: &Engine, all: &Moved) -> Result<(), Problem> {
    let json = serde_json::to_vec(all).map_err(disk)?;
    computer::save(&file(e), &json).map_err(disk)
}

/// The number of the project in this folder, also when it was taken out of Savrion.
pub fn number_of(e: &Engine, folder: &str) -> Result<Id, Problem> {
    let own = project_id(folder);
    let mut all = read(e);
    if let Some(id) = all.get(&own) {
        return Ok(id.clone());
    }
    if !all.values().any(|id| *id == own) {
        return Ok(own);
    }
    // The project that was here first is somewhere else now, and this is another one.
    let id = time::new_id();
    all.insert(own, id.clone());
    write(e, &all)?;
    Ok(id)
}

pub fn go(e: &Arc<Engine>, id: &Id, folder: &str) -> Result<Reply, Problem> {
    let mut project = e
        .hub
        .project(id)
        .ok_or_else(|| problem("This project is gone.", None))?;
    let found = e.git.look(Path::new(folder))?;
    e.git.ask_programs(&found.folder)?;
    let folder = found.folder.to_string_lossy().into_owned();
    let own = project_id(&folder);
    if own == project_id(&project.folder) && folder == project.folder {
        return Ok(Reply::Project { project });
    }
    if let Some(other) = e
        .hub
        .projects()
        .into_iter()
        .find(|p| p.id != *id && project_id(&p.folder) == own)
    {
        let text = format!(
            "This is already the folder of the project “{}”.",
            other.name
        );
        return Err(problem(&text, Some(folder)));
    }
    let tasks = e.hub.tasks_of(id);
    if let Some(t) = tasks.iter().find(|t| busy(t.state)) {
        let text = format!(
            "“{}” is still working. Stop it first, or wait until it's done.",
            t.title
        );
        return Err(problem(&text, None));
    }
    let here: Vec<&Task> = tasks
        .iter()
        .filter(|t| t.works == WorksIn::Folder)
        .collect();
    // First where each task works, so a folder that can't be used changes nothing.
    for t in &here {
        e.git.sit(
            &Desk {
                key: id.clone(),
                top: found.folder.clone(),
            },
            &t.id,
        )?;
    }
    let mut all = read(e);
    all.retain(|_, number| number != id);
    if own != *id {
        all.insert(own, id.clone());
    }
    write(e, &all)?;
    // A name that the folder gave goes along with it.
    let named = |f: &str| {
        Path::new(f)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
    };
    if Some(&project.name) == named(&project.folder).as_ref() {
        project.name = named(&folder).unwrap_or(folder.clone());
    }
    (project.folder, project.base) = (folder.clone(), found.base);
    e.store.put_project(&project).map_err(disk)?;
    computer::keep_out(Path::new(&folder));
    e.hub.change(Change::Project {
        project: project.clone(),
    });
    for t in here {
        let call = Call::ProjectMove {
            project: id.clone(),
            folder: folder.clone(),
        };
        // Its worker has the place in hand, and saves it.
        if e.tell_worker(&t.id, call, nobody()) {
            continue;
        }
        e.along(&t.id, &found.folder)?;
    }
    Ok(Reply::Project { project })
}

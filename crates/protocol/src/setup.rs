//! What gets every new copy of a project ready: the user's own files that Git doesn't have, and commands such as
//! `npm ci`. Nothing of it runs and no file is copied before the user said yes to exactly that list, once per project.

use super::*;

types! {
/// Kept by Savrion and never in the project or the copy, so an agent can't change it. First the files, then the
/// commands, in this order. An empty list is an answer too: new tasks start as they are.
#[derive(Eq, Default)]
pub struct SetupList {
    /// From the top of the project, with `/`. Copied from the user's folder when a task begins.
    pub files: Vec<String>,
    /// Each is one line, run as it is written with `cmd /c` in the copy, without a sandbox.
    pub steps: Vec<String>,
}

/// The reply to `project.setup`. Show `saved`, or else what is suggested, and let the user change it.
pub struct ProjectSetup {
    /// None: the user never answered. Then nothing runs and no file is copied.
    pub saved: Option<SetupList>,
    /// What Savrion read in the project's own files. Nothing ran for that.
    pub found: Vec<SetupFound>,
    /// The files of the user's folder that no copy gets by itself.
    pub files: Vec<SetupFile>,
    /// Steps of `saved` that run something of the project that changed since the user said yes. They don't run until the
    /// user says yes again: that is the same `project.setup.set`.
    pub changed: Vec<SetupChanged>,
}

#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum SetupWhat { /** The copy of the code itself. */ Code, Files, Packages, /** Any other command. */ Own }

pub struct SetupFound {
    pub command: String, pub what: SetupWhat,
    /// The file it was read from, such as `package-lock.json`.
    pub from: String,
    /// False: show it, but don't choose it for the user. Always so for a script that the project brings along.
    pub suggest: bool,
    /// The project's own script that it runs, whole. Show all of it.
    #[serde(default)] #[ts(optional = nullable)] pub script: Option<SetupScript>,
    /// A program it needs that isn't on this computer, such as `pnpm`.
    #[serde(default)] #[ts(optional = nullable)] pub missing: Option<String>,
}
#[derive(Eq)]
pub struct SetupScript { pub path: String, pub text: String }

pub struct SetupFile {
    pub path: String,
    /// It can hold passwords or keys. In the copy the agent can read them: say so, by name, before the user says yes.
    pub keys: bool,
    /// How many values are in it, for a `.env` file.
    pub values: Option<u32>,
    pub suggest: bool,
    #[ts(type = "number")] pub size: u64,
}
#[derive(Eq)]
pub struct SetupChanged { pub command: String, /** The files of the project, with how they are now. */ pub scripts: Vec<SetupScript> }

/// How far the copy of one task is.
#[derive(Eq, Default)]
pub struct SetupNow {
    /// A step runs.
    pub running: bool,
    /// `task.setup.run` came while the agent worked. It begins as soon as the agent is done.
    pub waits: bool,
    /// The start of the task doesn't wait for it anymore, whether all of it worked or not.
    pub over: bool,
    /// What worked in this copy: commands, and files by name.
    pub done: Vec<String>,
    /// The list this task uses. It can be one for this task only.
    #[serde(default)] pub list: SetupList,
    /// The agent knows how it went.
    #[serde(default)] pub told: bool,
    /// The task waits for the answer to `Task::question` with this id: `run` (this list, now and for every new task),
    /// `once` (only for this task), `skip` (this task starts without it) or `never` (all tasks do). After the user
    /// changed the list in the window and that is kept with `project.setup.set`: `saved`.
    #[serde(default)] #[ts(optional = nullable)] pub ask: Option<SetupAsk>,
}
#[derive(Eq)]
pub struct SetupAsk {
    pub question: Id, pub list: SetupList,
    /// Why Savrion asks again, when the user already said yes to this list.
    pub changed: Vec<SetupChanged>,
    /// The code comes from a pull request on GitHub and not from the user's own branch. Then `run` can't be chosen.
    pub pull: Option<u32>,
}

#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum SetupEnd {
    Done, Failed,
    /// By the user.
    Stopped,
    /// It didn't run: the script it starts changed since the user said yes.
    Changed,
}
}

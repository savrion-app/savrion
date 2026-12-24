//! Everything the window, the engine and the agents say to each other.
//! One owner: ask before changing it. The TypeScript types in `ui/src/protocol.ts` are made from
//! this file by `cargo test -p protocol`.
//!
//! On the pipe every message is a little endian u32 length followed by that many bytes of JSON.

// Messages are made once and sent at once. Boxes would only make them harder to read.
#![allow(clippy::large_enum_variant)]

use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// Goes up when old and new can no longer talk to each other.
/// Version 2 keeps scheduled drafts away from windows that treat the queue as immediately sendable.
pub const VERSION: u32 = 2;
/// Longer messages close the connection.
pub const MAX_FRAME: usize = 64 * 1024 * 1024;

/// Ids are ULIDs, so they sort by time.
pub type Id = String;
/// RFC 3339 in UTC, such as `2026-12-14T13:19:08.120Z`.
pub type Time = String;

macro_rules! types { ($($v:item)*) => { $(
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
    #[ts(export, export_to = "protocol.ts")]
    $v
)* } }

mod accounts;
pub use accounts::*;
mod acp;
pub use acp::*;
mod allow;
pub use allow::*;
mod auto;
pub use auto::*;
mod ai_review;
pub use ai_review::*;

mod branches;
pub use branches::*;

mod by_hand;
pub use by_hand::*;

mod folder;
pub use folder::*;

mod github;
pub use github::*;

mod search;
pub use search::*;

mod setup;
pub use setup::*;

mod plugins;
pub use plugins::*;
mod skills;
pub use skills::*;

mod prompt;
pub use prompt::*;

mod resets;
pub use resets::*;

mod settings;
pub use settings::*;

mod spot;
pub use spot::*;

mod subagents;
pub use subagents::*;

mod computer;
pub use computer::*;

mod chats;
pub use chats::*;

mod programs;
pub use programs::*;

mod page;
pub use page::*;

mod solve;
pub use solve::*;

mod back;
pub use back::*;

mod files;
pub use files::*;

mod calm;
pub use calm::*;

mod connect;
pub use connect::*;

// ---------- what exists

types! {
/// How much the agent decides.
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum Setting { PlanFirst, AskMe, /** Asks only for what is risky or leaves the copy. */ Automatic, /** "Full access" on screen: no step ever asks. */ OnItsOwn }

#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum Effort { Low, Medium, High, Extra, Max }

/// The table "The states of a task" in SPEC.md, section 8.
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum TaskState {
    Starting, Working,
    /// `Task::question` is filled.
    Question,
    /// Stopped by the user. `task.continue` goes on.
    Stopped,
    /// `Task::problem` says why.
    Failed,
    /// Done, with changed files that can be merged.
    Ready,
    /// Done, without changed files.
    Answered,
    /// Done, and what it changed is already in the folder: see `WorksIn`. Nothing to merge.
    Done,
    /// The 10 seconds in which a merge can be undone, and the merge itself.
    Merging,
    Merged,
}

pub struct Project {
    pub id: Id, pub name: String, pub folder: String,
    /// The branch tasks start from and merge into. None: the folder has no commit yet.
    pub base: Option<String>,
    #[ts(type = "number")] pub tasks: u64,
    pub used: Time,
    /// Where the last new task was told to work, so the next one does too. None: never chosen, so in the folder.
    #[serde(default)] #[ts(optional = nullable)] pub works: Option<WorksIn>,
}

#[derive(Copy, Eq, Default)]
pub struct Lines { pub files: u32, pub added: u32, pub removed: u32 }

pub struct Task {
    pub id: Id, pub project: Id, pub chat: Id, pub title: String,
    pub agent: AgentKind, pub model: Option<String>, pub effort: Option<Effort>, pub setting: Setting,
    /// Requested default for new helpers, distinct from the model a helper reports.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional = nullable)] pub subagent_model: Option<String>,
    pub state: TaskState,
    /// When it got this state. The sidebar counts from here.
    pub since: Time,
    pub created: Time,
    pub lines: Lines,
    pub question: Option<Question>,
    pub problem: Option<Problem>,
    /// Messages that wait until the agent is ready for them, oldest first.
    pub queue: Vec<Queued>,
    pub context: Option<Context>,
    pub merge: Option<MergeWait>,
    /// The last saved event of the chat.
    #[ts(type = "number")] pub seq: u64,
    /// The title of the step the agent is doing. None: it does none, or it waits for you.
    #[serde(default)] pub now: Option<String>,
    /// When the user deleted it. It stays in the list of tasks for 30 days, so search finds it and
    /// `task.bring_back` works. After that comes `Change::TaskGone`.
    #[serde(default)] pub deleted: Option<Time>,
    /// The last run of each kind of check in the copy, by the agent or by the user with `task.checks.run`, in the order
    /// of `CheckKind`.
    #[serde(default)] pub checks: Vec<Check>,
    /// The user's checks that run now. See `task.checks.run`.
    #[serde(default)] #[ts(optional = nullable)] pub running_checks: Option<ChecksRun>,
    /// A move to another agent that waits for its moment. See `task.move`.
    #[serde(default)] #[ts(optional = nullable)] pub moving: Option<Moving>,
    /// Its branch and pull request on GitHub, or the issue it began from.
    #[serde(default)] #[ts(optional = nullable)] pub github: Option<TaskGitHub>,
    /// How far its copy is: packages, `.env` and other steps. None: from before Savrion did that.
    #[serde(default)] #[ts(optional = nullable)] pub setup: Option<SetupNow>,
    /// Where it works. Change it with `task.place`.
    #[serde(default)] pub works: WorksIn,
    /// The whole path of the folder of the user it works in. None for a copy, and for a chat without a project that has
    /// made no file yet.
    #[serde(default)] #[ts(optional = nullable)] pub folder: Option<String>,
    /// Files it changed that another task in the same folder changed too. The other one has it as well.
    #[serde(default)] pub also: Vec<AlsoChanged>,
    /// A command waits until every file in the folder has a copy, and that takes longer than a moment. Only shown, and never
    /// saved. Commands that only read don't wait.
    #[serde(default)] #[ts(optional = nullable)] pub keeping: Option<Keeping>,
    /// Files it changed that Undo can't put back, such as what `.gitignore` leaves out.
    #[serde(default)] pub no_undo: Vec<LeftAlone>,
    /// Tasks that were working in the same folder when this one began. It's only to say so, and to offer an own copy.
    #[serde(default)] #[ts(as = "Option<Vec<Id>>", optional)] pub beside: Vec<Id>,
    /// How many subagents work now, also those that go on after the agent's answer. See `subagents.read`.
    #[serde(default)] pub subagents: u32,
    /// Set when a subagent asks `question`, and not the agent itself.
    #[serde(default)] #[ts(optional = nullable)] pub asked_by: Option<AskedBy>,
    /// Pinned, put away or in the archive, and where it came from.
    #[serde(default)] pub put: Put,
    /// It doesn't fit with the code it has to go into, and how far that is.
    #[serde(default)] #[ts(optional = nullable)] pub solve: Option<Solve>,
    /// What its agent started and that goes on, or went on before.
    #[serde(default)] #[ts(as = "Option<Vec<Program>>", optional)] pub programs: Vec<Program>,
    /// The account of its agent. "": the usual one. `task.move` changes it.
    #[serde(default)] #[ts(as = "Option<Id>", optional)] pub account: Id,
    /// It waits at a limit that the user set.
    #[serde(default)] #[ts(optional = nullable)] pub capped: Option<Capped>,
    /// What the user went back from, the oldest first. See `task.back`.
    #[serde(default)] #[ts(as = "Option<Vec<KeptPart>>", optional)] pub kept: Vec<KeptPart>,
    /// The user switched on that it goes on by itself after a limit. See `task.goes_on`.
    #[serde(default)] #[ts(optional = nullable)] pub goes_on: Option<GoesOn>,
    /// For a task in the user's own folder (`works` is `folder`): what is open in that folder now. None: not known yet,
    /// or the folder has no Git of its own. Only for tasks that did something since the engine started, or that a window
    /// named in `git.look`. Looked at again after each turn, when a window connects or sends `git.look`, and otherwise
    /// every 30 seconds while a window is open. Only shown, and never saved.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional = nullable)] pub head: Option<Head>,
    /// For a task in its own copy: how many commits the project's branch (`Project::base`) has that the copy doesn't.
    /// 0: up to date. None: not known yet, merged, archived, or it can't be told, such as for a copy of a pull request or
    /// of a folder without Git. Looked at like `head`. Only shown, and never saved.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional = nullable)] pub behind: Option<u32>,
    /// The window's ID of the send that started it (`send` in `task.start` and `task.schedule`). None: started without
    /// one, such as by an automation or before Savrion kept it. It stays when the task is renamed.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional = nullable)] pub send: Option<String>,
    /// It runs somewhere else than on this computer. `works` is `alone` then. None: here.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional = nullable)] pub spot: Option<Spot>,
    /// The branch its copy began at and merges into, when the user chose another one than `Project::base`.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional = nullable)] pub from: Option<String>,
}

#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum CheckKind { Test, Types, Lint, Format, Build }

#[derive(Copy, Eq, Default)] #[serde(rename_all = "snake_case")]
pub enum CheckBy { #[default] Agent, User }

/// The last run of a check of this kind. One command of the agent can be several kinds, with one result.
pub struct Check {
    pub kind: CheckKind,
    /// The whole command, as in the step.
    pub command: String,
    /// The step in the chat.
    pub step: Id,
    pub ok: bool,
    /// The exit code, when the agent's program tells it.
    pub code: Option<i32>,
    /// When it ended.
    pub at: Time,
    #[ts(type = "number")] pub ms: u64,
    /// The agent changed a file after it ran, so the result may be old.
    pub edited_after: bool,
    /// The agent ran it as a step, or the user with `task.checks.run`. Then `step` is the id in `check.done`.
    #[serde(default)] pub by: CheckBy,
}

/// The user's own checks of a project, kept by Savrion and never in the project or the copy, so an agent can't change
/// them. Each runs on its own, in this order, with `cmd /c` in the copy of the task.
pub struct CheckList {
    pub checks: Vec<OwnCheck>,
    /// The longest one check may take. Then it's ended with everything it started.
    pub seconds: u32,
}
/// One line of the list. `command` is the user's own, and runs as it is written.
pub struct OwnCheck { pub kind: CheckKind, pub command: String }

/// The user's checks that run now, with the commands as they are shown. `at`: the one that runs, from 0.
pub struct ChecksRun { pub commands: Vec<String>, pub at: u32, pub began: Time }

/// `done` of `of` files have a copy. Both 0: the count isn't known yet.
#[derive(Copy, Eq, Default)]
pub struct Keeping { pub done: u32, pub of: u32 }

/// The first message waits here until delivery or an explicit review.
pub struct Schedule {
    #[ts(type = "number")] pub at: u64,
    pub review: bool, pub revision: String,
    /// What an approved plan will actually run with. Only set for Plan first.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional = nullable)] pub after_plan: Option<Setting>,
}

pub struct Queued {
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional = nullable)] pub schedule: Option<Schedule>,
    pub id: Id, pub text: String, pub files: Vec<String>, pub when: When,
    /// Held back until then, also when the agent has nothing to do. Then it goes as `when` says. See `queue.hold`.
    #[serde(default)] #[ts(optional = nullable)] pub until: Option<Time>,
    /// The name of the limit of the task's agent that `until` waits for, such as "5 hours".
    #[serde(default)] #[ts(optional = nullable)] pub limit: Option<String>,
    /// There was no internet when it had to go. True: it waits until there is, also after a restart, and then goes as `when`
    /// says. False: the user sends it anyway, with `queue.hold` without a time.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional = nullable)] pub offline: Option<bool>,
}

/// When a message reaches an agent that is busy.
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum When { /** Stops the running step. */ Now, AfterStep, WhenDone }

#[derive(Copy, Eq)]
pub struct Context { pub used: u32, pub max: u32 }

pub struct Moving {
    pub agent: AgentKind, pub model: Option<String>,
    /// At this time, or earlier when `limit` is used up first.
    pub at: Option<Time>,
    /// The name of a limit of the task's agent, such as "5 hours".
    pub limit: Option<String>,
    #[serde(default)] #[ts(optional = nullable)] pub account: Option<Id>,
}

pub struct MergeWait { /** Until then Undo works. */ pub until: Time, pub into: String, /** The merge has begun. */ pub started: bool }

/// Something went wrong, in plain words, and what the user can do.
pub struct Problem { pub kind: ProblemKind, pub text: String, /** The raw message, behind Details. */ pub detail: Option<String> }

#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
/// `git_missing`: no Git on this computer, or one that is too old. `git_untrusted`: another Windows account owns the folder, so
/// Git doesn't touch it; `git.trust` changes that. `folder_gone`: a project isn't at its place; `project.move` changes that.
/// `taken`: something else has that name now, so nothing was put there.
/// `git_name`: Git doesn't know who a commit is from; `git.name` changes that.
/// `chat_lost`: the agent doesn't have its own copy of the chat anymore, so it can't go on with it.
/// The ones with `github`: GitHub's own program isn't installed; nobody is signed in there; the account may not do this;
/// GitHub asked to wait; the project isn't on GitHub; the pull request or branch changed since the user looked.
pub enum ProblemKind { AgentMissing, /** It's here, but this version can't work with Savrion. */ AgentOld, SignedOut, PlanLimit, Offline, AgentCrashed, EngineRestarted, MergeConflict, FolderBusy, Git, ChatLost, GithubMissing, GithubSignedOut, GithubNoRights, GithubWait, GithubNone, GithubMoved, GitMissing, GitUntrusted, FolderPrograms, GitName, FolderGone, Taken, Other }

pub struct AgentInfo {
    pub kind: AgentKind,
    /// None: it didn't say. See `found`.
    pub version: Option<String>,
    /// The program is on this computer. Found but without a version: it didn't answer yet, for example because a virus
    /// scanner still reads it. The engine asks again by itself.
    #[serde(default)] pub found: bool,
    /// None: we don't know until it runs.
    pub signed_in: Option<bool>,
    pub models: Vec<Model>,
    /// Verified defaults for new subagents on the usual account. Missing means unavailable.
    #[serde(default, skip_serializing_if = "Vec::is_empty")] #[ts(as = "Option<Vec<String>>", optional)] pub subagent_models: Vec<String>,
    pub limits: Vec<Limit>,
    /// The saved resets of the usual account's plan. None: it has none, or its program doesn't say it.
    #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional = nullable)] pub resets: Option<Resets>,
    /// How long a turn of this user with this agent usually takes, per effort. Only an effort with enough turns of its
    /// own is here: no estimate is better than a wrong one.
    #[serde(default)] pub estimates: Vec<Estimate>,
    /// Claude only: there is an API key for it on this computer, which is paid per use. None: there isn't.
    #[serde(default)] #[ts(optional = nullable)] pub key: Option<AgentKey>,
    /// This version is older than any that Savrion was tried with: the program's own command to update it. It runs
    /// when the user clicks (`agent.update`), or by itself (`agents.new.read`). With `found` false: there is one, but so old that
    /// Savrion can't start it.
    #[serde(default)] #[ts(optional = nullable)] pub old: Option<String>,
    /// Only for an agent that speaks the Agent Client Protocol: OpenCode, and what the user added.
    #[serde(default)] #[ts(optional = nullable)] pub acp: Option<AcpInfo>,
    /// Claude Code and Codex: the accounts beside the usual one. All above is about the usual one.
    #[serde(default)] #[ts(as = "Option<Vec<Account>>", optional)] pub accounts: Vec<Account>,
    /// How the user calls the usual account.
    #[serde(default)] #[ts(optional = nullable)] pub usual: Option<String>,
    /// In what a limit on use can be set for it: only what it really says.
    #[serde(default)] #[ts(as = "Option<Vec<CapUnit>>", optional)] pub counts: Vec<CapUnit>,
}
/// Agents that are updated by themselves. `agents`: only those with something to say.
pub struct AgentsNew { pub on: bool, pub agents: Vec<AgentNew> }
pub struct AgentNew {
    pub agent: AgentKind,
    /// The last time that worked.
    pub updated: Option<AgentMoved>,
    /// Why it isn't the newest now, in words for the user.
    pub trouble: Option<String>,
}
pub struct AgentMoved { pub from: String, pub to: String, pub at: Time }
/// `plan`: the user is signed in with a plan too. `used`: the key is what pays. Until the user chose (`chosen`), the plan
/// goes first. `agent.key` chooses.
#[derive(Copy, Eq)]
pub struct AgentKey { pub plan: bool, pub used: bool, pub chosen: bool }
/// The middle of the last turns that ended by themselves, without the time a question waited for the user.
pub struct Estimate {
    /// None: the model's own default.
    pub effort: Option<Effort>,
    #[ts(type = "number")] pub ms: u64,
    /// How many turns it comes from.
    pub turns: u32,
}
pub struct Model { pub id: String, pub name: String, pub efforts: Vec<Effort>, pub default: bool }
/// A part of a plan, such as 5 hours or a week.
pub struct Limit { pub name: String, /** 0 to 100. */ pub used: f32, pub resets: Option<Time> }
}

// ---------- questions

types! {
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum QuestionKind { /** May I do this step? */ Permission, /** A choice only the user can make. */ Choice, /** Start with this plan? */ Plan }

pub struct Question {
    pub id: Id, pub kind: QuestionKind, pub asked: Time,
    /// Agents can ask several things at once. A permission has exactly one part.
    pub parts: Vec<Part>,
    /// The step this permission is about.
    pub step: Option<Step>,
    /// One edit that changes several files: all of them, `step` is the first. One answer counts for all, so show every
    /// file before someone can allow it. Empty when it's only `step`.
    #[serde(default)] pub steps: Vec<Step>,
    /// For a plan: what its own headings say. None when it has none of them.
    #[serde(default)] #[ts(optional = nullable)] pub plan: Option<PlanParts>,
}
/// Taken from the plan's own headings ("Done when", "Files to modify" and the like), never guessed.
pub struct PlanParts {
    /// The text under that heading, as the agent wrote it.
    pub done_when: Option<String>,
    /// The files under that heading.
    pub will_change: Vec<String>,
}
pub struct Part {
    pub title: String,
    /// One line about what happens.
    pub line: Option<String>,
    pub answers: Vec<Answer>,
    pub many: bool,
    /// The user can always type. This says whether that text is an answer here.
    pub free: bool,
}
pub struct Answer {
    pub id: String, pub label: String, pub line: Option<String>,
    /// Gets the bright button. Never set on an answer that allows something risky.
    pub main: bool,
    /// The agent's own preview of this choice, as text (Claude's `preview`): often a small drawing or code.
    #[serde(default)] #[ts(optional = nullable)] pub preview: Option<String>,
    /// A picture of this choice, from the top of the task copy. Only a picture file that is really inside the copy.
    #[serde(default)] #[ts(optional = nullable)] pub picture: Option<String>,
}
/// The answer to one part: chosen ids, or the user's own text.
pub struct Given { pub answers: Vec<String>, pub text: Option<String> }
}

// ---------- events: one line each in the chat file

types! {
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum StepKind { Read, Edit, Command, Web, Tool, Plan, Picture, /** The page in the browser tab. `file` is its picture. */ Page, /** A picture or speech with a connection of the user. It costs money. */ Make }

pub struct Step {
    pub id: Id, pub kind: StepKind,
    /// The whole command, or the path from the top of the project. Never cut off by the engine.
    pub title: String,
    /// What the agent says it's for.
    pub why: Option<String>,
    /// The file that is read or changed, from the top of the project.
    pub file: Option<String>,
    /// For edits.
    pub diff: Option<String>,
    /// What else it does, in our words and not the agent's: "Goes on in the background." An unknown input of a tool is
    /// written out as it came. Show all of it before someone can allow the step.
    #[serde(default)] pub more: Vec<String>,
}

pub struct Event {
    /// Of this line, not of the pipe. New versions read old lines.
    pub v: u32,
    #[ts(type = "number")] pub seq: u64,
    pub at: Time, pub task: Id, pub chat: Id, pub turn: u32,
    /// Set when a helper of the agent did this.
    pub helper: Option<Id>,
    #[serde(flatten)] #[ts(flatten)] pub body: Body,
}

pub struct TodoItem { pub text: String, pub state: TodoState }
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum TodoState { Open, Doing, Done }

#[serde(tag = "type", content = "data")]
pub enum Body {
    #[serde(rename = "turn.started")] TurnStarted {},
    #[serde(rename = "turn.done")] TurnDone { #[ts(type = "number")] ms: u64, lines: Lines },
    /// `text` is None when the user pressed Stop. Otherwise it says in our words why Savrion ended the turn.
    #[serde(rename = "turn.stopped")] TurnStopped { #[ts(type = "number")] ms: u64, #[serde(default)] text: Option<String> },
    #[serde(rename = "turn.failed")] TurnFailed { problem: Problem },

    #[serde(rename = "message.user")] User { id: Id, text: String, files: Vec<String> },
    /// The agent stopped or crashed before it read this message, and it left the queue. The text can go back in the box.
    #[serde(rename = "message.unsent")] Unsent { id: Id, text: String, files: Vec<String> },
    /// The finished text. While it's being written, `Change::Delta` has the same id.
    #[serde(rename = "message.agent")] Agent { id: Id, text: String },
    #[serde(rename = "thinking")] Thinking { id: Id, text: String, #[ts(type = "number")] ms: u64 },

    #[serde(rename = "step.started")] StepStarted { step: Step },
    /// This step went without a question, because of something the user allowed before. Comes just before it starts.
    #[serde(rename = "step.allowed")] StepAllowed { step: Id, rule: Id, /** Only in this task. */ task: bool },
    /// Before this command deleted them, Savrion moved away what nobody could bring back: `went`, with how large it is. With
    /// `left` it couldn't, so the command didn't run. Comes just before the step.
    #[serde(rename = "step.rescued")] StepRescued { step: Id, went: Vec<String>, left: Vec<LeftAlone>, #[ts(type = "number")] bytes: u64 },
    /// Before a command that can change any file, Savrion makes a copy of every file in the folder of the user. These have
    /// none, so what is changed in them can't come back: the largest first, at most 200 of `count`. `why`: not one copy could
    /// be made, and there are no files here. `ran`: false: the command didn't run and the agent heard why. Each file is only
    /// told once in a task. Comes just before the step.
    #[serde(rename = "step.unkept")] StepUnkept { step: Id, files: Vec<LeftAlone>, count: u32, why: Option<String>, ran: bool },
    /// `output` is the part worth showing, at most 4,000 characters. The rest is in the file `full`.
    /// `code`: the exit code of a command, when the agent's program tells it.
    #[serde(rename = "step.done")] StepDone { step: Step, ok: bool, #[ts(type = "number")] ms: u64, output: Option<String>, full: Option<String>, #[serde(default)] #[ts(optional = nullable)] code: Option<i32> },
    /// Pictures that came from a tool or from the agent itself, or that Savrion made for it. Each of `files` is a whole path among
    /// our own files, as in `message.user`, and goes with the task. With `step` they belong to that step and come just before
    /// it's done. Without, they stand in the answer. `why`: our words when some aren't shown.
    #[serde(rename = "pictures")] Pictures { step: Option<Id>, files: Vec<String>, why: Option<String> },
    /// A check of the user's list began, with `task.checks.run`: not the agent's. `step.title` is the command, the kind
    /// is `command`. Its output comes as `Change::Delta` with the step's id.
    #[serde(rename = "check.started")] CheckStarted { step: Step, kind: CheckKind },
    /// Like `step.done`. `ended`: our words when it didn't end by itself: stopped, too long, or it couldn't start.
    #[serde(rename = "check.done")] CheckDone { step: Step, kind: CheckKind, ok: bool, #[ts(type = "number")] ms: u64, output: Option<String>, full: Option<String>, code: Option<i32>, ended: Option<String> },

    /// A step that gets the copy ready began. Not the agent's. `step.title` is the command, or the names of the files.
    /// Its output comes as `Change::Delta` with the step's id.
    #[serde(rename = "setup.started")] SetupStarted { step: Step, what: SetupWhat },
    /// Like `check.done`. `note`: a few words on how it went, such as "612 packages", or why it didn't.
    #[serde(rename = "setup.done")] SetupDone { step: Step, what: SetupWhat, end: SetupEnd, #[ts(type = "number")] ms: u64, note: Option<String>, output: Option<String>, full: Option<String>, code: Option<i32> },

    #[serde(rename = "question.asked")] Asked { question: Question },
    /// In Full access: without the user the agent decides this itself at `until`. None: it waits for the user after all.
    #[serde(rename = "question.waits")] Waits { question: Id, until: Option<Time> },
    #[serde(rename = "question.answered")] Answered { question: Id, given: Vec<Given>, /** "you", "away" when nobody was there in Full access, or the rule that answered. */ by: String },
    /// The answer was taken back, and the question is open again. It can be answered as if nothing happened.
    /// An answer was taken back, and its question is open again. `closed`: the questions that came after the answer and
    /// that this closed (they did not close without an answer). `put_back`: the files that are as they were before the
    /// answer again, and `steps`: the edits of those files.
    #[serde(rename = "question.reopened")] Reopened {
        question: Id,
        #[serde(default)] closed: Vec<Id>,
        #[serde(default)] put_back: Vec<String>,
        #[serde(default)] steps: Vec<Id>,
    },
    /// The agent stopped or crashed before an answer came.
    #[serde(rename = "question.expired")] Expired { question: Id },

    /// A subagent began, or one that was done goes on. `asked`: what it has to do, in the words of whoever started it.
    /// `parent`: the subagent that started it. `stop`: `subagent.stop` works.
    #[serde(rename = "helper.started")] HelperStarted { id: Id, title: String, #[serde(default)] #[ts(optional = nullable)] parent: Option<Id>, #[serde(default)] #[ts(optional = nullable)] asked: Option<String>, #[serde(default)] #[ts(optional = nullable)] role: Option<String>, #[serde(default)] #[ts(optional = nullable)] model: Option<String>, #[serde(default)] stop: bool },
    /// More became known about a subagent. None: nothing new about that. `tokens` is all it used until now.
    #[serde(rename = "helper.info")] HelperInfo { id: Id, model: Option<String>, #[ts(type = "number | null")] tokens: Option<u64>, stop: Option<bool> },
    /// `end` and `why` (why it failed) are None in old lines.
    #[serde(rename = "helper.done")] HelperDone { id: Id, ok: bool, #[serde(default)] #[ts(optional = nullable)] end: Option<HelperEnd>, #[serde(default)] #[ts(optional = nullable)] why: Option<String> },

    #[serde(rename = "usage")] Usage { #[ts(type = "number")] input: u64, #[ts(type = "number")] cached: u64, #[ts(type = "number")] output: u64, /** US dollars, only when it's paid per use and the agent says it. */ #[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional = nullable)] cost: Option<f64> },
    #[serde(rename = "plan.limit")] PlanLimit { limits: Vec<Limit> },
    #[serde(rename = "context.size")] ContextSize { context: Context },
    #[serde(rename = "context.compacted")] Compacted {},
    /// The agent began to sum up the older messages, which can take minutes. `context.compacted` follows, or any other event.
    #[serde(rename = "context.compacting")] Compacting {},
    /// The agent can't reach its company and tries again by itself. It's over with the next event of the agent.
    #[serde(rename = "connection.waiting")] ConnectionWaiting { /** The first one is 1. */ attempt: u32, /** None: unknown. */ next: Option<Time> },
    /// The agent's own list of what it's going to do. Each one takes the place of the one before.
    #[serde(rename = "todo")] Todo { items: Vec<TodoItem> },

    /// The code as it was at this moment. Saved before every message of the user.
    #[serde(rename = "snapshot")] Snapshot { commit: String },
    /// The task went on with another agent. `handover`: what the new agent is told with the next message, in our words
    /// and the user's. `notes`: the file that goes along, partly written by the old agent. Show it as a quiet line.
    #[serde(rename = "agent.moved")] Moved { from: AgentKind, to: AgentKind, model: Option<String>, handover: String, notes: String, /** From or to another account than the usual one. */ #[serde(default)] #[ts(optional = nullable)] account: Option<MovedAccount> },
    #[serde(rename = "setting.changed")] SettingChanged { setting: Setting, model: Option<String>, effort: Option<Effort> },
    #[serde(rename = "merge.waiting")] MergeWaiting { until: Time, into: String },
    #[serde(rename = "merge.undone")] MergeUndone {},
    /// Savrion closed during the 10 seconds or the merge itself, and nothing was merged. `text` says it in our words.
    #[serde(rename = "merge.stopped")] MergeStopped { text: String },
    #[serde(rename = "merge.done")] MergeDone { commit: String, into: String, lines: Lines },

    /// The task goes on somewhere else: see `task.place`. `stayed`: files that didn't come along, and why.
    #[serde(rename = "task.placed")] Placed { from: WorksIn, to: WorksIn, /** None: without one. */ project: Option<Id>, folder: Option<String>, brought: Vec<String>, stayed: Vec<LeftAlone> },
    /// After `task.undo`. `commit` is how it was just before: `task.undo` with that as `from` takes the Undo back.
    #[serde(rename = "files.undone")] Undone { undo: Undo, commit: String },
    /// Where the agent was in its own chat just before a message of the user. `at` is its own number of that place, and with
    /// it the agent itself can go back there. `whole`: everything it said until then is in there. Nothing to show.
    #[serde(rename = "chat.point")] Point { agent: AgentKind, #[serde(default)] account: Id, model: Option<String>, effort: Option<Effort>, session: Option<String>, at: Option<String>, whole: bool },
    /// The user went back to an earlier message, and what came after is in the chat `kept`: see `Task::kept`. `undo`: what
    /// happened to the files. None: they stayed. `brought`: it was the other way around, and the newer part came back.
    #[serde(rename = "chat.back")] Back { kept: Option<Id>, messages: u32, undo: Option<Undo>, forgets: Forgets, #[serde(default)] brought: bool, #[serde(default)] #[ts(optional = nullable)] problem: Option<Problem> },
    /// This chat began as a part of another one, and that one is still there as it was.
    #[serde(rename = "chat.branched")] Branched { task: Id, title: String },
    /// A limit stopped it, and it went on by itself when that started again.
    #[serde(rename = "goes.on")] WentOn {},
    /// After `task.commit`.
    #[serde(rename = "commit.done")] Committed { commit: String, branch: String, message: String, lines: Lines },

    /// A picture or speech, made with a connection of the user. It comes when the request begins, and once more with the same
    /// `id` when the thing is there or didn't come, also after its turn. The newest one counts.
    /// `about`: the words that it is made from. `file`: a whole path among our own files. None with a `trouble`: it didn't
    /// come. None without one: it's on its way, as long as `connect.making` says so.
    /// `size`: width and height, as asked and then as it is. `from`: the picture that it changes.
    #[serde(rename = "made")] Made { id: Id, kind: MadeKind, about: String, service: ConnectService, file: Option<String>, trouble: Option<String>, size: Option<[u32; 2]>, shape: Option<String>, from: Option<String>, voice: Option<String>, cost: MadeCost },

    /// Our own words about this task, such as what its copy can't hold. Never the agent's.
    #[serde(rename = "note")] Note { text: String },

    /// Shown as a grey line and never a crash.
    #[serde(rename = "unknown")] Unknown { #[ts(type = "unknown")] raw: Value },
}
}

// ---------- window to engine

types! {
/// What the window sends. Every request gets exactly one `Reply` with the same id.
pub struct Request { #[ts(type = "number")] pub id: u64, #[serde(flatten)] #[ts(flatten)] pub call: Call }

#[serde(tag = "cmd", content = "args")]
pub enum Call {
    /// The first message. Anything else before it closes the connection. After the reply comes one `Push::Snapshot`.
    #[serde(rename = "hello")] Hello { v: u32, secret: String },

    #[serde(rename = "project.add")] ProjectAdd { folder: String },
    #[serde(rename = "project.trust")] ProjectTrust { folder: String, stamp: String, trust: bool },
    /// Takes it out of the list. Files stay.
    #[serde(rename = "project.remove")] ProjectRemove { project: Id },
    /// Clones a repository into a new folder `<into>/<name>` and adds it. `url`: a web address, `git@host:path`,
    /// `owner/name` on GitHub, or a folder on this computer. Plain `git clone` with the user's own Git and its sign-in;
    /// Savrion keeps no passwords. `id` is the window's own name for it (letters, digits, - and _, at most 64), for `Change::Cloning` and
    /// Stop. A clone that fails or is stopped leaves nothing. The reply is `Project`.
    #[serde(rename = "project.clone")] ProjectClone { id: Id, url: String, into: String },
    #[serde(rename = "project.clone.stop")] ProjectCloneStop { id: Id },
    /// A new empty folder `<into>/<name>` with Git in it, added as a project. `commit`: also a first commit with nothing in
    /// it, only when the user agreed. The reply is `Project`.
    #[serde(rename = "project.new")] ProjectNew { into: String, name: String, commit: bool },
    /// The user's own checks of the project, and a suggestion read from the project's folder (nothing runs for that).
    /// The reply is `Checks`. `saved` is None until the user confirmed a list once with `project.checks.set`.
    #[serde(rename = "project.checks")] ProjectChecks { project: Id },
    /// Keeps the list the user confirmed, as it is shown to them. An empty list is allowed. The reply is `Checks`.
    #[serde(rename = "project.checks.set")] ProjectChecksSet { project: Id, checks: CheckList },
    /// From now on this asks again, at once. An id that is gone is fine.
    #[serde(rename = "allow.remove")] AllowRemove { rule: Id },
    /// Whether a question in Full access waits for the user, however long. Otherwise the agent decides after a minute.
    #[serde(rename = "away.read")] AwayRead {},
    #[serde(rename = "away.set")] AwaySet { waits: bool },
    /// Undo of `allow.remove`, until Savrion closes. The window only names the rule: it can't make one.
    #[serde(rename = "allow.bring_back")] AllowBringBack { rule: Id },
    /// What gets every new copy of the project ready, and what Savrion found for it. Nothing runs for that, and no value
    /// of a file goes to the window. The reply is `Setup`.
    #[serde(rename = "project.setup")] ProjectSetup { project: Id },
    /// Keeps the list the user confirmed, exactly as it was shown. New tasks use it from now on. The reply is `Setup`.
    #[serde(rename = "project.setup.set")] ProjectSetupSet { project: Id, setup: SetupList },

    /// The user types on New task with these choices. One agent for that starts now, and `task.start` with the same choices
    /// takes it. Any other choice, or 2 minutes without this call, ends it. Only for `works: folder`. The reply is `Done`.
    #[serde(rename = "agent.warm")] AgentWarm { project: Id, agent: AgentKind, account: Id, model: Option<String>, effort: Option<Effort>, setting: Setting, works: WorksIn },

    /// `works`: None for what the project had last. `project` "" starts a chat without one, whatever `works` says.
    #[serde(rename = "task.start")] TaskStart { project: Id, text: String, files: Vec<String>, agent: AgentKind, model: Option<String>, effort: Option<Effort>, setting: Setting, #[serde(default)] #[ts(optional = nullable)] works: Option<WorksIn>,
        /// Requires an explicit account and an adapter with verified fallback behavior.
        #[serde(default)] #[ts(optional = nullable)] subagent_model: Option<String>,
        /// What an approved plan goes on with, when the task begins with Plan first. None: Full access.
        #[serde(default)] #[ts(optional = nullable)] after_plan: Option<Setting>,
        /// None: what the project uses.
        #[serde(default)] #[ts(optional = nullable)] account: Option<Id>,
        /// The window's own ID for this send, kept on the task as `Task::send`. The window finds the task by it after a crash.
        /// The same ID again starts nothing: the reply is the task that it started, also when that is deleted now. With other
        /// words or files it's refused.
        #[serde(default)] #[ts(optional = nullable)] send: Option<String>,
        /// Only with an own copy: the branch it begins at, and merges into. None: `Project::base`. One that is only on a remote
        /// also becomes a branch on this computer. Nothing is opened in the user's folder.
        #[serde(default)] #[ts(optional = nullable)] from: Option<BranchRef> },
    /// Starts a task somewhere else than on this computer. A separate call, so an engine that doesn't know it can't
    /// start it here instead. `on`: a `Computer::id`, or "" for the cloud of the agent. `folder`: the whole path there,
    /// and for the cloud a folder here that comes from GitHub, or "" for none. The reply is `Task`.
    #[serde(rename = "task.start_at")] TaskStartAt { on: Id, folder: String, text: String, files: Vec<String>, agent: AgentKind, model: Option<String>, effort: Option<Effort>, setting: Setting,
        /// Of this computer, so only for the cloud.
        #[serde(default)] #[ts(optional = nullable)] account: Option<Id>,
        #[serde(default)] #[ts(optional = nullable)] send: Option<String> },
    /// The user's other computers. Connects to none of them. `look`: also ask Windows which Linuxes it has, which starts a
    /// program. The reply is `Computers`, also of the next four.
    #[serde(rename = "computers.read")] ComputersRead { look: bool },
    /// `kind` `ssh`: `address` is what the user types after `ssh`. `wsl`: the name of a Linux. Doesn't connect yet. One
    /// that was removed gets its tasks back.
    #[serde(rename = "computer.add")] ComputerAdd { kind: SpotKind, name: String, address: String },
    #[serde(rename = "computer.change")] ComputerChange { id: Id, name: String, address: String },
    /// Nothing changes on that computer, and its tasks stay in the list.
    #[serde(rename = "computer.remove")] ComputerRemove { id: Id },
    /// Connects, and looks which agents are there. That it can't is in the list and not an error.
    #[serde(rename = "computer.check")] ComputerCheck { id: Id },
    /// The folders in a folder there, to choose one. "": the home folder. The reply is `ComputerFolders`.
    #[serde(rename = "computer.folders")] ComputerFolders { id: Id, folder: String },
    /// Like task.start, with the first message held until `at` (milliseconds since 1970).
    /// A separate call means an older engine cannot silently send the message immediately.
    #[serde(rename = "task.schedule")] TaskSchedule {
        project: Id, text: String, files: Vec<String>, agent: AgentKind, model: Option<String>,
        #[serde(default)] #[ts(optional = nullable)] subagent_model: Option<String>,
        effort: Option<Effort>, setting: Setting, #[ts(type = "number")] at: u64,
        #[serde(default)] #[ts(optional = nullable)] works: Option<WorksIn>,
        #[serde(default)] #[ts(optional = nullable)] after_plan: Option<Setting>,
        #[serde(default)] #[ts(optional = nullable)] account: Option<Id>,
        #[serde(default)] #[ts(optional = nullable)] send: Option<String>,
        #[serde(default)] #[ts(optional = nullable)] from: Option<BranchRef> },
    /// The task goes on somewhere else with everything that was said. `project` "" and `alone`: without one. `bring`: the
    /// files it made, or for a copy its changes, come along; what is already there is never overwritten. An error while
    /// the agent works. The reply is `Task`, and the chat gets `task.placed`.
    #[serde(rename = "task.place")] TaskPlace { task: Id, project: Id, works: WorksIn, bring: bool },
    /// Takes out what this task changed since `from`, the commit of a `snapshot` event (None: since it started), in
    /// `files` or in all of them. What you or another task changed later stays. `look`: only says what would happen. The
    /// reply is `Undo`. Also for a copy.
    #[serde(rename = "task.undo")] TaskUndo { task: Id, from: Option<String>, files: Option<Vec<String>>, look: bool },
    /// What a commit of this task would be. Only for a task that works in a folder with Git. The reply is `CommitDraft`.
    #[serde(rename = "task.commit.draft")] TaskCommitDraft { task: Id },
    /// Commits what this task changed on the open branch, with the user's own Git. Their other changes, and what they
    /// staged, stay as they are. `seen`: the draft's `state`. `leave`: files that stay out. The reply is `Task`.
    #[serde(rename = "task.commit")] TaskCommit { task: Id, seen: String, message: String, leave: Vec<String> },
    /// The agent of the task writes the text of that commit, without the files in `leave`. It uses the user's plan. Nothing is
    /// committed. The reply is `Text`.
    #[serde(rename = "task.commit.write")] TaskCommitWrite { task: Id, leave: Vec<String> },
    /// Saves a file of the task somewhere else. `to` is a whole path. `over`: the user agreed to replace what is there.
    #[serde(rename = "task.save")] TaskSave { task: Id, path: String, to: String, over: bool },
    /// What nobody could bring back if these files and folders went away now. Before something is deleted, not after. Without
    /// `paths`: of the whole folder. It first keeps what it can keep, and changes nothing in the folder. The reply is `Lost`.
    #[serde(rename = "task.lost")] TaskLost { task: Id, paths: Vec<String> },
    /// What was moved away before a command deleted it, the newest first, also of tasks and projects that are gone. Savrion
    /// never empties this by itself. The reply is `Held`.
    #[serde(rename = "held.read")] HeldRead {},
    /// Puts it back where it was, or with another `name` in the same folder. Never over something that is there now: then
    /// nothing moves, and the problem is `taken`. The reply is `Done`.
    #[serde(rename = "held.back")] HeldBack { id: Id, #[serde(default)] #[ts(optional = nullable)] name: Option<String> },
    /// Deletes it for good, after the user agreed. The reply is `Done`.
    #[serde(rename = "held.delete")] HeldDelete { id: Id },
    /// `until` and `limit` hold it back, as `queue.hold` does: also when the agent has nothing to do.
    /// `send`: the window's own ID for this message, 26 letters and digits that begin with the time, as the engine's own IDs.
    /// It becomes the ID in the queue and in the chat. The same ID again sends nothing: the reply is the task when the message
    /// is there, and a problem when the user has it back or when the words are others. Only when `World::once` says so.
    #[serde(rename = "task.send")] TaskSend { task: Id, text: String, files: Vec<String>, when: When, #[serde(default)] #[ts(optional = nullable)] until: Option<Time>, #[serde(default)] #[ts(optional = nullable)] limit: Option<String>, #[serde(default)] #[ts(optional = nullable)] send: Option<Id> },
    /// The user types in this chat. When its agent isn't there it starts now, so that it's ready at `task.send`. No message
    /// goes and nothing of a plan is used, and nothing shows it. When that can't be, nothing happens. The reply is `Done`.
    #[serde(rename = "task.warm")] TaskWarm { task: Id },
    #[serde(rename = "task.unqueue")] TaskUnqueue { task: Id, queued: Id },
    /// Confirm the exact scheduled draft and current destination after reviewing them.
    #[serde(rename = "queue.approve")] QueueApprove { task: Id, queued: Id, revision: String },
    /// Ask to send the saved message now, retaining its ID and attachments.
    #[serde(rename = "queue.promote")] QueuePromote { task: Id, queued: Id },
    #[serde(rename = "task.answer")] TaskAnswer { task: Id, question: Id, given: Vec<Given> },
    /// Works for 6 seconds after the answer. Stops what it started and opens the same question again. The reply is `Done`,
    /// or `Text` with one sentence for the user when something already ran that can't be taken back.
    #[serde(rename = "task.answer.undo")] TaskAnswerUndo { task: Id, question: Id },
    /// The user is busy with this question, so it no longer answers itself. See `question.waits`.
    #[serde(rename = "question.wait")] QuestionWait { task: Id, question: Id },
    /// Only for messages the agent doesn't have yet. An error says it was too late.
    #[serde(rename = "queue.edit")] QueueEdit { task: Id, queued: Id, text: String },
    /// Puts it before that other one. None: at the end.
    #[serde(rename = "queue.move")] QueueMove { task: Id, queued: Id, before: Option<Id> },
    /// Takes back `task.unqueue`: the same message, with its id, its place and its time. It never starts an agent: when
    /// nothing works anymore it waits for the user. An error when the engine doesn't have it anymore, also after a
    /// restart, and for a message with a schedule.
    #[serde(rename = "queue.back")] QueueBack { task: Id, queued: Id },
    /// Holds a waiting message back until `until`, or with `limit` (a `Limit::name` of the task's agent) until that limit
    /// starts again. Both None: it goes as soon as it can. Also for a message to an agent that has nothing to do. It
    /// still goes after a restart of the engine, but not after Stop. An error when Savrion doesn't know when that limit
    /// starts again.
    #[serde(rename = "queue.hold")] QueueHold { task: Id, queued: Id, until: Option<Time>, limit: Option<String> },
    #[serde(rename = "task.stop")] TaskStop { task: Id },
    /// Goes on with another agent, in the same copy and chat. A task that works is stopped first, and then goes on by
    /// itself; an open question is closed. The new agent gets a handover with the next message: see `Body::Moved`. The
    /// reply is `Task`, once it's moved. `model`: None for the agent's default.
    /// With `until` or `limit` it moves later instead: at that time, or as soon as that limit of the task's agent is used
    /// up, and with both at whichever comes first. Until then it is `Task::moving`; it still happens after a restart of the engine. The reply is `Task` at once.
    #[serde(rename = "task.move")] TaskMove { task: Id, agent: AgentKind, model: Option<String>, #[serde(default)] #[ts(optional = nullable)] until: Option<Time>, #[serde(default)] #[ts(optional = nullable)] limit: Option<String>,
        /// Also to another account of the same agent. None: what the project uses.
        #[serde(default)] #[ts(optional = nullable)] account: Option<Id>,
        /// What the user made of the text of `task.handover`. None: as Savrion writes it.
        #[serde(default)] #[ts(optional = nullable)] handover: Option<String> },
    /// What another agent would be told now, for the user to read and change first. Changes nothing. The reply is `Text`.
    #[serde(rename = "task.handover")] TaskHandover { task: Id },
    /// What `task.back` would do from this message of the user. Also while the agent works. The reply is `Back`.
    #[serde(rename = "task.back.look")] TaskBackLook { task: Id, message: Id },
    /// Goes back to just before this message. What came after leaves the chat and is kept: see `Task::kept`. The agent
    /// forgets it. A task that works is stopped first. `files`: the files go back too, as an Undo does it, and `seen` are
    /// the ones the user saw for that. When it would be others, nothing happens and the reply is `Back`. Otherwise it's
    /// `Task`.
    #[serde(rename = "task.back")] TaskBack { task: Id, message: Id, files: bool, seen: Vec<String>, /** Files that stay as they are, because the user says so. */ #[serde(default)] leave: Vec<String> },
    /// Brings a kept part back, with its files. What was said in the meantime is kept in its place. The reply is `Task`.
    #[serde(rename = "task.back.undo")] TaskBackUndo { task: Id, kept: Id },
    /// A new chat that goes on from here, and this one stays as it is. `upto`: a message. One of the user isn't in the new
    /// chat itself, so it can be changed; one of the agent is. None: everything. A task with its own copy gets another
    /// copy, with the files as they were at that moment. Otherwise the new chat works in the same folder, with the files as
    /// they are now. The reply is the new `Task`.
    #[serde(rename = "task.branch")] TaskBranch { task: Id, upto: Option<Id> },
    /// Whether this task goes on by itself when a limit that stopped it starts again. It still does after a restart of
    /// Savrion. Stop takes it back for that time. The reply is `Task`.
    #[serde(rename = "task.goes_on")] TaskGoesOn { task: Id, on: bool },
    /// Takes back a move that waits. An error when none waits.
    #[serde(rename = "task.move.cancel")] TaskMoveCancel { task: Id },
    #[serde(rename = "task.continue")] TaskContinue { task: Id },
    /// A question about a chat, also while its agent works. A temporary copy of the agent answers it: it only reads, the chat
    /// itself doesn't change, and nothing of it is kept but how much it used. `id`: the window makes it, and `Change::Aside`
    /// has it. `before`: what was asked on the side earlier. An error for an agent that can't: only Claude Code and Codex
    /// can. The reply is `Aside`, once it's all there.
    #[serde(rename = "aside.ask")] AsideAsk { id: Id, task: Id, text: String, before: Vec<AsideSaid> },
    #[serde(rename = "aside.stop")] AsideStop { id: Id },
    /// Only on the user's click: runs the project's saved checks in the copy of the task, one after the other. This runs
    /// the task's changed code on this computer, without a sandbox: say so, with the commands, before. An error when no
    /// list is saved, it's empty, or the agent works. While they run, messages wait and Merge isn't possible. Each result
    /// comes as `check.started` and `check.done` in the chat and in `Task::checks`. The reply is `Task` at once.
    #[serde(rename = "task.checks.run")] TaskChecksRun { task: Id },
    /// Ends the check that runs, with everything it started, and the rest doesn't run. An error when none run.
    #[serde(rename = "task.checks.stop")] TaskChecksStop { task: Id },
    /// Gets the copy ready with what is left of the project's saved list: what failed, what was stopped and what is new in
    /// it. Only on the user's click. While the agent works it waits until that is done. The reply is `Task` at once.
    #[serde(rename = "task.setup.run")] TaskSetupRun { task: Id },
    /// Ends this step, with everything it started. The steps after it still run. Also takes back one that waits.
    #[serde(rename = "task.setup.stop")] TaskSetupStop { task: Id, step: Option<Id> },
    /// None leaves a value as it is.
    #[serde(rename = "task.set")] TaskSet { task: Id, title: Option<String>, setting: Option<Setting>, model: Option<String>, effort: Option<Effort> },
    /// Puts the files back as they were at that snapshot. The chat stays.
    #[serde(rename = "task.restore")] TaskRestore { task: Id, commit: String },
    /// Stops the agent first if it works. The chat and a snapshot stay for 30 days, see `Task::deleted`.
    #[serde(rename = "task.delete")] TaskDelete { task: Id },
    /// Takes the delete back. The agent doesn't go on by itself.
    #[serde(rename = "task.bring_back")] TaskBringBack { task: Id },

    /// Starts a program of `Task::programs` again, as it was. Only on the user's own click: it runs without a sandbox. The
    /// reply comes at once, and `Change::Task` says how it goes.
    #[serde(rename = "task.program.start")] TaskProgramStart { task: Id, program: Id },
    /// Ends it, with everything it started. The reply comes when it's gone.
    #[serde(rename = "task.program.stop")] TaskProgramStop { task: Id, program: Id },
    /// Takes it off the list, also when it runs: then it ends.
    #[serde(rename = "task.program.forget")] TaskProgramForget { task: Id, program: Id },
    /// Looks if they are still there. For when the user opens the chat.
    #[serde(rename = "task.program.look")] TaskProgramLook { task: Id },

    /// On top of the list, or not anymore. The reply is `Task`, also of the next two.
    #[serde(rename = "task.pin")] TaskPin { task: Id, pinned: bool },
    /// Stops the agent and closes the terminals. The chat and the code stay. False brings it back.
    #[serde(rename = "task.archive")] TaskArchive { task: Id, archived: bool },
    /// Puts it away until then: see `Put::later`. `later` None brings it back.
    #[serde(rename = "task.later")] TaskLater { task: Id, later: Option<LaterUntil> },

    /// Which chats of Claude Code and Codex are on this computer. Only reads. The reply is `Old`.
    #[serde(rename = "old.look")] OldLook {},
    /// Brings over the chats of these projects, by `OldProject::key`. They are in the list at once, and what was said is
    /// copied after that, or as soon as a chat is opened. Their own files never change. The reply is `Brought`.
    #[serde(rename = "old.bring")] OldBring { keys: Vec<String>, /** What their agents may do when they go on here. */ setting: Setting },
    /// The newest messages in any chat with all of these words. The reply is `Said`.
    #[serde(rename = "said.find")] SaidFind { text: String, limit: u32 },

    /// Saved events before `before` (none: the newest), oldest first. `helper`: only what this subagent did, with its
    /// start and end. `main`: without what subagents did, except their questions.
    #[serde(rename = "chat.read")] ChatRead { chat: Id, #[ts(type = "number | null")] before: Option<u64>, limit: u32, #[serde(default)] #[ts(optional = nullable)] helper: Option<Id>, #[serde(default)] #[ts(as = "Option<bool>", optional)] main: bool },
    /// Every subagent of a task, in the order they began. After that each change comes as `Change::Subagent`.
    #[serde(rename = "subagents.read")] SubagentsRead { task: Id },
    /// Stops one subagent and those it started. The agent goes on, and what it changed stays.
    #[serde(rename = "subagent.stop")] SubagentStop { task: Id, helper: Id },
    /// The whole output of a step, by the name in `StepDone::full`.
    #[serde(rename = "chat.output")] ChatOutput { chat: Id, full: String },

    /// What the task changed since `from`, the commit of a `snapshot` event of this task. None: since it started.
    #[serde(rename = "task.files")] TaskFiles { task: Id, #[serde(default)] from: Option<String> },
    /// The text of a file in the task's copy, also one that didn't change. `path` is from the top of the project. The reply
    /// is `Text`. An error when it's outside the copy, holds secrets, isn't text or is too large.
    #[serde(rename = "task.read")] TaskRead { task: Id, path: String },
    /// A Word, Excel, PowerPoint, CSV or TSV file of the task's copy, to look at. The same rules as `task.read`. The reply is
    /// `Text`: `Shown` of crates/documents as JSON.
    #[serde(rename = "task.document")] TaskDocument { task: Id, path: String },
    /// What is in one folder of the task's copy, for the Files tab: `folder` from the top with `/`, "" for the top. The
    /// reply is `Tree`. Then this window gets `Change::Tree` when what is in the folder changes, until `task.tree.close`.
    /// `.git` is never in it, and a link is never followed.
    #[serde(rename = "task.tree")] TaskTree { task: Id, folder: String },
    /// The window doesn't show this folder anymore, nor any inside it.
    #[serde(rename = "task.tree.close")] TaskTreeClose { task: Id, folder: String },
    /// The window shows this file. The same rules as `task.read`. The reply is `FileAt`. Then this window gets `Change::FileAt` when
    /// something writes it again, also with the same size, or takes it away, until `task.file.close`.
    #[serde(rename = "task.file.watch")] TaskFileWatch { task: Id, path: String },
    #[serde(rename = "task.file.close")] TaskFileClose { task: Id, path: String },
    /// A text file, to change it. Unlike `task.read` never through a link. The reply is `TextFile`. An error says why this one
    /// can't be changed here: it has secrets, isn't text, is read-only, or has signs that a save would lose.
    #[serde(rename = "task.text")] TaskText { task: Id, path: String },
    /// Saves a text file in one step: a crash leaves the old one or the new one. `state`: what the window knows is in the file;
    /// None: it knows that there is no file. The reply is `Written`, or `Differs` when that isn't so anymore, and then nothing
    /// changed. To save over it all the same, ask again with the state in that reply.
    #[serde(rename = "task.write")] TaskWrite { task: Id, path: String, text: String, form: TextForm, state: Option<String> },
    /// Makes an empty file or a folder, with the folders around it that aren't there yet. An error when something has that name.
    #[serde(rename = "task.make")] TaskMake { task: Id, path: String, folder: bool },
    /// Gives a file or folder another name or place, never in the place of something else.
    #[serde(rename = "task.rename")] TaskRename { task: Id, from: String, to: String },
    /// Puts files and folders in the Recycle Bin. `forever`: deletes them at once instead, only after a clear question. The
    /// reply is `Removed`.
    #[serde(rename = "task.remove")] TaskRemove { task: Id, paths: Vec<String>, #[serde(default)] forever: bool },
    /// Takes them out of the Recycle Bin again, by `Binned::back`. The reply is `Removed` with what is back in `gone`.
    #[serde(rename = "task.remove.undo")] TaskRemoveUndo { task: Id, back: Vec<Id> },
    /// Looks for text in all files where the task works, without what Git ignores, files that aren't text and files with
    /// secrets. The reply is `Done` at once. What is found comes to this window as `Change::Search` with this `id`, which
    /// the window makes up, and the last one has `end`. A window has one search: a new one ends the last.
    /// `exact`: capitals count. `word`: only whole words.
    #[serde(rename = "task.search")] TaskSearch { task: Id, id: Id, text: String, #[serde(default)] exact: bool, #[serde(default)] word: bool },
    /// Ends the search of this window. Its last `Change::Search` never comes.
    #[serde(rename = "task.search.stop")] TaskSearchStop {},

    /// A terminal for the user in the task's copy, with the user's own shell (PowerShell, else cmd). It runs without a
    /// sandbox, like checks: only the user types in it, and the agent never sees it. It ends with the task. The reply
    /// is `Term`; then `term.attach`. `runs`: the window types a command of the project first. On Windows that needs
    /// Command Prompt, because checks run through it too: PowerShell refuses `npm` on many computers, and its old version
    /// doesn't know `&&`.
    #[serde(rename = "term.open")] TermOpen { task: Id, cols: u16, rows: u16, #[serde(default)] runs: bool },
    /// What it showed so far (the last 1 MB), as `TermText`. From then on this window gets `Change::TermOutput`, and says
    /// with `term.ack` how far it has drawn. What it was too late for is skipped: then the next `at` is further.
    #[serde(rename = "term.attach")] TermAttach { term: Id },
    /// What the user typed or pasted, as the terminal sends it (`\r` for Enter). The reply comes once it's taken.
    #[serde(rename = "term.input")] TermInput { term: Id, data: String },
    /// The window has drawn the output until `at`. More only comes while less than 256 KB isn't acked. The shell waits for
    /// it, but after 2 seconds without an ack it goes on.
    #[serde(rename = "term.ack")] TermAck { term: Id, #[ts(type = "number")] at: u64 },
    #[serde(rename = "term.resize")] TermResize { term: Id, cols: u16, rows: u16 },
    /// Ends it with everything that it started, and takes it away.
    #[serde(rename = "term.close")] TermClose { term: Id },
    /// Goes on with this chat in the agent's own terminal program. Until that ends, or `term.close` ends it, no message goes
    /// out from here. What was said there comes in the chat. The reply is `Term`; then `term.attach`.
    #[serde(rename = "task.terminal")] TaskTerminal { task: Id, cols: u16, rows: u16 },
    #[serde(rename = "task.diff")] TaskDiff { task: Id, file: String, #[serde(default)] from: Option<String> },
    /// This agent looks at everything the task changed. It can only read, and uses the user's plan. The reply is `AiReview`, once
    /// it's done.
    #[serde(rename = "task.review")] TaskReview { task: Id, agent: AgentKind, model: Option<String> },
    /// The last one since the engine started, and which agent looks now. `wait`: only once nobody looks anymore. The reply is
    /// `AiReview`.
    #[serde(rename = "task.review.read")] TaskReviewRead { task: Id, wait: bool },
    /// Stops what `task.review` or `task.commit.write` started for this task. The reply is `Done`.
    #[serde(rename = "task.aside.stop")] TaskAsideStop { task: Id },
    /// It's over: what it used, and a line for the chat. A window can't send it.
    #[serde(skip)] #[ts(skip)] TaskAside { task: Id, agent: AgentKind, account: Id, used: Vec<Body>, note: Option<String> },
    /// Its agent has to close when it has nothing to do, because its program is about to be replaced. A window can't send it.
    #[serde(skip)] #[ts(skip)] TaskRest { task: Id },
    /// Starts the 10 seconds. Does one commit on the base branch of the user's own folder afterwards. `seen` is the `state`
    /// of the `Files` that the user looked at. An error when the copy is different by now, also after the 10 seconds.
    #[serde(rename = "task.merge")] TaskMerge { task: Id, seen: String, message: Option<String> },
    #[serde(rename = "task.merge.undo")] TaskMergeUndo { task: Id },
    /// Ends the 10 seconds at once. The same checks, for the same `seen`.
    #[serde(rename = "task.merge.now")] TaskMergeNow { task: Id },

    /// Keeps an automation. `id` None: a new one. `on`: it may start by itself from now on. An error when the plan can't
    /// work, such as a project that is gone. What was missed before this moment never starts. The reply is `Auto`.
    #[serde(rename = "auto.set")] AutoSet { id: Option<Id>, plan: AutoPlan, on: bool },
    #[serde(rename = "auto.on")] AutoOn { id: Id, on: bool },
    /// Starts it at once, also when it's off. An error when a run still goes on. The reply is `Auto`.
    #[serde(rename = "auto.run")] AutoRunNow { id: Id },
    /// Ends the run that goes on, with its task. What was done stays in the task.
    #[serde(rename = "auto.stop")] AutoStop { id: Id },
    /// The same plan again, switched off. The reply is `Auto`.
    #[serde(rename = "auto.copy")] AutoCopy { id: Id },
    /// It never starts again. A run that goes on ends by itself, and its tasks stay.
    #[serde(rename = "auto.delete")] AutoDelete { id: Id },
    /// Takes the delete back. It's on again if it was.
    #[serde(rename = "auto.bring_back")] AutoBringBack { id: Id },
    /// Runs that are over, newest first, from before the run `before`. `id` None: of all automations. The reply is `AutoRuns`.
    #[serde(rename = "auto.runs")] AutoRuns { id: Option<Id>, before: Option<Id>, limit: u32 },
    /// When this would start next, and when it would have started last week. Starts nothing. The reply is `AutoWeek`.
    #[serde(rename = "auto.week")] AutoWeek { project: Id, starts: Starts },
    /// Runs the command that looks first once, only on the user's click, and starts no agent. The reply is `AutoLook`.
    #[serde(rename = "auto.look")] AutoLook { project: Id, command: String },
    /// Ends that command.
    #[serde(rename = "auto.look.stop")] AutoLookStop {},
    /// Puts a comment of a run on GitHub, with exactly this text. `at`: which of `AutoRun::comments`. The reply is `Auto`.
    #[serde(rename = "auto.post")] AutoPost { id: Id, run: Id, at: u32, text: String },
    /// The user doesn't want that comment, or with `back` wants it after all.
    #[serde(rename = "auto.post.drop")] AutoPostDrop { id: Id, run: Id, at: u32, back: bool },
    /// Keeping the computer awake while an agent works, or an automation starts soon. The reply is `Awake`.
    #[serde(rename = "awake.read")] AwakeRead {},
    #[serde(rename = "awake.set")] AwakeSet { on: bool, battery: bool },
    /// Whether work that a restart of Savrion cut off goes on by itself. Off until the user wants it. Work that is cut off
    /// again soon after waits for the user all the same. The reply is `Again`.
    #[serde(rename = "again.read")] AgainRead {},
    #[serde(rename = "again.set")] AgainSet { on: bool },

    /// What Savrion knows of a project on GitHub, after asking GitHub as `age` says. Ask only for a screen that someone
    /// looks at. `pages`: how many times 100 issues (0 is 1). The reply is `GitHub`, also when GitHub can't be reached:
    /// then `problem` says why and the lists are the last known. `Change::GitHub` follows each time something changes.
    #[serde(rename = "github.read")] GithubRead { project: Id, what: GitHubWhat, age: GitHubAge, #[serde(default)] pages: u32 },
    /// One pull request with its files and comments. The reply is `Pull`.
    #[serde(rename = "github.pull")] GithubPull { project: Id, number: u32, age: GitHubAge },
    /// One issue with its comments. The reply is `Issue`.
    #[serde(rename = "github.issue")] GithubIssue { project: Id, number: u32 },
    /// Why a check of CI failed, by `Ci::id`. The reply is `Why`.
    #[serde(rename = "github.why")] GithubWhy { project: Id, check: String },
    /// The whole log of a check. The reply is `Text`.
    #[serde(rename = "github.log")] GithubLog { project: Id, check: String },
    /// The user has read this file of a pull request, or hasn't after all. It counts for this `head` only.
    #[serde(rename = "github.seen")] GithubSeen { project: Id, number: u32, head: String, file: String, read: bool },
    /// Only on the click that showed exactly this, with `repo` as it was on the screen. The reply is `Posted`.
    #[serde(rename = "github.post")] GithubPost { project: Id, repo: String, post: Post },
    /// Merges on GitHub: 10 seconds from now, or with `when_passed` as soon as CI passes. Only exactly `head`, and only
    /// into `into`: a newer commit or another branch ends it. It also waits after a restart. The reply is `Done`; see `Pull::merging`.
    #[serde(rename = "github.merge")] GithubMerge { project: Id, repo: String, number: u32, head: String, into: String, way: MergeWay, when_passed: bool },
    #[serde(rename = "github.merge.undo")] GithubMergeUndo { project: Id, number: u32 },
    /// Writes down a part of GitHub for an agent, quoted as the words of others. The reply is `Quote`: `path` for `files`
    /// of a message, `text` is exactly what the agent gets.
    #[serde(rename = "github.quote")] GithubQuote { project: Id, part: GitHubPart },
    /// A new task from an issue, or on the branch of a pull request (`pull`). `quote`: the `path` of a `Quote`. The rest is
    /// as in `task.start`. Nothing is posted. The reply is `Task`.
    #[serde(rename = "github.task")] GithubTask { project: Id, number: u32, pull: bool, title: String, quote: Option<String>, text: String, files: Vec<String>, agent: AgentKind, model: Option<String>, effort: Option<Effort>, setting: Setting, #[serde(default)] #[ts(optional = nullable)] after_plan: Option<Setting>, /** It clashes with the branch it goes into: the agent puts them together first, as `task.solve` does. */ #[serde(default)] #[ts(as = "Option<bool>", optional)] solve: bool, /** As in `task.start`. Only when `World::once` says so. */ #[serde(default)] #[ts(optional = nullable)] send: Option<String> },
    /// Suggests a branch, title and text for the pull request of a task. The reply is `PullDraft`.
    #[serde(rename = "github.draft")] GithubDraft { task: Id },
    /// Commits what `seen` names, pushes it to `branch_repo` and opens the pull request. `leave`: files that stay out. Only
    /// on the click that showed all of this. The reply is `Task` with `Task::github`.
    #[serde(rename = "task.pull")] TaskPull { task: Id, seen: String, repo: String, branch_repo: String, branch: String, into: String, title: String, text: String, message: String, leave: Vec<String>, reviewers: Vec<String>, draft: bool },
    /// Commits and pushes what is new to the branch the task already has. The reply is `Task`, or `Theirs` when someone
    /// else pushed there first; then nothing was pushed. `after`: put it behind `Theirs::head`. Nothing is ever overwritten.
    #[serde(rename = "task.push")] TaskPush { task: Id, seen: String, branch_repo: String, branch: String, message: String, leave: Vec<String>, after: Option<String> },
    /// Signs in with GitHub's own program, through the user's browser. The reply is `Done`; then `Change::GitHubSignIn`
    /// has the code. Savrion never sees the sign-in itself.
    #[serde(rename = "github.signin")] GithubSignIn {},
    #[serde(rename = "github.signin.stop")] GithubSignInStop {},
    /// Only inside the engine: the pull request of this task was merged on GitHub.
    #[serde(skip)] #[ts(skip)] PullMerged { task: Id, pull: Pull },

    /// The agent of the task puts its work and the newest code together, in its copy and never in the user's folder. The
    /// copy is saved first. `text`: what the user wants with it. Nothing merges or is pushed by this. The reply is `Task`.
    #[serde(rename = "task.solve")] TaskSolve { task: Id, #[serde(default)] #[ts(optional = nullable)] text: Option<String> },
    /// Puts the copy back as it was before `task.solve`. What the agent made of it stays in the task's history. The reply
    /// is `Task`.
    #[serde(rename = "task.solve.back")] TaskSolveBack { task: Id },
    /// The engine itself found this, or found that it fits again. A window can't send it.
    #[serde(skip)] #[ts(skip)] TaskClashes { task: Id, found: Option<Solve> },
    /// What a question on the side used. A window can't send it.
    #[serde(skip)] #[ts(skip)] TaskAsideUsed { task: Id, agent: AgentKind, body: Body },
    /// A restart cut this task off, and it goes on by itself. A window can't send it.
    #[serde(skip)] #[ts(skip)] TaskGoesAgain { task: Id },
    /// The engine looked where the task stands: `Task::head` and `Task::behind`. A window can't send it.
    #[serde(skip)] #[ts(skip)] TaskStands { task: Id, head: Option<Head>, behind: Option<u32> },
    /// The window came to the front, or opened `task`: look again at the branch in the user's folders and how far copies
    /// are behind. From then on that task is looked at too, as every task that did something since the engine started.
    /// Cheap, and the answer comes later as a change of the task. The reply is `Done` at once.
    #[serde(rename = "git.look")] GitLook { #[serde(default)] #[ts(optional = nullable)] task: Option<Id> },
    /// The answer to a clash of two tasks: which one goes first. `text` goes along to the agent that puts them together.
    /// Without `first` the question stays open and `text` goes to both tasks. The reply is `Done`.
    #[serde(rename = "clash.answer")] ClashAnswer { id: Id, first: Option<Id>, #[serde(default)] #[ts(optional = nullable)] text: Option<String> },
    /// Gets what is new on GitHub into the branch that is open in the user's folder, only on their click. When it doesn't
    /// fit, or would touch a file with changes they didn't commit, nothing changes and the problem names the files. The
    /// reply is `Pulled`.
    #[serde(rename = "project.pull")] ProjectPull { project: Id },
    /// The branches of a project. Only reads, and doesn't ask the internet. The reply is `Branches`.
    #[serde(rename = "project.branches")] ProjectBranches { project: Id },
    /// Opens another branch in the user's own folder, only on their click. Changes they didn't commit come along. When one of
    /// those would be overwritten, a task works in the folder, or Git is halfway with something, nothing changes and the
    /// problem says what to do. The reply is `BranchOpened`.
    #[serde(rename = "project.branch.open")] ProjectBranchOpen { project: Id, branch: BranchRef },
    /// Makes a new branch where the folder is now, and opens it. No file changes. The reply is `BranchOpened`.
    #[serde(rename = "project.branch.new")] ProjectBranchNew { project: Id, name: String },

    /// Saves a pasted picture or a long text, because agents can only read files. `data` is base64. The reply is `Text` with
    /// the whole path, for `files` of a message. It stays as long as the task it's sent to. Never sent: 30 days.
    #[serde(rename = "file.keep")] FileKeep { name: String, data: String },
    /// What a file is that the user adds, and what the agent can use of it: text of Word, Excel, PowerPoint and PDF, and a JPEG
    /// of an iPhone photo. That can take up to half a minute. Asking again with `give` of an earlier reply costs nothing. The reply is `Look`.
    #[serde(rename = "file.look")] FileLook { file: String, /** Used once. */ #[serde(default)] #[ts(as = "Option<String>", optional = nullable)] password: Option<Password> },
    /// The answer to `Push::Page`.
    #[serde(rename = "page.done")] PageDone { id: Id, said: PageSaid },

    /// Files and folders by name, for `@` in the message box: of the copy of `task`, and without one what a new task of the
    /// project will have. The best first. `first`: names to put higher, such as what changed or was opened last, the most
    /// wanted first; without `text` these come first, then the top of the project. `limit` 0 only reads the names, so that
    /// the next one answers at once. The reply is `Found`.
    #[serde(rename = "files.find")] FilesFind { project: Id, task: Option<Id>, text: String, first: Vec<String>, limit: u32 },

    /// The user's own rules for agents. The reply is `Rules`.
    #[serde(rename = "rules.read")] RulesRead {},
    /// Keeps the whole list. Every agent hears it with the next message of its task. The reply is `Rules`.
    #[serde(rename = "rules.set")] RulesSet { rules: Vec<HouseRule> },
    /// What tasks used in the last days, from the chats on this computer, also of tasks that are gone from the list. The
    /// reply is `Usage`.
    #[serde(rename = "usage.read")] UsageRead { days: u32 },
    /// What runs now and what it takes. Takes half a second. The reply is `Resources`.
    #[serde(rename = "resources.read")] ResourcesRead {},
    /// How much Savrion keeps on this computer. Reads every folder, so it can take a while. The reply is `Storage`.
    #[serde(rename = "storage.read")] StorageRead {},

    /// The folder of a project moved or got another name: from now on it is this one. Its tasks, chats and settings stay.
    /// An error when a task works there, or when this folder is of another project. The reply is `Project`.
    #[serde(rename = "project.move")] ProjectMove { project: Id, folder: String },
    /// What a clone of this project lacks. Only reads. The reply is `Extras`.
    #[serde(rename = "project.extras")] ProjectExtras { project: Id },
    /// Gets that, only on the click that showed `from`. Runs `git lfs pull` and `git submodule update --init` in the user's
    /// folder. The reply is `Extras`, with what still lacks. `project.clone.stop` with `id` ends it.
    #[serde(rename = "project.extras.get")] ProjectExtrasGet { project: Id, id: Id },
    /// After the problem `git_untrusted`, only on the click that showed this folder: from now on the user's Git trusts it,
    /// although another Windows account owns it. Adds one line to the user's own Git settings. The reply is `Done`.
    #[serde(rename = "git.trust")] GitTrust { folder: String },
    /// After the problem `git_name`: who commits are from, exactly as the user typed it. In Git's own settings of this project,
    /// or (`all`) of all of them. The reply is `Done`.
    #[serde(rename = "git.name")] GitName { project: Id, name: String, email: String, all: bool },
    /// Looks again if Git is installed. `Change::Git` follows when that is different. The reply is `Done`.
    #[serde(rename = "git.check")] GitCheck {},
    /// Ends the work of this `Wait`. What waited for it gets an error.
    #[serde(rename = "wait.stop")] WaitStop { id: Id },

    /// Looks again which agents are installed.
    #[serde(rename = "agents.check")] AgentsCheck {},
    /// The agents that Savrion knows by name, and which of them are on this computer. Only looks on the disk and starts
    /// nothing. The reply is `Known`.
    #[serde(rename = "agents.known")] AgentsKnown {},
    /// Only on the user's click: starts the agent's own sign-in, which opens the user's browser. The reply comes when that
    /// is over, with `Agents` as they are then. Again: the one that waits ends first.
    #[serde(rename = "agent.signin")] AgentSignIn { agent: AgentKind, /** "": the usual one. */ #[serde(default)] #[ts(as = "Option<Id>", optional)] account: Id },
    /// What the sign-in page gave the user, for the program that waits. It goes straight on and is kept nowhere.
    #[serde(rename = "agent.signin.code")] AgentSignInCode { code: String },
    /// What waited gets the problem `signed_out`.
    #[serde(rename = "agent.signin.stop")] AgentSignInStop {},
    /// Whether the API key on this computer pays for this agent, and not the plan. Holds for what starts from now on. The
    /// reply is `Agents`.
    #[serde(rename = "agent.key")] AgentKey { agent: AgentKind, used: bool },
    /// On the user's click, after the window showed `command`: runs that, the agent's own way to update (`AgentInfo.old`).
    /// Another text than the engine knows is refused, and so is one while that agent works. A message that comes meanwhile
    /// waits. The reply is `AgentUpdated`, also when it didn't work.
    #[serde(rename = "agent.update")] AgentUpdate { agent: AgentKind, command: String },
    /// Whether Claude Code and Codex are updated by themselves while nothing works with them, and how that went. On until the
    /// user turns it off. The reply is `AgentsNew`. `Change::AgentsNew` follows when something of it changes.
    #[serde(rename = "agents.new.read")] AgentsNewRead {},
    #[serde(rename = "agents.new.set")] AgentsNewSet { on: bool },
    /// Ends that command and all it started, also halfway.
    #[serde(rename = "agent.update.stop")] AgentUpdateStop {},
    /// Only for OpenCode and what the user added: whether it can be used. Off: Savrion starts nothing of it. The reply is
    /// `Agents`.
    #[serde(rename = "agent.switch")] AgentSwitch { agent: AgentKind, on: bool },
    /// Only what the user typed and confirmed: another agent that speaks the Agent Client Protocol, with the command that
    /// starts it. No shell reads that command. An error when there is no such program. The reply is `Agents`.
    #[serde(rename = "agent.add")] AgentAdd { name: String, command: String },
    /// Takes one out that the user added. Its tasks stay and can go on with another agent. The reply is `Agents`.
    #[serde(rename = "agent.remove")] AgentRemove { agent: AgentKind },

    /// Another account of Claude Code or Codex. `folder`: one that the user has already. None: Savrion makes one. Nothing is
    /// copied into it. The reply is `Agents`, as for all of these. Signing in is `agent.signin`.
    #[serde(rename = "account.add")] AccountAdd { agent: AgentKind, name: String, folder: Option<String>, same: bool },
    /// Another name ("" is the usual account), or whether it gets what the usual one has.
    #[serde(rename = "account.set")] AccountSet { agent: AgentKind, account: Id, name: Option<String>, same: Option<bool> },
    /// Takes it off the list. Its folder stays. Not while one of its tasks works.
    #[serde(rename = "account.remove")] AccountRemove { agent: AgentKind, account: Id },
    /// Undo of that.
    #[serde(rename = "account.back")] AccountBack { agent: AgentKind, account: Id },
    /// Deletes the folder of one that is off the list, when Savrion made it: its sign-in, its settings and its chats there.
    #[serde(rename = "account.wipe")] AccountWipe { agent: AgentKind, account: Id },
    /// What new tasks of this project use.
    #[serde(rename = "account.use")] AccountUse { project: Id, agent: AgentKind, account: Id },
    /// Asks the agent's own program which resets this account has now, and how full its limits are. Uses nothing. The reply is
    /// `ResetOffer`.
    #[serde(rename = "reset.look")] ResetLook { agent: AgentKind, account: Id },
    /// Uses the reset of that offer. Only on the user's own yes: nothing in the engine asks for this by itself, and programs of an agent
    /// can't connect. It can't be undone. The reply is `ResetUsed`.
    #[serde(rename = "reset.use")] ResetUse { agent: AgentKind, account: Id, key: Id },
    /// The user comes back from the page where Claude's resets are used. Asks this agent once how full its limits are now, through
    /// its own program, and lets go on what waited for one that isn't full anymore. Uses nothing. The reply is `Done`.
    #[serde(rename = "reset.back")] ResetBack { agent: AgentKind, account: Id },
    /// Only inside the engine: a reset started these limits of the task's agent again, so what waited for them goes on.
    #[serde(skip)] #[ts(skip)] TaskLifted { task: Id, limits: Vec<String> },
    /// Makes or changes a limit on use. `used` and `more` in it mean nothing.
    #[serde(rename = "cap.set")] CapSet { cap: Cap },
    #[serde(rename = "cap.remove")] CapRemove { id: Id },
    /// What the user has in Claude Code and Codex, from their files: nothing starts. `project`: also what is in its folder.
    /// The reply is `Plugins`, as for all of these but the plan.
    #[serde(rename = "plugins.read")] PluginsRead { project: Option<Id> },
    /// Whether Savrion starts agents with it, everywhere or in one project. `on` null: in this project the same as
    /// everywhere. Kept by Savrion; no file of an agent changes.
    #[serde(rename = "plugins.switch")] PluginsSwitch { id: String, project: Option<Id>, on: Option<bool> },
    /// Only on the user's click: starts these servers for a moment, through their agent, to see if they work.
    #[serde(rename = "plugins.check")] PluginsCheck { ids: Vec<String>, project: Option<Id> },
    /// Signs an agent in to an online server, in the user's own browser. The agent keeps the sign-in; Savrion never has it.
    /// `Change::PlugSignIn` brings the page to open, and the reply is `Plugins` when it's over.
    #[serde(rename = "plugins.signin")] PluginsSignIn { id: String, agent: AgentKind, project: Option<Id> },
    /// Stops the sign-in that waits now.
    #[serde(rename = "plugins.signin.stop")] PluginsSignInStop {},
    /// The agent forgets its sign-in at this server.
    #[serde(rename = "plugins.signout")] PluginsSignOut { id: String, agent: AgentKind, project: Option<Id> },
    /// What an address, a command or a piece of settings would add. Nothing runs. The reply is `PluginPlan`.
    #[serde(rename = "plugins.look")] PluginsLook { text: String, name: Option<String> },
    /// Only after the user read the plan and said yes. `runs` is that of the plan: an error when it would be something else
    /// now. `write`: with the agent's own command, so that it is there outside Savrion too. `project`: only on in there.
    #[serde(rename = "plugins.add")] PluginsAdd { text: String, name: String, runs: String, agents: Vec<AgentKind>, write: bool, project: Option<Id> },
    /// Takes out what was added here, and nothing else.
    #[serde(rename = "plugins.remove")] PluginsRemove { id: String, project: Option<Id> },
    /// Brings back what `plugins.remove` took out last.
    #[serde(rename = "plugins.back")] PluginsBack { id: String, project: Option<Id> },
    /// What would be added, before anything is. A link is read with https and only from the place it names. Nothing of it runs, and
    /// no agent gets anything. The reply is `SkillPlan`.
    #[serde(rename = "skills.look")] SkillsLook { from: SkillFrom },
    /// Only after the user saw the plan with this `stamp`, or pressed Add on one of our own. `skills`: the names that were chosen.
    /// `project`: only on in there. `plugins.remove` and `plugins.back` work for it too. The reply is `Plugins`.
    #[serde(rename = "skills.add")] SkillsAdd { stamp: String, skills: Vec<String>, agents: Vec<AgentKind>, project: Option<Id> },
    /// What this project brings along: from its files only, nothing starts. The reply is `Brought`.
    #[serde(rename = "brought.read")] BroughtRead { project: Id },
    /// The user's answer, for these ids: yes or no. Refused when something in the project changed since `stamp`.
    #[serde(rename = "brought.answer")] BroughtAnswer { project: Id, stamp: String, yes: Vec<String>, no: Vec<String> },
    /// The services the user connected. The reply is `Connections`, as for all of these but the choices.
    #[serde(rename = "connect.read")] ConnectRead {},
    /// Tries the key without spending anything, and keeps it in the store of the system. Takes the place of an older one.
    #[serde(rename = "connect.add")] ConnectAdd { service: ConnectService, #[ts(type = "string")] key: ConnectKey },
    #[serde(rename = "connect.check")] ConnectCheck { service: ConnectService },
    /// Takes the key out of the store of the system.
    #[serde(rename = "connect.remove")] ConnectRemove { service: ConnectService },
    /// What can be chosen there. The reply is `ConnectChoices`.
    #[serde(rename = "connect.choices")] ConnectChoices { service: ConnectService, what: ConnectWhat },
    /// The voice, or the model for pictures.
    #[serde(rename = "connect.choose")] ConnectChoose { service: ConnectService, choice: ConnectChoice },
    /// The models of OpenRouter that stand in the menu of the agents that can use them.
    #[serde(rename = "connect.models")] ConnectModels { ids: Vec<String> },
    /// None: without one.
    #[serde(rename = "connect.limit")] ConnectLimit { service: ConnectService, limit: Option<SpendLimit> },
    /// Which service makes pictures, when more can.
    #[serde(rename = "connect.pictures")] ConnectPictures { service: ConnectService },
    /// Whether this one, the `id` of a `made`, is still on its way. The reply is `Making`, as for `connect.stop`.
    #[serde(rename = "connect.making")] ConnectMaking { id: Id },
    /// Stops only this one.
    #[serde(rename = "connect.stop")] ConnectStop { id: Id },
    /// The user wants one that didn't come once more. It takes the place of the old one in the chat.
    #[serde(rename = "connect.again")] ConnectAgain { task: Id, id: Id },
    /// Ends the engine at once, for Quit and for an update. An error when a task works or is being merged, and then the
    /// engine goes on. Open windows don't count.
    #[serde(rename = "engine.stop")] EngineStop {},
    /// Like engine.stop, but returns Calm without stopping if a website still runs.
    #[serde(rename = "engine.stopForUpdate")] EngineStopForUpdate {},
    /// What would be disturbed if Savrion ended now. The reply is `Calm`.
    #[serde(rename = "engine.calm")] EngineCalm {},
}
}

// ---------- engine to window

types! {
/// What the engine sends.
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Push {
    Reply { #[ts(type = "number")] id: u64, result: Outcome },
    /// Everything that exists, once. After that only changes.
    Snapshot { snapshot: World },
    /// At most one per 16 ms.
    Changes { changes: Vec<Change> },
    /// For the program of the window, which answers with `page.done`. The interface never gets it.
    Page { id: Id, task: Id, project: Id, what: PageDo },
}

#[serde(rename_all = "snake_case")]
pub enum Outcome { Ok(Reply), Err(Problem) }

#[serde(tag = "is", rename_all = "snake_case")]
pub enum Reply {
    Done,
    Project { project: Project },
    Task { task: Task },
    Events { events: Vec<Event>, /** There are older ones. */ more: bool },
    Text { text: String },
    Look { look: FileLook },
    /// `state` names exactly what is in the copy now. Give it to `task.merge`.
    Files { files: Vec<FileChange>, state: String },
    AiReview { agent: Option<AgentKind>, review: Option<AiReview> },
    /// `ended`: why it isn't done, in our words. None: the command says that it worked. `said`: the end of what it wrote.
    /// Whether there is a new version, `before` and `after` tell.
    AgentUpdated { agents: Vec<AgentInfo>, before: Option<String>, after: Option<String>, ended: Option<String>, said: String },
    Undo { undo: Undo },
    Calm { calm: Calm },
    Back { look: BackLook },
    CommitDraft { draft: CommitDraft },
    Lost { lost: Lost },
    Held { held: Vec<Held> },
    Away { waits: bool },
    Awake { awake: Awake },
    Again { on: bool },
    AgentsNew { new: AgentsNew },
    /// Tokens as in `Body::Usage`.
    Aside { text: String, #[ts(type = "number")] input: u64, #[ts(type = "number")] cached: u64, #[ts(type = "number")] output: u64 },
    Agents { agents: Vec<AgentInfo> },
    /// `offer` None: there is none to use. `used`: an earlier one that wasn't sure turns out to be used.
    ResetOffer { offer: Option<ResetOffer>, used: bool },
    /// `limits` and `left` as they are after it. `left` None: not known. `tasks`: how many go on because of it.
    ResetUsed { end: ResetEnd, limits: Vec<Limit>, left: Option<u32>, tasks: u32 },
    Known { agents: Vec<KnownAgent> },
    Checks { saved: Option<CheckList>, suggested: CheckList },
    Setup { setup: ProjectSetup },
    Computers { computers: Computers },
    ComputerFolders { folders: ComputerFolders },
    Tree { folder: String, entries: Vec<TreeEntry> },
    /// None: it isn't there.
    FileAt { at: Option<FileAt> },
    TextFile { file: TextFile },
    Written { state: String },
    /// Something else changed the file. `now` None: it's gone.
    Differs { now: Option<TextFile> },
    /// `no_bin`: nothing happened to these, because this place has no Recycle Bin or they don't fit in it.
    Removed { gone: Vec<Binned>, no_bin: Vec<String>, left: Vec<LeftAlone> },
    /// `fresh`: the names are as they are now. Otherwise they are read again at this moment: ask once more a little later.
    Found { hits: Vec<Hit>, fresh: bool },
    Term { term: TermInfo },
    Auto { auto: Automation },
    AutoRuns { runs: Vec<AutoRun>, /** There are older ones. */ more: bool },
    /// `note`: what these moments leave out, in our words.
    AutoWeek { next: Option<Time>, week: Vec<AutoMoment>, note: Option<String> },
    /// `ok`: it ended by itself without an error. No output and `ok`: there is nothing to do.
    AutoLook { ok: bool, output: String, #[ts(type = "number")] ms: u64 },
    /// Output of a terminal: `data` starts at `at`, counted in bytes of UTF-8 since it began.
    TermText { #[ts(type = "number")] at: u64, data: String },
    #[serde(rename = "github")] GitHub { github: GitHub },
    Pull { page: PullPage },
    Issue { page: IssuePage },
    Why { why: CiWhy },
    Quote { path: String, text: String },
    PullDraft { draft: PullDraft },
    /// `commits` 0: there was nothing new. `from`: such as `origin/main`.
    Pulled { commits: u32, files: u32, from: String },
    Branches { branches: Branches },
    BranchOpened { opened: BranchOpened },
    Theirs { theirs: Theirs },
    Rules { rules: Vec<HouseRule> },
    Usage { rows: Vec<UsageRow>, limits: Vec<UsageLimit> },
    Resources { resources: Resources },
    Storage { storage: Storage },
    Subagents { subagents: Vec<Subagent> },
    Extras { extras: Extras },
    Old { old: OldChats },
    Plugins { page: PlugPage },
    Brings { brought: Brought },
    PluginPlan { plan: PlugPlan },
    SkillPlan { plan: SkillPlan },
    Connections { connections: Connections },
    ConnectChoices { choices: Vec<ConnectChoice> },
    /// `draft`: how it looks so far, a file among our own that goes when the picture is there. Only some services send one.
    Making { going: bool, draft: Option<String> },
    /// How many chats and projects are new in the list.
    Brought { chats: u32, projects: u32 },
    /// `fresh`: every chat was looked through. Otherwise that still goes on: ask once more a little later.
    Said { said: Vec<SaidLine>, fresh: bool },
    /// The page of what was posted, and the number of a new issue.
    Posted { url: Option<String>, number: Option<u32> },
}

/// The last time a file was written, and its bytes. `time` is only there to compare.
pub struct FileAt {
    pub time: String,
    #[ts(type = "number")] pub size: u64,
}

/// One name in a folder of a copy. Folders first, then files, each by name without case.
pub struct TreeEntry {
    pub name: String,
    pub folder: bool,
    /// A link or junction: shown, never followed, never opened.
    pub link: bool,
    /// The project's `.gitignore` leaves it out of snapshots and Merge. A quiet mark: it's still listed.
    pub ignored: bool,
    /// Bytes, for files.
    #[ts(type = "number | null")] pub size: Option<u64>,
}

/// A terminal of the user. `shell`: "PowerShell" or "Command Prompt". `code`: the exit code once the shell ended; it
/// stays in the list until `term.close`.
pub struct TermInfo {
    pub id: Id, pub task: Id, pub shell: String, pub cols: u16, pub rows: u16,
    pub alive: bool, pub code: Option<i32>, pub began: Time,
    /// The chat itself goes on in it, in the agent's own program, which `shell` names. It isn't one of the user.
    #[serde(default)] #[ts(as = "Option<bool>", optional)] pub agent: bool,
    /// Whether it's still this chat, as the agent says itself. The user can open another one in it, and that one doesn't come
    /// back. None: this agent doesn't say it, or not yet.
    #[serde(default)] #[ts(optional)] pub same: Option<bool>,
}

pub struct World { pub projects: Vec<Project>, pub tasks: Vec<Task>, pub agents: Vec<AgentInfo>, /** As `Change::Looking`. */ #[serde(default)] #[ts(as = "Option<bool>", optional)] pub looking: bool, /** The limits that the user set. */ #[serde(default)] #[ts(as = "Option<Vec<Cap>>", optional)] pub caps: Vec<Cap>, /** What agents may do without a question, the newest last. */ #[serde(default)] pub allowed: Vec<AllowRule>, #[serde(default)] pub terms: Vec<TermInfo>, #[serde(default)] pub autos: Vec<Automation>, #[serde(default)] pub skills: Vec<SkillList>,
    /// Why there is no Git to work with: it isn't installed, or it's too old. Chats without a project work without it.
    #[serde(default)] pub git: Option<Problem>,
    #[serde(default)] pub waits: Vec<Wait>,
    /// Tasks that change the same lines.
    #[serde(default)] #[ts(as = "Option<Vec<TaskClash>>", optional)] pub clashes: Vec<TaskClash>,
    /// This engine knows `send` in `task.send` and `github.task`, so a message that comes again isn't sent twice. An older one says nothing and
    /// takes no notice of it.
    #[serde(default)] #[ts(as = "Option<bool>", optional)] pub once: bool }

#[serde(tag = "is", rename_all = "snake_case")]
pub enum Change {
    Project { project: Project }, ProjectGone { id: Id },
    Task { task: Task }, TaskGone { id: Id },
    /// Saved in the chat file.
    Event { event: Event },
    /// A subagent of this task began, did something or ended.
    Subagent { task: Id, subagent: Subagent },
    /// Text that is still being written. Not saved, so it's gone after a restart of the engine.
    Delta { task: Id, chat: Id, /** Of the message, thinking or step it belongs to. */ id: Id, kind: DeltaKind, add: String },
    /// The answer to `aside.ask` while it's written: `add` comes behind what was there. `doing`: what it reads now. Only for
    /// the window that asked.
    Aside { id: Id, add: String, doing: Option<String> },
    /// What the user could say next, as the agent guessed it after its turn. Nothing sends it by itself. Not saved, and gone
    /// as soon as something else happens in the chat.
    Suggested { task: Id, text: String },
    Agents { agents: Vec<AgentInfo> },
    /// The shell of the user still has to say where programs are, so an agent can be missing from the list that is on this
    /// computer. Off: the list is whole, and one that isn't in it is gone.
    Looking { on: bool },
    AgentsNew { new: AgentsNew },
    /// The whole list, also when what is used changed.
    Caps { caps: Vec<Cap> },
    /// How far a `project.clone` is. `phase` is Git's own words, such as "Receiving objects". `percent`: when Git says it.
    Cloning { id: Id, phase: String, percent: Option<u8> },
    /// The changed files of a task since its start, each time they were counted again: after a turn, after Undo of an
    /// answer, a restore, a merge, Undo of a merge and Bring back. The same as the `task.files` reply with `from` null.
    TaskFiles { task: Id, files: Vec<FileChange>, state: String },
    /// What is in a folder that the window asked for with `task.tree`, after it changed.
    Tree { task: Id, folder: String, entries: Vec<TreeEntry> },
    /// A file that the window asked for with `task.file.watch` was written again. None: it's gone.
    FileAt { task: Id, path: String, at: Option<FileAt> },
    /// What `task.search` found since the last one, sorted by path.
    Search { id: Id, files: Vec<SearchFile>, end: Option<SearchEnd> },
    Term { term: TermInfo }, TermGone { id: Id },
    Skills { list: SkillList },
    /// Git came, went or is too old. None: it's fine.
    Git { problem: Option<Problem> },
    /// The whole list, each time one begins or ends.
    Waits { waits: Vec<Wait> },
    /// The whole list, each time one comes, goes or is answered.
    Clashes { clashes: Vec<TaskClash> },
    /// The whole list, each time a rule is made, used, removed or brought back.
    Allowed { allowed: Vec<AllowRule> },
    /// How many chats from other programs still have to be copied. 0: all of them are here.
    OldLeft { left: u32 },
    Auto { auto: Automation }, AutoGone { id: Id },
    /// New output of a terminal that is attached, from `at` on.
    TermOutput { term: Id, #[ts(type = "number")] at: u64, data: String },
    #[serde(rename = "github")] GitHub { github: GitHub },
    /// A sign-in that goes on. `code` is typed at `url`, in the user's own browser. `done`: it's over; `problem` says if it
    /// didn't work.
    #[serde(rename = "github_signin")] GitHubSignIn { code: Option<String>, url: Option<String>, done: bool, problem: Option<Problem> },
    /// A sign-in of an agent that waits. `url`: its page, for when the browser didn't open. `code`: it can also take a code
    /// from that page. `wrong`: the last code wasn't right.
    #[serde(rename = "agent_signin")] AgentSignIn { agent: AgentKind, #[serde(default)] #[ts(as = "Option<Id>", optional)] account: Id, url: Option<String>, code: bool, wrong: bool },
    /// The page of a sign-in at an online server. Only the window that asked for it opens it.
    #[serde(rename = "plug_signin")] PlugSignIn { id: String, agent: AgentKind, url: String },
}
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum DeltaKind { Text, Thinking, Output }

#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum FileState { Added, Changed, Removed, Renamed }
pub struct FileChange {
    pub path: String, pub from: Option<String>, pub state: FileState, pub added: u32, pub removed: u32, pub binary: bool,
    /// What the agent itself said its last edit of this file was for. None when it said nothing. Never ours.
    #[serde(default)] #[ts(optional = nullable)] pub why: Option<String>,
    /// It changed while a command of this task ran that didn't name it, so it can also be of the user. Or another task worked
    /// in the same folder at that moment, and then it can be of either.
    #[serde(default)] pub maybe: bool,
}
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_event_is_one_flat_line() {
        let e = Event {
            v: 1,
            seq: 4,
            at: "2026-12-14T13:19:08Z".into(),
            task: "t".into(),
            chat: "c".into(),
            turn: 1,
            helper: None,
            body: Body::Agent {
                id: "m".into(),
                text: "Hi".into(),
            },
        };
        let j = serde_json::to_value(&e).unwrap();
        assert_eq!(
            j,
            json!({"v":1,"seq":4,"at":"2026-12-14T13:19:08Z","task":"t","chat":"c","turn":1,"helper":null,"type":"message.agent","data":{"id":"m","text":"Hi"}})
        );
        assert_eq!(serde_json::from_value::<Event>(j).unwrap(), e);
    }

    #[test]
    fn requests_and_replies_survive_the_trip() {
        let r: Request =
            serde_json::from_value(json!({"id":7,"cmd":"task.stop","args":{"task":"t"}})).unwrap();
        assert_eq!(
            r,
            Request {
                id: 7,
                call: Call::TaskStop { task: "t".into() }
            }
        );
        let r: Request =
            serde_json::from_value(json!({"id":8,"cmd":"agents.check","args":{}})).unwrap();
        assert_eq!(r.call, Call::AgentsCheck {});
        let p = Push::Reply {
            id: 7,
            result: Outcome::Ok(Reply::Done),
        };
        let j = serde_json::to_value(&p).unwrap();
        assert_eq!(j, json!({"t":"reply","id":7,"result":{"ok":{"is":"done"}}}));
        assert_eq!(serde_json::from_value::<Push>(j).unwrap(), p);
    }
}

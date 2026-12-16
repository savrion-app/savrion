//! Automations: work that starts by itself.
//!
//! What comes from GitHub has words of other people in it. Show them as text, and never as ours.

use super::*;

types! {
/// What the user decides about an automation. `auto.set` keeps it whole.
pub struct AutoPlan {
    pub name: String, pub project: Id,
    /// The instruction: the user's own words, and the first message of every task it starts.
    pub text: String,
    pub agent: AgentKind, pub model: Option<String>, pub effort: Option<Effort>,
    /// How much the agent may decide. Never more than this, and only a setting that can be chosen for a task.
    pub setting: Setting,
    pub starts: Starts,
    /// A command of the user that looks first, one line. It runs in the project's own folder, with the user's rights
    /// and without a sandbox, like checks. When it prints nothing, no agent starts. `$LAST_RUN` becomes the time of the run
    /// before.
    pub first: Option<String>,
    /// Runs once for what was missed while the computer was off. False: waits for the next time.
    pub catch_up: bool,
    /// The user's own limits. None of them is ever set by us.
    pub limit: AutoLimit,
    /// Switches itself off after this many failures in a row. None: never, it only says so.
    pub pause_after: Option<u32>,
    /// None: in its own copy, because the user may be working in the folder at that moment.
    #[serde(default)] #[ts(optional = nullable)] pub works: Option<WorksIn>,
    /// With Plan first: what it goes on with once the user approved the plan, from the window like in `task.start`.
    #[serde(default)] #[ts(optional = nullable)] pub after_plan: Option<Setting>,
    /// It may write on GitHub by itself, in the user's name. False: what it wants to write waits in `AutoRun::comments`.
    #[serde(default)] pub posts: bool,
}

#[derive(Copy, Eq, Default)]
pub struct AutoLimit {
    /// How long the agent may work in one run. Waiting for the user doesn't count.
    pub minutes: Option<u32>,
    /// About how much of the agent's plan one run may use, in percent of its first limit, such as "5 hours".
    pub percent: Option<u32>,
}

#[derive(Eq)] #[serde(tag = "on", rename_all = "snake_case")]
pub enum Starts {
    /// Only with Run now.
    Hand {},
    Time { every: Every },
    /// Files of the project's own folder changed, and then nothing for `quiet` minutes. What `.gitignore` leaves out
    /// doesn't count. `only`: a folder or file from the top (`docs`), or an ending (`*.md`). None: all of them.
    Files { only: Option<String>, quiet: u32 },
    /// A task of the project is done, or only when it's merged. Tasks that an automation started don't count, so
    /// automations never start each other in a circle.
    Task { merged: bool },
    /// Something new in the project's repository on GitHub. Savrion asks for it now and then, see `AutoGitHub::every`.
    /// `anyone`: also when somebody without write rights there did it. Accounts of programs (bots) never count, and
    /// neither does what an automation made itself.
    #[serde(rename = "github")] GitHub { event: GitHubEvent, anyone: bool },
}

#[derive(Eq)] #[serde(tag = "is", rename_all = "snake_case")]
pub enum GitHubEvent {
    /// `label`: only with this one, also when it gets it later.
    Issue { label: Option<String> },
    Pull {},
    /// Somebody else wrote or reviewed on an open pull request of the user.
    Talk {},
    /// The checks of the newest commit of this branch are done, and one failed. None: the main branch there.
    Check { branch: Option<String> },
}

/// `at` is in minutes after midnight, on the clock of this computer, also after that changed its time zone. A time that
/// is skipped when summer time begins moves along with the clock, and one that comes twice counts once.
#[derive(Eq)] #[serde(tag = "is", rename_all = "snake_case")]
pub enum Every {
    Day { at: u16 },
    Weekdays { at: u16 },
    /// 0 is Monday.
    Week { days: Vec<u8>, at: u16 },
    /// A day a month doesn't have becomes its last day.
    Month { day: u8, at: u16 },
    /// Counted from midnight, so it has to fit in a day: 15 minutes, 1 hour, 6 hours.
    Minutes { minutes: u16, weekdays: bool },
}

pub struct Automation {
    pub id: Id, pub plan: AutoPlan, pub on: bool, pub created: Time,
    /// The next time it starts, when it starts at a time and is on.
    pub next: Option<Time>,
    /// The run that goes on now. There is never more than one.
    pub running: Option<AutoRun>,
    /// How often it already has to start again once this run is over.
    pub waiting: u32,
    /// Failures in a row.
    pub fails: u32,
    /// Why Savrion switched it off, in our words. None: the user did, or it's on.
    pub paused: Option<String>,
    /// When the user deleted it. `auto.bring_back` works for 30 days.
    pub deleted: Option<Time>,
    /// The last seven that are over, newest last.
    pub runs: Vec<AutoRun>,
    /// How asking GitHub goes. None: it doesn't start by GitHub, it's off, or nobody asked yet.
    #[serde(default)] pub github: Option<AutoGitHub>,
}

pub struct AutoGitHub {
    pub repo: Option<String>,
    /// How many seconds lie between two questions now. So this is how late something new can be noticed.
    pub every: u32,
    /// It's this often because the computer runs on its battery.
    pub battery: bool,
    /// When GitHub last answered. What happened before the first answer never counts.
    pub looked: Option<Time>,
    /// Why the last question failed. It asks again by itself.
    pub problem: Option<Problem>,
    /// What started nothing, because the one who did it has no write rights.
    pub strangers: u32,
}

#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum AutoState {
    Starting,
    /// The command that looks first runs.
    Looking, Working,
    /// The agent asked something, and only the user can answer. Not for a choice in Full access: that one it makes itself.
    Waiting,
    Done,
    /// The command that looks first found nothing, so no agent started.
    Nothing,
    Failed,
    /// By the user, or at the user's own limit.
    Stopped,
}

/// Why it started.
#[serde(tag = "is", rename_all = "snake_case")]
pub enum AutoWhy {
    Hand {}, Time {},
    /// `files`: at most 100 names.
    Files { files: Vec<String>, count: u32 },
    Task { task: Id, title: String, merged: bool },
    /// `title` and `by` are words of others. For a failed check `title` has the names of the checks, and `by` the branch.
    #[serde(rename = "github")] GitHub {
        what: GitHubNews,
        number: Option<u32>,
        title: String,
        by: String,
        url: Option<String>,
        /// The user pressed Run now, to try it on something that happened before.
        #[serde(default)] tried: bool,
    },
}

#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum GitHubNews { Issue, Pull, Comment, Review, Check }

/// What an agent wants to say on GitHub. It stands there only when `state` is `posted`.
pub struct AutoComment {
    /// `owner/name`. None: the repository of the project.
    pub repo: Option<String>,
    pub number: u32, pub text: String, pub state: CommentState,
    pub url: Option<String>,
    /// Why it isn't there, or why that isn't sure.
    pub problem: Option<String>,
}
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum CommentState { Draft, /** On its way. */ Posting, Posted, /** The user doesn't want it. */ Dropped, /** Look on GitHub. */ Unsure }

/// It started later than planned. `why` is in our words.
pub struct AutoLate { pub planned: Time, pub why: String }

pub struct AutoRun {
    pub id: Id, pub auto: Id,
    /// The task it started. None: it didn't come that far. The task itself can be gone by now.
    pub task: Option<Id>,
    pub began: Time, pub ended: Option<Time>,
    pub why: AutoWhy, pub late: Option<AutoLate>,
    pub state: AutoState,
    /// What came of it in one line: the first words of the agent's last message, or ours when something went wrong.
    pub text: String,
    /// The raw message, or what the command printed.
    pub detail: Option<String>,
    pub lines: Lines,
    /// How long the agent worked, without waiting for the user.
    #[ts(type = "number")] pub ms: u64,
    /// About how much of that limit of the plan it used, in percent. None: the agent didn't say.
    pub used: Option<f32>, pub used_of: Option<String>,
    #[ts(type = "number")] pub tokens: u64,
    /// How often its time came while this run still went on. Those didn't start.
    pub skipped: u32,
    /// What only the user can do, as the agent named it at the end, and what couldn't be deleted safely. One per item.
    #[serde(default)] pub left: Vec<String>,
    /// How many choices it made itself, because nobody answered.
    #[serde(default)] pub decided: u32,
    #[serde(default)] pub comments: Vec<AutoComment>,
}

/// Keeping the computer awake. Off until the user wants it.
#[derive(Copy, Eq, Default)]
pub struct Awake {
    pub on: bool,
    /// Also on the battery.
    pub battery: bool,
    /// It's kept awake at this moment.
    pub now: bool,
    /// This system can't do it yet.
    pub cannot: bool,
}

/// A moment last week at which it would have started.
pub struct AutoMoment { pub at: Time, /** What happened then. None: it was only the time. */ pub what: Option<String> }
}

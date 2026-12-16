//! Pull requests, issues and CI. Everything here that has a text of someone else (titles, comments, logs, names of
//! branches) comes from strangers: show it as text, never run it, and never give it to an agent as the user's words.

use super::*;

types! {
/// How old an answer may be.
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum GitHubAge {
    /// What Savrion knows already. Never goes to the internet.
    Kept,
    /// Asks GitHub if something changed, for a screen that someone looks at.
    Looked,
    /// The same, and reads everything again. For the button.
    Again,
}
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum GitHubWhat { Pulls, Issues }

/// What Savrion knows about one project on GitHub.
pub struct GitHub {
    pub project: Id,
    /// `owner/name` where pull requests go. Name it in every click that posts something. None: not on GitHub.
    pub repo: Option<String>,
    /// The page of the repository.
    pub url: Option<String>,
    /// The account of the user.
    pub me: Option<String>,
    /// The account may push and merge.
    pub can_write: bool,
    /// The ways to merge that the repository allows, the usual one first.
    pub ways: Vec<MergeWay>,
    /// Open ones, the last changed first.
    pub pulls: Vec<Pull>,
    /// The last 30 that were merged, the newest first.
    pub merged: Vec<Pull>,
    /// Open ones, the last changed first.
    pub issues: Vec<Issue>,
    /// There are more open issues than these. Ask with `pages` one higher.
    pub more_issues: bool,
    /// When GitHub last confirmed each list. None: never.
    pub pulls_at: Option<Time>, pub issues_at: Option<Time>,
    /// Why the last question failed. The lists stay as they were then.
    pub problem: Option<Problem>,
    /// GitHub asked to wait until then.
    pub wait_until: Option<Time>,
}

#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum MergeWay { /** One commit. */ Squash, /** All commits and a merge commit. */ Merge, Rebase }

#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum PullState { Open, Draft, Merged, Closed }
/// Does it fit on the branch it goes into? `behind`: that branch has newer commits that GitHub wants in it first.
/// `blocked`: a rule of the repository, such as a missing approval.
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum Fits { Unknown, Clean, Clash, Behind, Blocked }
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum Verdict { /** Nobody has to approve it. */ None, Needed, Approved, ChangesAsked }
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum Risk { Low, Some, High }

pub struct Pull {
    pub number: u32, pub title: String, pub url: String,
    pub author: String,
    /// The user opened it.
    pub mine: bool,
    pub state: PullState,
    /// The newest commit. Give it back with everything that is about what the user saw.
    pub head: String,
    pub branch: String,
    /// `owner/name` of a fork, when the branch is not in the repository itself.
    pub fork: Option<String>,
    pub into: String,
    pub lines: Lines,
    pub opened: Time, pub updated: Time,
    pub merged: Option<Time>, pub merged_by: Option<String>,
    pub fits: Fits,
    pub verdict: Verdict,
    pub approved_by: Vec<String>, pub changes_by: Vec<String>,
    /// People and teams that still have to look.
    pub asked: Vec<String>,
    /// The user is one of them.
    pub asks_me: bool,
    pub ci: Vec<Ci>,
    /// Open conversations in the files, and all comments.
    pub open_talks: u32, pub comments: u32,
    pub labels: Vec<String>,
    /// Issues that close when it's merged.
    pub closes: Vec<u32>,
    pub risk: Risk,
    /// Why, in a few of our own words: "who may see what".
    pub risk_why: Option<String>,
    /// The files that matter, and which of them the user has read at this `head`. Merge only works once all are read.
    pub matter: Vec<String>, pub read: Vec<String>,
    /// A merge that the user clicked and that hasn't happened yet.
    pub merging: Option<PullMerge>,
    /// Our words on why such a merge didn't go on.
    pub stopped: Option<String>,
}

pub struct PullMerge {
    pub head: String, pub way: MergeWay,
    /// Until then Undo works. None: it waits for CI.
    pub until: Option<Time>,
    /// GitHub is asked now.
    pub started: bool,
    /// What it still waits for, or why it isn't sure, in our words.
    pub says: Option<String>,
}

#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum CiState { Waiting, Running, Passed, Failed, Skipped }
/// One check in CI.
pub struct Ci {
    /// For `github.why` and `github.log`. None: another service than GitHub Actions and we only have its page.
    pub id: Option<String>,
    /// For `rerun`.
    pub run: Option<String>,
    pub name: String, pub state: CiState,
    pub began: Option<Time>, pub ended: Option<Time>,
    pub url: Option<String>,
    /// What the check itself says, on one line.
    pub says: Option<String>,
}

pub struct Issue {
    pub number: u32, pub title: String, pub url: String, pub author: String,
    pub labels: Vec<String>,
    /// The user is one of the people on it.
    pub mine: bool,
    pub people: Vec<String>,
    pub comments: u32, pub opened: Time, pub updated: Time,
}

/// One comment, or a review.
pub struct Said {
    pub id: String, pub author: String, pub at: Time,
    /// Markdown of a stranger: no HTML, and no pictures from the internet without a click.
    pub text: String,
}
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum ReviewKind { Comment, Approved, ChangesAsked, Dismissed }
pub struct Review { pub kind: ReviewKind, pub said: Said }
/// A conversation at a line of a file.
pub struct Talk {
    pub file: String,
    /// In the new file, or in the old one when `old`. None: that line is gone.
    pub line: Option<u32>, pub old: bool,
    pub solved: bool, pub outdated: bool,
    /// The first one began it. Answer to the first one's id.
    pub said: Vec<Said>,
}
pub struct PullFile {
    pub change: FileChange,
    /// As `git diff` shows it, without the heading. None: GitHub doesn't give it (too large, or not text).
    pub diff: Option<String>,
    /// It's one of `Pull::matter`, and why.
    pub why: Option<String>,
}
pub struct PullPage {
    pub pull: Pull, pub text: String,
    pub files: Vec<PullFile>,
    pub comments: Vec<Said>, pub reviews: Vec<Review>, pub talks: Vec<Talk>,
    /// There is more on GitHub than is shown here.
    pub more: bool,
    /// The branch can be pushed to: ours, or a fork that allows it.
    pub can_push: bool,
}
pub struct IssuePage {
    pub issue: Issue, pub open: bool, pub text: String, pub comments: Vec<Said>, pub more: bool,
    /// Points that its text and comments have as a list to tick or under a heading like "Done when". Never made up.
    pub points: Vec<String>,
}

/// The one useful part of a failed check.
pub struct CiWhy {
    /// The line that says what went wrong. None: we couldn't find one. Then offer the whole log.
    pub line: Option<String>,
    /// A few lines after it.
    pub after: Vec<String>,
    /// Where in the log, from 1, and how many lines it has.
    pub at: u32, pub of: u32,
    /// `file:line` when the line names one.
    pub place: Option<String>,
}

/// What the agent gets of GitHub, always quoted as the words of others.
#[serde(tag = "is", rename_all = "snake_case")]
pub enum GitHubPart {
    /// The text and all comments.
    Issue { number: u32, /** The points the user picked as "done when". */ picked: Vec<String> },
    Pull { number: u32 },
    /// Why a check failed: its name and the lines of `github.why`.
    Check { number: u32, id: String },
    /// One conversation at a line, by the id of its first comment.
    Talk { number: u32, id: String },
}

/// The branch and the pull request of a task.
pub struct TaskGitHub {
    pub repo: String,
    /// It began from this issue. Merging closes it.
    pub issue: Option<u32>,
    pub pull: Option<u32>,
    pub url: Option<String>,
    /// The branch on GitHub, and in which repository.
    pub branch: Option<String>, pub branch_repo: Option<String>,
    /// The last commit we pushed or began with.
    pub head: Option<String>,
    /// When we last pushed.
    pub pushed: Option<Time>,
    /// `state` of the `Files` at that moment. The same now: nothing new to push.
    pub state: Option<String>,
    /// Someone else opened it. Nothing is pushed there before the user does it.
    pub theirs: bool,
    pub merged: bool,
}

/// One sentence of a suggested text, and where it comes from.
pub struct Sourced { pub text: String, pub from: String }
pub struct LeftOut { pub path: String, /** In our words: "has keys, never goes". */ pub why: String }
/// What opening a pull request would do, before the user changes anything. Nothing of it is on GitHub yet.
pub struct PullDraft {
    pub repo: String, pub branch_repo: String, pub branch: String, pub into: String,
    /// For the commit, and as the title.
    pub title: String,
    pub text: Vec<Sourced>,
    /// The template of the project, to fill in. It's part of the text.
    pub template: Option<String>,
    /// Files that can never go along.
    pub never: Vec<LeftOut>,
    /// People who can be asked to review.
    pub people: Vec<String>,
    /// Is there a `.github/workflows` for pull requests.
    pub has_ci: bool,
}
/// Someone else's commits on the branch that we don't have.
pub struct Theirs {
    /// The newest one. Give it back as `after` to put yours behind it.
    pub head: String,
    pub commits: Vec<TheirCommit>,
    /// Files that both changed at the same lines. Not empty: yours can't go behind it by itself.
    pub clash: Vec<String>,
}
pub struct TheirCommit { pub commit: String, pub by: String, pub at: Time, pub title: String, pub files: Vec<String> }

pub struct LineComment { pub file: String, pub line: u32, /** At the old side. */ pub old: bool, pub text: String }

/// Something that goes to GitHub in the user's name. Exactly this, and only on the click that showed it.
#[serde(tag = "is", rename_all = "snake_case")]
pub enum Post {
    Comment { number: u32, text: String },
    /// An answer in the conversation that this comment began.
    Answer { number: u32, to: String, text: String },
    /// `head`: the commit the user looked at. Refused when there is a newer one.
    Review { number: u32, head: String, kind: ReviewKind, text: String, lines: Vec<LineComment> },
    /// Changes what is given.
    Edit { number: u32, title: Option<String>, text: Option<String> },
    /// A draft becomes ready for review.
    Ready { number: u32 },
    Close { number: u32 },
    Reopen { number: u32 },
    AskReview { number: u32, people: Vec<String> },
    /// Runs the failed checks again.
    Rerun { number: u32, run: String },
    Issue { title: String, text: String },
}
}

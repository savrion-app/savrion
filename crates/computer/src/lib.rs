//! What every part needs of this computer: putting a file in its place although another program looks at it, keeping a
//! small file safely, and finding the programs that are installed.

mod files;
mod link;
#[cfg(unix)]
mod login;
mod plain;
mod programs;
pub mod reach;

/// Git prints section and variable names in lower case. Subsection names keep their case.
pub const GIT_PROGRAMS: &str = concat!(
    r"^(core\.(hooksPath|hookspath|fsmonitor|sshcommand|askpass|editor|pager|gitproxy|alternaterefscommand)|",
    r"credential(\..*)?\.helper|gpg(\..*)?\.program|gpg\.ssh\.defaultkeycommand|sequence\.editor|",
    r"alias\..*|pager\..*|hook\..*\.(event|enabled|command)|",
    r"filter\..*\.(clean|smudge|process)|diff\.(external|.*\.(command|textconv))|merge\..*\.driver|",
    r"(difftool|mergetool)\..*\.(cmd|path)|remote\..*\.(uploadpack|receivepack|vcs)|submodule\..*\.update|",
    r"lfs\.(customtransfer\..*\.path|extension\..*\.(clean|smudge)))$"
);

pub use files::{load, rename, rename_for, save};
pub use link::{leads_to, link_folder, unlink_folder};
pub use plain::{look_plain, open_plain, read_plain, read_plain_text};
#[cfg(unix)]
pub use programs::shell;
pub use programs::{
    allowed, begin, equip, find, folders, git, ignores_case, keep_out, managed, refresh, runs, settle, turn, unsure,
    var,
};

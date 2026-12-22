//! What every part needs of this computer: putting a file in its place although another program looks at it, keeping a
//! small file safely, and finding the programs that are installed.

mod files;
mod link;
mod programs;
pub mod reach;
mod tab;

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
pub use programs::{allowed, find, folders, git, keep_out, refresh, var};
pub use tab::{browser_tab, browser_tab_on};

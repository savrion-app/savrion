//! What every part needs of this computer: putting a file in its place although another program looks at it, keeping a
//! small file safely, and finding the programs that are installed.

mod files;
mod link;
#[cfg(unix)]
mod login;
mod programs;
pub mod reach;

/// Git prints section and variable names in lower case. Subsection names keep their case.
pub const GIT_PROGRAMS: &str = concat!(
    r"^(core\.(hooksPath|hookspath|fsmonitor|sshcommand|askpass|editor|pager|gitproxy|alternaterefscommand)|",
    r"credential\.(.*\.)?[a-z]*helper|gpg(\..*)?\.program|gpg\.ssh\.defaultkeycommand|sequence\.editor|",
    r"alias\..*|pager\..*|hook\..*\.(event|enabled|command)|",
    r"filter\..*\.(clean|smudge|process)|diff\.(external|.*\.(command|textconv))|merge\..*\.driver|",
    r"(difftool|mergetool)\..*\.(cmd|path)|remote\..*\.(uploadpack|receivepack|vcs)|submodule\..*\.update|",
    r"lfs\.(customtransfer\..*\.path|extension\..*\.(clean|smudge))|",
    r"protocol\.(ext\.)?allow|trailer\..*\.(cmd|command)|gc\.recentobjectshook|interactive\.difffilter|",
    r"tar\..*\.command|(man|browser)\..*\.(cmd|path)|guitool\..*\.cmd|imap\.tunnel|instaweb\.(httpd|modulepath)|",
    r"sendemail\.(.*\.)?(sendmailcmd|smtpserver|tocmd|cccmd|headercmd)|svn\.authorsprog)$"
);

/// If `sendemail.smtpserver` is a program. Most often it's the name of a computer.
pub fn is_mail_program(server: &str) -> bool {
    server.starts_with(['/', '\\', '~']) || server.as_bytes().get(1) == Some(&b':')
}

pub use files::{load, rename, rename_for, save};
pub use link::{leads_to, link_folder, unlink_folder};
#[cfg(unix)]
pub use programs::shell;
pub use programs::{
    allowed, begin, equip, find, folders, git, ignores_case, keep_out, managed, refresh, runs, settle, turn, unsure,
    var,
};

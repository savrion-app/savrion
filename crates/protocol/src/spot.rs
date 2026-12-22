//! Work that doesn't run on this computer: on another one of the user over SSH, in a Linux of WSL, or in the cloud of the
//! agent's maker. `ssh` does the sign-in, with the user's own settings. Savrion never sees a key or a password.

use super::*;

types! {
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum SpotKind { Ssh, Wsl, Cloud }

/// Where a task runs that doesn't run on this computer. What it makes stays there: there is no Undo, no list of changes and
/// no copy of its own in Savrion.
#[derive(Eq)]
pub struct Spot {
    /// `Computer::id`. "" for the cloud.
    pub on: Id,
    pub kind: SpotKind,
    /// How the computer was called when the task began. Show the name in the list when it's still there.
    pub name: String,
    /// The whole path there. For the cloud: the folder here whose repository on GitHub it works from.
    pub folder: String,
}

/// A computer that the user added. Kept in `computers.json`.
#[derive(Eq)]
pub struct Computer {
    pub id: Id,
    pub kind: SpotKind,
    pub name: String,
    /// What `ssh` gets, such as `me@studio` or a name of the user's own settings of ssh. For WSL: the name of the Linux.
    pub address: String,
    /// The folders that tasks worked in there, the last one first.
    #[serde(default)] pub folders: Vec<String>,
    /// What was there when Savrion last got in. None: never yet.
    #[serde(default)] #[ts(optional = nullable)] pub seen: Option<ComputerSeen>,
    /// Why Savrion couldn't get there the last time.
    #[serde(default)] #[ts(optional = nullable)] pub problem: Option<String>,
    /// Which one that was. None: another reason.
    #[serde(default)] #[ts(optional = nullable)] pub why: Option<ComputerWhy>,
}

#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
/// `new_key`: this computer doesn't know that one yet. `other_key`: it has another key than before.
pub enum ComputerWhy { NewKey, OtherKey, WantsKey, NoName, NoAnswer, NoShell }

#[derive(Eq)]
pub struct ComputerSeen {
    /// `Linux`, `Mac` or what it calls itself.
    pub system: String,
    pub agents: Vec<ComputerAgent>,
    pub at: Time,
}

#[derive(Eq)]
pub struct ComputerAgent { pub agent: AgentKind, pub version: String }

/// The reply to every call about computers, except `computer.folders`.
#[derive(Eq)]
pub struct Computers {
    pub all: Vec<Computer>,
    /// The Linuxes of WSL 2 on this computer that aren't in `all` yet.
    pub linuxes: Vec<String>,
    /// False: this computer has no `ssh`.
    pub ssh: bool,
    /// The agents here that can work in the cloud of their maker.
    pub cloud: Vec<AgentKind>,
}

#[derive(Eq)]
pub struct ComputerFolders {
    /// The whole path of this folder.
    pub folder: String,
    /// The names of the folders in it. Hidden ones aren't there.
    pub inside: Vec<String>,
}
}

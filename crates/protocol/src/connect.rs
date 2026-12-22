//! Services that the user connects with a key of their own, so that every agent in Savrion can use them.

use super::*;

types! {
#[derive(Copy, Eq)] #[serde(rename_all = "lowercase")]
pub enum ConnectService { OpenAi, OpenRouter, ElevenLabs }

#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum ConnectWhat { Voices, Pictures, /** For agents. */ Models }

/// One service, also when it isn't connected.
pub struct Connection {
    pub service: ConnectService,
    /// None: it isn't connected.
    pub since: Option<Time>,
    /// In our words, why it can't be used now. None: nothing is known to be wrong.
    pub trouble: Option<String>,
    /// What the service said is left there, when it was last asked.
    pub left: Option<String>,
    /// The voice, or the model for pictures. None: the usual one.
    pub choice: Option<ConnectChoice>,
    pub limit: Option<SpendLimit>,
    /// Since the first of this month, or in the period of the limit: US dollars, or credits when `credits`.
    pub spent: f64,
    /// How many requests in that time can have cost something without saying how much. They aren't in `spent`.
    #[serde(default)] pub unpriced: u32,
    pub credits: bool,
    /// Counted by us from the published prices: the service doesn't say it.
    pub about: bool,
}

/// A limit that the user set. At that amount nothing new begins.
#[derive(Copy)]
pub struct SpendLimit { pub amount: f64, pub per: SpendPer }
#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum SpendPer { Day, Month }

/// A voice or a model.
pub struct ConnectChoice { pub id: String, pub name: String, /** A few words about it. */ #[serde(default)] pub about: String }

pub struct Connections {
    pub list: Vec<Connection>,
    /// Which one makes pictures now.
    pub pictures: Option<ConnectService>,
    /// Where the keys are, as the user knows it: "Windows Credential Manager".
    pub place: String,
    /// The agents here that can use the models of OpenRouter, and which models stand in their menu.
    pub agents: Vec<String>,
    pub models: Vec<ConnectChoice>,
}

#[derive(Copy, Eq)] #[serde(rename_all = "snake_case")]
pub enum MadeKind { Picture, Speech }

/// What the service said that it cost. Both None: it didn't.
#[derive(Copy, Default)]
pub struct MadeCost {
    /// US dollars.
    pub usd: Option<f64>,
    pub credits: Option<f64>,
    /// Counted by us from the published prices.
    #[serde(default)] pub about: bool,
}
}

/// A key, only on its way from the window to the store of the system. Never printed, and never saved by us.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ConnectKey(pub String);

impl std::fmt::Debug for ConnectKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ConnectKey(...)")
    }
}

//! What Codex tells besides its answer: that it lost the connection, that it can't open a chat, its own warnings, and why
//! it stopped. Each in plain words, with what to do about it.

use super::*;

/// Another of our own programs can still be letting go of the chat, after Stop for example. For this long we try again.
const LETS_GO: Duration = Duration::from_millis(400);
const TRIES: u32 = 8;
/// After this it's said that Codex takes long to start. Nothing ends it: a virus scanner can hold it for minutes.
const SLOW: Duration = Duration::from_secs(60);

/// Opening a chat, or a new one.
pub(super) struct Opening {
    /// What we ask Codex, to ask it again.
    say: Value,
    tries: u32,
    again: Option<Instant>,
    /// Since when this process starts, until the user was told that it takes long.
    since: Option<Instant>,
    /// Warnings that came before there was a turn to show them in.
    notes: Vec<String>,
    /// Where its settings file has a mistake, if it said so.
    pub(super) bad_settings: Option<String>,
}

impl Default for Opening {
    fn default() -> Opening {
        Opening {
            say: Value::Null,
            tries: 0,
            again: None,
            since: Some(Instant::now()),
            notes: vec![],
            bad_settings: None,
        }
    }
}

impl Opening {
    /// Something has to be looked at again soon.
    pub(super) fn waits(&self) -> bool {
        self.again.is_some() || self.since.is_some()
    }
    /// For the next process.
    pub(super) fn once_more(self) -> Opening {
        Opening {
            notes: self.notes,
            ..Opening::default()
        }
    }
    #[cfg(test)]
    pub(super) fn began(&mut self, ago: Duration) {
        self.since = Instant::now().checked_sub(ago);
    }
}

impl Chat {
    pub(super) fn open_chat(&mut self, say: Value) {
        self.opening.say = say;
        self.ask_open();
    }

    pub(super) fn ask_open(&mut self) {
        let method = if self.how.resume.is_some() && self.how.fork {
            "thread/fork"
        } else if self.how.resume.is_some() {
            "thread/resume"
        } else {
            "thread/start"
        };
        let mut say = self.opening.say.clone();
        // A chat that goes on has kept it. One from before this tool doesn't get it.
        if method == "thread/start" && self.page.is_on() {
            say["dynamicTools"] = self.page.for_codex().into();
        }
        if self.how.plugs.through.is_some() {
            say["modelProvider"] = crate::Through::codex_name().into();
        }
        self.request(Wait::Thread, method, say);
    }

    /// Called now and then while Codex starts.
    pub(super) fn opening_goes_on(&mut self) {
        if self.main.is_some() {
            self.opening.since = None;
        }
        if self.opening.again.is_some_and(|at| at <= Instant::now()) {
            self.opening.again = None;
            self.ask_open();
        }
        let slow = self.opening.since.is_some_and(|s| s.elapsed() >= SLOW);
        if slow && self.turn.is_some() {
            self.opening.since = None;
            let text = "Codex takes long to start. It can still come. Or press Stop, and send your message again.";
            self.body(None, Body::Note { text: text.into() });
        }
    }

    /// Codex didn't open the chat. Only one that is really gone may count as lost: then all of it is sent again.
    pub(super) fn not_opened(&mut self, said: String) {
        let has = |words: &[&str]| words.iter().any(|w| said.contains(w));
        let detail = Some(said.clone());
        if self.how.resume.is_some() {
            if self.how.at.is_some()
                && has(&["lastTurnId", "last turn", "last_turn", "turn not found"])
            {
                let text = "Codex can't go back to that place in this chat.";
                self.over = Some(problem(ProblemKind::ChatLost, text, detail));
                return;
            }
            if has(&[
                "no rollout found",
                "thread not found",
                "empty session file",
                "is empty",
            ]) {
                let text = "Codex doesn't have this chat anymore.";
                self.over = Some(problem(ProblemKind::ChatLost, text, detail));
                return;
            }
            // The chat of the user stays as it is: not closed, not back in the list. All of it goes along as text instead.
            if self.how.aside && has(&["active writer", "is archived"]) {
                let text = "Codex can't make a copy of this chat now.";
                self.over = Some(problem(ProblemKind::ChatLost, text, detail));
                return;
            }
            if has(&["active writer"]) {
                self.opening.tries += 1;
                if self.opening.tries < TRIES {
                    self.opening.again = Some(Instant::now() + LETS_GO);
                    return;
                }
                let text = "This chat is open in another program, such as Codex in a terminal. Close it there, and send your message again.";
                self.over = Some(problem(ProblemKind::Other, text, detail));
                return;
            }
            if has(&["is archived"]) && self.opening.tries == 0 {
                self.opening.tries = 1;
                let which = json!({ "threadId": self.how.resume });
                return self.request(Wait::Unarchive, "thread/unarchive", which);
            }
        }
        // What it doesn't know of our own question means that it's too old or too new.
        if has(&["unknown variant", "missing field", "unknown method"]) {
            return self.unknown_version(said);
        }
        let text = "Codex can't open this chat now. Nothing of it is lost.";
        self.over = Some(problem(ProblemKind::Other, text, detail));
    }

    pub(super) fn unarchived(&mut self) {
        let text = "You had archived this chat in Codex. It's back in its list now, because you went on with it.";
        self.opening.notes.push(text.into());
        self.ask_open();
    }

    /// A warning of Codex itself. What only comes from how we start it, or what the user sees in another way, is left out.
    pub(super) fn warned(&mut self, method: &str, p: &Value) {
        let said = match method {
            "model/rerouted" => {
                let (from, to) = (text(&p["fromModel"]), text(&p["toModel"]));
                let why = match p["reason"].as_str() {
                    Some("highRiskCyberActivity") => {
                        ", because OpenAI takes this for risky security work"
                    }
                    _ => "",
                };
                let (thread, turn) = (text(&p["threadId"]), text(&p["turnId"]));
                if !thread.is_empty()
                    && self.main.as_deref() != Some(thread)
                    && let Some(h) = self.helpers.iter_mut().find(|h| h.thread == thread)
                {
                    // A late warning can describe a previous turn. Keep the warning, but
                    // only change the model of a helper still working on that exact turn.
                    if !h.done
                        && !turn.is_empty()
                        && self.turns.get(thread).map(String::as_str) == Some(turn)
                        && !to.trim().is_empty()
                        && h.model.as_deref() != Some(to)
                    {
                        h.model = Some(to.into());
                        let info = Body::HelperInfo {
                            id: h.id.clone(),
                            model: h.model.clone(),
                            tokens: None,
                            stop: None,
                        };
                        self.body(None, info);
                    }
                    format!("Codex switched a subagent from {from} to {to}{why}.")
                } else {
                    format!("{to} answers now in place of {from}{why}.")
                }
            }
            "warning" => text(&p["message"]).trim().to_string(),
            _ => {
                let parts = [&p["summary"], &p["details"]].map(|t| text(t).trim());
                let file = text(&p["path"]);
                if parts[0].starts_with("Invalid configuration") {
                    let file = Some(file)
                        .filter(|f| !f.is_empty())
                        .unwrap_or("config.toml");
                    // The detail names the file again.
                    let why = parts[1].strip_prefix(file).unwrap_or(parts[1]);
                    let why = why.trim_start_matches(':').trim();
                    self.opening.bad_settings = Some(format!("{file}: {why}"));
                    format!(
                        "There is a mistake in the settings of Codex, so it uses its standard ones and not yours. {file}: {why}"
                    )
                } else {
                    parts.join(" ").trim().to_string()
                }
            }
        };
        let left_out = [
            // About the empty folder that it starts in.
            "Project-local config",
            // About what we switch on ourselves.
            "Under-development features",
            // The user already sees that it waits for the connection.
            "Falling back from WebSockets",
        ];
        // We switch these off for older versions too. A newer one that no longer has one says so, and the user can't do
        // anything about it.
        let ours = |f: &str| said.contains(&format!("[features].{f}`"));
        if said.is_empty()
            || left_out.iter().any(|l| said.starts_with(l))
            || (method == "deprecationNotice" || method == "configWarning" || method == "warning")
                && super::OFF.iter().any(|f| ours(f))
        {
            return;
        }
        let said = match said.char_indices().nth(500) {
            Some((end, _)) => format!("{}…", &said[..end]),
            None => said,
        };
        let ours = method == "model/rerouted" || said.starts_with("There is a mistake");
        let said = if ours {
            said
        } else {
            format!("Codex warns: {said}")
        };
        self.opening.notes.push(said);
        self.tell_notes(false);
    }

    /// `last`: there won't be another moment.
    pub(super) fn tell_notes(&mut self, last: bool) {
        if !last && (self.main.is_none() || self.turn.is_none()) {
            return;
        }
        let chat = self.main.clone().or(self.how.resume.clone());
        let chat = chat.unwrap_or_default();
        for text in std::mem::take(&mut self.opening.notes) {
            if crate::first_time(&chat, &text) {
                self.body(None, Body::Note { text });
            }
        }
    }

    /// Codex tries by itself: older ones for about a minute, newer ones for as long as there is no network. Then the turn
    /// goes on where it was, so it isn't ended here. Only being signed out never passes.
    pub(super) fn retry(&mut self, error: &Value) {
        let found = known_problem(error);
        let said = text(&error["message"]);
        // "Reconnecting... 3/5", and "Reconnecting... waiting for network"
        let part = said.split('/').next().unwrap_or_default();
        let attempt: Option<u32> = part
            .rsplit(|c: char| !c.is_ascii_digit())
            .next()
            .and_then(|n| n.parse().ok());
        if self.fail.is_some() || self.stop.is_some() {
            return;
        }
        if found.kind == ProblemKind::SignedOut && attempt.unwrap_or(0) >= 3 {
            self.fail = Some(found);
            if let Some(thread) = self.main.clone()
                && let Some(turn) = self.turns.get(&thread).cloned()
            {
                self.cut(&thread, &turn);
            }
            return;
        }
        // One short hiccup of a server isn't worth a word. No connection is: each of those was already five tries.
        let show = found.kind == ProblemKind::Offline || attempt.is_none_or(|n| n > 1);
        if show && self.turn.is_some() {
            // Codex doesn't say when the next try is.
            let (attempt, next) = (attempt.unwrap_or(1), None);
            self.body(None, Body::ConnectionWaiting { attempt, next });
        }
    }

    /// Sums up the older messages, because the user asked for it.
    pub(super) fn compact(&mut self, thread: String, id: Id) {
        self.open_turn();
        if !self.told {
            self.emit(Out::Read { id });
            let text = "There is nothing to sum up yet.".into();
            self.body(None, Body::Note { text });
            self.end_turn(done);
            return self.next();
        }
        self.busy = true;
        let which = json!({ "threadId": thread });
        self.request(Wait::Compact(id), "thread/compact/start", which);
    }
}

/// The message asks for a summary, and nothing else.
pub(super) fn is_compact(w: &Waiting) -> bool {
    w.id.is_some() && w.text.trim() == "/compact"
}

/// Codex ended by itself. Some reasons are known by what it said last.
pub(super) fn crashed(detail: String) -> Problem {
    let has = |words: &str| detail.contains(words);
    let (kind, text) = if has("approval_policy = \"untrusted\"") {
        (
            ProblemKind::Other,
            "Codex doesn't accept the line approval_policy = \"untrusted\" in its settings anymore. Remove it from config.toml in the folder .codex, and try again.",
        )
    } else if has("unknown configuration field") || has("Unknown feature flag") {
        (
            ProblemKind::Other,
            "This version of Codex doesn't work with Savrion yet. Look for a new version of Savrion.",
        )
    } else if has("unexpected argument") || has("unrecognized subcommand") {
        (
            ProblemKind::AgentOld,
            "This version of Codex is too old for Savrion. Update Codex.",
        )
    } else if has("failed to initialize sqlite") {
        (
            ProblemKind::Other,
            "Codex can't open its own list of chats. Close other programs that use Codex, and try again.",
        )
    } else {
        (ProblemKind::AgentCrashed, "Codex stopped unexpectedly.")
    };
    problem(kind, text, Some(detail))
}

pub(super) fn signed_out(detail: Option<String>) -> Problem {
    problem(
        ProblemKind::SignedOut,
        "You are signed out of Codex. Sign in again to go on.",
        detail,
    )
}

pub(super) fn known_problem(error: &Value) -> Problem {
    let info = &error["codexErrorInfo"];
    let kind = info
        .as_str()
        .or_else(|| info.as_object()?.keys().next().map(String::as_str))
        .unwrap_or_default();
    let code = info.as_object().and_then(|o| o.values().next());
    let code = code.and_then(|c| c["httpStatusCode"].as_u64());
    let said = [&error["message"], &error["additionalDetails"]].map(text);
    let said = said.join("\n").trim().to_string();
    let detail = Some(said.clone()).filter(|s| !s.is_empty());
    let has = |words: &[&str]| words.iter().any(|w| said.contains(w));
    if kind == "unauthorized" || code == Some(401) || has(&["401 Unauthorized"]) {
        return signed_out(detail);
    }
    let cut_off = [
        "error sending request",
        "dns error",
        "timed out",
        "waiting for network",
    ];
    use ProblemKind::{Offline, Other, PlanLimit};
    let (kind, text) = match kind {
        "usageLimitExceeded" => (PlanLimit, "Your Codex limit is reached for now."),
        // Money that somebody set a maximum to. Waiting doesn't always help.
        "apiKeySpendLimitExceeded" => (
            PlanLimit,
            "The maximum amount for your API key is used up. It's set on the website of OpenAI.",
        ),
        "projectSpendLimitExceeded" => (
            PlanLimit,
            "The maximum amount for your project at OpenAI is used up. It's set on the website of OpenAI.",
        ),
        "organizationSpendLimitExceeded" => (
            PlanLimit,
            "The maximum amount for your organization at OpenAI is used up. Ask whoever manages it.",
        ),
        "rateLimitExceeded" => (
            Other,
            "Too much was asked of Codex too fast. Wait a minute, and try again.",
        ),
        // Waiting doesn't help here.
        "sessionBudgetExceeded" => (
            Other,
            "This chat has used up the budget that is set for it in Codex. Start a new task to go on.",
        ),
        "contextWindowExceeded" => (
            Other,
            "This chat is too long for the model. Start a new task.",
        ),
        "cyberPolicy" | "bioPolicy" | "misalignmentPolicyViolation" => (
            Other,
            "OpenAI stopped this, because it can be against their rules. Say it in another way, or ask something else.",
        ),
        "tooManyDenials" => (
            Other,
            "Codex stopped, because it heard no too many times in a row. Tell it what you want it to do.",
        ),
        "sandboxError" => (
            Other,
            "Codex couldn't run something on this computer. Try again.",
        ),
        _ if has(&["unsupported_country"]) => (
            Other,
            "OpenAI doesn't offer Codex in the country you seem to be in. A VPN can be the reason.",
        ),
        _ if code == Some(403) || has(&["403 Forbidden"]) => (
            Offline,
            "Something blocks the way to Codex. Most often that's a firewall, a VPN or the network of a company.",
        ),
        _ if has(&cut_off) || kind == "httpConnectionFailed" && code.is_none() => (
            Offline,
            "Codex can't be reached. Check your internet connection.",
        ),
        "policyCapacityUnavailable" | "flexUnavailable" => (
            Other,
            "Codex is too busy for this model now. Try again in a moment, or choose another model.",
        ),
        "serverOverloaded" | "internalServerError" => (
            Other,
            "Codex has a problem on its side. Try again in a moment.",
        ),
        _ if kind == "modelNotFound" || has(&["model is not supported", "does not exist"]) => (
            Other,
            "This model doesn't exist, or your plan doesn't include it. Choose another model.",
        ),
        _ => (Other, "Codex stopped with an error."),
    };
    problem(kind, text, detail)
}

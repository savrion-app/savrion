//! What Claude tells besides its answer: its warnings, why it stopped or didn't start, and what a turn used. Each in plain
//! words, with what to do about it.

use super::*;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

/// How much each model remembers, as Claude told it. It only says so after the first answer.
static ROOM: LazyLock<Mutex<HashMap<String, u32>>> = LazyLock::new(Default::default);
/// What each chat had used when we last heard it, in the order of `Body::Usage`. A chat that goes on starts there.
static USED: LazyLock<Mutex<HashMap<String, [u64; 3]>>> = LazyLock::new(Default::default);

fn lock<T>(of: &'static Mutex<T>) -> MutexGuard<'static, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Until Claude says it, only a name that has it in it is sure. 0: unknown, and then nothing is shown.
pub(super) fn room_of(model: &str) -> u32 {
    if model.contains("[1m]") {
        return 1_000_000;
    }
    lock(&ROOM).get(model).copied().unwrap_or(0)
}

impl Chat {
    /// Said once in a chat, also when Claude says it again after each start.
    pub(super) fn note(&mut self, text: String) {
        self.notes.push(text);
        self.tell_notes();
    }

    /// Only while there is a turn: between two of them a line would start one.
    pub(super) fn tell_notes(&mut self) {
        if self.turn.is_none() {
            return;
        }
        let chat = self.session.clone().unwrap_or_default();
        for text in std::mem::take(&mut self.notes) {
            if crate::first_time(&chat, &text) {
                self.body(None, Body::Note { text });
            }
        }
    }

    /// A message of the program itself that isn't about a turn. The documentation says to leave out what we don't know,
    /// so only words that a person can read are shown.
    pub(super) fn warned(&mut self, v: &Value) {
        let said = |key: &str| v[key].as_str().map(str::trim).filter(|s| !s.is_empty());
        let words = match text(&v["subtype"]) {
            // "info" is only for who reads along in a transcript.
            "informational" if v["level"] == "info" => None,
            "informational" => said("content").map(|s| format!("Claude Code says: {s}")),
            "notification" if matches!(text(&v["priority"]), "high" | "immediate") => {
                said("text").map(|s| format!("Claude Code says: {s}"))
            }
            "session_writes_lost" => Some(
                "Your disk is full, so Claude Code can't save this chat. Make room, or it forgets what was said last. \
                 Savrion's own copy of the chat is another one."
                    .into(),
            ),
            "model_refusal_fallback" => {
                let (from, to) = (text(&v["original_model"]), text(&v["fallback_model"]));
                Some(format!(
                    "{from} didn't want to answer this, so {to} answered in its place."
                ))
            }
            "model_refusal_no_fallback" => said("content").map(Into::into),
            _ => None,
        };
        if let Some(words) = words {
            self.note(words);
        }
    }

    /// Summing up takes a minute or more, and nothing else is heard then.
    pub(super) fn status(&mut self, v: &Value) {
        if v["status"] == "compacting" && self.turn.is_some() {
            self.body(None, Body::Compacting {});
        }
        if v["compact_result"] == "failed" {
            let why = text(&v["compact_error"]).trim();
            let text = format!("Claude couldn't sum up the older messages. {why}");
            self.note(text.trim().into());
        }
    }

    /// Where the money comes from. Only said when it isn't what the user sees in Savrion.
    pub(super) fn paid_by(&mut self, v: &Value) {
        let from = match text(&v["apiKeySource"]) {
            "ANTHROPIC_API_KEY" if !crate::key::untold() => return,
            "ANTHROPIC_API_KEY" => "from the settings on this computer",
            "apiKeyHelper" if crate::key::elsewhere() => return,
            "apiKeyHelper" => "from a script in its own settings (apiKeyHelper)",
            _ => return,
        };
        self.note(format!(
            "Claude uses an API key {from}. So what you do here is paid per use, and not your plan."
        ));
    }

    /// `modelUsage` counts everything since the chat began, also what helpers used. `usage` leaves them out.
    pub(super) fn count(&mut self, v: &Value) {
        let cost = self.spent_all(v);
        let of = |m: &Value, keys: &[&str]| -> u64 {
            keys.iter().map(|k| m[*k].as_u64().unwrap_or(0)).sum()
        };
        let main = &v["usage"];
        let main = [
            of(main, &["input_tokens", "cache_creation_input_tokens"]),
            of(main, &["cache_read_input_tokens"]),
            of(main, &["output_tokens"]),
        ];
        let mut now = [0; 3];
        for m in v["modelUsage"].as_object().into_iter().flatten() {
            now[0] += of(m.1, &["inputTokens", "cacheCreationInputTokens"]);
            now[1] += of(m.1, &["cacheReadInputTokens"]);
            now[2] += of(m.1, &["outputTokens"]);
        }
        let chat = self.session.clone().unwrap_or_default();
        let before = self.used.or_else(|| lock(&USED).get(&chat).copied());
        let used = if now == [0; 3] {
            main
        } else {
            (self.used, _) = (Some(now), lock(&USED).insert(chat, now));
            match before {
                // Older versions begin at zero each time, also in a chat that goes on.
                Some(b) if (0..3).any(|i| b[i] > now[i]) => now,
                Some(b) => [now[0] - b[0], now[1] - b[1], now[2] - b[2]],
                // What was used before we knew this chat isn't of this turn.
                None => main,
            }
        };
        let [input, cached, output] = used;
        if input + cached > 0 {
            let used = Body::Usage {
                input,
                cached,
                output,
                cost,
            };
            self.body(None, used);
        }
    }

    /// How much the model remembers, once Claude says it.
    pub(super) fn room(&mut self, v: &Value) {
        let window = v["modelUsage"][&self.model]["contextWindow"].as_u64();
        let window = window.filter(|w| *w > 0).map(|w| w as u32);
        if let Some(window) = window {
            lock(&ROOM).insert(self.model.clone(), window);
        }
        let max = window.unwrap_or(match self.context.max {
            0 => 200_000,
            known => known,
        });
        if max != self.context.max {
            self.context.max = max;
            let context = self.context;
            self.body(None, Body::ContextSize { context });
        }
    }

    /// When the plan is used up, some accounts go on with money.
    pub(super) fn pays(&mut self, info: &Value) {
        if info["errorCode"] == "credits_required" {
            self.needs_credit = true;
        }
        let pays = info["isUsingOverage"] == true || info["overageInUse"] == true;
        if pays && !self.paying {
            self.note("Your plan is used up for now. Claude goes on with extra usage, which costs money on top of your plan.".into());
        }
        self.paying = pays;
    }

    /// Why a turn ended without an answer.
    pub(super) fn why(&self, v: &Value, error: &str) -> Problem {
        let (kind, said) = error.split_once(": ").unwrap_or(("", text(&v["result"])));
        let more = v["errors"].as_array();
        let more = more.map(|e| e.iter().map(text).collect::<Vec<_>>().join("\n"));
        let detail = if said.trim().is_empty() {
            more
        } else {
            Some(said.to_string())
        };
        let other = |text: &str| problem(ProblemKind::Other, text, detail.clone());
        match text(&v["terminal_reason"]) {
            "prompt_too_long" | "blocking_limit" | "rapid_refill_breaker" => {
                return other(TOO_LONG);
            }
            "image_error" => return other(PICTURE),
            _ => {}
        }
        if kind == "rate_limit" && self.needs_credit {
            return other(
                "This needs extra usage, and that isn't on for your account. Choose another model, or turn it on at claude.ai.",
            );
        }
        let blocked = v["api_error_status"] == 403;
        let cut_off = ["connect", "network", "ECONN", "ENOTFOUND", "timed out"];
        if !blocked && cut_off.iter().any(|w| said.contains(w)) {
            return offline(detail);
        }
        known_problem(kind, detail)
    }
}

const TOO_LONG: &str = "This chat is too long for Claude. Use Compact at the ring in the message box, or start a new task.";
const PICTURE: &str = "Claude can't use a picture in this chat, most often because it's too large. Send your message again without it, \
    or with a smaller one. If that fails too, start a new task.";

/// Claude refused to start, and says why. New reasons come with its own words.
pub(super) fn not_started(reason: &str, v: &Value) -> Problem {
    let errors = v["errors"].as_array().into_iter().flatten();
    let said = errors.map(text).collect::<Vec<_>>().join("\n");
    let file = text(&v["invalid_config_file"]["path"]);
    let broken = format!(
        "Claude Code can't read its own settings: there is a mistake in {file}. Repair it, or ask Claude Code in a terminal to bring back a copy."
    );
    use ProblemKind::{ChatLost, Other, SignedOut};
    let (kind, text) = match reason {
        "resume_target_not_found" => (ChatLost, "Claude Code doesn't have this chat anymore."),
        "session_held_by_background" => (
            Other,
            "This chat is open in another program, such as Claude Code in a terminal. Close it there, and send your message again.",
        ),
        "cli_version_too_old" => (
            Other,
            "This version of Claude Code is too old to be used. Update Claude Code.",
        ),
        "config_file_invalid" if !file.is_empty() => (Other, broken.as_str()),
        "consumer_terms_review_in_terminal" => (
            Other,
            "Anthropic has new terms. Open a terminal, type claude, and read them there. Then try again.",
        ),
        "consumer_terms_accept_on_web" => (
            Other,
            "Anthropic has new terms. Read and accept them at claude.ai, and then try again.",
        ),
        "org_signin_ended" | "gateway_signin_required" => (
            SignedOut,
            "Your sign-in for Claude Code has ended. Sign in again to go on.",
        ),
        "shell_tool_missing" => (
            Other,
            "Claude Code can't find a program to run commands with. Install Git for Windows, and try again.",
        ),
        "temp_dir_unusable" => (
            Other,
            "Claude Code can't write in the temporary folder of this computer. Is the disk full?",
        ),
        "cwd_unavailable" => (Other, "Claude Code can't open the folder of this project."),
        "proxy_invalid" => (
            Other,
            "The address of the proxy on this computer isn't right, so Claude Code can't start. It's in HTTPS_PROXY or HTTP_PROXY.",
        ),
        r if r.starts_with("org_")
            || r.starts_with("gateway_")
            || r.contains("managed")
            || r.starts_with("remote_")
            || r == "provider_not_allowed" =>
        {
            (
                Other,
                "Your organization has rules for Claude Code that stop it here. Ask whoever manages it.",
            )
        }
        _ => (
            Other,
            "Claude Code didn't want to start. It says why below.",
        ),
    };
    problem(kind, text, Some(said).filter(|s| !s.is_empty()))
}

/// It ended by itself. Older versions don't say why in another way than on their error output.
pub fn crashed(detail: String) -> Problem {
    let old = ["unknown option", "unknown argument", "too many arguments"];
    if old.iter().any(|w| detail.contains(w)) {
        let text = "This version of Claude Code is too old for Savrion. Update Claude Code.";
        return problem(ProblemKind::AgentOld, text, Some(detail));
    }
    problem(
        ProblemKind::AgentCrashed,
        "Claude Code stopped unexpectedly.",
        Some(detail),
    )
}

pub(super) fn offline(detail: Option<String>) -> Problem {
    problem(
        ProblemKind::Offline,
        "Claude can't be reached. Check your internet connection.",
        detail,
    )
}

pub(super) fn known_problem(kind: &str, detail: Option<String>) -> Problem {
    let said = detail.clone().unwrap_or_default();
    let has = |words: &[&str]| words.iter().any(|w| said.contains(w));
    use ProblemKind::{Offline, Other, PlanLimit, SignedOut};
    // Anthropic itself refuses with words of its own. Anything else that says 403 stands in between.
    let own = [
        "permission_error",
        "revoked",
        "organization",
        "authentication_error",
    ];
    let wall = ["API Error: 403", "HTTP 403", "403 Forbidden"];
    let (kind, text) = match kind {
        "authentication_failed" | "" | "unknown" if has(&wall) && !has(&own) => (
            Offline,
            "Something blocks the way to Claude. Most often that's a firewall, a VPN or the network of a company. \
             It can also be that Claude isn't offered in the country you seem to be in.",
        ),
        "authentication_failed" | "oauth_org_not_allowed" => (
            SignedOut,
            "You are signed out of Claude Code. Sign in again to go on.",
        ),
        "account_on_hold" => (
            Other,
            "Anthropic has put your account on hold. Why, and what you can do, is at claude.ai/restricted",
        ),
        "verification_required" => (
            Other,
            "Anthropic wants to know first that it's you. Go to claude.ai, and do what it asks there.",
        ),
        "rate_limit" => (PlanLimit, "Your Claude limit is reached for now."),
        // Waiting doesn't help here, so it isn't a limit of a plan.
        "billing_error" => (
            Other,
            "Your Anthropic account has no credit left. Add credit on Anthropic's website, then try again.",
        ),
        "cloud_credential_error" => (
            Other,
            "The sign-in of your cloud provider, such as Amazon or Google, doesn't work anymore. Sign in there again.",
        ),
        "overloaded" | "server_error" => (
            Other,
            "Claude has a problem on its side. Try again in a moment.",
        ),
        "model_not_found" => (
            Other,
            "This model doesn't exist, or your plan doesn't include it. Choose another model.",
        ),
        "max_output_tokens" => (
            Other,
            "The answer got longer than Claude may write at once, so it was cut off. Ask for it in smaller parts.",
        ),
        _ if has(&["Prompt is too long", "Context limit reached"]) => (Other, TOO_LONG),
        _ if has(&["Image was too large", "an image in the", "resize image"]) => (Other, PICTURE),
        "invalid_request" => (
            Other,
            "Claude refused this message. Send it again in another way, or start a new task.",
        ),
        _ => (Other, "Claude Code stopped with an error."),
    };
    problem(kind, text, detail)
}

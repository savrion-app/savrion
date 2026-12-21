//! The saved resets of a Codex plan, through Codex's own app server: `account/rateLimits/read` tells them (the count from
//! 0.141, each one from 0.143) and `account/rateLimitResetCredit/consume` uses one. Older versions leave the count out and
//! refuse the second as an unknown request. Codex keeps the sign-in: nothing here reads it or calls OpenAI.

use super::*;

/// One saved reset, with the name Codex gave it.
#[derive(Debug, Clone, PartialEq)]
pub struct Credit {
    pub id: String,
    pub reset: SavedReset,
}

/// Which account answered, as numbers that say nothing about it. To see that it's still the same one.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Who {
    id: Option<u64>,
    mail: Option<u64>,
}

impl Who {
    /// Only what both know can differ.
    pub fn differs(&self, other: &Who) -> bool {
        let two = |a: Option<u64>, b: Option<u64>| matches!((a, b), (Some(a), Some(b)) if a != b);
        two(self.id, other.id) || two(self.mail, other.mail)
    }
}

/// The same number in every version of Savrion (FNV-1a).
fn number(v: &Value) -> Option<u64> {
    let text = v.as_str().filter(|t| !t.is_empty())?;
    let add = |n: u64, b: u8| (n ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    Some(text.bytes().fold(0xcbf2_9ce4_8422_2325, add))
}

/// What the account has at this moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub limits: Vec<Limit>,
    /// None: this Codex, or this account, doesn't say it.
    pub count: Option<u32>,
    /// The first to expire first. None: only the count is known.
    pub credits: Option<Vec<Credit>>,
    /// Those that are being used at this moment, by their name.
    pub busy: Vec<String>,
    /// Whether the plan can be used, as OpenAI says it. Newer versions only.
    pub free: Option<bool>,
    pub who: Who,
}

impl Plan {
    fn of(v: &Value, account: &Value) -> Plan {
        let saved = &v["rateLimitResetCredits"];
        Plan {
            limits: limits(v),
            count: saved["availableCount"]
                .as_i64()
                .map(|n| n.clamp(0, i64::from(u32::MAX)) as u32),
            credits: saved["credits"].as_array().map(|all| credits(all)),
            busy: list(&saved["credits"])
                .filter(|c| c["status"] == "redeeming")
                .map(|c| text(&c["id"]).into())
                .collect(),
            free: v["ordinaryUsageAllowed"].as_bool(),
            who: Who {
                id: number(&v["accountId"]),
                mail: number(&account["email"]),
            },
        }
    }

    /// For the windows. None: there is nothing to show.
    pub fn resets(&self) -> Option<Resets> {
        let count = self.count.filter(|n| *n > 0)?;
        let list = self.credits.iter().flatten().map(|c| c.reset.clone());
        Some(Resets {
            count,
            list: list.take(count as usize).collect(),
            unsure: false,
        })
    }
}

/// Only those that can be used now.
fn credits(all: &[Value]) -> Vec<Credit> {
    let words = |v: &Value| {
        let line: String = one_line(v.as_str()?).chars().take(200).collect();
        Some(line.trim().to_string()).filter(|l| !l.is_empty())
    };
    let one = |v: &Value| {
        let until = v["expiresAt"].as_u64().and_then(limit_reset);
        Some(Credit {
            id: v["id"].as_str().filter(|id| !id.is_empty())?.into(),
            reset: SavedReset {
                name: words(&v["title"]),
                about: words(&v["description"]),
                dated: until.is_some() || v["expiresAt"].is_null(),
                until,
            },
        })
    };
    let ready = all.iter().filter(|v| v["status"] == "available");
    let mut list: Vec<Credit> = ready.filter_map(one).collect();
    list.sort_by(|a, b| {
        let last = |c: &Credit| (c.reset.until.is_none(), c.reset.until.clone());
        last(a).cmp(&last(b))
    });
    list
}

/// As the check of all agents tells it, without which account it is.
pub(super) fn saved(v: &Value) -> Option<Resets> {
    Plan::of(v, &Value::Null).resets()
}

/// How a use ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Used {
    Reset,
    /// This key had already used one.
    Already,
    Nothing,
    NoCredit,
    /// Codex said no before it asked OpenAI, so nothing was used. In its own words.
    Refused(String),
    /// No clear answer. It may have been used.
    Unsure(String),
}

/// What went wrong before anything could be used.
#[derive(Debug, Clone, PartialEq)]
pub enum NoPlan {
    Missing,
    Silent,
    /// In Codex's own words.
    Refused(String),
}

enum No {
    /// An answer that says no, with its code.
    Error(i64, String),
    Lost(String),
}

/// How long Codex may take for one answer. Its own calls to OpenAI end after 10 seconds.
const ANSWER: Duration = Duration::from_secs(20);

struct Talk<W, R> {
    to: W,
    from: Reader<R>,
    id: usize,
    wait: Duration,
}

impl<W: tokio::io::AsyncWrite + Unpin, R: tokio::io::AsyncBufRead + Unpin> Talk<W, R> {
    async fn say(&mut self, line: &Value) -> Io<()> {
        self.to.write_all(format!("{line}\n").as_bytes()).await?;
        self.to.flush().await
    }

    async fn ask(&mut self, method: &str, params: Value) -> Result<Value, No> {
        self.id += 1;
        let (id, wait) = (self.id, self.wait);
        let ask = json!({ "id": id, "method": method, "params": params });
        let answer = async {
            self.say(&ask)
                .await
                .map_err(|why| No::Lost(why.to_string()))?;
            loop {
                let line = match self.from.next_line().await {
                    Ok(Some(line)) => line,
                    Ok(None) => return Err(No::Lost("Codex ended".into())),
                    Err(why) => return Err(No::Lost(why.to_string())),
                };
                let v: Value = serde_json::from_str(&line).unwrap_or_default();
                if v["id"] != id || !v["method"].is_null() {
                    continue;
                }
                let error = &v["error"];
                return match error.is_null() {
                    true => Ok(v["result"].clone()),
                    false => Err(No::Error(
                        error["code"].as_i64().unwrap_or_default(),
                        text(&error["message"]).into(),
                    )),
                };
            }
        };
        timeout(wait, answer)
            .await
            .unwrap_or_else(|_| Err(No::Lost("Codex didn't answer in time".into())))
    }

    async fn begin(&mut self) -> Result<(), No> {
        self.ask("initialize", hello()).await?;
        self.say(&json!({"method":"initialized"}))
            .await
            .map_err(|why| No::Lost(why.to_string()))
    }

    async fn plan(&mut self) -> Result<Plan, NoPlan> {
        let no = |no: No| match no {
            No::Error(_, words) => NoPlan::Refused(words),
            No::Lost(_) => NoPlan::Silent,
        };
        // It says more than whose it is. That stays here.
        let account = self.ask("account/read", json!({})).await.map_err(no)?;
        let limits = self
            .ask("account/rateLimits/read", Value::Null)
            .await
            .map_err(no)?;
        Ok(Plan::of(&limits, &account["account"]))
    }

    async fn consume(&mut self, key: &str, credit: Option<&str>) -> Used {
        let mut params = json!({ "idempotencyKey": key });
        if let Some(id) = credit {
            params["creditId"] = json!(id);
        }
        match self
            .ask("account/rateLimitResetCredit/consume", params)
            .await
        {
            Ok(v) => match text(&v["outcome"]) {
                "reset" => Used::Reset,
                "alreadyRedeemed" => Used::Already,
                "nothingToReset" => Used::Nothing,
                "noCredit" => Used::NoCredit,
                other => Used::Unsure(format!("Codex answered: {other}")),
            },
            // A request that Codex itself refuses never went to OpenAI: an unknown method, or no sign-in with a plan.
            // Everything else, such as a time-out on the way, can have arrived.
            Err(No::Error(-32600 | -32601 | -32602, words)) => Used::Refused(words),
            Err(No::Error(_, words) | No::Lost(words)) => Used::Unsure(words),
        }
    }
}

type Program = Talk<tokio::process::ChildStdin, BufReader<ChildStdout>>;

/// A Codex that runs for this alone, with one account. It ends when this is dropped, and it never starts a conversation.
pub struct PlanTalk {
    talk: Program,
    _child: Child,
    _job: Job,
}

impl PlanTalk {
    pub async fn open(exe: &Path, env: &[(String, String)]) -> Result<PlanTalk, NoPlan> {
        let mut child = server(exe, env).spawn().map_err(|_| NoPlan::Missing)?;
        let job = Job::new(&child).map_err(|_| NoPlan::Silent)?;
        let (Some(to), Some(from)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(NoPlan::Silent);
        };
        let mut talk = Talk {
            to,
            from: BufReader::new(from).lines(),
            id: 0,
            wait: ANSWER,
        };
        talk.begin().await.map_err(|_| NoPlan::Silent)?;
        Ok(PlanTalk {
            talk,
            _child: child,
            _job: job,
        })
    }

    pub async fn plan(&mut self) -> Result<Plan, NoPlan> {
        self.talk.plan().await
    }

    /// Uses one reset. `key` names this one use: asked again with the same key, OpenAI never takes a second one.
    /// `credit`: which one. None lets OpenAI choose, for a version that only tells how many there are.
    pub async fn consume(&mut self, key: &str, credit: Option<&str>) -> Used {
        self.talk.consume(key, credit).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays these answers to the questions in their order, and gives back what was asked.
    async fn told(answers: &[Value], key: &str, credit: Option<&str>) -> (Used, Vec<Value>) {
        let mut lines = String::new();
        for (i, a) in answers.iter().enumerate() {
            let mut a = a.clone();
            a["id"] = json!(i + 1);
            // Something else in between never counts as the answer.
            lines += &format!("{}\n{a}\n", json!({"method":"account/rateLimits/updated"}));
        }
        let mut talk = Talk {
            to: vec![],
            from: lines.as_bytes().lines(),
            id: 0,
            wait: Duration::from_secs(5),
        };
        let used = talk.consume(key, credit).await;
        let sent = std::str::from_utf8(&talk.to).unwrap().lines();
        (
            used,
            sent.map(|l| serde_json::from_str(l).unwrap()).collect(),
        )
    }

    #[tokio::test]
    async fn every_answer_to_a_use_is_told_apart() {
        let no = |code: i64, words: &str| json!({"error":{"code":code,"message":words}});
        let end = |o: &str| json!({"result":{"outcome":o}});
        let old = "Invalid request: unknown variant `account/rateLimitResetCredit/consume`";
        let late = "rate limit reset consume timed out";
        for (answer, wanted) in [
            (end("reset"), Used::Reset),
            (end("alreadyRedeemed"), Used::Already),
            (end("nothingToReset"), Used::Nothing),
            (end("noCredit"), Used::NoCredit),
            (no(-32600, old), Used::Refused(old.into())),
            // Codex gave up waiting, so nobody knows.
            (no(-32603, late), Used::Unsure(late.into())),
        ] {
            assert_eq!(told(&[answer], "k1", Some("c1")).await.0, wanted);
        }
        // An outcome that doesn't exist yet, and no answer at all.
        for answers in [vec![end("later")], vec![]] {
            let (used, _) = told(&answers, "k1", None).await;
            assert!(matches!(used, Used::Unsure(_)), "{used:?}");
        }
    }

    #[tokio::test]
    async fn the_key_and_the_chosen_reset_go_along() {
        let done = json!({"result":{"outcome":"reset"}});
        let (_, sent) = told(std::slice::from_ref(&done), "k1", Some("c1")).await;
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0]["method"], "account/rateLimitResetCredit/consume");
        assert_eq!(
            sent[0]["params"],
            json!({"idempotencyKey":"k1","creditId":"c1"})
        );
        let (_, sent) = told(&[done], "k2", None).await;
        assert_eq!(sent[0]["params"], json!({"idempotencyKey":"k2"}));
    }

    #[test]
    fn saved_resets_are_read_as_each_version_tells_them() {
        // Before 0.141, a plan without any, and one that OpenAI says nothing about.
        assert_eq!(saved(&json!({"rateLimits":{}})), None);
        assert_eq!(saved(&json!({"rateLimitResetCredits":null})), None);
        assert_eq!(
            saved(&json!({"rateLimitResetCredits":{"availableCount":0,"credits":[]}})),
            None
        );
        // 0.141 and 0.142: only how many.
        let only = saved(&json!({"rateLimitResetCredits":{"availableCount":2}})).unwrap();
        assert_eq!((only.count, only.list.len()), (2, 0));

        let one = |id: &str, status: &str, until: Value| json!({"id":id,"resetType":"codexRateLimits","status":status,"grantedAt":1,"expiresAt":until,"title":"Full\nreset","description":" "});
        let v = json!({"accountId":"a","rateLimitResetCredits":{"availableCount":5,"credits":[
            one("never", "available", Value::Null), one("used", "redeemed", json!(5)), one("late", "available", json!(1_800_000_000)),
            one("busy", "redeeming", json!(5)), one("soon", "available", json!(1_790_000_000)), one("", "available", json!(1))]}});
        let plan = Plan::of(&v, &json!({"email":"someone"}));
        let ids: Vec<_> = plan.credits.iter().flatten().map(|c| &c.id[..]).collect();
        assert_eq!(ids, ["soon", "late", "never"]);
        let shown = plan.resets().unwrap();
        assert_eq!((shown.count, shown.list.len()), (5, 3));
        assert_eq!(shown.list[0].name.as_deref(), Some("Full reset"));
        assert_eq!(shown.list[0].about, None);
        assert!(shown.list[2].until.is_none() && shown.list[2].dated);
    }

    #[test]
    fn another_account_is_seen_by_what_both_know() {
        let who =
            |id: &str, mail: &str| Plan::of(&json!({"accountId":id}), &json!({"email":mail})).who;
        assert!(!who("a", "m").differs(&who("a", "m")));
        assert!(who("a", "m").differs(&who("b", "m")));
        assert!(who("", "m").differs(&who("a", "n")));
        assert!(!who("", "m").differs(&who("a", "")));
    }
}

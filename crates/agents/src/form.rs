//! A question of a program that gives an agent tools (an MCP server), as a question card. It asks for a few values, or to
//! open a page in the browser. Both agents pass such a question on as the MCP standard has it ("elicitation").
//!
//! The words are of that server and not of the agent, so each part says who asks. What can't be shown whole is refused,
//! and the chat says so.

use crate::now;
use protocol::*;
use serde_json::{Map, Value, json};

/// Says no to the whole question. The window then doesn't ask the other parts.
pub const NO: &str = crate::TO_NOBODY;
/// Yes, and the window opens `line` of this answer in the browser.
pub const OPEN: &str = "open-page";
/// Leaves out a value that isn't needed.
const SKIP: &str = "skip";
/// What the server filled in already.
const AS_IS: &str = "default";

pub struct Form {
    server: String,
    message: String,
    /// A page to open, instead of values.
    page: Option<String>,
    fields: Vec<Field>,
    /// What was answered well already.
    got: Map<String, Value>,
    /// Why a value was asked again.
    wrong: Map<String, Value>,
}

struct Field {
    name: String,
    title: String,
    about: Option<String>,
    needed: bool,
    default: Option<Value>,
    kind: Kind,
}

enum Kind {
    /// The value and its name.
    One(Vec<(Value, String)>),
    Many(Vec<(Value, String)>),
    Text {
        min: u64,
        max: u64,
    },
    Number {
        whole: bool,
        min: f64,
        max: f64,
    },
}

/// What comes of the answers.
pub enum Said {
    /// Goes to the agent.
    Reply(Value),
    /// A value doesn't fit. Ask `parts` again: only what is still open is in it.
    Again,
}

impl Form {
    /// None: we can't show this whole, so nobody can say yes to it.
    pub fn read(server: &str, message: &str, url: Option<&str>, schema: &Value) -> Option<Form> {
        let mut form = Form {
            server: crate::one_line(server),
            message: message.trim().into(),
            page: None,
            fields: vec![],
            got: Map::new(),
            wrong: Map::new(),
        };
        if form.server.is_empty() {
            return None;
        }
        if let Some(url) = url {
            // Only what a browser opens as a page. Nothing that starts a program.
            let page = url.strip_prefix("https://")?;
            let odd = |c: char| c.is_whitespace() || c.is_control();
            if page.is_empty() || url.chars().any(odd) {
                return None;
            }
            form.page = Some(url.into());
            return Some(form);
        }
        if schema.is_null() {
            return Some(form);
        }
        let needed = schema["required"].as_array();
        let needed = |name: &str| needed.is_some_and(|all| all.iter().any(|n| n == name));
        for (name, p) in schema["properties"].as_object()? {
            form.fields.push(field(name, p, needed(name))?);
        }
        Some(form)
    }

    fn open(&self) -> impl Iterator<Item = &Field> {
        let done = |f: &&Field| !self.got.contains_key(&f.name) || self.wrong.contains_key(&f.name);
        self.fields.iter().filter(done)
    }

    pub fn question(&self, id: Id) -> Question {
        Question {
            id,
            kind: QuestionKind::Choice,
            asked: now(),
            parts: self.parts(),
            step: None,
            steps: vec![],
            plan: None,
        }
    }

    fn parts(&self) -> Vec<Part> {
        let who = format!("The tool “{}” asks this.", self.server);
        let no = || answer(NO, "Don’t answer", None);
        let title = |t: &str| match t.trim() {
            "" => format!("The tool “{}” wants an answer", self.server),
            t => t.to_string(),
        };
        if let Some(page) = &self.page {
            return vec![Part {
                title: title(&self.message),
                line: Some(format!("{who} It wants to open a page in your browser.")),
                answers: vec![answer(OPEN, "Open the page", Some(page.clone())), no()],
                many: false,
                free: false,
            }];
        }
        if self.fields.is_empty() {
            return vec![Part {
                title: title(&self.message),
                line: Some(who),
                answers: vec![answer("yes", "Yes", None), no()],
                many: false,
                free: false,
            }];
        }
        let part = |(i, f): (usize, &Field)| {
            let wrong = self.wrong.get(&f.name).and_then(Value::as_str);
            // What the server wants to know this for, above its first value.
            let message = (i == 0).then_some(self.message.as_str());
            let sent = "What you answer goes to that tool.";
            let lines = [wrong, message, f.about.as_deref(), Some(&who), Some(sent)];
            let lines: Vec<&str> = lines
                .into_iter()
                .flatten()
                .filter(|l| !l.is_empty() && *l != f.title)
                .collect();
            let mut answers: Vec<Answer> = match &f.kind {
                Kind::One(all) | Kind::Many(all) => (1..)
                    .zip(all)
                    .map(|(n, (_, label)): (u32, _)| answer(&n.to_string(), label, None))
                    .collect(),
                _ => vec![],
            };
            if let Some(v) = f.default.as_ref().filter(|_| answers.is_empty()) {
                let shown = v.as_str().map_or_else(|| v.to_string(), Into::into);
                answers.push(answer(AS_IS, &shown, None));
            }
            let many = matches!(f.kind, Kind::Many(_));
            if !f.needed {
                answers.push(answer(SKIP, "Leave this empty", None));
            }
            answers.push(no());
            Part {
                title: f.title.clone(),
                line: Some(lines.join(" ")),
                answers,
                many,
                free: matches!(f.kind, Kind::Text { .. } | Kind::Number { .. }),
            }
        };
        self.open().enumerate().map(part).collect()
    }

    pub fn answered(&mut self, given: Vec<Given>) -> Said {
        if given.iter().any(|g| g.answers.iter().any(|a| a == NO)) {
            return Said::Reply(refused());
        }
        if self.page.is_some() || self.fields.is_empty() {
            let yes = given.iter().any(|g| !g.answers.is_empty());
            return Said::Reply(if yes { self.accepted() } else { refused() });
        }
        let names: Vec<String> = self.open().map(|f| f.name.clone()).collect();
        self.wrong.clear();
        for (i, name) in names.iter().enumerate() {
            let Some(field) = self.fields.iter().find(|f| f.name == *name) else {
                continue;
            };
            let none = Given {
                answers: vec![],
                text: None,
            };
            match field.value(given.get(i).unwrap_or(&none)) {
                Ok(v) => drop(self.got.insert(name.clone(), v)),
                Err(why) => drop(self.wrong.insert(name.clone(), why.into())),
            }
        }
        if self.wrong.is_empty() {
            Said::Reply(self.accepted())
        } else {
            Said::Again
        }
    }

    fn accepted(&self) -> Value {
        let filled = self.got.iter().filter(|(_, v)| !v.is_null());
        let content: Map<String, Value> = filled.map(|(k, v)| (k.clone(), v.clone())).collect();
        json!({ "action": "accept", "content": content })
    }
}

pub fn refused() -> Value {
    json!({ "action": "decline" })
}

/// Said in the chat when a question can't be shown.
pub fn not_shown(server: &str) -> Body {
    let server = crate::one_line(server);
    let text = format!(
        "The tool “{server}” asked something that Savrion can’t show, so it got no answer. What it was doing may have failed."
    );
    Body::Note { text }
}

fn answer(id: &str, label: &str, line: Option<String>) -> Answer {
    Answer {
        id: id.into(),
        label: label.into(),
        line,
        main: false,
        preview: None,
        picture: None,
    }
}

fn field(name: &str, p: &Value, needed: bool) -> Option<Field> {
    let said = |k: &str| p[k].as_str().map(str::trim).filter(|s| !s.is_empty());
    let kind = match p["type"].as_str()? {
        "boolean" => Kind::One(vec![
            (Value::Bool(true), "Yes".into()),
            (Value::Bool(false), "No".into()),
        ]),
        "string" => match choices(p)? {
            all if all.is_empty() => Kind::Text {
                min: p["minLength"].as_u64().unwrap_or(0),
                max: p["maxLength"].as_u64().unwrap_or(u64::MAX),
            },
            all => Kind::One(all),
        },
        kind @ ("number" | "integer") => Kind::Number {
            whole: kind == "integer",
            min: p["minimum"].as_f64().unwrap_or(f64::MIN),
            max: p["maximum"].as_f64().unwrap_or(f64::MAX),
        },
        "array" => match choices(&p["items"])? {
            all if all.is_empty() => return None,
            all => Kind::Many(all),
        },
        _ => return None,
    };
    Some(Field {
        name: name.into(),
        title: said("title").unwrap_or(name).into(),
        about: said("description").map(Into::into),
        needed,
        default: Some(p["default"].clone()).filter(|d| !d.is_null()),
        kind,
    })
}

/// The values to choose from, in each of the ways the standard has. Empty: any text. None: one of them can't be read.
fn choices(p: &Value) -> Option<Vec<(Value, String)>> {
    let named = p["oneOf"].as_array().or(p["anyOf"].as_array());
    if let Some(all) = named {
        let one = |o: &Value| {
            let v = o["const"].as_str()?;
            Some((v.into(), o["title"].as_str().unwrap_or(v).into()))
        };
        return all.iter().map(one).collect();
    }
    let all = p["enum"].as_array().map(Vec::as_slice).unwrap_or_default();
    let name = |i: usize| p["enumNames"][i].as_str();
    let one = |(i, v): (usize, &Value)| {
        let v = v.as_str()?;
        Some((v.into(), name(i).unwrap_or(v).into()))
    };
    all.iter().enumerate().map(one).collect()
}

impl Field {
    /// Null: left empty.
    fn value(&self, g: &Given) -> Result<Value, &'static str> {
        let pick = |all: &[(Value, String)], id: &String| {
            let i = id.parse::<usize>().ok()?.checked_sub(1)?;
            all.get(i).map(|(v, _)| v.clone())
        };
        if g.answers.iter().any(|a| a == SKIP) && !self.needed {
            return Ok(Value::Null);
        }
        if g.answers.iter().any(|a| a == AS_IS)
            && let Some(v) = &self.default
        {
            return Ok(v.clone());
        }
        let text = g.text.as_deref().unwrap_or_default().trim();
        match &self.kind {
            Kind::One(all) => {
                let v = g.answers.first().and_then(|id| pick(all, id));
                v.ok_or("Choose one of these.")
            }
            Kind::Many(all) => {
                let chosen: Vec<Value> = g.answers.iter().filter_map(|id| pick(all, id)).collect();
                if chosen.is_empty() && self.needed {
                    return Err("Choose at least one.");
                }
                Ok(chosen.into())
            }
            Kind::Text { .. } | Kind::Number { .. } if text.is_empty() => {
                Err("This can’t stay empty.")
            }
            Kind::Text { min, max } => match text.chars().count() as u64 {
                n if n < *min => Err("That was too short."),
                n if n > *max => Err("That was too long."),
                _ => Ok(text.into()),
            },
            Kind::Number { whole, min, max } => {
                // Also as it is written in many countries.
                let n: f64 = text
                    .replace(',', ".")
                    .parse()
                    .map_err(|_| "That wasn’t a number.")?;
                match n {
                    n if !n.is_finite() => Err("That wasn’t a number."),
                    n if *whole && n.fract() != 0.0 => Err("That has to be a whole number."),
                    n if n < *min => Err("That number was too small."),
                    n if n > *max => Err("That number was too large."),
                    n if *whole && n.abs() < 9e15 => Ok((n as i64).into()),
                    n => Ok(n.into()),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(fields: Value, needed: Value) -> Option<Form> {
        let schema = json!({ "type": "object", "properties": fields, "required": needed });
        Form::read("tracker", "Where does it go?", None, &schema)
    }

    fn chose(id: &str) -> Given {
        Given {
            answers: vec![id.into()],
            text: None,
        }
    }

    fn typed(text: &str) -> Given {
        Given {
            answers: vec![],
            text: Some(text.into()),
        }
    }

    fn reply(said: Said) -> Value {
        match said {
            Said::Reply(v) => v,
            Said::Again => panic!("asked again"),
        }
    }

    #[test]
    fn every_kind_of_value_gets_its_own_part() {
        let mut f = read(
            json!({
                "a_team": { "type": "string", "title": "Team", "oneOf": [{ "const": "w", "title": "Web" }, { "const": "a", "title": "App" }] },
                "b_tags": { "type": "array", "items": { "type": "string", "enum": ["bug", "idea"] } },
                "c_days": { "type": "integer", "minimum": 1, "maximum": 30 },
                "d_note": { "type": "string", "description": "A short note" },
                "e_mail": { "type": "boolean", "title": "Send a mail?" },
            }),
            json!(["a_team", "c_days", "e_mail"]),
        )
        .unwrap();
        let parts = f.question("q".into()).parts;
        let titles: Vec<&str> = parts.iter().map(|p| p.title.as_str()).collect();
        assert_eq!(
            titles,
            ["Team", "b_tags", "c_days", "d_note", "Send a mail?"]
        );
        // Who asks is always said, and there is always a way to say no.
        for p in &parts {
            assert!(p.line.as_ref().unwrap().contains("“tracker”"));
            assert!(p.answers.iter().any(|a| a.id == NO) && p.answers.iter().all(|a| !a.main));
        }
        assert!(
            parts[0]
                .line
                .as_ref()
                .unwrap()
                .contains("Where does it go?")
        );
        assert!(parts[1].many && !parts[1].free && parts[2].free && !parts[4].free);
        let given = vec![
            chose("2"),
            chose("1"),
            typed(" 7 "),
            chose(SKIP),
            chose("2"),
        ];
        let content = json!({ "a_team": "a", "b_tags": ["bug"], "c_days": 7, "e_mail": false });
        assert_eq!(
            reply(f.answered(given)),
            json!({ "action": "accept", "content": content })
        );
    }

    #[test]
    fn a_value_that_doesnt_fit_is_asked_again_and_only_that_one() {
        let fields =
            json!({ "days": { "type": "integer", "maximum": 30 }, "name": { "type": "string" } });
        let mut f = read(fields, json!(["days", "name"])).unwrap();
        for (wrong, why) in [("soon", "a number"), ("1.5", "whole"), ("31", "too large")] {
            let given = if f.wrong.is_empty() {
                vec![typed(wrong), typed("Ann")]
            } else {
                vec![typed(wrong)]
            };
            assert!(matches!(f.answered(given), Said::Again));
            let parts = f.question("q".into()).parts;
            assert_eq!(parts.len(), 1);
            let line = parts[0].line.as_ref().unwrap();
            assert!(line.contains(why), "{line}");
        }
        let content = json!({ "days": 3, "name": "Ann" });
        assert_eq!(reply(f.answered(vec![typed("3")]))["content"], content);
    }

    #[test]
    fn no_is_no_for_all_of_it() {
        let fields = json!({ "a": { "type": "string" }, "b": { "type": "string" } });
        let mut f = read(fields, json!(["a"])).unwrap();
        assert_eq!(reply(f.answered(vec![typed("x"), chose(NO)])), refused());
        // Without values it's only yes or no.
        let mut f = read(json!({}), json!([])).unwrap();
        assert_eq!(f.question("q".into()).parts[0].title, "Where does it go?");
        assert_eq!(reply(f.answered(vec![chose("yes")]))["action"], "accept");
        assert_eq!(reply(f.answered(vec![])), refused());
    }

    #[test]
    fn only_a_real_page_can_be_opened() {
        let page = |url| Form::read("tracker", "Sign in", Some(url), &Value::Null);
        for odd in [
            "http://a.example/",
            "file:///C:/x.exe",
            "https://",
            "https://a.example/ x",
            "ms-settings:",
            "",
        ] {
            assert!(page(odd).is_none(), "{odd}");
        }
        let mut f = page("https://a.example/in?x=1").unwrap();
        let parts = f.question("q".into()).parts;
        // The whole address shows before anything opens.
        let line = parts[0].answers[0].line.as_deref();
        assert_eq!(line, Some("https://a.example/in?x=1"));
        assert_eq!(reply(f.answered(vec![chose(OPEN)]))["action"], "accept");
    }

    #[test]
    fn what_cant_be_shown_isnt_asked() {
        for odd in [
            json!({ "type": "object" }),
            json!({ "type": "array", "items": { "type": "string" } }),
            json!({ "type": "string", "enum": [1, 2] }),
            json!({}),
        ] {
            assert!(read(json!({ "a": odd }), json!([])).is_none(), "{odd}");
        }
    }
}

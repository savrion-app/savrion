//! What the agent asks of us: a yes for a step, and the files and terminals that we use for it. Nothing here happens
//! before the engine said yes.

use super::*;

/// How a command ended, as the protocol has it.
pub fn exit(code: Option<i32>) -> Value {
    json!({ "exitCode": code, "signal": code.is_none().then_some("killed") })
}

const NO_PLACE: &str = "Savrion can't tell where this file is. Use its whole path.";

/// A folder, a setting or an unclear step needs a separate question.
fn plain_shell(more: &[String]) -> Option<bool> {
    match more {
        [] => Some(false),
        [shell] if shell == crate::POWERSHELL => Some(true),
        _ => None,
    }
}

fn run_yes(line: String, more: &[String]) -> Option<Yes> {
    Some(Yes::Run {
        line,
        powershell: plain_shell(more)?,
    })
}

// Environment values are deliberately absent from the step. Two such requests that
// look alike may set different values, so neither pending nor past answers can be shared.
fn permission_key(call: &Value, steps: &[Read]) -> String {
    if !call["rawInput"]["env"].is_null() {
        new_id()
    } else {
        key(steps)
    }
}

fn take_run(tools: &mut HashMap<String, Tool>, line: &str, more: &[String]) -> Option<String> {
    let shell = plain_shell(more)?;
    for (id, tool) in tools {
        if let Some(at) = tool.yes.iter().position(
            |y| matches!(y, Yes::Run { line: l, powershell } if l == line && *powershell == shell),
        ) {
            tool.yes.remove(at);
            return Some(id.clone());
        }
    }
    None
}

#[test]
fn a_terminal_yes_matches_one_line_in_one_shell_once() {
    let powershell = [crate::POWERSHELL.to_string()];
    let plain = &[][..];
    let extra = ["Runs in another folder.".to_string()];
    let line = "npm test";
    assert!(run_yes(line.into(), &extra).is_none());
    for (approved, other) in [(plain, &powershell[..]), (&powershell[..], plain)] {
        let mut tool = Tool::new(&Value::Null);
        tool.yes.push(run_yes(line.into(), approved).unwrap());
        let mut tools = HashMap::from([("one".to_string(), tool)]);
        assert!(take_run(&mut tools, line, other).is_none());
        assert!(take_run(&mut tools, "npm start", approved).is_none());
        assert!(take_run(&mut tools, line, &extra).is_none());
        assert_eq!(take_run(&mut tools, line, approved).as_deref(), Some("one"));
        assert!(take_run(&mut tools, line, approved).is_none());
    }
}

#[test]
fn terminal_shell_arguments_cannot_borrow_a_plain_yes() {
    let dir = tempfile::tempdir().unwrap();
    for (program, flags) in [
        ("sh", vec!["-c"]),
        ("bash", vec!["-l"]),
        ("bash", vec!["-ic"]),
        ("zsh", vec!["-lc"]),
        ("pwsh", vec!["-NoProfile"]),
        ("powershell.exe", vec!["-NoProfile", "-Command"]),
        ("cmd.exe", vec!["/c"]),
    ] {
        let mut args = flags.clone();
        args.push("npm test");
        let request = json!({ "command": program, "args": args });
        let wish = Wish::with_program(&request, dir.path(), |name| {
            Some(crate::acp::Program {
                exe: name.into(),
                args: vec![],
            })
        })
        .unwrap();
        assert!(wish.title.starts_with(program));
        assert!(flags.iter().all(|flag| wish.title.contains(*flag)));
        assert!(wish.title.contains("npm test"));
        assert!(plain_shell(&wish.more).is_none());
        let fallback = Wish::with_program(&request, dir.path(), |_| None).unwrap();
        assert!(plain_shell(&fallback.more).is_none());
        let call = json!({ "kind": "execute", "rawInput": request });
        let steps = steps::read(&call, dir.path(), false);
        assert!(plain_shell(&steps[0].step.more).is_none());
    }
}

#[test]
fn terminal_environment_needs_a_new_decision_without_showing_values() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["PAGER", "GIT_PAGER", "CI", "NO_COLOR", "CUSTOM"] {
        let request = json!({
            "command": "npm test",
            "env": [{ "name": name, "value": "synthetic-private-value" }]
        });
        let wish = Wish::with_program(&request, dir.path(), |_| None).unwrap();
        assert!(plain_shell(&wish.more).is_none());
        assert!(wish.more.iter().any(|m| m.contains(name)));
        assert!(!wish.more.join(" ").contains("synthetic-private-value"));
        let call = json!({ "kind": "execute", "rawInput": request });
        let steps = steps::read(&call, dir.path(), false);
        assert!(plain_shell(&steps[0].step.more).is_none());
        assert!(
            !steps[0]
                .step
                .more
                .join(" ")
                .contains("synthetic-private-value")
        );
        assert_ne!(permission_key(&call, &steps), permission_key(&call, &steps));
    }
    let normal = json!({ "command": "npm test" });
    let wish = Wish::with_program(&normal, dir.path(), |_| None).unwrap();
    assert_eq!(plain_shell(&wish.more), Some(cfg!(windows)));
}

impl Talk {
    pub(super) fn asked(&mut self, method: &str, request: Value, p: Value) {
        let terminal = matches!(
            method,
            "terminal/output" | "terminal/release" | "terminal/kill" | "terminal/wait_for_exit"
        );
        let its = self.session.is_some() && p["sessionId"].as_str() == self.session.as_deref();
        // After Stop, and from a conversation inside the agent that nobody sees, nobody can say yes.
        if !its || self.stop.is_some() {
            return match method {
                "session/request_permission" => self.reply(&request, cancelled()),
                "elicitation/create" => self.reply(&request, json!({ "action": "cancel" })),
                // What it still has to know about a command that ended.
                _ if its && terminal => self.terminal(method, request, &p),
                _ if its => self.fail(&request, -32800, STOPPED),
                _ => self.fail(&request, -32602, "Savrion doesn't know this session."),
            };
        }
        if terminal {
            return self.terminal(method, request, &p);
        }
        self.flush();
        match method {
            "session/request_permission" => self.hold(Instant::now() + SOON, request, p),
            // It asks this after our yes, and writes the file itself too. Both at the same time could break it.
            "fs/write_text_file" if self.kind == AgentKind::OpenCode => {
                self.reply(&request, json!({}))
            }
            "fs/write_text_file" => self.wants_write(request, &p),
            "fs/read_text_file" => self.wants_read(request, p),
            "terminal/create" => self.wants_run(request, &p),
            "elicitation/create" => {
                let url = p["url"].as_str().filter(|_| p["mode"] == "url");
                match Form::read(&self.name, text(&p["message"]), url, &p["requestedSchema"]) {
                    Some(form) => self.ask_form(request, form),
                    None => {
                        self.reply(&request, form::refused());
                        self.body(form::not_shown(&self.name));
                    }
                }
            }
            _ => self.fail(&request, -32601, "Savrion doesn't have this."),
        }
    }

    /// OpenCode tells what a step is about in another message, which can come just after the question.
    pub(super) fn hold(&mut self, until: Instant, request: Value, p: Value) {
        let tool = self.tools.get(text(&p["toolCall"]["toolCallId"]));
        let known = tool.is_some_and(|t| t.told);
        if self.kind != AgentKind::OpenCode || known || Instant::now() >= until {
            return self.permission(request, p);
        }
        self.held.push((until, request, p));
    }

    pub(super) fn permission(&mut self, request: Value, p: Value) {
        let new = &p["toolCall"];
        let (id, raw) = (text(&new["toolCallId"]).to_string(), &new["rawInput"]);
        let options = &p["options"];
        // First it asks for the folder outside the project, and then for the step itself. The step is what we judge.
        if self.kind == AgentKind::OpenCode
            && (raw["directories"].is_array() || raw["parentDir"].is_string())
        {
            return self.choose_option(&request, options, true);
        }
        let tool = self
            .tools
            .entry(id.clone())
            .or_insert_with(|| Tool::new(new));
        merge(&mut tool.call, new);
        let call = tool.call.clone();
        // Nothing happens with it before we asked for that ourselves.
        if self.page.is_on() && paged::is_ours(&call) {
            tool.closed = true;
            return self.choose_option(&request, options, true);
        }
        if call["kind"] == "switch_mode" {
            let parts = call["content"].as_array().into_iter().flatten();
            let said: Vec<String> = parts.map(|c| words(&c["content"])).collect();
            let plan = call["rawInput"]["plan"]
                .as_str()
                .map_or_else(|| said.join("\n"), Into::into);
            if !plan.trim().is_empty() {
                tool.closed = true;
                return self.ask_plan(Some((request, options.clone())), plan);
            }
        }
        let steps = self.steps_of(&call);
        let its = permission_key(&call, &steps);
        let tool = self.tools.get(&id);
        if tool.is_some_and(|t| t.passed.as_ref() == Some(&its) && !t.closed) {
            return self.choose_option(&request, options, true);
        }
        // Asked twice at the same time: one answer for both.
        let same = self
            .asks
            .values_mut()
            .find(|a| a.tool.as_ref() == Some(&id) && a.key == its);
        if let Some(Ask {
            what: Asked::Permission { requests, .. },
            ..
        }) = same
        {
            return requests.push(request);
        }
        let what = Asked::Permission {
            requests: vec![request],
            options: options.clone(),
        };
        self.ask(Ask {
            what,
            key: its,
            tool: Some(id),
            steps,
        });
    }

    pub(super) fn ask(&mut self, mut ask: Ask) {
        let looks = |r: &Read| page::only_looks(&r.step, r.place);
        if self.setting == Setting::PlanFirst
            && !only_reads(&ask.steps)
            && !ask.steps.iter().all(looks)
        {
            return self.refuse(ask, PLAN_FIRST);
        }
        // The same step can be on the screen already, when the agent began before it asked.
        let shown = ask.tool.as_ref().and_then(|t| self.tools.get(t));
        if let Some(tool) = shown.filter(|t| t.begun.is_some() && !t.closed) {
            for (r, shown) in ask.steps.iter_mut().zip(&tool.steps) {
                r.step.id = shown.id.clone();
            }
        }
        let mut all = ask
            .steps
            .iter()
            .map(|r| (r.step.clone(), r.place))
            .collect::<Vec<_>>();
        if all.is_empty() {
            return self.refuse(ask, "Savrion couldn't read what this step does.");
        }
        let (step, place) = all.remove(0);
        let id = new_id();
        self.asks.insert(id.clone(), ask);
        self.emit(Out::Step {
            ask: id,
            helper: None,
            step,
            place,
            also: all,
        });
    }

    pub(super) fn allowed(&mut self, ask: Ask) {
        let tool = ask.tool.clone().unwrap_or_default();
        let steps: Vec<Step> = ask.steps.iter().map(|r| r.step.clone()).collect();
        self.begin(&tool, steps);
        match ask.what {
            Asked::Permission { requests, options } => {
                let yes = ask.steps.into_iter().filter_map(|r| match r.step.kind {
                    StepKind::Edit => Some(Yes::Write {
                        file: r.step.file?,
                        after: r.after?,
                    }),
                    StepKind::Read => Some(Yes::Read { file: r.step.file? }),
                    StepKind::Command => run_yes(r.step.title, &r.step.more),
                    _ => None,
                });
                if let Some(t) = self.tools.get_mut(&tool) {
                    t.yes.extend(yes);
                    t.passed = Some(ask.key);
                }
                for request in requests {
                    self.choose_option(&request, &options, true);
                }
            }
            Asked::Write {
                request,
                path,
                content,
            } => {
                let done = self.write_file(&path, &content);
                if let (Err(why), Some(t)) = (&done, self.tools.get_mut(&tool)) {
                    t.output = why.clone();
                }
                // First the chat, so that the step is over before the agent goes on.
                self.close(&tool, done.is_ok());
                self.written(&request, done);
            }
            Asked::Read { request, params } => {
                let read = self.read_file(&params);
                self.close(&tool, read.is_ok());
                self.told_file(&request, read);
            }
            Asked::Run { request, wish } => self.run(request, *wish, tool),
            Asked::Page {
                name,
                input,
                answer,
                began,
            } => {
                began.notify_one();
                if let Some(step) = ask.steps.first() {
                    self.use_page(tool, &step.step, &name, &input, answer);
                }
            }
            Asked::Plan(_) | Asked::Form(..) => {}
        }
    }

    pub(super) fn refuse(&mut self, ask: Ask, why: &str) {
        let why = if why.trim().is_empty() { DECLINED } else { why };
        if let Some(t) = ask.tool.as_ref().and_then(|t| self.tools.get_mut(t)) {
            t.refused = t.begun.is_none();
        }
        match ask.what {
            Asked::Permission { requests, options } => {
                for request in requests {
                    self.choose_option(&request, &options, false);
                }
                // The protocol has no place for a reason there.
                if why != DECLINED {
                    let what: Vec<String> =
                        ask.steps.iter().map(|r| one_line(&r.step.title)).collect();
                    self.whys.push(format!("“{}”: {why}", what.join(", ")));
                }
            }
            Asked::Write { request, .. }
            | Asked::Read { request, .. }
            | Asked::Run { request, .. } => {
                self.fail(&request, -32603, why);
            }
            Asked::Plan(Some((request, options))) => self.choose_option(&request, &options, false),
            Asked::Plan(None) => {}
            Asked::Form(request, _) => self.reply(&request, form::refused()),
            Asked::Page { answer, .. } => drop(answer.send(Words::no(why).mcp())),
        }
    }

    /// Only for this one time: what is allowed from now on is decided in Savrion, and not by the agent.
    fn choose_option(&self, request: &Value, options: &Value, yes: bool) {
        let find = |kind: &str| options.as_array()?.iter().find(|o| o["kind"] == kind);
        let found = match yes {
            true => find("allow_once"),
            false => find("reject_once").or_else(|| find("reject_always")),
        };
        if yes && found.is_none() {
            let text = format!(
                "{} has no way to allow a step only once, so it didn't run.",
                self.name
            );
            self.body(Body::Note { text });
        }
        let chosen =
            |o: &Value| json!({ "outcome": { "outcome": "selected", "optionId": o["optionId"] } });
        self.reply(request, found.map_or_else(cancelled, chosen));
    }

    /// The agent doesn't need the answer anymore.
    pub(super) fn given_up(&mut self, request: &Value) {
        let its = |a: &Ask| match &a.what {
            Asked::Permission { requests, .. } => requests.contains(request),
            Asked::Write { request: r, .. }
            | Asked::Read { request: r, .. }
            | Asked::Run { request: r, .. }
            | Asked::Form(r, _) => r == request,
            Asked::Page { .. } => false,
            Asked::Plan(r) => r.as_ref().is_some_and(|(r, _)| r == request),
        };
        let asked = self
            .asks
            .iter()
            .find(|(_, a)| its(a))
            .map(|(id, _)| id.clone());
        if let Some(question) = asked {
            self.asks.remove(&question);
            self.body(Body::Expired { question });
        } else if !self.held.iter().any(|h| h.1 == *request) {
            // It had its answer already.
            return;
        }
        self.held.retain(|h| h.1 != *request);
        self.fail(request, -32800, "Cancelled.");
    }

    // ---------- questions that aren't about a step

    pub(super) fn ask_form(&mut self, request: Value, form: Form) {
        let id = new_id();
        let question = form.question(id.clone());
        self.wonder(id, question, Asked::Form(request, form));
    }

    pub(super) fn ask_plan(&mut self, request: Option<(Value, Value)>, plan: String) {
        let start = Answer {
            id: "start".into(),
            label: "Start with this plan".into(),
            line: None,
            main: true,
            preview: None,
            picture: None,
        };
        let part = Part {
            title: "Start with this plan?".into(),
            line: Some(plan),
            answers: vec![start],
            many: false,
            free: true,
        };
        let id = new_id();
        let question = Question {
            id: id.clone(),
            kind: QuestionKind::Plan,
            asked: now(),
            parts: vec![part],
            step: None,
            steps: vec![],
            plan: None,
        };
        self.wonder(id, question, Asked::Plan(request));
    }

    fn wonder(&mut self, id: Id, question: Question, what: Asked) {
        self.asks.insert(
            id.clone(),
            Ask {
                what,
                key: String::new(),
                tool: None,
                steps: vec![],
            },
        );
        self.emit(Out::Ask {
            ask: id,
            helper: None,
            question,
        });
    }

    pub(super) fn plan_answered(&mut self, request: Option<(Value, Value)>, given: Vec<Given>) {
        let start = given.iter().any(|g| g.answers.iter().any(|a| a == "start"));
        if start && self.setting == Setting::PlanFirst {
            self.setting = Setting::AskMe;
            self.tried.clear();
        }
        let said: Vec<String> = given.into_iter().filter_map(|g| g.text).collect();
        let said = said.join("\n");
        let words = match (start, said.trim()) {
            (true, "") => "The user agreed with this plan. Start with it now.".to_string(),
            (true, s) => format!(
                "The user agreed with this plan. Start with it now. The user also says: {s}"
            ),
            (false, "") => "The user doesn't want to start with this plan.".into(),
            (false, s) => format!("The user wants the plan changed: {s}"),
        };
        match request {
            Some((request, options)) => {
                self.choose_option(&request, &options, start);
                if !start {
                    self.whys.push(words);
                }
            }
            None => {
                self.follow = Some(words);
                // It may have to leave its mode for plans first.
                self.ready = false;
                self.choose();
            }
        }
    }

    // ---------- files

    /// The tool call that this belongs to, when the agent told of one. Otherwise it's a step of its own.
    fn tool_for(&mut self, kind: &str, same: impl Fn(&Value) -> bool) -> String {
        let fits =
            |t: &Tool| !t.closed && !t.refused && t.begun.is_none() && t.call["kind"] == kind;
        let open: Vec<_> = self.tools.iter().filter(|(_, t)| fits(t)).collect();
        let only = open.first().filter(|_| open.len() == 1);
        if let Some((id, _)) = open.iter().find(|(_, t)| same(&t.call)).or(only) {
            return id.to_string();
        }
        let id = format!("savrion {}", new_id());
        self.tools.insert(id.clone(), Tool::new(&Value::Null));
        id
    }

    fn has_yes(&self, fits: impl Fn(&Yes) -> bool) -> bool {
        self.tools.values().any(|t| t.yes.iter().any(&fits))
    }

    fn wants_write(&mut self, request: Value, p: &Value) {
        let (path, content) = (
            text(&p["path"]).to_string(),
            text(&p["content"]).to_string(),
        );
        let Some(read) = steps::write(&self.root, &path, &content) else {
            return self.fail(&request, -32602, NO_PLACE);
        };
        let (file, lf) = (read.step.file.clone(), content.replace("\r\n", "\n"));
        let known = |y: &Yes| matches!(y, Yes::Write { file: f, after } if Some(f) == file.as_ref() && *after == lf);
        if self.has_yes(known) {
            let done = self.write_file(&path, &content);
            return self.written(&request, done);
        }
        let root = self.root.clone();
        let its = |call: &Value| {
            steps::read(call, &root, false)
                .iter()
                .any(|r| r.step.file == file)
        };
        let tool = self.tool_for("edit", its);
        let steps = vec![read];
        let what = Asked::Write {
            request,
            path,
            content,
        };
        self.ask(Ask {
            what,
            key: key(&steps),
            tool: Some(tool),
            steps,
        });
    }

    fn write_file(&self, path: &str, content: &str) -> Result<(), String> {
        // Again, because a link can have been made since the question.
        let file = self.real(path)?;
        let write = || {
            if let Some(folder) = file.parent() {
                std::fs::create_dir_all(folder)?;
            }
            std::fs::write(&file, content)
        };
        write().map_err(|e| format!("This file couldn't be written: {e}"))
    }

    fn written(&self, request: &Value, done: Result<(), String>) {
        match done {
            Ok(()) => self.reply(request, json!({})),
            Err(why) => self.fail(request, -32603, &why),
        }
    }

    fn real(&self, path: &str) -> Result<PathBuf, String> {
        match crate::step::find(&self.root, &self.root, path) {
            // A file that isn't there yet can have a `\\` at its end, and then Windows takes it for a folder.
            crate::step::Place::Inside(_, file) | crate::step::Place::Outside(file) => {
                Ok(file.components().collect())
            }
            crate::step::Place::Unknown => Err(NO_PLACE.into()),
        }
    }

    fn wants_read(&mut self, request: Value, p: Value) {
        let path = text(&p["path"]);
        let call = json!({ "kind": "read", "title": path, "locations": [{ "path": path }] });
        let steps = steps::read(&call, &self.root, false);
        let file = steps.first().and_then(|r| r.step.file.clone());
        // An agent reads a file again before it writes it.
        let known = |y: &Yes| match y {
            Yes::Read { file: f } | Yes::Write { file: f, .. } => Some(f) == file.as_ref(),
            Yes::Run { .. } => false,
        };
        if self.has_yes(known) {
            let read = self.read_file(&p);
            return self.told_file(&request, read);
        }
        let root = self.root.clone();
        let its = |call: &Value| {
            steps::read(call, &root, false)
                .iter()
                .any(|r| r.step.file == file)
        };
        let tool = self.tool_for("read", its);
        let what = Asked::Read { request, params: p };
        self.ask(Ask {
            what,
            key: key(&steps),
            tool: Some(tool),
            steps,
        });
    }

    fn read_file(&self, p: &Value) -> Result<String, (i64, String)> {
        let file = self.real(text(&p["path"])).map_err(|why| (-32602, why))?;
        let bytes = computer::read_plain(&file).map_err(|e| {
            let gone = e.kind() == std::io::ErrorKind::NotFound;
            (
                if gone { -32002 } else { -32603 },
                format!("This file couldn't be read: {e}"),
            )
        })?;
        let all = String::from_utf8_lossy(&bytes);
        let from = p["line"].as_u64().map_or(0, |n| n.saturating_sub(1)) as usize;
        let most = p["limit"].as_u64().map_or(usize::MAX, |n| n as usize);
        Ok(all.split_inclusive('\n').skip(from).take(most).collect())
    }

    fn told_file(&self, request: &Value, read: Result<String, (i64, String)>) {
        match read {
            Ok(content) => self.reply(request, json!({ "content": content })),
            Err((code, why)) => self.fail(request, code, &why),
        }
    }

    // ---------- terminals

    fn wants_run(&mut self, request: Value, p: &Value) {
        let Some(wish) = Wish::read(p, &self.root) else {
            let why =
                "Savrion can't run this: there is no command in it, or its folder isn't there.";
            return self.fail(&request, -32602, why);
        };
        if let Some(tool) = take_run(&mut self.tools, &wish.title, &wish.more) {
            return self.run(request, wish, tool);
        }
        let line = wish.title.clone();
        let tool = self.tool_for("execute", |call| {
            steps::command_line(call).as_ref() == Some(&line)
        });
        let told = self
            .tools
            .get(&tool)
            .map(|t| text(&t.call["rawInput"]["description"]));
        let step = Step {
            id: new_id(),
            kind: StepKind::Command,
            title: line,
            why: told.map(one_line).filter(|w| !w.is_empty()),
            file: None,
            diff: None,
            more: wish.more.clone(),
        };
        let steps = vec![Read {
            step,
            place: Place::Unknown,
            after: None,
        }];
        let what = Asked::Run {
            request,
            wish: Box::new(wish),
        };
        self.ask(Ask {
            what,
            key: key(&steps),
            tool: Some(tool),
            steps,
        });
    }

    fn run(&mut self, request: Value, wish: Wish, tool: String) {
        self.terms_made += 1;
        let id = format!("term-{}", self.terms_made);
        match Term::start(
            &id,
            tool.clone(),
            &wish,
            &self.root,
            &self.guard,
            self.heard.clone(),
        ) {
            Ok(term) => {
                self.jobs.push(term.job.clone());
                self.terms.insert(id.clone(), term);
                self.reply(&request, json!({ "terminalId": id }));
            }
            Err(why) => {
                let why = format!("This command couldn't start: {why}");
                if let Some(t) = self.tools.get_mut(&tool) {
                    t.output = why.clone();
                }
                self.close(&tool, false);
                self.fail(&request, -32603, &why);
            }
        }
    }

    fn terminal(&mut self, method: &str, request: Value, p: &Value) {
        let id = text(&p["terminalId"]).to_string();
        let Some(term) = self.terms.get_mut(&id) else {
            return self.fail(&request, -32002, "This terminal is gone.");
        };
        let answer = match method {
            "terminal/output" => {
                let (output, truncated) = term.output();
                let mut all = json!({ "output": output, "truncated": truncated });
                if let Some(code) = term.code {
                    all["exitStatus"] = exit(code);
                }
                all
            }
            "terminal/wait_for_exit" => match term.code {
                Some(code) => exit(code),
                None => return term.waits.push(request),
            },
            _ => {
                term.kill();
                json!({})
            }
        };
        // One that still ends is only forgotten after that, so that its step ends well.
        if method == "terminal/release" && term.code.is_some() {
            self.terms.remove(&id);
        }
        self.reply(&request, answer);
    }

    pub fn heard(&mut self, heard: Heard) {
        match heard {
            Heard::Page(name, input, answer, began) => self.page_call(name, input, answer, began),
            Heard::Text(id, bytes) => {
                let Some(term) = self.terms.get_mut(&id) else {
                    return;
                };
                term.add(&bytes);
                let tool = self.tools.get(&term.tool).filter(|t| !t.closed);
                if let Some(step) = tool.and_then(|t| t.steps.first()) {
                    let add = String::from_utf8_lossy(&bytes).into_owned();
                    let (id, kind) = (step.id.clone(), DeltaKind::Output);
                    self.emit(Out::Delta { id, kind, add });
                }
            }
            Heard::Ended(id, code) => {
                let Some(term) = self.terms.get_mut(&id) else {
                    return;
                };
                term.code = Some(code);
                let (output, _) = term.output();
                let (tool, waits) = (term.tool.clone(), std::mem::take(&mut term.waits));
                if let Some(t) = self.tools.get_mut(&tool) {
                    (t.output, t.code) = (output, code);
                }
                // What the agent says about it later changes nothing: we ran it.
                self.close(&tool, code == Some(0));
                for request in waits {
                    self.reply(&request, exit(code));
                }
            }
        }
    }
}

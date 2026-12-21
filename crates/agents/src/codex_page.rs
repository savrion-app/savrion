//! The page in the browser tab, for Codex. It knows the tool from `thread/start` and asks us to do it (`item/tool/call`), so
//! nothing can happen before we do it ourselves. If the hook came first, the step is known and allowed by then.

use super::*;

impl Chat {
    /// What a tool of ours will do, as a step.
    pub(super) fn page_what(&self, name: &str, input: &Value) -> What {
        let name = page::plain(name).to_string();
        let (step, place) = self.page.step(new_id(), &name, input);
        What::Page(name, input.clone(), step, place)
    }

    pub(super) fn page_call(&mut self, request: &Value, p: &Value, over: bool) {
        let item = text(&p["callId"]);
        let (input, name) = (&p["arguments"], page::plain(text(&p["tool"])));
        if over || item.is_empty() {
            return self.reply(request, Words::no(STOPPED).codex());
        }
        if let Some(open) = self.steps.get(item) {
            let same = matches!(&open.what, What::Page(n, i, ..) if n == name && i == input);
            return match same && open.allowed && !open.closed && open.begun.is_none() {
                true => self.use_page(item, request.clone()),
                false => self.reply(request, Words::no("This wasn't allowed.").codex()),
            };
        }
        let What::Page(_, _, step, place) = self.page_what(name, input) else {
            return;
        };
        let helper = text(&p["threadId"]);
        let helper = (Some(helper) != self.main.as_deref())
            .then(|| self.helper_of(helper))
            .flatten();
        let open = Open {
            steps: vec![step.clone()],
            places: vec![place],
            more: vec![],
            helper,
            turn: text(&p["turnId"]).into(),
            what: What::Page(name.into(), input.clone(), step, place),
            cwd: self.how.cwd.clone(),
            lock: Some(Lock::Page(request.clone())),
            held: None,
            allowed: false,
            begun: None,
            closed: false,
        };
        self.steps.insert(item.into(), open);
        self.ask(item);
    }

    /// Only after a yes of the engine.
    pub(super) fn use_page(&mut self, item: &str, request: Value) {
        self.starts(item);
        let Some(Open {
            what: What::Page(name, input, step, _),
            ..
        }) = self.steps.get(item)
        else {
            return;
        };
        match self.page.read(name, input) {
            Ok(what) => {
                let step = step.clone();
                let ask = self.page.ask(Waits::Codex(request), &step, what);
                self.emit(ask);
            }
            Err(why) => self.reply(&request, Words::no(why).codex()),
        }
    }
}

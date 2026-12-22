//! Signing in to an online server, and out of it. The agent does that and keeps what comes of it (`agents::plug_sign_in`).
//! Here it's only remembered that it happened, never with what.

use super::*;
use agents::SignEnd;

/// What a sign-in looks like after an agent said this of the server.
pub(super) fn after(before: Option<&PlugSeen>, now: &PlugState) -> Option<PlugSign> {
    let sign = before.and_then(|b| b.sign);
    match now {
        // Agents renew a sign-in by themselves, so an old one can work again.
        PlugState::Works => sign.map(|_| PlugSign::In),
        PlugState::SignIn { .. } => {
            let worked = before.is_some_and(|b| b.state == PlugState::Works);
            match sign {
                Some(PlugSign::In) => Some(PlugSign::Expired),
                None if worked => Some(PlugSign::Expired),
                other => other,
            }
        }
        // It says nothing about the sign-in.
        PlugState::Failed { .. } => sign,
    }
}

impl Plugins {
    /// What the agent starts with for this one server, and its name there.
    fn one(
        &self,
        id: &str,
        agent: AgentKind,
        project: Option<&Project>,
    ) -> Result<(Plugs, String), Problem> {
        let kept = lock(&self.kept).clone();
        let found = read::read(&self.homes, project.map(|p| Path::new(&p.folder)));
        let (with, names) = only(&kept, &found, agent, project.map(|p| &p.id), |i| i == id);
        let name = names.into_iter().next();
        let name = name.ok_or_else(|| problem("This isn’t in the list anymore.", None))?;
        Ok((with, name))
    }

    /// `page` gets the address to open. It ends when the user is done in the browser, or stops it.
    pub(super) async fn sign_in(
        &self,
        id: &str,
        agent: AgentKind,
        project: Option<&Project>,
        page: impl FnMut(String) + Send,
    ) -> Result<(), Problem> {
        let (with, name) = self.one(id, agent, project)?;
        let stop = Arc::new(Notify::new());
        // One at a time: the user has one browser to look at.
        if let Some(before) = lock(&self.signing).replace(stop.clone()) {
            before.notify_one();
        }
        let end = match self.fake {
            true => pretend(&name, &stop).await,
            false => {
                agents::plug_sign_in(agent, with, &name, &self.env_of(agent), &stop, page).await
            }
        };
        lock(&self.signing).take_if(|now| Arc::ptr_eq(now, &stop));
        let (state, sign) = match end? {
            SignEnd::In => (PlugState::Works, PlugSign::In),
            SignEnd::Refused => (asks(agent, &name), PlugSign::Refused),
        };
        self.signed(agent, &name, state, Some(sign));
        Ok(())
    }

    pub(super) fn stop_sign_in(&self) {
        if let Some(stop) = lock(&self.signing).take() {
            stop.notify_one();
        }
    }

    pub(super) async fn sign_out(
        &self,
        id: &str,
        agent: AgentKind,
        project: Option<&Project>,
    ) -> Result<(), Problem> {
        let (with, name) = self.one(id, agent, project)?;
        if !self.fake {
            agents::plug_sign_out(agent, with, &name, &self.env_of(agent)).await?;
        }
        self.signed(agent, &name, asks(agent, &name), None);
        Ok(())
    }

    fn signed(&self, agent: AgentKind, name: &str, state: PlugState, sign: Option<PlugSign>) {
        let now = PlugSeen {
            state,
            at: time::now(),
            sign,
        };
        let mut seen = lock(&self.seen);
        seen.insert(seen_as(agent, name), now);
        self.save_seen(&seen);
        self.signs.fetch_add(1, Ordering::Relaxed);
    }

    /// One that is taken out takes its sign-ins along, and nothing of it is remembered. `Err`: an agent still has one. The
    /// server goes all the same.
    pub(super) async fn forget(&self, added: &Added) -> Result<(), Problem> {
        let name = &added.server.name;
        let mut stays = vec![];
        for agent in &added.agents {
            let key = seen_as(*agent, name);
            let signed = lock(&self.seen).get(&key).and_then(|s| s.sign);
            // What `mcp remove` of the agent takes out has no sign-in anymore. A refused one never had it.
            let has = matches!(signed, Some(PlugSign::In | PlugSign::Expired));
            if has && !added.written && !self.fake {
                let with = Plugs {
                    added: vec![added.server.clone()],
                    ..Plugs::default()
                };
                let env = self.env_of(*agent);
                if agents::plug_sign_out(*agent, with, name, &env)
                    .await
                    .is_err()
                {
                    stays.push(super::name(*agent));
                }
            }
            let mut seen = lock(&self.seen);
            if seen.remove(&key).is_some() {
                self.save_seen(&seen);
            }
        }
        match stays.is_empty() {
            true => Ok(()),
            false => Err(problem(
                &format!(
                    "{name} is removed, but {} couldn’t take out its sign-in. You can end it in your account at that service.",
                    stays.join(" and ")
                ),
                None,
            )),
        }
    }
}

fn asks(agent: AgentKind, name: &str) -> PlugState {
    let words = ["mcp", "login", name].map(String::from);
    PlugState::SignIn {
        how: agents::line(agent, &words),
    }
}

/// With `--fake` nothing starts and no page opens. The name of a server says how it goes.
async fn pretend(name: &str, stop: &Notify) -> Result<SignEnd, Problem> {
    let wait = if name.contains("slow") { 60_000 } else { 50 };
    tokio::select! {
        _ = tokio::time::sleep(std::time::Duration::from_millis(wait)) => match name.contains("refuse") {
            true => Ok(SignEnd::Refused),
            false => Ok(SignEnd::In),
        },
        _ = stop.notified() => Err(problem("You stopped the sign-in.", None)),
    }
}

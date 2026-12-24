//! Services that the user connects with a key of their own: OpenAI, OpenRouter and ElevenLabs. Added once, most agents here can
//! have a picture made or a text read aloud, and some can use the models of OpenRouter.
//!
//! **The key** is in the store of the system (`crates/connect/src/keys.rs`). `connections.json` has all the rest: what was
//! chosen, the limit of the user and what was spent. An agent only gets words and the path of a file.

use crate::engine::{Asker, Engine, blocking, blocking_light, disk, job};
use crate::hub::lock;
use crate::{files, problem, time};
use agents::{MadeSaid, Make, Makes};
use connect::keys::Keys;
use connect::{Cost, Draw, Gate, Line, Secret, Service, Shape, Site, Trouble};
use protocol::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use tokio::sync::{OnceCell, mpsc};

/// Makers whose newest model stands in the menu until the user chooses. More than these would hide an agent's own models.
const MAKERS: [&str; 8] = [
    "anthropic",
    "openai",
    "google",
    "x-ai",
    "deepseek",
    "qwen",
    "moonshotai",
    "z-ai",
];
/// Days of spending that are kept.
const DAYS: usize = 400;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Kept {
    /// By the id of the service. One that this version doesn't know stays as it is.
    #[serde(default)]
    services: BTreeMap<String, One>,
    #[serde(default)]
    pictures: Option<String>,
    #[serde(default)]
    models: Vec<Model>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct One {
    /// None: removed. What was spent stays, so that adding it again doesn't start a limit anew.
    #[serde(default)]
    since: Option<Time>,
    #[serde(default)]
    trouble: Option<String>,
    #[serde(default)]
    left: Option<String>,
    #[serde(default)]
    choice: Option<ConnectChoice>,
    #[serde(default)]
    limit: Option<SpendLimit>,
    /// By day, such as `2026-12-21`: US dollars, or credits for ElevenLabs.
    #[serde(default)]
    spent: BTreeMap<String, f64>,
    /// By day: how many requests can have cost something, without anybody saying how much.
    #[serde(default)]
    unpriced: BTreeMap<String, u32>,
    #[serde(default)]
    about: bool,
}

pub struct Connect {
    file: PathBuf,
    keys: Keys,
    site: Site,
    kept: Mutex<Kept>,
    gate: OnceCell<Gate>,
    /// What is being made now, by its id in the chat.
    going: Mutex<BTreeMap<Id, Going>>,
}

fn of(s: ConnectService) -> Service {
    match s {
        ConnectService::OpenAi => Service::OpenAi,
        ConnectService::OpenRouter => Service::OpenRouter,
        ConnectService::ElevenLabs => Service::ElevenLabs,
    }
}

fn told(s: Service) -> ConnectService {
    match s {
        Service::OpenAi => ConnectService::OpenAi,
        Service::OpenRouter => ConnectService::OpenRouter,
        Service::ElevenLabs => ConnectService::ElevenLabs,
    }
}

fn today() -> String {
    time::now().chars().take(10).collect()
}

impl One {
    /// What was spent today or this month, in UTC as the services count.
    fn spent(&self, per: SpendPer) -> f64 {
        Self::sum(&self.spent, per)
    }

    fn sum<N: Copy + std::iter::Sum>(days: &BTreeMap<String, N>, per: SpendPer) -> N {
        let day = today();
        let from = if per == SpendPer::Day {
            &day[..]
        } else {
            &day[..7]
        };
        let all = days.iter().filter(|(d, _)| d.starts_with(from));
        all.map(|(_, n)| *n).sum()
    }

    fn no_price(&mut self) {
        *self.unpriced.entry(today()).or_default() += 1;
        while self.unpriced.len() > DAYS {
            self.unpriced.pop_first();
        }
    }

    fn reached(&self, service: Service) -> Option<String> {
        let limit = self.limit.filter(|l| self.spent(l.per) >= l.amount)?;
        let amount = match service {
            Service::ElevenLabs => format!("{} credits", limit.amount),
            _ => format!("${}", limit.amount),
        };
        let per = if limit.per == SpendPer::Day {
            "day"
        } else {
            "month"
        };
        Some(format!(
            "Your limit of {amount} a {per} for {} is reached. You can change it under Plugins.",
            service.name()
        ))
    }
}

impl Connect {
    pub fn open(data: &Path, fake: bool) -> Self {
        let own = !fake && std::env::var_os("SAVRION_DATA").is_none_or(|v| v.is_empty());
        // Tests and a second Savrion never touch the keys of the user.
        let group = match own {
            true => "Savrion".to_string(),
            false => {
                use sha2::{Digest, Sha256};
                let mark = Sha256::digest(data.to_string_lossy().as_bytes());
                format!(
                    "Savrion test {}",
                    mark[..6]
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect::<String>()
                )
            }
        };
        // Pretend services on this computer, only for the test agent.
        let port = std::env::var("SAVRION_FAKE_SERVICES").ok().filter(|_| fake);
        let site = port
            .and_then(|p| p.parse().ok())
            .map_or(Site::default(), Site::pretend);
        let file = data.join("connections.json");
        let kept = computer::load(&file).unwrap_or_default();
        Self {
            file,
            keys: Keys::new(&group),
            site,
            kept: Mutex::new(kept),
            gate: OnceCell::new(),
            going: Mutex::default(),
        }
    }

    fn save(&self, change: impl FnOnce(&mut Kept)) -> Result<(), Problem> {
        let mut kept = lock(&self.kept);
        change(&mut kept);
        let json = serde_json::to_vec_pretty(&*kept).map_err(disk)?;
        computer::save(&self.file, &json).map_err(disk)
    }

    fn one(&self, service: Service) -> One {
        lock(&self.kept)
            .services
            .get(service.id())
            .cloned()
            .unwrap_or_default()
    }

    fn is_on(kept: &Kept, service: Service) -> bool {
        kept.services
            .get(service.id())
            .is_some_and(|o| o.since.is_some())
    }

    /// Which one makes pictures: the user's choice, or the one there is.
    fn drawer(kept: &Kept) -> Option<Service> {
        let chosen = kept.pictures.as_deref().and_then(Service::from_id);
        let all = chosen
            .into_iter()
            .chain([Service::OpenAi, Service::OpenRouter]);
        all.into_iter().find(|s| Self::is_on(kept, *s))
    }

    /// For an agent that starts now. Nothing without a connection.
    pub fn makes(&self) -> Makes {
        let kept = lock(&self.kept);
        Makes {
            pictures: Self::drawer(&kept).map(|s| s.name().into()),
            speech: Self::is_on(&kept, Service::ElevenLabs)
                .then(|| Service::ElevenLabs.name().into()),
            bridge: std::env::current_exe().ok(),
        }
    }

    /// Changes when an agent has to start again for it.
    pub fn stamp(&self, model: Option<&str>) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let makes = self.makes();
        let mut h = DefaultHasher::new();
        (makes.pictures, makes.speech, model.filter(|m| through(m))).hash(&mut h);
        // 0 for everybody without a connection.
        match h.finish() {
            _ if !lock(&self.kept)
                .services
                .values()
                .any(|o| o.since.is_some())
                && model.is_none_or(|m| !through(m)) =>
            {
                0
            }
            n => n,
        }
    }

    /// The key, when a request may go now. It asks the store of the system, which can take a moment.
    fn line(&self, service: Service) -> Result<Line, String> {
        let one = self.one(service);
        if one.since.is_none() {
            return Err(format!(
                "{} isn’t connected anymore. Add it under Plugins.",
                service.name()
            ));
        }
        if let Some(why) = one.reached(service) {
            return Err(why);
        }
        let key = self.keys.get(service)?;
        let key = key.ok_or_else(|| {
            format!(
                "The key for {} isn’t in {} anymore. Add it again under Plugins.",
                service.name(),
                connect::keys::PLACE
            )
        })?;
        Ok(Line {
            service,
            key,
            site: self.site,
        })
    }

    fn spend(&self, service: Service, cost: Cost) {
        let amount = if service == Service::ElevenLabs {
            cost.credits
        } else {
            cost.usd
        };
        let kept = self.save(|k| {
            let one = k.services.entry(service.id().into()).or_default();
            one.trouble = None;
            one.about |= cost.about;
            match amount {
                Some(n) if n > 0.0 => {
                    *one.spent.entry(today()).or_default() += n;
                    while one.spent.len() > DAYS {
                        one.spent.pop_first();
                    }
                }
                Some(_) => {}
                None => one.no_price(),
            }
        });
        let _ = kept;
    }

    /// One that went out and never said what it cost: it was stopped, or what came back was no use.
    fn no_price(&self, service: Service) {
        let _ = self.save(|k| {
            k.services
                .entry(service.id().into())
                .or_default()
                .no_price()
        });
    }

    /// Something that stays wrong until the user does something about it.
    fn failed(&self, service: Service, why: &Trouble) {
        if matches!(
            why,
            Trouble::WrongKey | Trouble::NoCredit | Trouble::KeyLimit
        ) {
            let say = why.say(service);
            let _ = self.save(|k| {
                if let Some(one) = k.services.get_mut(service.id()) {
                    one.trouble = Some(say);
                }
            });
        }
    }

    fn page(&self, e: &Engine) -> Connections {
        let kept = lock(&self.kept).clone();
        let list = connect::ALL.into_iter().map(|s| {
            let one = kept.services.get(s.id()).cloned().unwrap_or_default();
            let per = one.limit.map_or(SpendPer::Month, |l| l.per);
            Connection {
                service: told(s),
                spent: one.spent(per),
                unpriced: One::sum(&one.unpriced, per),
                since: one.since,
                trouble: one.trouble,
                left: one.left,
                choice: one.choice,
                limit: one.limit,
                credits: s == Service::ElevenLabs,
                about: one.about,
            }
        });
        let can = |a: &&AgentInfo| a.found && a.kind != AgentKind::Fake && goes(a);
        Connections {
            list: list.collect(),
            pictures: Self::drawer(&kept).map(told),
            place: connect::keys::PLACE.into(),
            agents: e
                .hub
                .agents()
                .iter()
                .filter(can)
                .map(|a| agents::name(a.kind))
                .collect(),
            models: kept.models.iter().map(choice_of).collect(),
        }
    }

    /// The task that a picture or a sound is being made for now. Somebody pays for it, and it can take minutes, also after the
    /// agent is done.
    pub fn is_making(&self) -> Option<Id> {
        lock(&self.going).values().next().map(|g| g.task.clone())
    }

    fn making(&self, id: &Id) -> Reply {
        let going = lock(&self.going);
        let draft = going.get(id).and_then(|g| g.draft.as_ref());
        Reply::Making {
            going: going.contains_key(id),
            draft: draft.map(|d| d.to_string_lossy().into_owned()),
        }
    }

    /// The models of OpenRouter that stand in the menu of the agents that can use them.
    pub fn show(&self, e: &Engine) {
        let kept = lock(&self.kept);
        let on = Self::is_on(&kept, Service::OpenRouter);
        let models = if on { kept.models.clone() } else { vec![] };
        drop(kept);
        e.hub.more_models(models);
    }
}

fn choice_of(m: &Model) -> ConnectChoice {
    ConnectChoice {
        id: m.id.trim_start_matches(agents::PREFIX).into(),
        name: m.name.clone(),
        about: String::new(),
    }
}

/// This model goes through OpenRouter.
pub fn through(model: &str) -> bool {
    model.starts_with(agents::PREFIX)
}

pub fn goes(a: &AgentInfo) -> bool {
    agents::can_go_through(a.kind, a.acp.as_ref().and_then(|a| a.preset.as_deref()))
}

/// After an agent's own models, in each of its accounts too.
pub fn add_models(agents: &mut [AgentInfo], more: &[Model]) {
    for a in agents {
        let goes = goes(a) && a.kind != AgentKind::Fake;
        let own = std::iter::once((&mut a.models, true));
        // An account without a list of its own shows the one of the agent.
        let others = a.accounts.iter_mut().map(|x| (&mut x.models, false));
        for (models, usual) in own.chain(others) {
            models.retain(|m| !through(&m.id));
            if goes && (usual || !models.is_empty()) {
                models.extend_from_slice(more);
            }
        }
    }
}

/// As the menu has it: "Z.ai: GLM 5.4" is "GLM 5.4 (OpenRouter)".
fn model_of(m: connect::AgentModel) -> Model {
    let short = m.name.split_once(": ").map_or(m.name.as_str(), |(_, n)| n);
    let effort = |e: &String| match e.as_str() {
        "low" => Some(Effort::Low),
        "medium" => Some(Effort::Medium),
        "high" => Some(Effort::High),
        "xhigh" => Some(Effort::Extra),
        "max" => Some(Effort::Max),
        _ => None,
    };
    let mut efforts: Vec<Effort> = m.efforts.iter().filter_map(effort).collect();
    efforts.sort_by_key(|e| *e as u8);
    Model {
        id: format!("{}{}", agents::PREFIX, m.id),
        name: format!("{short} (OpenRouter)"),
        efforts,
        default: false,
    }
}

/// The newest one of each known maker. The list has the newest first.
fn first_models(all: &[connect::AgentModel]) -> Vec<Model> {
    let plain = |id: &str| !id.contains([':', '~']);
    let newest = |maker: &&str| {
        all.iter()
            .find(|m| plain(&m.id) && m.id.split('/').next() == Some(maker))
    };
    MAKERS
        .iter()
        .filter_map(newest)
        .cloned()
        .map(model_of)
        .collect()
}

/// OpenRouter for the agents, with the key put in here.
struct Router(Weak<Engine>);

impl connect::Rules for Router {
    fn line(&self) -> Result<Line, String> {
        let e = self.0.upgrade().ok_or("Savrion is closing.")?;
        e.connect.line(Service::OpenRouter)
    }

    fn spent(&self, usd: Option<f64>) {
        let Some(e) = self.0.upgrade() else { return };
        let service = Service::OpenRouter;
        match usd {
            Some(_) => e.connect.spend(
                service,
                Cost {
                    usd,
                    ..Cost::default()
                },
            ),
            // It can have ended before there was an answer, so it says nothing about what was wrong before.
            None => e.connect.no_price(service),
        }
    }
}

/// The way to a model of OpenRouter for one agent. It's closed when this is dropped.
pub async fn way(
    e: &Arc<Engine>,
    agent: AgentKind,
) -> Result<(agents::Through, connect::Pass), Problem> {
    if !e.fake && !e.hub.agents().iter().any(|a| a.kind == agent && goes(a)) {
        let text = format!(
            "{} can’t use the models of OpenRouter. Choose another model.",
            agents::name(agent)
        );
        return Err(problem(&text, None));
    }
    let cannot = |e: std::io::Error| {
        problem(
            "Savrion couldn’t open the way to OpenRouter.",
            Some(e.to_string()),
        )
    };
    let of = Arc::downgrade(e);
    let gate = e
        .connect
        .gate
        .get_or_try_init(|| Gate::open(Arc::new(Router(of))))
        .await
        .map_err(cannot)?;
    let engine = e.clone();
    // Before the agent starts, so that the user hears it in our words.
    blocking(move || {
        engine
            .connect
            .line(Service::OpenRouter)
            .map(drop)
            .map_err(|why| problem(&why, None))
    })
    .await?;
    let pass = gate.pass().map_err(cannot)?;
    let through = agents::Through {
        address: pass.address.clone(),
        word: pass.word.clone(),
    };
    Ok((through, pass))
}

/// The same for any model: nothing for one of the agent itself. The pass has to stay as long as the agent runs.
pub async fn way_of(
    e: &Arc<Engine>,
    agent: AgentKind,
    model: Option<&str>,
) -> Result<(Option<agents::Through>, Option<connect::Pass>), Problem> {
    if !model.is_some_and(through) {
        return Ok((None, None));
    }
    let (way, pass) = way(e, agent).await?;
    Ok((Some(way), Some(pass)))
}

// ---------- making

/// What there is to tell about one request: that it begins, and what came of it.
pub struct Made {
    /// The answer for the agent, with the id of its question. None at the beginning, and when the user asked.
    pub said: Option<(Id, MadeSaid)>,
    /// For the chat.
    pub body: Option<Body>,
}

/// A request on its way, for the window: see `connect.making`.
#[derive(Default)]
struct Going {
    task: Id,
    draft: Option<PathBuf>,
    stop: Arc<tokio::sync::Notify>,
}

/// Takes it off the list and its drafts off the disk, also when the request is given up.
struct Listed {
    e: Arc<Engine>,
    id: Id,
}

impl Listed {
    fn draft(&self, task: &Id, bytes: Vec<u8>) {
        let name = format!(
            "draft.{}",
            connect::look(&bytes).map_or("png", |k| k.ending())
        );
        let Ok(file) = files::keep_made(&self.e.data, task, &name, &bytes) else {
            return;
        };
        let mut going = lock(&self.e.connect.going);
        let old = match going.get_mut(&self.id) {
            Some(one) => one.draft.replace(file),
            None => Some(file),
        };
        drop(going);
        old.iter().for_each(|f| files::drop_made(f));
    }
}

impl Drop for Listed {
    fn drop(&mut self) {
        let gone = lock(&self.e.connect.going).remove(&self.id);
        gone.and_then(|g| g.draft)
            .iter()
            .for_each(|f| files::drop_made(f));
    }
}

/// A request that can cost something. When it's dropped halfway, or ends in a way that says nothing, it had no price.
struct Owed<'a> {
    connect: &'a Connect,
    service: Service,
    on: bool,
}

impl<'a> Owed<'a> {
    async fn hear<T>(
        connect: &'a Connect,
        service: Service,
        work: impl Future<Output = Result<T, Trouble>>,
    ) -> Result<T, Trouble> {
        let mut owed = Owed {
            connect,
            service,
            on: true,
        };
        let ended = work.await;
        owed.on = matches!(ended, Err(Trouble::Slow | Trouble::Odd(_)));
        ended
    }
}

impl Drop for Owed<'_> {
    fn drop(&mut self) {
        if self.on {
            self.connect.no_price(self.service);
        }
    }
}

/// What is being made for one task now.
pub struct Making {
    to: mpsc::UnboundedSender<Made>,
    from: mpsc::UnboundedReceiver<Made>,
    running: Vec<tokio::task::JoinHandle<()>>,
    /// Those that began and have no end yet, as they stand in the chat.
    open: BTreeMap<Id, Body>,
}

impl Default for Making {
    fn default() -> Self {
        let (to, from) = mpsc::unbounded_channel();
        Self {
            to,
            from,
            running: vec![],
            open: BTreeMap::new(),
        }
    }
}

impl Drop for Making {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Making {
    /// Ends the requests themselves. What it gives has to stand in the chat.
    pub fn stop(&mut self) -> Vec<Body> {
        for one in self.running.drain(..) {
            one.abort();
        }
        let mut all = vec![];
        while let Ok(made) = self.from.try_recv() {
            self.note(&made);
            all.extend(made.body);
        }
        for (_, mut body) in std::mem::take(&mut self.open) {
            if let Body::Made { trouble, .. } = &mut body {
                *trouble = Some(STOPPED.into());
            }
            all.push(body);
        }
        all
    }

    pub fn is_empty(&self) -> bool {
        self.running.iter().all(|r| r.is_finished()) && self.from.is_empty()
    }

    pub fn has(&self, id: &Id) -> bool {
        self.open.contains_key(id)
    }

    /// `folder`: where a path that the agent named starts. `ask`: the question of the agent, or None for the user. `step`:
    /// the id in the chat.
    pub fn make(
        &mut self,
        e: &Arc<Engine>,
        task: &Id,
        folder: &Path,
        (ask, step): (Option<Id>, Id),
        what: Make,
    ) {
        self.running.retain(|r| !r.is_finished());
        let (e, task, folder, to) = (e.clone(), task.clone(), folder.to_owned(), self.to.clone());
        // The engine doesn't end while somebody pays for this.
        let busy = job();
        self.running.push(tokio::spawn(async move {
            let _busy = busy;
            let began = |body: &Body| {
                let body = Some(body.clone());
                let _ = to.send(Made { said: None, body });
            };
            let (said, body) = make(&e, &task, &folder, step, what, &began).await;
            let said = ask.map(|id| (id, said));
            let _ = to.send(Made { said, body });
        }));
    }

    pub async fn hear(&mut self) -> Made {
        match self.from.recv().await {
            Some(made) => {
                self.note(&made);
                made
            }
            // `to` lives as long as this.
            None => std::future::pending().await,
        }
    }

    fn note(&mut self, made: &Made) {
        let Some(body) = &made.body else { return };
        if let Body::Made {
            id, file, trouble, ..
        } = body
        {
            match file.is_none() && trouble.is_none() {
                true => self.open.insert(id.clone(), body.clone()),
                false => self.open.remove(id),
            };
        }
    }
}

const STOPPED: &str = "Stopped before it was done.";

/// What one that didn't come was made from, to ask for it once more.
pub fn once_more(body: &Body) -> Option<Make> {
    let Body::Made {
        kind,
        about,
        file: None,
        shape,
        from,
        voice,
        ..
    } = body
    else {
        return None;
    };
    Some(match kind {
        MadeKind::Picture => Make::Picture {
            words: about.clone(),
            from: from.clone(),
            shape: shape.clone(),
        },
        MadeKind::Speech => Make::Speech {
            text: about.clone(),
            voice: voice.clone(),
        },
    })
}

fn no(line: impl Into<String>) -> MadeSaid {
    MadeSaid {
        ok: false,
        line: line.into(),
        theirs: String::new(),
    }
}

/// `began` hears how it stands in the chat before anything goes out. The second thing this gives is how it ends there.
async fn make(
    e: &Arc<Engine>,
    task: &Id,
    folder: &Path,
    step: Id,
    what: Make,
    began: &(dyn Fn(&Body) + Sync),
) -> (MadeSaid, Option<Body>) {
    let service = match &what {
        Make::Picture { .. } => Connect::drawer(&lock(&e.connect.kept)).unwrap_or(Service::OpenAi),
        Make::Speech { .. } => Service::ElevenLabs,
    };
    let choice = e.connect.one(service).choice;
    // A path that leads nowhere is for the agent to solve. The user sees that in the step.
    let mut old = None;
    if let Make::Picture {
        from: Some(path), ..
    } = &what
    {
        let path = match source(folder, path) {
            Ok(path) => path,
            Err(said) => return (said, None),
        };
        let at = path.clone();
        let read = tokio::task::spawn_blocking(move || read_picture(&at)).await;
        match read.unwrap_or_else(|_| Err(BROKE.into())) {
            Ok((bytes, size)) => old = Some((path, bytes, size)),
            Err(why) => return (no(why), None),
        }
    }
    let (kind, about, shape, size, voice) = match &what {
        Make::Picture { words, shape, .. } => {
            // Known before it's there, so that nothing in the chat jumps. A picture that is changed keeps its own.
            let shape = shape.clone().or(old.is_none().then(|| "square".into()));
            let size = match shape.as_deref() {
                Some("wide") => [1536, 1024],
                Some("tall") => [1024, 1536],
                Some(_) => [1024, 1024],
                None => old.as_ref().map_or([1024, 1024], |o| o.2),
            };
            (MadeKind::Picture, words, shape, Some(size), None)
        }
        Make::Speech { text, voice } => {
            let voice = voice.clone().or(choice.as_ref().map(|c| c.name.clone()));
            (MadeKind::Speech, text, None, None, voice)
        }
    };
    let mut body = Body::Made {
        id: step.clone(),
        kind,
        about: about.clone(),
        service: told(service),
        file: None,
        trouble: None,
        size,
        shape,
        from: old.as_ref().map(|o| o.0.to_string_lossy().into_owned()),
        voice,
        cost: MadeCost::default(),
    };
    let stop = Arc::new(tokio::sync::Notify::new());
    let going = Going {
        task: task.clone(),
        draft: None,
        stop: stop.clone(),
    };
    lock(&e.connect.going).insert(step.clone(), going);
    let listed = Listed {
        e: e.clone(),
        id: step,
    };
    began(&body);
    let work = ask(
        e,
        task,
        &listed,
        service,
        choice,
        what,
        old.map(|o| o.1),
        &mut body,
    );
    let ended = tokio::select! {
        ended = work => ended,
        () = stop.notified() => Err((no("The user stopped this."), STOPPED.into())),
    };
    let said = match ended {
        Ok(said) => said,
        Err((said, why)) => {
            if let Body::Made { trouble, .. } = &mut body {
                *trouble = Some(why);
            }
            said
        }
    };
    (said, Some(body))
}

const BROKE: &str = "Something in Savrion broke.";

/// The request itself. It fills in `body`. `Err`: the words for the agent, and those for the user.
#[allow(clippy::too_many_arguments)]
async fn ask(
    e: &Arc<Engine>,
    task: &Id,
    listed: &Listed,
    service: Service,
    choice: Option<ConnectChoice>,
    what: Make,
    old: Option<Vec<u8>>,
    body: &mut Body,
) -> Result<MadeSaid, (MadeSaid, String)> {
    let ours = |why: String| (no(why.clone()), why);
    let engine = e.clone();
    let line = tokio::task::spawn_blocking(move || engine.connect.line(service))
        .await
        .unwrap_or_else(|_| Err(BROKE.into()))
        .map_err(ours)?;
    let refused = |t: Trouble| {
        e.connect.failed(service, &t);
        let why = t.say(service);
        let said = match t {
            // Their words, and not ours.
            Trouble::Refused(theirs) => MadeSaid {
                theirs,
                ..no(format!("{} refused this.", service.name()))
            },
            _ => no(why.clone()),
        };
        (said, why)
    };
    let (bytes, ending, real, paid, words, with) = match what {
        Make::Picture { words, shape, .. } => {
            let shape = match shape.as_deref() {
                Some("wide") => Some(Shape::Wide),
                Some("tall") => Some(Shape::Tall),
                Some(_) => Some(Shape::Square),
                None => old.is_none().then_some(Shape::Square),
            };
            let how = Draw {
                words,
                from: old,
                shape,
                model: choice.map(|c| c.id).unwrap_or_default(),
            };
            let draft = |draft| listed.draft(task, draft);
            let work = connect::draw(&line, &how, &draft);
            let made = Owed::hear(&e.connect, service, work)
                .await
                .map_err(refused)?;
            let kind = made.kind.ending();
            (
                made.bytes,
                kind,
                Some(made.size),
                made.cost,
                how.words,
                None,
            )
        }
        Make::Speech { text, voice } => {
            let voice = voice_for(&line, voice, choice)
                .await
                .map_err(|said| (said, "ElevenLabs has no voice with that name.".to_string()))?
                .map_err(refused)?;
            let work = connect::speak(&line, &text, &voice.id);
            let made = Owed::hear(&e.connect, service, work)
                .await
                .map_err(refused)?;
            let kind = made.kind.ending();
            (made.bytes, kind, None, made.cost, text, Some(voice.name))
        }
    };
    e.connect.spend(service, paid);
    let name = format!("{}.{ending}", file_name(&words, real.is_some()));
    let (data, of) = (e.data.clone(), task.clone());
    let kept =
        tokio::task::spawn_blocking(move || files::keep_made(&data, &of, &name, &bytes)).await;
    let Ok(Ok(kept)) = kept else {
        let why = "It was made, but Savrion couldn’t save the file. Is the disk full?";
        return Err(ours(why.into()));
    };
    let kept = kept.to_string_lossy().into_owned();
    let what = match real {
        Some(_) => "The picture is in the chat.",
        None => "The sound is in the chat, with a player.",
    };
    let said = MadeSaid {
        ok: true,
        line: format!("{what} File: {kept}{}", price(paid)),
        theirs: String::new(),
    };
    if let Body::Made {
        file,
        size,
        voice,
        cost,
        ..
    } = body
    {
        (*file, *size, *voice) = (Some(kept), real, with);
        *cost = MadeCost {
            usd: paid.usd,
            credits: paid.credits,
            about: paid.about,
        };
    }
    Ok(said)
}

/// The outer `Err`: there is no such voice, for the agent.
async fn voice_for(
    line: &Line,
    named: Option<String>,
    chosen: Option<ConnectChoice>,
) -> Result<Result<connect::Voice, Trouble>, MadeSaid> {
    if let (None, Some(c)) = (&named, chosen) {
        return Ok(Ok(connect::Voice {
            id: c.id,
            name: c.name,
            about: c.about,
        }));
    }
    let all = match connect::voices(line).await {
        Ok(all) => all,
        Err(t) => return Ok(Err(t)),
    };
    let Some(name) = named else {
        return Ok(all.into_iter().next().ok_or(Trouble::Here(
            "There is no voice in this ElevenLabs account yet.".into(),
        )));
    };
    let low = name.to_lowercase();
    let found = all.iter().find(|v| v.name.to_lowercase() == low);
    let found = found.or_else(|| all.iter().find(|v| v.name.to_lowercase().starts_with(&low)));
    found.cloned().map(Ok).ok_or_else(|| {
        let names: Vec<&str> = all.iter().take(30).map(|v| v.name.as_str()).collect();
        MadeSaid {
            theirs: names.join(", "),
            ..no("There is no voice with that name. These are there:")
        }
    })
}

fn price(c: Cost) -> String {
    let about = if c.about { "about " } else { "" };
    match (c.usd, c.credits) {
        (Some(usd), _) => format!("\nIt cost {about}${usd:.3}."),
        (_, Some(n)) => format!("\nIt cost {n} credits."),
        _ => String::new(),
    }
}

/// Never a place on another computer: only asking for it would tell that one who the user is.
fn source(folder: &Path, path: &str) -> Result<PathBuf, MadeSaid> {
    let slashes = |p: &str| p.starts_with("\\\\") || p.starts_with("//");
    let path = path.strip_prefix("file:///").unwrap_or(path);
    let full = folder.join(path);
    if slashes(path) && !full.starts_with(folder) || agents::is_device(&full.to_string_lossy()) {
        return Err(no("Only a picture on this computer can be changed."));
    }
    Ok(full)
}

/// And its width and height.
fn read_picture(path: &Path) -> Result<(Vec<u8>, [u32; 2]), String> {
    use std::io::Read;
    const MOST: u64 = 25 << 20;
    let gone = || "The picture to change isn’t there. Give its whole path.".to_string();
    // The file that is open is the one that is judged.
    if !std::fs::metadata(path).map_err(|_| gone())?.is_file() {
        return Err(gone());
    }
    let file = std::fs::File::open(path).map_err(|_| gone())?;
    let mut all = vec![];
    file.take(MOST + 1)
        .read_to_end(&mut all)
        .map_err(|_| gone())?;
    match connect::measure(&all) {
        Some((kind, size)) if kind.is_picture() => Ok((all, size)),
        _ => Err("Only a PNG, JPEG or WebP picture up to 25 MB can be changed.".into()),
    }
}

/// The first words of it.
fn file_name(about: &str, picture: bool) -> String {
    let good = |c: char| if c.is_alphanumeric() { c } else { ' ' };
    let plain: String = about.chars().take(200).map(good).collect();
    let mut name = String::new();
    for word in plain.split_whitespace() {
        if name.chars().count() + word.chars().count() > 40 {
            break;
        }
        name += if name.is_empty() { "" } else { " " };
        name += word;
    }
    match name.is_empty() {
        true if picture => "picture".into(),
        true => "speech".into(),
        false => name,
    }
}

// ---------- the page

pub fn call(e: &Arc<Engine>, call: Call, to: Asker) {
    let e = e.clone();
    tokio::spawn(async move { to.reply(answer(&e, call).await) });
}

/// The key without the limit: looking at an account costs nothing. After an update a Mac can ask its user whether Savrion may
/// read it, so Quit doesn't wait for this.
async fn line_of(e: &Arc<Engine>, service: Service) -> Result<Line, Problem> {
    let e = e.clone();
    blocking_light(move || {
        let key = e
            .connect
            .keys
            .get(service)
            .map_err(|why| problem(&why, None))?;
        let gone = || {
            problem(
                &format!(
                    "The key for {} isn’t in {} anymore. Add it again.",
                    service.name(),
                    connect::keys::PLACE
                ),
                None,
            )
        };
        Ok(Line {
            service,
            key: key.ok_or_else(gone)?,
            site: e.connect.site,
        })
    })
    .await
}

async fn answer(e: &Arc<Engine>, call: Call) -> Result<Reply, Problem> {
    let c = &e.connect;
    let say = |s: Service| move |t: Trouble| problem(&t.say(s), None);
    let kept = |s: Service, change: Box<dyn FnOnce(&mut One) + Send>| {
        let e = e.clone();
        blocking(move || {
            e.connect.save(|k| {
                if let Some(one) = k.services.get_mut(s.id()).filter(|o| o.since.is_some()) {
                    change(one);
                }
            })
        })
    };
    match call {
        Call::ConnectMaking { id } => return Ok(c.making(&id)),
        Call::ConnectStop { id } => {
            if let Some(one) = lock(&c.going).get(&id) {
                one.stop.notify_one();
            }
            return Ok(c.making(&id));
        }
        Call::ConnectRead {} => {}
        Call::ConnectAdd { service, key } => {
            let service = of(service);
            let odd = || {
                problem(
                    "This doesn’t look like a key. Copy the whole key, without spaces around it.",
                    None,
                )
            };
            let line = Line {
                service,
                key: Secret::new(&key.0).ok_or_else(odd)?,
                site: c.site,
            };
            drop(key);
            let left = line.check().await.map_err(|t| match t {
                Trouble::WrongKey => problem(
                    &format!(
                        "{} doesn’t accept this key. Copy it again, or make a new one there.",
                        service.name()
                    ),
                    None,
                ),
                t => problem(&t.say(service), None),
            })?;
            // Without these it works too: they are asked for again when they're needed.
            let voice = match service {
                Service::ElevenLabs => connect::voices(&line)
                    .await
                    .ok()
                    .and_then(|v| v.into_iter().next()),
                _ => None,
            };
            let models = match service {
                Service::OpenRouter => line.agent_models().await.ok(),
                _ => None,
            };
            let engine = e.clone();
            blocking(move || {
                let c = &engine.connect;
                c.keys
                    .put(service, &line.key)
                    .map_err(|why| problem(&why, None))?;
                c.save(|k| {
                    if let Some(all) = models.filter(|_| k.models.is_empty()) {
                        k.models = first_models(&all);
                    }
                    let one = k.services.entry(service.id().into()).or_default();
                    one.since.get_or_insert_with(time::now);
                    (one.left, one.trouble) = (left, None);
                    if one.choice.is_none() {
                        one.choice = voice.map(|v| ConnectChoice {
                            id: v.id,
                            name: v.name,
                            about: v.about,
                        });
                    }
                })?;
                c.show(&engine);
                Ok(())
            })
            .await?;
        }
        Call::ConnectCheck { service } => {
            let service = of(service);
            let line = line_of(e, service).await;
            let looked = match &line {
                Ok(line) => line
                    .check()
                    .await
                    .map_err(|t| (t.say(service), t != Trouble::Away)),
                Err(p) => Err((p.text.clone(), true)),
            };
            // No internet says nothing about the key.
            if let Err((why, false)) = &looked {
                return Err(problem(why, None));
            }
            kept(
                service,
                Box::new(move |one| match looked {
                    Ok(left) => (one.left, one.trouble) = (left, None),
                    Err((why, _)) => one.trouble = Some(why),
                }),
            )
            .await?;
        }
        Call::ConnectRemove { service } => {
            let (service, engine) = (of(service), e.clone());
            blocking(move || {
                let c = &engine.connect;
                c.keys.remove(service).map_err(|why| problem(&why, None))?;
                c.save(|k| {
                    if let Some(one) = k.services.get_mut(service.id()) {
                        (one.since, one.trouble, one.left, one.choice) = (None, None, None, None);
                    }
                    if service == Service::OpenRouter {
                        k.models.clear();
                    }
                })?;
                c.show(&engine);
                Ok(())
            })
            .await?;
        }
        Call::ConnectChoices { service, what } => {
            let service = of(service);
            let line = line_of(e, service).await?;
            let choices = match what {
                ConnectWhat::Voices => {
                    let all = connect::voices(&line).await.map_err(say(service))?;
                    all.into_iter()
                        .map(|v| ConnectChoice {
                            id: v.id,
                            name: v.name,
                            about: v.about,
                        })
                        .collect()
                }
                ConnectWhat::Pictures => {
                    let all = connect::picture_models(&line).await.map_err(say(service))?;
                    let about = |changes| if changes { "" } else { "Only new pictures" };
                    all.into_iter()
                        .map(|m| ConnectChoice {
                            id: m.id,
                            name: m.name,
                            about: about(m.changes).into(),
                        })
                        .collect()
                }
                ConnectWhat::Models => {
                    let all = line.agent_models().await.map_err(say(service))?;
                    all.into_iter()
                        .map(|m| ConnectChoice {
                            id: m.id,
                            name: m.name,
                            about: String::new(),
                        })
                        .collect()
                }
            };
            return Ok(Reply::ConnectChoices { choices });
        }
        Call::ConnectModels { ids } => {
            let service = Service::OpenRouter;
            let all = line_of(e, service)
                .await?
                .agent_models()
                .await
                .map_err(say(service))?;
            // In the order of the list: the newest first.
            let models = all
                .into_iter()
                .filter(|m| ids.contains(&m.id))
                .map(model_of)
                .collect();
            let engine = e.clone();
            blocking(move || {
                engine.connect.save(|k| k.models = models)?;
                engine.connect.show(&engine);
                Ok(())
            })
            .await?;
        }
        Call::ConnectChoose { service, choice } => {
            let known = match service {
                ConnectService::ElevenLabs => choice.id.bytes().all(|b| b.is_ascii_alphanumeric()),
                _ => connect::is_model(&choice.id),
            };
            if !known {
                return Err(problem("This can’t be chosen.", None));
            }
            kept(of(service), Box::new(|one| one.choice = Some(choice))).await?;
        }
        Call::ConnectLimit { service, limit } => {
            if limit.is_some_and(|l| !l.amount.is_finite() || l.amount < 0.0) {
                return Err(problem("A limit is an amount of 0 or more.", None));
            }
            kept(of(service), Box::new(move |one| one.limit = limit)).await?;
        }
        Call::ConnectPictures { service } => {
            let engine = e.clone();
            blocking(move || {
                engine
                    .connect
                    .save(|k| k.pictures = Some(of(service).id().into()))
            })
            .await?;
        }
        _ => return Err(problem("This doesn’t work yet.", None)),
    }
    let e = e.clone();
    blocking(move || {
        Ok(Reply::Connections {
            connections: e.connect.page(&e),
        })
    })
    .await
}

#[cfg(test)]
#[path = "connect_tests.rs"]
mod tests;

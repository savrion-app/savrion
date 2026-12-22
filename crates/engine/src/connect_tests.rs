use super::*;

fn open(data: &Path) -> Connect {
    Connect::open(data, true)
}

fn model(id: &str, name: &str) -> connect::AgentModel {
    connect::AgentModel {
        id: id.into(),
        name: name.into(),
        efforts: vec!["high".into(), "low".into(), "odd".into()],
    }
}

#[test]
fn a_file_name_comes_from_the_words_and_leads_nowhere() {
    for (words, name) in [
        ("A red fox, in the snow!", "A red fox in the snow"),
        ("../../.ssh/config", "ssh config"),
        ("???", "picture"),
        (
            "word word word word word word word word word word word",
            "word word word word word word word word",
        ),
    ] {
        assert_eq!(file_name(words, true), name);
    }
    assert_eq!(file_name("", false), "speech");
}

#[test]
fn a_limit_counts_for_its_own_period_and_stays_after_a_remove() {
    let dir = tempfile::tempdir().unwrap();
    let c = open(dir.path());
    let cost = |usd| Cost {
        usd: Some(usd),
        ..Cost::default()
    };
    c.save(|k| {
        let one = k.services.entry("openai".into()).or_default();
        one.since = Some(time::now());
        one.spent.insert("2020-01-01".into(), 90.0);
        one.limit = Some(SpendLimit {
            amount: 1.0,
            per: SpendPer::Month,
        });
    })
    .unwrap();
    assert_eq!(c.one(Service::OpenAi).reached(Service::OpenAi), None);
    c.spend(Service::OpenAi, cost(0.6));
    assert_eq!(c.one(Service::OpenAi).reached(Service::OpenAi), None);
    c.spend(Service::OpenAi, cost(0.4));
    let again = open(dir.path());
    let why = again.line(Service::OpenAi).unwrap_err();
    assert!(why.contains("$1 a month"), "{why}");
}

/// Such a one can't count for the limit, so the page says how many there were.
#[test]
fn a_request_without_a_price_is_counted_as_one() {
    let dir = tempfile::tempdir().unwrap();
    let c = open(dir.path());
    let usd = |usd| Cost {
        usd,
        ..Cost::default()
    };
    for cost in [Some(0.5), None, Some(0.0), None] {
        c.spend(Service::OpenRouter, usd(cost));
    }
    // Credits are what counts there.
    c.spend(Service::ElevenLabs, usd(Some(0.5)));
    let all: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("connections.json")).unwrap())
            .unwrap();
    let of = |s: &str| all["services"][s]["unpriced"][today()].clone();
    assert_eq!((of("openrouter"), of("elevenlabs")), (2.into(), 1.into()));
    assert_eq!(all["services"]["openrouter"]["spent"][today()], 0.5);
    let one = open(dir.path()).one(Service::OpenRouter);
    let old = |per| One::sum(&[("2020-01-01".to_string(), 9)].into(), per);
    for per in [SpendPer::Day, SpendPer::Month] {
        assert_eq!((One::sum(&one.unpriced, per), old(per)), (2, 0));
    }
}

/// A picture that was stopped halfway, or that came as something else, can be on the bill.
#[tokio::test]
async fn one_that_is_stopped_or_thrown_away_has_no_price() {
    let dir = tempfile::tempdir().unwrap();
    let c = open(dir.path());
    let count = || One::sum(&c.one(Service::OpenAi).unpriced, SpendPer::Day);
    for (ended, more) in [
        (Ok(()), 0),
        (Err(Trouble::WrongKey), 0),
        (Err(Trouble::Away), 0),
        (Err(Trouble::Slow), 1),
        (Err(Trouble::Odd("a picture")), 1),
    ] {
        let before = count();
        let told = Owed::hear(&c, Service::OpenAi, async { ended.clone() }).await;
        assert_eq!((told, count() - before), (ended, more));
    }
    let before = count();
    let work = Owed::hear(&c, Service::OpenAi, std::future::pending::<Result<(), _>>());
    let limit = std::time::Duration::from_millis(20);
    assert!(tokio::time::timeout(limit, work).await.is_err());
    assert_eq!(count() - before, 1);
}

#[test]
fn a_service_of_a_newer_version_stays_in_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("connections.json");
    std::fs::write(
        &file,
        r#"{"services":{"notion":{"since":"2027-01-01T00:00:00Z"}}}"#,
    )
    .unwrap();
    let c = open(dir.path());
    c.save(|k| k.pictures = Some("openai".into())).unwrap();
    assert!(std::fs::read_to_string(&file).unwrap().contains("notion"));
    assert_eq!(c.makes().pictures, None);
}

#[test]
fn the_menu_begins_with_the_newest_of_known_makers() {
    let all = [
        model("z-ai/glm-5.4:free", "Z.ai: GLM 5.4 (free)"),
        model("z-ai/glm-5.4", "Z.ai: GLM 5.4"),
        model("z-ai/glm-5", "Z.ai: GLM 5"),
        model("someone/else", "Someone: Else"),
    ];
    let first = first_models(&all);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].id, "openrouter:z-ai/glm-5.4");
    assert_eq!(first[0].name, "GLM 5.4 (OpenRouter)");
    assert_eq!(first[0].efforts, [Effort::Low, Effort::High]);
}

#[test]
fn without_a_connection_no_agent_starts_differently() {
    let dir = tempfile::tempdir().unwrap();
    let c = open(dir.path());
    assert_eq!(c.stamp(Some("opus")), 0);
    let makes = c.makes();
    assert!(makes.pictures.is_none() && makes.speech.is_none());
    assert!(!dir.path().join("connections.json").exists());
}

#[test]
fn another_computer_is_never_asked_for_a_picture() {
    let folder = Path::new(if cfg!(windows) { "C:\\work" } else { "/work" });
    // Only Windows reads the first one as another computer. Elsewhere it's a plain name in the folder.
    let first = cfg!(windows).then_some("\\\\server\\share\\a.png");
    for path in first.into_iter().chain(["//server/share/a.png"]) {
        assert!(source(folder, path).is_err(), "{path}");
    }
    assert_eq!(source(folder, "a.png").unwrap(), folder.join("a.png"));
}

fn begun(id: &str) -> Body {
    Body::Made {
        id: id.into(),
        kind: MadeKind::Picture,
        about: "a red fox".into(),
        service: ConnectService::OpenAi,
        file: None,
        trouble: None,
        size: Some([1536, 1024]),
        shape: Some("wide".into()),
        from: None,
        voice: None,
        cost: MadeCost::default(),
    }
}

fn ended(mut body: Body, with: &str) -> Body {
    if let Body::Made { file, .. } = &mut body {
        *file = Some(with.into());
    }
    body
}

#[tokio::test]
async fn a_stop_gives_each_one_that_began_an_end() {
    let mut m = Making::default();
    let say = |m: &Making, body: Body| {
        let body = Some(body);
        m.to.send(Made { said: None, body }).ok().unwrap();
    };
    say(&m, begun("heard"));
    m.hear().await;
    assert!(m.has(&"heard".into()));
    // Nobody heard these two yet: one is done and was paid for, so it isn't lost.
    say(&m, begun("new"));
    say(&m, begun("done"));
    say(&m, ended(begun("done"), "C:/a.png"));
    let mut last = BTreeMap::new();
    for body in m.stop() {
        if let Body::Made {
            id, file, trouble, ..
        } = body
        {
            last.insert(id, (file, trouble));
        }
    }
    let stopped = (None, Some(STOPPED.to_string()));
    assert_eq!(last["heard"], stopped);
    assert_eq!(last["new"], stopped);
    assert_eq!(last["done"], (Some("C:/a.png".into()), None));
    assert!(m.is_empty() && m.stop().is_empty());
}

#[test]
fn only_what_did_not_come_can_be_made_again() {
    let Some(Make::Picture { words, from, shape }) = once_more(&begun("a")) else {
        panic!()
    };
    assert_eq!((words.as_str(), from), ("a red fox", None));
    assert_eq!(shape.as_deref(), Some("wide"));
    assert!(once_more(&ended(begun("a"), "C:/a.png")).is_none());
    assert!(once_more(&Body::MergeUndone {}).is_none());
}

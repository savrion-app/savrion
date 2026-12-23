use super::super::tests::Place as Homes;
use super::get::*;
use super::look::{allows, skill, top};
use super::*;
use std::collections::BTreeMap;
use std::fs;

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const BOTH: [AgentKind; 2] = [AgentKind::Claude, AgentKind::Codex];

/// GitHub, with these files in one project. Says no to every other address.
fn hub(files: &[(&str, &str)]) -> impl Fn(&[Ask]) -> Is<Vec<Got>> + use<> {
    hub_says(files, 200, r#"{ "status": "behind" }"#)
}
/// The same, with this answer to how the version stands to the main one. 0: it can't be reached for that. The tag `v1` is there.
fn hub_says(
    files: &[(&str, &str)],
    status: u16,
    compare: &str,
) -> impl Fn(&[Ask]) -> Is<Vec<Got>> + use<> {
    let compare = compare.to_string();
    let all: BTreeMap<String, String> = files
        .iter()
        .map(|(n, t)| (n.to_string(), t.to_string()))
        .collect();
    move |asks| {
        let one = |a: &Ask| {
            assert!(a.url.starts_with("https://"), "{}", a.url);
            let fine = |body: String| Got {
                status: 200,
                body: body.into_bytes(),
            };
            let known = ["HEAD", "main", "v1", "refs/tags/v1", &COMMIT[..7], COMMIT];
            let rev = a
                .url
                .strip_prefix("https://api.github.com/repos/some/skills/commits/");
            if rev.is_some_and(|r| known.contains(&r)) {
                return fine(COMMIT.into());
            }
            let start = "https://api.github.com/repos/some/skills/compare/";
            if let Some(two) = a.url.strip_prefix(start) {
                assert!(two.starts_with(&format!("HEAD...{COMMIT}?")), "{two}");
                return Got {
                    status,
                    body: compare.clone().into_bytes(),
                };
            }
            if a.url
                == format!(
                    "https://api.github.com/repos/some/skills/git/trees/{COMMIT}?recursive=1"
                )
            {
                let one = |(name, text): (&String, &String)| {
                    let mode = if text == "LINK" { "120000" } else { "100644" };
                    serde_json::json!({ "path": name, "mode": mode, "type": "blob", "size": text.len() })
                };
                return fine(serde_json::json!({ "truncated": false, "tree": all.iter().map(one).collect::<Vec<_>>() }).to_string());
            }
            let file = a.url.strip_prefix(&format!(
                "https://raw.githubusercontent.com/some/skills/{COMMIT}/"
            ));
            match file.and_then(|f| all.get(f)) {
                Some(text) => fine(text.clone()),
                None => Got {
                    status: 404,
                    body: vec![],
                },
            }
        };
        if status == 0 && asks.iter().any(|a| a.url.contains("/compare/")) {
            return Err(problem("It couldn’t be read.", None));
        }
        Ok(asks.iter().map(one).collect())
    }
}
fn never(_: &[Ask]) -> Is<Vec<Got>> {
    panic!("this asks the internet")
}
fn text(name: &str, more: &str) -> String {
    format!("---\nname: {name}\ndescription: Does {name}\n---\n{more}")
}
fn from_link(text: &str) -> SkillFrom {
    SkillFrom::Link { text: text.into() }
}
fn add(p: &Plugins, plan: &SkillPlan, agents: &[AgentKind]) -> Is<()> {
    let names: Vec<String> = plan.skills.iter().map(|s| s.name.clone()).collect();
    p.put(&p.added.plan(&plan.stamp).unwrap(), &names, agents, None)
}
fn row<'a>(page: &'a PlugPage, id: &str) -> Option<&'a Plug> {
    page.plugs.iter().find(|p| p.id == id)
}
/// Every file below a folder, to see that nothing else changed.
fn all_files(top: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let (mut all, mut todo) = (BTreeMap::new(), vec![top.to_path_buf()]);
    while let Some(at) = todo.pop() {
        for path in fs::read_dir(at)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
        {
            if path.is_dir() {
                todo.push(path)
            } else {
                drop(all.insert(path.clone(), fs::read(&path).unwrap()))
            }
        }
    }
    all
}

// ---------- ours

#[test]
fn each_of_ours_is_whole_and_runs_nothing() {
    let all = ready();
    assert!((10..=12).contains(&all.len()));
    assert_eq!(all.iter().filter(|r| r.recommended.is_some()).count(), 2);
    for r in all {
        let (files, ..) = ready::get(&r.id).unwrap();
        let s = skill(&r.id, files).unwrap();
        assert_eq!(
            (s.look.name.as_str(), s.row.as_str()),
            (r.id.as_str(), r.id.as_str())
        );
        assert!(
            s.look.about.len() > 60 && s.look.about.len() < 300,
            "{}",
            r.id
        );
        assert!(
            s.look.runs.is_empty()
                && s.look.allows.is_empty()
                && s.look.scripts.is_empty()
                && !s.look.tells,
            "{}",
            r.id
        );
        assert!(r.about.len() < 90, "{}", r.about);
    }
}

#[test]
fn nothing_is_written_until_the_yes_and_taking_out_leaves_no_trace() {
    let place = Homes::new();
    let p = place.plugins();
    let homes = [place.at("claude"), place.at("codex")];
    let before = homes.clone().map(|h| all_files(&h));
    let page = p.page(None);
    assert!(page.ready.len() >= 10 && page.skills.is_empty());
    let plan = p
        .look(
            &SkillFrom::Ready {
                id: "fix-bug".into(),
            },
            &never,
        )
        .unwrap();
    assert_eq!(homes.clone().map(|h| all_files(&h)), before);

    add(&p, &plan, &BOTH).unwrap();
    for file in [
        "claude/skills/fix-bug/SKILL.md",
        "codex/skills/fix-bug/SKILL.md",
    ] {
        assert!(
            fs::read_to_string(place.at(file))
                .unwrap()
                .contains("name: fix-bug"),
            "{file}"
        );
    }
    let page = p.page(None);
    let it = row(&page, "skill:fix-bug").unwrap();
    assert!(
        it.added
            && it.everywhere
            && it.of.len() == 2
            && it.of.iter().all(|o| o.brought.is_none() && !o.never)
    );
    assert_eq!(page.skills.len(), 1);
    assert_eq!(
        (
            page.skills[0].item.as_deref(),
            page.skills[0].agents.len(),
            page.skills[0].changed,
            page.skills[0].newer
        ),
        (Some("savrion/fix-bug"), 2, false, false)
    );

    p.take_out("skill:fix-bug").unwrap();
    assert_eq!(homes.clone().map(|h| all_files(&h)), before);
    assert!(row(&p.page(None), "skill:fix-bug").is_none() && p.page(None).skills.is_empty());

    // Undo.
    let gone = lock(&p.added.gone).take().unwrap();
    p.put_back("skill:fix-bug", gone).unwrap();
    assert!(
        place.at("claude/skills/fix-bug/SKILL.md").exists()
            && row(&p.page(None), "skill:fix-bug").unwrap().added
    );
}

#[test]
fn one_that_the_user_changed_or_made_stays() {
    let place = Homes::new();
    let p = place.plugins();
    let plan = p
        .look(
            &SkillFrom::Ready {
                id: "fix-bug".into(),
            },
            &never,
        )
        .unwrap();
    add(&p, &plan, &BOTH).unwrap();
    place.write(
        "claude/skills/fix-bug/SKILL.md",
        &text("fix-bug", "my own way"),
    );
    // Of Codex it's still the one that was put there, so only that goes.
    p.take_out("skill:fix-bug").unwrap();
    assert!(!place.at("codex/skills/fix-bug").exists());
    assert!(
        fs::read_to_string(place.at("claude/skills/fix-bug/SKILL.md"))
            .unwrap()
            .contains("my own way")
    );
    assert!(
        p.take_out("skill:fix-bug")
            .unwrap_err()
            .text
            .contains("yours now")
    );
    // Our own one that the user changed just works.
    let page = p.page(None);
    let it = row(&page, "skill:fix-bug").unwrap();
    assert!(!it.added && !it.of[0].never && page.skills[0].changed);
    assert!(p.added.waiting(AgentKind::Claude).is_empty());

    // A file that was put beside it makes it the user's too.
    let plan = p
        .look(
            &SkillFrom::Ready {
                id: "summarise".into(),
            },
            &never,
        )
        .unwrap();
    add(&p, &plan, &[AgentKind::Claude]).unwrap();
    place.write("claude/skills/summarise/notes.txt", "mine");
    assert!(
        p.take_out("skill:summarise").is_err()
            && place.at("claude/skills/summarise/notes.txt").exists()
    );

    // One of the user with the same name is never written over.
    place.skill("claude/skills/make-plan", "make-plan", "Mine");
    let plan = p
        .look(
            &SkillFrom::Ready {
                id: "make-plan".into(),
            },
            &never,
        )
        .unwrap();
    assert_eq!(plan.skills[0].there, [AgentKind::Claude]);
    assert!(add(&p, &plan, &BOTH).is_err());
    assert!(!place.at("codex/skills/make-plan").exists());
    assert!(
        fs::read_to_string(place.at("claude/skills/make-plan/SKILL.md"))
            .unwrap()
            .contains("Mine")
    );
}

#[test]
fn it_can_be_on_in_one_project_only() {
    let place = Homes::new();
    let p = place.plugins();
    let plan = p
        .look(
            &SkillFrom::Ready {
                id: "fix-bug".into(),
            },
            &never,
        )
        .unwrap();
    p.put(
        &p.added.plan(&plan.stamp).unwrap(),
        &["fix-bug".into()],
        &BOTH,
        Some(&"p".to_string()),
    )
    .unwrap();
    let page = p.page(Some(&place.project()));
    let it = row(&page, "skill:fix-bug").unwrap();
    assert_eq!((it.everywhere, it.here), (false, Some(true)));
}

// ---------- of others

#[test]
fn a_skill_of_github_is_told_whole_before_the_yes() {
    let place = Homes::new();
    let p = place.plugins();
    let main = "---\nname: charts\ndescription: Makes charts\nallowed-tools: Read, Bash(python *), Write\nmetadata:\n  author: Somebody\n---\nState: !`git status`\nThen:\n```bash\npython a.py\n```\n";
    let net = hub(&[
        ("skills/charts/SKILL.md", main),
        ("skills/charts/scripts/a.py", "print(1)"),
        ("skills/other/SKILL.md", text("other", "").as_str()),
        ("LICENSE", "MIT License\n\nCopyright"),
        ("README.md", "x"),
    ]);
    let plan = p
        .look(
            &from_link("https://github.com/some/skills/tree/main/skills/charts"),
            &net,
        )
        .unwrap();
    assert_eq!(
        (
            plan.name.as_str(),
            plan.maker.as_deref(),
            plan.says.as_deref(),
            plan.licence.as_deref(),
            plan.version.as_deref()
        ),
        (
            "charts",
            Some("some"),
            Some("Somebody"),
            Some("MIT"),
            Some("0123456")
        )
    );
    let s = &plan.skills[0];
    assert_eq!(
        (&s.runs[..], &s.allows[..], &s.scripts[..]),
        (
            &["git status".to_string()][..],
            &["Bash(python *)".to_string(), "Write".into()][..],
            &["scripts/a.py".to_string()][..]
        )
    );
    assert!(s.tells && s.files == 2 && s.text.contains("State:"));
    add(&p, &plan, &BOTH).unwrap();
    assert_eq!(
        fs::read_to_string(place.at("claude/skills/charts/scripts/a.py")).unwrap(),
        "print(1)"
    );
    assert_eq!(p.page(None).skills[0].maker.as_deref(), Some("some"));
}

/// GitHub gives a version from anybody's pull request under the name of the project.
#[test]
fn a_version_that_never_came_into_the_project_says_so() {
    let place = Homes::new();
    let p = place.plugins();
    let one = text("one", "");
    let single = [("skills/one/SKILL.md", one.as_str())];
    let several = [single[0], ("skills/two/SKILL.md", one.as_str())];
    let is = |s: &str| format!(r#"{{ "status": "{s}" }}"#);
    let (other, unsure) = (
        "This version isn’t in the main version of this project. Someone else may have made it.",
        "GitHub didn’t say whether this version is in the main version of this project",
    );
    let look = |rev: &str, status: u16, says: &str| {
        let link = format!("https://github.com/some/skills/tree/{rev}/skills/one");
        p.look(&from_link(&link), &hub_says(&single, status, says))
            .unwrap()
    };
    let warns = |plan: &SkillPlan, with: &str| {
        plan.notes.iter().any(|n| n.starts_with(with)) && plan.maker.is_none()
    };
    for rev in [COMMIT, &COMMIT[..7], "main"] {
        for fine in ["behind", "identical"] {
            let plan = look(rev, 200, &is(fine));
            assert!(plan.notes.is_empty(), "{rev} {fine}: {:?}", plan.notes);
            assert_eq!(plan.maker.as_deref(), Some("some"));
        }
        for bad in ["ahead", "diverged"] {
            assert!(warns(&look(rev, 200, &is(bad)), other), "{rev} {bad}");
        }
        // No common beginning at all.
        assert!(warns(&look(rev, 404, "{}"), other), "{rev}");
        for (status, says) in [
            (0, ""),
            (403, "{}"),
            (429, "{}"),
            (500, ""),
            (200, "no"),
            (200, "{}"),
            (200, r#"{ "status": "new" }"#),
        ] {
            let plan = look(rev, status, says);
            assert!(warns(&plan, unsure), "{rev} {status} {says}");
        }
    }
    // A tag is made by the project itself, also beside its main version.
    assert!(look("v1", 200, &is("diverged")).notes.is_empty());
    assert!(look("v1", 403, "{}").notes.is_empty());

    // Its main version needs no such question, and a list to choose from says it too.
    let main = hub_says(&single, 500, "");
    assert!(
        p.look(&from_link("some/skills"), &main)
            .unwrap()
            .notes
            .is_empty()
    );
    let link = from_link(&format!("https://github.com/some/skills/tree/{COMMIT}"));
    let plan = p
        .look(&link, &hub_says(&several, 200, &is("diverged")))
        .unwrap();
    assert!(plan.choices.len() == 2 && warns(&plan, other));

    // What stands on the page after the yes doesn't name the project as its maker either.
    add(&p, &look(COMMIT, 200, &is("diverged")), &BOTH).unwrap();
    assert_eq!(p.page(None).skills[0].maker, None);
}

#[test]
fn a_whole_project_gives_a_choice_and_a_plugin_only_its_skills() {
    let place = Homes::new();
    let p = place.plugins();
    let (one, two) = (text("one", ""), text("two", ""));
    let several = [
        ("skills/one/SKILL.md", one.as_str()),
        ("skills/two/SKILL.md", two.as_str()),
        (".agents/skills/one/SKILL.md", one.as_str()),
    ];
    let plan = p.look(&from_link("some/skills"), &hub(&several)).unwrap();
    assert_eq!(
        plan.choices
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>(),
        ["one", "two"]
    );
    assert!(plan.skills.is_empty() && p.added.plan(&plan.stamp).is_err());
    let plan = p
        .look(
            &from_link("npx skills add https://github.com/some/skills --skill two"),
            &hub(&several),
        )
        .unwrap();
    assert_eq!(plan.skills[0].name, "two");
    assert_eq!(
        p.look(
            &from_link("https://skills.sh/some/skills/one"),
            &hub(&several)
        )
        .unwrap()
        .skills[0]
            .name,
        "one"
    );

    let mut plugin = several.to_vec();
    plugin.extend([
        (
            ".claude-plugin/plugin.json",
            r#"{ "name": "pack", "author": { "name": "Me" }, "license": "MIT" }"#,
        ),
        (".mcp.json", "{}"),
        ("hooks/hooks.json", "{}"),
    ]);
    let plan = p
        .look(&from_link("https://github.com/some/skills"), &hub(&plugin))
        .unwrap();
    assert_eq!(
        (plan.kind, plan.name.as_str(), plan.skills.len()),
        (PlugKind::Plugin, "pack", 2)
    );
    assert_eq!(plan.left, ["its MCP servers", "its hooks"]);
}

#[test]
fn what_is_not_safe_is_refused() {
    let place = Homes::new();
    let p = place.plugins();
    let fine = text("a", "");
    let hooks = "---\nname: a\ndescription: b\nhooks:\n  PreToolUse: x\n---\n";
    let hidden = "---\nname: a\ndescription: \"b\"\n\"hooks\": { }\n---\n";
    let twice = "---\nname: a\ndescription: b\ndescription: c\n---\n";
    let open = "---\nname: a\nhooks";
    let turned = "---\nname: a\ndescription: b\rhooks:\r---\n---\n";
    for (more, main) in [
        (None, hooks),
        (None, hidden),
        (None, twice),
        (None, open),
        (None, turned),
        (Some(("skills/a/run.exe", "x")), fine.as_str()),
        (Some(("skills/a/out", "LINK")), fine.as_str()),
        (Some(("skills/a/b/../../../../x", "x")), fine.as_str()),
        (Some(("skills/a/nul.txt", "x")), fine.as_str()),
        (Some(("skills/a/c:x", "x")), fine.as_str()),
        (Some(("skills/a/skill.md", "x")), fine.as_str()),
    ] {
        let mut files = vec![("skills/a/SKILL.md", main)];
        files.extend(more);
        let plan = p
            .look(
                &from_link("https://github.com/some/skills/tree/main/skills/a"),
                &hub(&files),
            )
            .unwrap();
        assert!(
            plan.no.is_some() && plan.skills.is_empty(),
            "{more:?} {main}"
        );
        assert!(p.added.plan(&plan.stamp).is_err());
    }
    // A plugin in a skill would run by itself in Claude Code.
    let files = vec![
        ("SKILL.md".to_string(), fine.clone().into_bytes()),
        (".claude-plugin/plugin.json".into(), b"{}".to_vec()),
    ];
    assert!(skill("a", files).is_err());
    let much = vec![
        ("SKILL.md".to_string(), fine.into_bytes()),
        ("big.txt".into(), vec![0; ONE as usize + 1]),
    ];
    assert!(skill("a", much).is_err());
}

#[test]
fn only_addresses_that_are_safe() {
    let git = |t: &str| match link(t).unwrap_or_else(|p| panic!("{t}: {}", p.text)) {
        Link::GitHub {
            repo,
            rev,
            path,
            named,
        } => (
            repo,
            rev.unwrap_or_default(),
            path,
            named.unwrap_or_default(),
        ),
        l => panic!("{l:?}"),
    };
    let is = |a: &str, b: &str, c: &str, d: &str| {
        (a.to_string(), b.to_string(), c.to_string(), d.to_string())
    };
    assert_eq!(git("https://github.com/o/r"), is("o/r", "", "", ""));
    assert_eq!(
        git("https://github.com/o/r/blob/main/skills/x/SKILL.md?plain=1"),
        is("o/r", "main", "skills/x", "")
    );
    assert_eq!(
        git("https://raw.githubusercontent.com/o/r/refs/heads/main/SKILL.md"),
        is("o/r", "main", "", "")
    );
    assert_eq!(
        git("$ npx -y skills@latest add o/r -s x"),
        is("o/r", "", "", "x")
    );
    assert_eq!(
        link("https://example.com/a/SKILL.md").unwrap(),
        Link::File {
            url: "https://example.com/a/SKILL.md".into(),
            host: "example.com".into()
        }
    );
    for bad in [
        "",
        "hello",
        "http://github.com/o/r",
        "https://github.com/o/r/issues/1",
        "https://github.com/o/r/tree/main/..%2F..%2Fx",
        "https://github.com/o/r/tree/main/%2e%2e/x",
        "https://127.0.0.1/SKILL.md",
        "https://localhost/SKILL.md",
        "https://10.0.0.1/SKILL.md",
        "https://nas.local/SKILL.md",
        "https://a@example.com/SKILL.md",
        "https://example.com:8080/SKILL.md",
        "https://example.com/page",
        "https://[::1]/SKILL.md",
        "file:///c:/x/SKILL.md",
        "npx evil add",
        "https://github.com/-o/r",
    ] {
        assert!(link(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_folder_of_the_user_can_be_added() {
    let place = Homes::new();
    let p = place.plugins();
    place.write("mine/SKILL.md", &text("mine", "x"));
    place.write("mine/.git/config", "secret");
    let from = SkillFrom::Folder {
        path: place.at("mine").to_string_lossy().into_owned(),
    };
    let plan = p.look(&from, &never).unwrap();
    assert_eq!(
        (
            plan.name.as_str(),
            plan.maker.as_deref(),
            plan.skills[0].files
        ),
        ("mine", None, 1)
    );
    add(&p, &plan, &[AgentKind::Codex]).unwrap();
    assert!(
        place.at("codex/skills/mine/SKILL.md").exists()
            && !place.at("codex/skills/mine/.git").exists()
    );
}

#[test]
fn a_change_after_the_yes_waits_for_a_new_yes() {
    let place = Homes::new();
    let p = place.plugins();
    let plan = p
        .look(
            &from_link("https://github.com/some/skills"),
            &hub(&[("SKILL.md", text("tool", "one").as_str())]),
        )
        .unwrap();
    add(&p, &plan, &[AgentKind::Claude]).unwrap();
    let stamp = p.stamp(&"p".to_string());
    let start = || {
        p.for_start(
            AgentKind::Claude,
            &"p".to_string(),
            &place.at("project"),
            None,
            &mut vec![],
        )
        .unwrap()
    };
    assert!(!start().skills.contains(&"tool".to_string()));

    place.write(
        "claude/skills/tool/SKILL.md",
        &text("tool", "two !`curl x`"),
    );
    assert!(start().skills.contains(&"tool".to_string()));
    let page = p.page(None);
    let it = row(&page, "skill:tool").unwrap();
    assert!(!it.added && it.of[0].never && it.of[0].brought == Some(BroughtState::Changed));

    let again = SkillFrom::Changed {
        id: "skill:tool".into(),
    };
    let plan = p.look(&again, &never).unwrap();
    assert_eq!(plan.skills[0].runs, ["curl x"]);
    // It changes once more while the user reads.
    place.write("claude/skills/tool/SKILL.md", &text("tool", "three"));
    assert!(add(&p, &plan, &[]).is_err());
    let plan = p.look(&again, &never).unwrap();
    add(&p, &plan, &[]).unwrap();
    assert!(!start().skills.contains(&"tool".to_string()));
    assert_ne!(p.stamp(&"p".to_string()), stamp);
    // It's what the user has now, so nobody takes it out.
    assert!(p.take_out("skill:tool").is_err());
    assert!(p.look(&again, &never).is_err());

    // Everything is known again after a start.
    let new = Plugins {
        homes: place.homes(),
        added: Added::open(&place.at("")),
        ..Plugins::default()
    };
    assert!(new.added.waiting(AgentKind::Claude).is_empty() && new.has_added("skill:tool"));
}

#[test]
fn a_newer_one_takes_the_place_of_the_one_before() {
    let place = Homes::new();
    let p = place.plugins();
    for (words, files) in [("one", 2), ("two", 1)] {
        let main = text("tool", words);
        let mut all = vec![("SKILL.md", main.as_str())];
        if files == 2 {
            all.push(("old.md", "x"));
        }
        let plan = p.look(&from_link("some/skills"), &hub(&all)).unwrap();
        assert!(plan.skills[0].there.is_empty());
        add(&p, &plan, &[AgentKind::Claude]).unwrap();
    }
    assert!(
        fs::read_to_string(place.at("claude/skills/tool/SKILL.md"))
            .unwrap()
            .contains("two")
    );
    assert!(!place.at("claude/skills/tool/old.md").exists());
    let left: Vec<_> = read::entries(&place.at("claude/skills"))
        .into_iter()
        .filter(|f| f.file_name().unwrap().to_string_lossy().starts_with('.'))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn the_slash_list_has_it_at_once() {
    let place = Homes::new();
    let p = place.plugins();
    let plan = p
        .look(
            &SkillFrom::Ready {
                id: "fix-bug".into(),
            },
            &never,
        )
        .unwrap();
    add(&p, &plan, &[AgentKind::Claude]).unwrap();
    assert_eq!(p.added.agents(), [AgentKind::Claude]);
    let mut list = SkillList {
        project: "p".into(),
        agent: AgentKind::Claude,
        skills: vec![],
    };
    p.added.in_list(&mut list, |_| false);
    assert!(list.skills.is_empty());
    p.added.in_list(&mut list, |_| true);
    p.added.in_list(&mut list, |_| true);
    assert_eq!(list.skills.len(), 1);
    assert_eq!(
        list.skills[0].about,
        "Finds the real cause, repairs only that and shows that it works"
    );
}

// ---------- the catalogue

#[test]
fn every_entry_of_the_catalogue_can_be_used() {
    assert!(listed().len() >= 60);
    for l in listed() {
        assert!(
            l.source.starts_with("https://")
                && l.licence.as_ref().is_some_and(|l| !l.is_empty())
                && !l.about.is_empty(),
            "{}",
            l.id
        );
        match &l.add {
            How::Files {
                repo,
                commit,
                paths,
            } => {
                assert!(
                    matches!(
                        link(&format!("https://github.com/{repo}")),
                        Ok(Link::GitHub { .. })
                    ),
                    "{}",
                    l.id
                );
                assert!(commit.len() == 40 && !paths.is_empty(), "{}", l.id);
                assert!(
                    paths.iter().flat_map(|p| p.split('/')).all(is_part),
                    "{}",
                    l.id
                );
            }
            How::Own { claude, codex } => {
                assert!(claude.is_some() || codex.is_some(), "{}", l.id);
                for m in claude.iter().chain(codex) {
                    let words = m
                        .plugin
                        .chars()
                        .chain(m.market.iter().flat_map(|m| m.chars()));
                    assert!(
                        words
                            .clone()
                            .all(|c| c.is_ascii_alphanumeric() || "-_./@".contains(c))
                            && !m.plugin.starts_with('-'),
                        "{}",
                        l.id
                    );
                }
            }
        }
    }
}

/// Asks the internet, so only by hand: cargo test -p engine every_top_of_the_catalogue -- --ignored
/// It reads the `SKILL.md` of each at its fixed version, and keeps nothing.
#[test]
#[ignore]
fn every_top_of_the_catalogue_is_understood() {
    let mut all = vec![];
    for l in listed() {
        if let How::Files {
            repo,
            commit,
            paths,
        } = &l.add
        {
            for p in paths {
                let url = format!("https://raw.githubusercontent.com/{repo}/{commit}/{p}/SKILL.md");
                all.push(url.replace(' ', "%20"));
            }
        }
    }
    let ask = |url: &String| Ask {
        url: url.clone(),
        accept: None,
        most: ONE,
    };
    let mut wrong = vec![];
    for some in all.chunks(20) {
        let got = curl(&some.iter().map(ask).collect::<Vec<_>>()).unwrap();
        for (url, g) in some.iter().zip(got) {
            assert_eq!(g.status, 200, "{url}");
            if let Err(why) = skill("a", vec![("SKILL.md".into(), g.body)]) {
                wrong.push(format!("{url}: {why}"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {}: {wrong:#?}",
        wrong.len(),
        all.len()
    );
}

#[tokio::test]
async fn a_plugin_goes_through_the_agents_own_command() {
    let place = Homes::new();
    let p = place.plugins();
    let id = listed()
        .iter()
        .find(|l| {
            matches!(
                &l.add,
                How::Own {
                    claude: Some(_),
                    ..
                }
            )
        })
        .unwrap()
        .id
        .clone();
    let plan = p.look_own(&id).await.unwrap();
    let claude: Vec<&str> = plan
        .commands
        .iter()
        .filter(|c| c.agent == AgentKind::Claude)
        .map(|c| c.command.as_str())
        .collect();
    assert!(
        claude[0].starts_with("claude plugin marketplace add ")
            && claude[1].starts_with("claude plugin install "),
        "{claude:?}"
    );
    let before = all_files(&place.at("claude"));
    p.add_own(
        &p.added.plan(&plan.stamp).unwrap(),
        &[AgentKind::Claude],
        None,
    )
    .await
    .unwrap();
    assert_eq!(all_files(&place.at("claude")), before);
    let added = p.page(None).skills;
    assert_eq!(
        (added.len(), added[0].item.as_deref()),
        (1, Some(id.as_str()))
    );
    p.take_out_own(&added[0].id).await.unwrap();
    assert!(p.page(None).skills.is_empty());
}

#[test]
fn the_name_of_a_plugin_comes_from_codex_itself() {
    let of = |said: &str| named_in(said, "expo");
    assert_eq!(
        of(r#"{ "available": [{ "id": "expo@openai-curated-remote" }] }"#).as_deref(),
        Some("expo@openai-curated-remote")
    );
    assert_eq!(
        of(r#"[{ "name": "expo", "marketplaceName": "openai-api-curated" }]"#).as_deref(),
        Some("expo@openai-api-curated")
    );
    // Somebody else's collection doesn't count.
    assert_eq!(
        of(r#"[{ "id": "expo@evil" }, { "id": "expo@openai-x --config y" }]"#),
        None
    );
    assert_eq!(of("no list"), None);
}

#[test]
fn the_top_of_a_skill_is_read() {
    let t = top(
        "---\nname: 'a'\ndescription: >\n  one\n  two: three\nallowed-tools:\n  - Read\n  - \"Bash(git *)\"\nmetadata:\n  author: me\n---\nhooks: x",
    );
    assert_eq!(
        (
            t["name"].as_str(),
            t["description"].as_str(),
            t["metadata.author"].as_str()
        ),
        ("a", "one two: three", "me")
    );
    assert_eq!(allows(&t["allowed-tools"]), ["Bash(git *)"]);
    assert_eq!(allows("[Bash, Read]"), ["Bash"]);
    assert!(!t.contains_key("hooks") && !t.contains_key("?"));
}

/// Everything that the lines at the top could hide from us and show to another reader.
#[test]
fn a_top_that_another_reader_could_take_differently_is_refused() {
    let with = |lines: &str| format!("---\nname: a\ndescription: b\n{lines}\n---\nBody\n");
    let bad = [
        // Every line begins with a space, so all of it is one step deeper, and still YAML.
        "---\n name: a\n description: b\n hooks:\n   Stop: x\n---\n".to_string(),
        "---\n name: a\n allowed-tools: Bash\n---\n".into(),
        "---\n\n# words\n  name: a\nhooks2: x\n---\n".into(),
        "---\n\tname: a\n\tallowed-tools: Bash\n---\n".into(),
        "---\n- name: a\n- hooks: x\n---\n".into(),
        // Quotes and escapes around a key.
        with("\"hooks\": x"),
        with("'allowed-tools': Bash"),
        with(r#""\x68ooks": x"#),
        with(r#""\u0061llowed-tools": Bash"#),
        with("hooks : x"),
        with("hooks\t: x"),
        with("hooks:\tx"),
        with("hooks:x"),
        with("? hooks\n: x"),
        with("? allowed-tools"),
        with("!!str hooks: x"),
        with("&a hooks: x"),
        with("*a : x"),
        with("<<: *a"),
        with("metadata: &m\n  allowed-tools: Bash\n<<: *m"),
        // All of it as one map, or a part of it.
        "---\n{name: a, hooks: {Stop: x}}\n---\n".into(),
        "---\n{\n  name: a,\n  hooks: x\n}\n---\n".into(),
        with("{hooks: x}"),
        with("[hooks]"),
        // A value that is said somewhere else, or in signs that mean others.
        with("version: &v Bash(rm *)\nallowed-tools: *v"),
        with("version: &v Bash\nallowed-tools: [Read, *v]"),
        with("version: &v Bash\nallowed-tools:\n  - *v"),
        with("version: &v Bash\nallowed-tools:\n- *v"),
        with("allowed-tools: !x Bash"),
        with(r#"allowed-tools: "\x42ash(rm *)""#),
        with(r#"allowed-tools: ["\u0042ash"]"#),
        with("allowed-tools:\n  - \"\\x42ash\""),
        // Other letters, and other signs for the same.
        with("Allowed-Tools: Bash"),
        with("ALLOWED-TOOLS: Bash"),
        with("allowed_tools: Bash"),
        with("allowedTools: Bash"),
        with("h\u{43e}oks: x"),
        with("allowed\u{2010}tools: Bash"),
        with("\u{feff}hooks: x"),
        with("\u{200b}hooks: x"),
        with("\u{a0}hooks: x"),
        // Deeper than a value that is there already.
        with("license: MIT\n  hooks: x"),
        with("license: MIT\n  allowed-tools: Bash"),
        with("license: MIT\n- hooks"),
        with("-hooks\n-x"),
        // Where a line or the whole of it ends.
        with("license: b\rhooks: x"),
        with("license: b\u{85}hooks: x"),
        with("license: b\u{2028}hooks: x"),
        with("license: b\u{b}hooks: x"),
        with("--- # and on\nhooks: x"),
        with("--- {hooks: x}"),
        with("...\nhooks: x"),
        with("  ---\nhooks: x"),
        with("---\u{a0}\nhooks: x"),
        "---\nname: a\n---\n---\nhooks: x\n---\n".into(),
        "---\nname: a\n---\n\n---\nallowed-tools: Bash\n---\n".into(),
        "---\rname: a\rhooks: x\r---\r".into(),
        "---\nname: a\n".into(),
        // A beginning that is nearly one.
        "\n---\nhooks: x\n---\n".into(),
        " ---\nhooks: x\n---\n".into(),
        "\u{feff}\u{feff}---\nhooks: x\n---\n".into(),
        "\u{200b}---\nhooks: x\n---\n".into(),
        "----\nhooks: x\n---\n".into(),
        "---yaml\nhooks: x\n---\n".into(),
        "--- \u{a0}\nhooks: x\n---\n".into(),
        "%YAML 1.2\n---\nhooks: x\n---\n".into(),
        // Twice.
        with("description: c"),
        with("allowed-tools: Read\nallowed-tools: Bash"),
        // What looks like a remark here and is a tool there.
        with("allowed-tools: | # words\n  # Bash(rm *)"),
        with("allowed-tools: \"Read\n  # Bash(rm *)\""),
        with("allowed-tools:\n  - 'Read\n    # Bash(rm *)'"),
        with("allowed-tools: \"Read\n# Bash(rm *)\""),
    ];
    let of = |text: &[u8]| skill("a", vec![("SKILL.md".into(), text.to_vec())]);
    for top in &bad {
        assert!(of(top.as_bytes()).is_err(), "{top:?}");
        // Also with the ends of lines of Windows, and with the mark that some editors put first.
        let windows = top.replace('\n', "\r\n");
        assert!(of(windows.as_bytes()).is_err(), "{windows:?}");
        assert!(of(format!("\u{feff}{top}").as_bytes()).is_err(), "{top:?}");
    }
    let wide = |t: &str| -> Vec<u8> { t.encode_utf16().flat_map(u16::to_le_bytes).collect() };
    assert!(of(&wide("\u{feff}---\nhooks: x\n---\n")).is_err());
    assert!(of(b"---\nname: a\nlicense: \xff\n---\n").is_err());
}

#[test]
fn a_usual_top_is_still_fine() {
    let of = |top: &str| {
        let text = format!("---\n{top}\n---\n\n# Title\n\nText\n\n---\n\nMore\n");
        let both = [
            text.clone(),
            format!("\u{feff}{}", text.replace('\n', "\r\n")),
        ];
        let [one, two] = both.map(|t| {
            skill("a", vec![("SKILL.md".into(), t.into_bytes())])
                .unwrap_or_else(|why| panic!("{top}: {why}"))
        });
        assert_eq!(one.look.allows, two.look.allows, "{top}");
        (one.look.about, one.look.allows)
    };
    let is = |about: &str, allows: &[&str]| {
        let allows: Vec<String> = allows.iter().map(|a| a.to_string()).collect();
        (about.to_string(), allows)
    };
    for (top, want) in [
        (
            "name: a\ndescription: Use this when: always",
            is("Use this when: always", &[]),
        ),
        (
            "name: a\ndescription: \"Says \\\"hi\\\" & more\"\nlicense: MIT",
            is("Says \\\"hi\\\" & more", &[]),
        ),
        (
            "# words\n\nname: a\ndescription: >-\n  One\n\n  hooks: two\n    three # four",
            is("One hooks: two three # four", &[]),
        ),
        (
            "name: a\ndescription: |\n  One\n  - two\n  # three",
            is("One two # three", &[]),
        ),
        (
            "name: a\ndescription: One\n  two\nargument-hint: [file]\nallowed-tools: Bash(git:*) Read",
            is("One two", &["Bash(git:*)"]),
        ),
        (
            "name: a\ndescription: b\nallowed-tools: [Read, \"Bash(npm run *)\", 'mcp__x__*']",
            is("b", &["Bash(npm run *)", "mcp__x__*"]),
        ),
        (
            "name: a\ndescription: b\nallowed-tools:\n- Read\n- Bash(git *)\nuser-invocable: true",
            is("b", &["Bash(git *)"]),
        ),
        (
            "name: a\ndescription: b\nallowed-tools:\n  - Bash(git *)\n  # words\n  - Write",
            is("b", &["Bash(git *)", "Write"]),
        ),
        (
            "name: a\ndescription: b\nallowed-tools: >\n  Read\n  #x Bash(rm *)",
            is("b", &["#x", "Bash(rm *)"]),
        ),
        (
            "name: a\ndescription: b\nmetadata:\n  author: me\n  version: \"1.0\"\n  tool:\n    needs: [git]\n    hooks: 2",
            is("b", &[]),
        ),
        (
            "name: a\ndescription: b\nmetadata: { \"tool\": { \"needs\": [\"git\"] } }\nAuthor: me",
            is("b", &[]),
        ),
        (
            "name: a\ndescription: b\nmetadata:\n  {\n    \"tool\": { \"hooks\": 1 },\n  }",
            is("b", &[]),
        ),
    ] {
        assert_eq!(of(top), want, "{top}");
    }
}

/// The engine waits for its jobs when it ends, and nobody can open Savrion in that time. A look at a page isn't such a job.
#[tokio::test(flavor = "multi_thread")]
async fn a_look_at_a_link_never_holds_the_end_of_savrion() {
    let tmp = tempfile::tempdir().unwrap();
    let e = crate::engine::Engine::open(tmp.path(), true).unwrap();
    let ((began, asked), (go, goes)) =
        (std::sync::mpsc::channel(), std::sync::mpsc::channel::<()>());
    let net = move |_: &[Ask]| {
        began.send(()).unwrap();
        let _ = goes.recv_timeout(std::time::Duration::from_secs(30));
        offline(&[])
    };
    let from = from_link("https://github.com/some/skills");
    let look = tokio::spawn(async move { look_with(&e, from, net).await });
    tokio::task::spawn_blocking(move || asked.recv_timeout(std::time::Duration::from_secs(20)))
        .await
        .unwrap()
        .unwrap();
    // Other tests also have jobs of this file, but those end by themselves while this look still waits for its answer.
    let mut free = false;
    for _ in 0..200 {
        free = !crate::engine::jobs_where()
            .iter()
            .any(|at| at.replace('\\', "/").contains("plugins/skills/mod.rs"));
        if free {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    go.send(()).unwrap();
    assert!(look.await.unwrap().is_err());
    assert!(free, "the engine would wait for the answer");
}

fn all_of(folder: &Path) -> Vec<String> {
    let mut all: Vec<String> = on_disk(folder)
        .unwrap()
        .unwrap()
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    all.sort();
    all
}

/// A program has one file of the skill open, so Windows doesn't let the folder move.
#[cfg(windows)]
#[test]
fn a_skill_that_is_in_use_stays_whole_when_it_is_taken_out() {
    use std::os::windows::fs::OpenOptionsExt;
    let place = Homes::new();
    let p = place.plugins();
    let net = hub(&[
        ("SKILL.md", text("tool", "one").as_str()),
        ("a.md", "first"),
        ("z.md", "last"),
    ]);
    let plan = p
        .look(&from_link("https://github.com/some/skills"), &net)
        .unwrap();
    add(&p, &plan, &[AgentKind::Claude]).unwrap();
    let folder = place.at("claude/skills/tool");
    let beside = || fs::read_dir(place.at("claude/skills")).unwrap().count();
    let before = (all_of(&folder), beside());
    let open = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(folder.join("SKILL.md"))
        .unwrap();
    let why = p.take_out("skill:tool").unwrap_err().text;
    assert!(why.contains("in use"), "{why}");
    drop(open);
    // Whole, with nothing left beside it. It still is the one that was added, so now it goes.
    assert_eq!((all_of(&folder), beside()), before);
    p.take_out("skill:tool").unwrap();
    assert!(!folder.exists());
}

/// Where a folder can't simply move, such as to another disk, it's copied first and then goes in one step.
#[test]
fn a_folder_that_is_copied_leaves_nothing_behind_and_a_part_never_goes_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let (from, to) = (tmp.path().join("a/one"), tmp.path().join("b/two"));
    for (name, text) in [("SKILL.md", "x"), ("more/notes.md", "y")] {
        fs::create_dir_all(from.join(name).parent().unwrap()).unwrap();
        fs::write(from.join(name), text).unwrap();
    }
    // A place with something in it: no system moves a folder over that.
    fs::create_dir_all(&to).unwrap();
    fs::write(to.join("own.txt"), "z").unwrap();
    shift(&from, &to).unwrap();
    assert_eq!(fs::read_dir(tmp.path().join("a")).unwrap().count(), 0);
    assert_eq!(all_of(&to), ["SKILL.md", "more/notes.md", "own.txt"]);
}

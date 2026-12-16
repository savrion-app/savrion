//! Which files of a pull request matter, from their names and sizes alone. No AI, so it's the same every time.

use protocol::Risk;

/// The words of a path, also the ones inside `refundMail` and `user_roles`.
fn words(path: &str) -> Vec<String> {
    let mut all = vec![];
    let (mut word, mut before) = (String::new(), ' ');
    for c in path.chars() {
        if !c.is_alphanumeric() || (c.is_uppercase() && before.is_lowercase()) {
            all.push(std::mem::take(&mut word));
        }
        if c.is_alphanumeric() {
            word.extend(c.to_lowercase());
        }
        before = c;
    }
    all.push(word);
    all.retain(|w| !w.is_empty());
    all
}

const MONEY: &str = "handles money";
const ACCESS: &str = "who may see or do what";
const DATA: &str = "changes the database";
const DEPLOY: &str = "how it's checked or deployed";
const PACKAGES: &str = "changes packages";

const MONEY_WORDS: &str = "pay payment payments billing refund refunds charge charges checkout stripe";
const ACCESS_WORDS: &str = "auth login signin session sessions password passwords permission permissions role roles \
                            access oauth token tokens security crypto secret secrets admin";

/// Tests, texts and files that programs write.
fn quiet(path: &str, words: &[String]) -> bool {
    let low = path.to_lowercase();
    let test = ["test", "tests", "spec", "specs", "fixtures", "snapshots", "mocks", "stories"];
    let ends = [".md", ".mdx", ".txt", ".lock", ".snap", ".svg", ".png", ".jpg", ".jpeg", ".webp", ".gif", ".ico"];
    let lock = ["package-lock.json", "pnpm-lock.yaml", "bun.lockb", "go.sum"];
    words.iter().any(|w| test.contains(&w.as_str()))
        || ends.iter().any(|e| low.ends_with(e))
        || lock.iter().any(|l| low.ends_with(l))
        || low.starts_with("docs/")
}

/// Why this file matters by its name. None: it doesn't.
pub fn matters(path: &str) -> Option<(Risk, &'static str)> {
    let words = words(path);
    if quiet(path, &words) {
        return None;
    }
    let has = |list: &str| list.split_whitespace().any(|l| words.iter().any(|w| w == l));
    let low = path.to_lowercase();
    if low.starts_with(".github/workflows/") || has("deploy deployment terraform kubernetes k8s") {
        return Some((Risk::High, DEPLOY));
    }
    if has("migration migrations") || low.ends_with(".sql") || low.ends_with("schema.prisma") {
        return Some((Risk::High, DATA));
    }
    if has(MONEY_WORDS) {
        return Some((Risk::High, MONEY));
    }
    if has(ACCESS_WORDS) {
        return Some((Risk::High, ACCESS));
    }
    let name = low.rsplit('/').next().unwrap_or(&low).to_string();
    let packages = "package.json cargo.toml pyproject.toml go.mod gemfile composer.json requirements.txt dockerfile";
    packages.split(' ').any(|p| p == name).then_some((Risk::Some, PACKAGES))
}

/// The risk of the whole, why, and the files to read. `files`: path, and how many lines changed.
pub fn weigh(files: &[(String, u32)]) -> (Risk, Option<String>, Vec<String>) {
    let named: Vec<_> = files.iter().filter_map(|(p, _)| Some((p, matters(p)?))).collect();
    let pick = |risk: Risk| -> Option<(Risk, Option<String>, Vec<String>)> {
        let found: Vec<_> = named.iter().filter(|(_, (r, _))| *r == risk).collect();
        let why = found.first().map(|(_, (_, w))| w.to_string())?;
        Some((risk, Some(why), found.iter().map(|(p, _)| p.to_string()).collect()))
    };
    if let Some(found) = pick(Risk::High) {
        return found;
    }
    // No name says anything. Then the size does, of what people wrote themselves.
    let mut own: Vec<&(String, u32)> = files.iter().filter(|(p, _)| !quiet(p, &words(p))).collect();
    let all: u32 = own.iter().map(|f| f.1).sum();
    let some = pick(Risk::Some);
    if all >= 200 {
        own.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        let mut read: Vec<String> = some.map(|s| s.2).unwrap_or_default();
        for (path, _) in own.into_iter().take(2).filter(|f| f.1 >= 40) {
            if !read.contains(path) {
                read.push(path.clone());
            }
        }
        return (Risk::Some, Some("a large change".into()), read);
    }
    some.unwrap_or((Risk::Low, None, vec![]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn risk(files: &[(&str, u32)]) -> (Risk, Vec<String>) {
        let files: Vec<_> = files.iter().map(|(p, n)| (p.to_string(), *n)).collect();
        let (risk, _, read) = weigh(&files);
        (risk, read)
    }

    #[test]
    fn names_say_more_than_size() {
        let (r, read) =
            risk(&[("server/payments/refunds.ts", 4), ("web/CoursePage.tsx", 900), ("refunds.test.ts", 30)]);
        assert_eq!((r, read), (Risk::High, vec!["server/payments/refunds.ts".to_string()]));
        assert_eq!(risk(&[("src/userRoles.ts", 1)]).0, Risk::High);
        assert_eq!(risk(&[("src/author.ts", 1), ("src/display.ts", 3)]).0, Risk::Low, "only whole words");
        assert_eq!(
            risk(&[("package.json", 2), ("package-lock.json", 4000)]),
            (Risk::Some, vec!["package.json".into()])
        );
        assert_eq!(risk(&[("locales/nl.ts", 386), ("a.ts", 2)]), (Risk::Some, vec!["locales/nl.ts".into()]));
        assert_eq!(risk(&[("docs/payments.md", 500)]), (Risk::Low, vec![]));
    }
}

//! Code or documents, from names alone.

use crate::Kind;
use std::path::Path;

/// Names are paths from the top of the project, with `/` or `\`.
pub fn kind<S: AsRef<str>>(names: impl IntoIterator<Item = S>) -> Kind {
    let mut t = Tally::default();
    for n in names {
        t.add(n.as_ref());
    }
    t.kind()
}

/// Reads at most 20,000 names, the folders near the top first. Reads no files.
pub fn kind_of_folder(folder: &Path) -> Kind {
    let mut t = Tally::default();
    let mut next = std::collections::VecDeque::from([folder.to_path_buf()]);
    let mut left = 20_000;
    while let Some(dir) = next.pop_front() {
        // A folder we may not open says nothing
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            left -= 1;
            if left == 0 {
                return t.kind();
            }
            let name = e.file_name();
            let Some(name) = name.to_str() else { continue };
            // A link isn't a folder here, so this can't go round in circles
            match e.file_type() {
                Ok(f) if f.is_dir() && !made(name) => next.push_back(e.path()),
                Ok(f) if f.is_file() => t.add(name),
                _ => {}
            }
        }
    }
    t.kind()
}

/// Folders that programs fill, not people.
fn made(folder: &str) -> bool {
    folder.starts_with('.')
        || matches!(
            folder,
            "node_modules"
                | "target"
                | "vendor"
                | "dist"
                | "build"
                | "bin"
                | "obj"
                | "venv"
                | "__pycache__"
        )
}

#[derive(Default)]
struct Tally {
    code: u32,
    office: u32,
    /// Notes and lists that belong to both worlds.
    notes: u32,
    /// Files that only code has, such as `Cargo.toml`.
    sure: bool,
}

impl Tally {
    fn add(&mut self, path: &str) {
        let cut = path.rfind(['/', '\\']);
        let name = cut.map_or(path, |i| &path[i + 1..]);
        if let Some(i) = cut
            && path[..i].split(['/', '\\']).any(made)
        {
            return;
        }
        if matches!(
            name,
            "package.json"
                | "Cargo.toml"
                | "go.mod"
                | "pyproject.toml"
                | "requirements.txt"
                | "pom.xml"
                | "build.gradle"
                | "Gemfile"
                | "composer.json"
                | "CMakeLists.txt"
                | "Makefile"
                | "Dockerfile"
                | "tsconfig.json"
                | "CLAUDE.md"
                | "AGENTS.md"
        ) {
            self.sure = true;
            return;
        }
        // "~$" is what Word leaves next to an open document
        let Some((start, end)) = name.rsplit_once('.') else {
            return;
        };
        if start.starts_with("~$") || end.len() > 10 {
            return;
        }
        let mut low = [0; 10];
        let low = &mut low[..end.len()];
        low.copy_from_slice(end.as_bytes());
        low.make_ascii_lowercase();
        match &*low {
            b"doc" | b"docx" | b"docm" | b"dotx" | b"odt" | b"rtf" | b"pages" | b"xls"
            | b"xlsx" | b"xlsm" | b"ods" | b"numbers" | b"ppt" | b"pptx" | b"odp" | b"key"
            | b"pdf" | b"epub" | b"tex" | b"bib" => self.office += 1,
            b"md" | b"txt" | b"csv" | b"tsv" | b"markdown" => self.notes += 1,
            b"rs" | b"ts" | b"tsx" | b"js" | b"jsx" | b"mjs" | b"cjs" | b"py" | b"ipynb"
            | b"go" | b"java" | b"kt" | b"kts" | b"scala" | b"c" | b"h" | b"cc" | b"cpp"
            | b"hpp" | b"cs" | b"fs" | b"vb" | b"swift" | b"m" | b"mm" | b"rb" | b"php" | b"pl"
            | b"lua" | b"luau" | b"dart" | b"ex" | b"exs" | b"erl" | b"hs" | b"ml" | b"clj"
            | b"zig" | b"nim" | b"r" | b"jl" | b"sh" | b"bash" | b"ps1" | b"bat" | b"cmd"
            | b"sql" | b"html" | b"htm" | b"css" | b"scss" | b"less" | b"vue" | b"svelte"
            | b"astro" | b"sol" | b"asm" | b"s" | b"glsl" | b"hlsl" | b"wgsl" | b"proto"
            | b"graphql" | b"tf" | b"sln" | b"csproj" | b"gradle" | b"lean" => self.code += 1,
            _ => {}
        }
    }

    fn kind(&self) -> Kind {
        let code = self.code as f32 + if self.sure { 10.0 } else { 0.0 };
        // Next to code, notes are mostly its manual
        let notes = self.notes as f32 * if code > 0.0 { 0.2 } else { 1.0 };
        let documents = self.office as f32 + notes;
        match code / (code + documents) {
            s if s.is_nan() => Kind::Unknown,
            s if s >= 0.75 => Kind::Code,
            s if s <= 0.25 => Kind::Documents,
            _ => Kind::Both,
        }
    }
}

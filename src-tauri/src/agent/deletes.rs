//! What a delete touches, for Auto: a delete runs when everything it removes
//! is inside the session's folder (a checkpoint is taken first, so it can be
//! undone). It's refused when it reaches outside (Temp and the tools' caches
//! too: other programs' files are there, and downloaded models), when
//! it would take a `.git` folder or the session's folder itself (a
//! checkpoint can't bring those back), or when Relay can't tell what it
//! deletes.
//!
//! Strict on purpose: a target is followed through variables, pipes, globs,
//! braces and `cd`, and looked up on disk. What can't be followed is refused,
//! never guessed.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use super::paths::{self, Zone};
use super::rules::{refuse, Cmd, Facts, Rules, Up, Val};
use super::shell::Shell;
use super::Refusal;

/// Where relative paths start, as far as Relay can follow `cd`.
#[derive(Debug, Clone)]
pub struct Place {
    pub cwd: PathBuf,
    /// Every folder the line may be in: one, unless a `cd` could have failed.
    may: Vec<PathBuf>,
    /// Where it stays if the `cd` before `&&` fails.
    if_failed: Vec<PathBuf>,
    /// A `cd` to somewhere Relay can't tell.
    lost: bool,
}

impl Place {
    pub fn new(cwd: &Path) -> Place {
        Place { cwd: cwd.to_path_buf(), may: vec![cwd.to_path_buf()], if_failed: Vec::new(), lost: false }
    }

    /// Before each command: past an `&&` chain, a failed `cd` counts again.
    pub fn next(&mut self, and: bool) {
        if !and {
            let back = std::mem::take(&mut self.if_failed);
            self.may.extend(back);
            self.may.dedup();
        }
    }

    pub fn go(&mut self, line: &Line, dir: &str, subshell: bool) {
        let Ok(dirs) = line.words(dir, self) else {
            self.lost = true;
            self.cwd = paths::resolve(&self.cwd, dir);
            return;
        };
        let Some(dir) = dirs.first().filter(|d| dirs.len() == 1 && *d != "-") else {
            self.lost = true;
            return;
        };
        let old = std::mem::take(&mut self.may);
        let full = paths::expand(dir).replace('/', "\\");
        if Path::new(&full).is_absolute() && !subshell {
            self.lost = false;
        }
        self.may = old.iter().map(|p| paths::resolve(p, dir)).collect();
        self.cwd = paths::resolve(&self.cwd, dir);
        if subshell {
            self.may.extend(old);
        } else if !self.may.iter().all(|p| p.is_dir()) {
            self.if_failed.extend(old);
        }
    }

    pub fn lost(&self) -> bool {
        self.lost
    }

    /// Every folder the line may be in here.
    pub fn folders(&self) -> &[PathBuf] {
        &self.may
    }

    pub fn back(&mut self) {
        self.lost = true;
    }
}

/// A line being judged: its commands and the variables it sets.
pub struct Line<'a> {
    pub cmds: &'a [Cmd],
    pub vars: &'a HashMap<String, Vec<Val>>,
    pub shell: Shell,
}

/// Something a delete removes: a path (it may hold wildcards), or what a
/// listing finds under it.
#[derive(Debug, Clone)]
pub struct Target {
    word: String,
    /// Things under the path (a listing's), not the path itself.
    under: bool,
    /// Only what has these names (`-name '*.log'`).
    names: Vec<String>,
    /// Leaves `.git` alone (`-Exclude .git`, `-not -path './.git/*'`, a
    /// listing that doesn't show hidden folders).
    spares_git: bool,
}

/// Relay can't tell what's deleted.
struct Unclear(String);

type Found = Result<Vec<Target>, Unclear>;

/// Follows at most this many steps (pipes into variables into pipes…).
const HOPS: usize = 12;
/// Entries looked at on disk before a delete counts as too big to check.
const LOOK_MAX: usize = 500_000;

fn unclear(what: impl Into<String>) -> Refusal {
    refuse(
        "unclear delete",
        format!("Relay can't tell what this would delete ({}).", what.into()),
        "name the files or folders to delete, with paths inside the folder.",
    )
}

/// Decides a delete of `path` (full and real): Ok when it's in the folder.
/// Wildcards are fine in it.
pub fn may_delete(r: &Rules, path: &Path, facts: &mut Facts) -> Result<(), Refusal> {
    check(r, path, false, &[], false, true, facts)
}

fn outside(r: &Rules, p: &Path) -> Refusal {
    refuse("deleting outside the folder", format!("{} is outside {}.", p.display(), r.folder.display()), "delete only inside the folder; leave this, and mention it in your final message.")
}

fn git_folder(shown: String) -> Refusal {
    refuse("deleting .git", format!("{shown} is (or holds) a .git folder: the repository's whole history, which can't be brought back."), "leave the .git folder: delete the other files by name.")
}

fn wild(s: &str) -> bool {
    s.contains(['*', '?', '['])
}

fn is_git(name: &str) -> bool {
    // Windows drops trailing dots and spaces; `.git::$INDEX_ALLOCATION` is `.git`.
    name.split(':').next().unwrap_or("").trim_end_matches(['.', ' ']).eq_ignore_ascii_case(".git")
}

/// `names` as patterns; none means everything.
fn patterns(names: &[String]) -> Vec<regex::Regex> {
    names.iter().filter_map(|n| pattern(n)).collect()
}

/// One path segment's wildcard as a pattern (`[a-z]` too).
fn pattern(seg: &str) -> Option<regex::Regex> {
    let mut re = String::from("(?is)^");
    let mut chars = seg.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' => re.push_str(".*"),
            '?' => re.push('.'),
            '[' => {
                // A set matches more than it should when it's odd: any character.
                let set: String = chars.by_ref().take_while(|x| *x != ']').collect();
                let plain = !set.is_empty() && set.chars().all(|x| x.is_alphanumeric() || matches!(x, '-' | '_' | '!' | '^'));
                re.push_str(&if plain { format!("[{}]", set.replacen('!', "^", usize::from(set.starts_with('!')))) } else { ".".into() });
            }
            c => re.push_str(&regex::escape(&c.to_string())),
        }
    }
    re.push('$');
    regex::Regex::new(&re).ok()
}

fn check(r: &Rules, path: &Path, under: bool, names: &[String], spares_git: bool, dots: bool, facts: &mut Facts) -> Result<(), Refusal> {
    let shown = paths::shown(path, r.folder);
    let segs: Vec<String> = path.components().filter_map(|c| if let Component::Normal(s) = c { Some(s.to_string_lossy().into_owned()) } else { None }).collect();
    let at = path.components().position(|c| matches!(c, Component::Normal(s) if wild(&s.to_string_lossy())));
    // The folder itself, or one holding it.
    if paths::within(r.folder, path) && !(under && paths::within(path, r.folder)) {
        if paths::within(path, r.folder) {
            return Err(refuse("deleting the folder", "That's the session's folder itself.", "delete what's inside it by name instead."));
        }
        return Err(outside(r, path));
    }
    match paths::zone(path, r.folder, r.credentials, r.scratch) {
        Zone::Folder => {}
        Zone::Credential => return Err(refuse("reading credentials", format!("{shown} is where keys, tokens or passwords are kept."), "leave it.")),
        Zone::Scratch | Zone::Protected => return Err(outside(r, path)),
    }
    let depth = r.folder.components().filter(|c| matches!(c, Component::Normal(_))).count();
    if segs.iter().skip(depth).any(|s| is_git(s)) {
        return Err(git_folder(shown));
    }
    facts.deletes = true;
    // What's there now.
    let mut left = LOOK_MAX;
    let names = patterns(names);
    let Some(at) = at else {
        return look(r, path, &names, spares_git, &mut left);
    };
    let base: PathBuf = path.components().take(at).collect();
    let seg = path.components().nth(at).map(|c| c.as_os_str().to_string_lossy().into_owned()).unwrap_or_default();
    let last = at + 1 == path.components().count();
    let re = pattern(&seg).ok_or_else(|| unclear(format!("the wildcard {seg}")))?;
    for e in std::fs::read_dir(&base).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        // `*` leaves names that start with a dot alone, except where it doesn't.
        if !re.is_match(&name) || (name.starts_with('.') && !dots && !seg.starts_with('.')) {
            continue;
        }
        if is_git(&name) {
            if last && spares_git {
                continue;
            }
            return Err(git_folder(paths::shown(&e.path(), r.folder)));
        }
        look(r, &e.path(), &names, spares_git, &mut left)?;
    }
    Ok(())
}

/// Looks through what's on disk at `p` for what a delete mustn't take: a
/// `.git`, and links that lead out of the folder (some tools delete what's
/// behind them). With `names`, only those entries are deleted.
fn look(r: &Rules, p: &Path, names: &[regex::Regex], spares_git: bool, left: &mut usize) -> Result<(), Refusal> {
    let link = |e: &Path| -> Result<(), Refusal> {
        let to = paths::real(e);
        match paths::zone(&to, r.folder, r.credentials, r.scratch) {
            Zone::Folder => Ok(()),
            _ => Err(refuse("deleting outside the folder", format!("{} is a link to {}, outside the folder.", paths::shown(e, r.folder), to.display()), "leave that link, and mention it in your final message.")),
        }
    };
    let Ok(meta) = std::fs::symlink_metadata(p) else { return Ok(()) };
    if reparse(&meta) {
        return link(p);
    }
    if !meta.is_dir() {
        return Ok(());
    }
    // (folder, whether it's inside a .git,
    // and whether everything in it goes (it, or a folder it's in, was named))
    let mut stack = vec![(p.to_path_buf(), false, names.is_empty())];
    while let Some((dir, in_git, whole)) = stack.pop() {
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            *left = left.checked_sub(1).ok_or_else(|| unclear(format!("{} holds too many files to check", paths::shown(p, r.folder))))?;
            let name = e.file_name().to_string_lossy().into_owned();
            let hit = whole || names.iter().any(|n| n.is_match(&name));
            let git = is_git(&name);
            if (git || in_git) && hit && !spares_git {
                return Err(git_folder(paths::shown(&if git { e.path() } else { dir.clone() }, r.folder)));
            }
            let Ok(meta) = e.metadata() else { continue };
            if reparse(&meta) {
                if hit {
                    link(&e.path())?;
                }
            } else if meta.is_dir() {
                stack.push((e.path(), in_git || git, hit));
            }
        }
    }
    Ok(())
}

#[cfg(windows)]
fn reparse(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    // A junction or symlink. (OneDrive's files are reparse points too, and
    // lead nowhere else: `link` lets those through.)
    m.file_attributes() & 0x400 != 0
}
#[cfg(not(windows))]
fn reparse(m: &std::fs::Metadata) -> bool {
    m.file_type().is_symlink()
}

// ---- what a word names ----------------------------------------------------------------------

impl Line<'_> {
    fn var(&self, name: &str) -> Option<&Vec<Val>> {
        if self.shell != Shell::Bash { self.vars.get(&name.to_lowercase()) } else { self.vars.get(name) }
    }

    /// A word's texts, its variables filled in. Err: something in it is
    /// only known when it runs.
    fn words(&self, word: &str, at: &Place) -> Result<Vec<String>, Unclear> {
        let mut todo = vec![(word.to_string(), 0usize)];
        let mut out = Vec::new();
        while let Some((w, hops)) = todo.pop() {
            if hops > HOPS || out.len() + todo.len() > 64 {
                return Err(Unclear(word.into()));
            }
            let Some((from, to, name, env)) = variable(&w, self.shell) else {
                if w.contains(['`', '…']) || (w.contains('$') && self.shell != Shell::Cmd) || (w.contains('%') && self.shell == Shell::Cmd) || (w.contains('!') && self.shell == Shell::Cmd) {
                    return Err(Unclear(word.into()));
                }
                out.push(w);
                continue;
            };
            let vals: Vec<String> = match self.var(&name).filter(|_| !env || self.shell == Shell::Cmd) {
                // The environment's value counts too: the line may use it before it sets its own.
                Some(vals) => vals.iter().chain(self.known(&name, env, at).map(Val::Text).as_ref()).map(|v| if let Val::Text(t) = v { Some(t.clone()) } else { None }).collect::<Option<_>>().ok_or_else(|| Unclear(word.into()))?,
                None => vec![self.known(&name, env, at).ok_or_else(|| Unclear(word.into()))?],
            };
            todo.extend(vals.into_iter().map(|v| (format!("{}{v}{}", &w[..from], &w[to..]), hops + 1)));
        }
        Ok(out.into_iter().flat_map(|w| braces(&w)).collect())
    }

    /// A variable the line doesn't set: the current folder, or the environment's.
    fn known(&self, name: &str, env: bool, at: &Place) -> Option<String> {
        let up = name.to_uppercase();
        if matches!(up.as_str(), "PWD" | "CD") && !env {
            return (at.may.len() == 1 && !at.lost && at.if_failed.is_empty()).then(|| at.cwd.to_string_lossy().into_owned());
        }
        if up == "HOME" {
            return paths::home().map(|h| h.to_string_lossy().into_owned());
        }
        // PowerShell's plain $names never come from the environment.
        if self.shell == Shell::PowerShell && !env {
            return None;
        }
        std::env::var(name).ok().filter(|v| !v.trim().is_empty() && !v.contains(['$', '%']))
    }

    /// What a word handed to a delete names.
    fn named(&self, word: &str, c: &Cmd, at: &Place, hops: usize) -> Found {
        if hops > HOPS {
            return Err(Unclear(word.into()));
        }
        // $_ and $_.FullName: what the pipe around the block holds.
        if let Some(n) = word.strip_prefix("(…").and_then(|r| r.split_once(')')) {
            return self.listed(n.0.parse().map_err(|_| Unclear(n.1.into()))?, at, hops + 1);
        }
        let bare = word.trim().trim_matches('"').trim_start_matches("$(").trim_end_matches(')');
        if self.shell == Shell::PowerShell {
            let (head, tail) = bare.split_once('.').unwrap_or((bare, ""));
            let whole = tail.is_empty() || ["fullname", "pspath", "path"].contains(&tail.to_lowercase().as_str());
            if matches!(head.to_lowercase().as_str(), "$_" | "$psitem") && whole {
                let up = c.block.and_then(|b| self.cmds.get(b)).and_then(|b| b.up.clone()).ok_or_else(|| Unclear(word.into()))?;
                return self.piped(&up, c, at, hops + 1);
            }
            if let Some(vals) = head.strip_prefix('$').and_then(|n| self.var(n)).filter(|_| whole) {
                return self.each(vals, c, at, hops);
            }
        } else if let Some(name) = word.strip_prefix('$').map(|n| n.trim_start_matches('{').trim_end_matches('}')) {
            if let Some(vals) = self.var(name) {
                return self.each(vals, c, at, hops);
            }
            if let Some(n) = word.strip_prefix("$(…").and_then(|r| r.strip_suffix(')')).and_then(|n| n.parse().ok()) {
                return self.listed(n, at, hops + 1);
            }
        }
        Ok(self.words(word, at)?.into_iter().map(|word| Target { word, under: false, names: Vec::new(), spares_git: false }).collect())
    }

    fn each(&self, vals: &[Val], c: &Cmd, at: &Place, hops: usize) -> Found {
        let mut out = Vec::new();
        for v in vals {
            match v {
                Val::Text(t) => out.extend(self.named(t, c, at, hops + 1)?),
                Val::From(n) => out.extend(self.listed(*n, at, hops + 1)?),
                Val::Unknown => return Err(Unclear("a value worked out while it runs".into())),
            }
        }
        Ok(out)
    }

    fn piped(&self, up: &Up, c: &Cmd, at: &Place, hops: usize) -> Found {
        match up {
            Up::Cmd(n) => self.listed(*n, at, hops),
            Up::Values(v) => {
                let mut out = Vec::new();
                for w in v {
                    out.extend(self.named(w, c, at, hops + 1)?);
                }
                Ok(out)
            }
        }
    }

    /// What command `n` lists.
    fn listed(&self, n: usize, at: &Place, hops: usize) -> Found {
        let c = self.cmds.get(n).filter(|_| hops <= HOPS).ok_or_else(|| Unclear("a long chain of commands".into()))?;
        let no = || Unclear(format!("what {} gives", if c.raw.is_empty() { "the pipe" } else { &c.raw }));
        let up = |hops: usize| self.piped(c.up.as_ref().ok_or_else(no)?, c, at, hops);
        let words = |list: Vec<String>, under: bool, names: Vec<String>, spares_git: bool| -> Found {
            let mut out = Vec::new();
            for w in if list.is_empty() { vec![".".to_string()] } else { list } {
                out.extend(self.words(&w, at)?.into_iter().map(|word| Target { word, under, names: names.clone(), spares_git }));
            }
            Ok(out)
        };
        match c.name.as_str() {
            // Filters let through some of what they get.
            "where-object" | "sort-object" | "select-object" | "tee-object" if c.args.iter().all(|a| !a.to_lowercase().starts_with("-expand")) => up(hops + 1),
            "select-object" if c.args.iter().any(|a| a.eq_ignore_ascii_case("fullname")) => up(hops + 1),
            "foreach-object" if c.args.iter().all(|a| matches!(a.trim_matches(['{', '}', ' ']).to_lowercase().as_str(), "$_" | "$_.fullname" | "fullname" | "-membername")) => up(hops + 1),
            "grep" | "head" | "tail" | "sort" | "uniq" if c.up.is_some() && !c.args.iter().any(|a| a.starts_with("-") && a.contains('o') && c.name == "grep") => up(hops + 1),
            "tr" if c.up.is_some() && c.args.iter().all(|a| matches!(a.as_str(), "\\n" | "\n" | "\\0" | "n" | "0" | " ")) => up(hops + 1),
            "get-childitem" | "get-item" | "resolve-path" => {
                let p = ps_args(&c.args, &["filter", "include"]);
                // It doesn't show hidden folders (.git is one) unless asked.
                let hidden = p.flags.iter().any(|f| (f.len() > 1 && "force".starts_with(f.as_str())) || f == "hidden" || f.starts_with("attr") || f == "ah");
                words(p.targets, c.name == "get-childitem", p.names, !hidden || p.skips_git)
            }
            "join-path" => {
                let parts = ps_args(&c.args, &[]).targets;
                words(vec![parts.join("\\")], false, Vec::new(), false)
            }
            "ls" | "dir" => {
                let list: Vec<String> = c.args.iter().filter(|a| !a.starts_with('-') && !(self.shell == Shell::Cmd && a.starts_with('/'))).cloned().collect();
                let all = c.args.iter().any(|a| a.starts_with('-') && a.to_lowercase().contains('a'));
                words(list, true, Vec::new(), !all)
            }
            "find" => {
                let f = Find::of(&c.args);
                words(f.roots, true, f.names, f.skips_git)
            }
            "echo" | "printf" | "write-output" => words(c.args.iter().filter(|a| !a.starts_with('-') && !a.starts_with('%')).cloned().collect(), false, Vec::new(), false),
            // Tracked or untracked files: never anything in .git.
            "git" if c.args.first().is_some_and(|a| a == "ls-files") => words(Vec::new(), true, Vec::new(), true),
            _ => Err(no()),
        }
    }
}

/// `find`'s roots, name filters, and whether it leaves `.git` alone.
struct Find {
    roots: Vec<String>,
    names: Vec<String>,
    skips_git: bool,
}

impl Find {
    fn of(args: &[String]) -> Find {
        // -L, -H, -P, -O3 come before the roots.
        let roots: Vec<String> = args.iter().skip_while(|a| matches!(a.as_str(), "-L" | "-H" | "-P") || a.starts_with("-O")).take_while(|a| !a.starts_with(['-', '(', '!'])).cloned().collect();
        let either = args.iter().any(|a| matches!(a.as_str(), "-o" | "-or" | ","));
        let mut names = Vec::new();
        let mut skips_git = false;
        for (i, w) in args.windows(2).enumerate() {
            let not = i > 0 && matches!(args[i - 1].as_str(), "!" | "-not");
            match w[0].as_str() {
                "-name" | "-iname" if !not => names.push(w[1].clone()),
                "-path" | "-wholename" | "-ipath" | "-name" if not => skips_git |= !either && w[1].trim_end_matches(['*', '/']).ends_with(".git"),
                _ => {}
            }
        }
        // `-name a -o -size 0`: the names don't limit the rest.
        let others = args.iter().any(|a| matches!(a.as_str(), "-size" | "-empty" | "-newer" | "-mtime" | "-mmin" | "-path" | "-regex" | "-user" | "-perm" | "-type"));
        if either && others {
            names.clear();
        }
        Find { roots, names, skips_git }
    }
}

struct PsArgs {
    targets: Vec<String>,
    names: Vec<String>,
    flags: Vec<String>,
    skips_git: bool,
}

/// A PowerShell file command's arguments: what it works on, the names it's
/// limited to, its switches.
fn ps_args(args: &[String], limits: &[&str]) -> PsArgs {
    let mut out = PsArgs { targets: Vec::new(), names: Vec::new(), flags: Vec::new(), skips_git: false };
    let mut taking = "";
    for a in args {
        let flag = a.strip_prefix('-').filter(|f| f.starts_with(|c: char| c.is_ascii_alphabetic())).map(str::to_lowercase);
        if let Some(f) = flag {
            // Names can be shortened (-LiteralP, -ea).
            let is = |full: &str, least: usize| f.len() >= least && full.starts_with(&f);
            taking = if is("path", 1) || is("literalpath", 1) || is("pspath", 2) || f == "lp" || is("childpath", 2) || is("additionalchildpath", 2) {
                "path"
            } else if is("filter", 2) {
                "filter"
            } else if is("include", 3) {
                "include"
            } else if is("exclude", 3) {
                "exclude"
            } else if is("erroraction", 6) || f == "ea" || is("warningaction", 8) || f == "wa" || is("credential", 2) || is("stream", 2) || is("depth", 1) || is("outvariable", 4) || is("errorvariable", 6) || is("first", 2) || is("attributes", 2) {
                "value"
            } else {
                "switch"
            };
            out.flags.push(f);
            continue;
        }
        match taking {
            "filter" | "include" => {
                if limits.contains(&taking) {
                    out.names.push(a.clone());
                }
                if taking == "filter" {
                    taking = "";
                }
            }
            "exclude" => out.skips_git |= is_git(a),
            "value" => taking = "",
            // -Confirm:$false
            "switch" if a.eq_ignore_ascii_case("$false") || a.eq_ignore_ascii_case("$true") => taking = "",
            "path" => out.targets.push(a.clone()),
            _ => {
                taking = "";
                out.targets.push(a.clone());
            }
        }
    }
    out
}

/// The first variable in a word: where it is, its name, and whether it's the
/// environment's (`$env:X`, `%X%`).
fn variable(w: &str, shell: Shell) -> Option<(usize, usize, String, bool)> {
    use std::sync::OnceLock;
    static PS: OnceLock<regex::Regex> = OnceLock::new();
    static SH: OnceLock<regex::Regex> = OnceLock::new();
    static CMD: OnceLock<regex::Regex> = OnceLock::new();
    let (re, src) = match shell {
        Shell::PowerShell => (&PS, r"(?i)\$\{(env:)?([a-z_]\w*)\}|\$(env:)?([a-z_]\w*)"),
        Shell::Bash => (&SH, r"\$\{()([A-Za-z_]\w*)\}|\$()([A-Za-z_]\w*)"),
        Shell::Cmd => (&CMD, r"%()([A-Za-z_][\w()]*)%"),
    };
    let c = re.get_or_init(|| regex::Regex::new(src).unwrap()).captures(w)?;
    let all = c.get(0)?;
    let name = c.get(2).or(c.get(4))?.as_str().to_string();
    let env = shell == Shell::Cmd || c.get(1).or(c.get(3)).is_some_and(|m| !m.as_str().is_empty());
    // `$x.Name`, `$x[0]`: a part of the value, not the value.
    if shell == Shell::PowerShell && !env && w[all.end()..].starts_with(['[']) {
        return None;
    }
    Some((all.start(), all.end(), name, env))
}

/// `a{b,c}` as `ab` and `ac`.
fn braces(w: &str) -> Vec<String> {
    let mut out = vec![w.to_string()];
    for _ in 0..6 {
        let mut next = Vec::new();
        let mut again = false;
        for w in &out {
            // The innermost group: its closing brace comes first.
            let group = w.char_indices().filter(|(_, c)| *c == '}').find_map(|(e, _)| w[..e].rfind('{').map(|s| (s, e))).filter(|(s, e)| w[*s..*e].contains(','));
            match group {
                Some((s, e)) if out.len() < 256 => {
                    again = true;
                    next.extend(w[s + 1..e].split(',').map(|p| format!("{}{p}{}", &w[..s], &w[e + 1..])));
                }
                _ => next.push(w.clone()),
            }
        }
        out = next;
        if !again {
            break;
        }
    }
    out
}

// ---- a delete command -----------------------------------------------------------------------

/// Judges a command that deletes. `more`: it also deletes what its pipe holds
/// though it names files itself (`xargs rm`).
pub fn judge(r: &Rules, line: &Line, c: &Cmd, at: &Place, more: bool, facts: &mut Facts) -> Result<(), Refusal> {
    let mut words: Vec<String> = Vec::new();
    let (mut names, mut skips_git) = (Vec::new(), false);
    // What `*` takes: PowerShell shows hidden folders only with -Force.
    let mut dots = line.shell == Shell::Cmd && c.name != "del" && c.name != "erase";
    if matches!(c.name.as_str(), "remove-item" | "clear-content" | "clear-item") || line.shell == Shell::PowerShell && c.name != "rimraf" {
        let p = ps_args(&c.args, &["filter", "include"]);
        dots = p.flags.iter().any(|f| f == "force" || f == "fo" || f == "for" || f == "forc");
        (words, names, skips_git) = (p.targets, p.names, p.skips_git);
    } else if line.shell == Shell::Cmd {
        for a in &c.args {
            if a.starts_with('/') && a.len() <= 4 {
                continue;
            }
            words.push(a.clone());
        }
        // del /s takes the name in every folder below.
        if c.args.iter().any(|a| a.eq_ignore_ascii_case("/s")) && matches!(c.name.as_str(), "del" | "erase") {
            let mut out = Vec::new();
            for w in words.drain(..) {
                let (dir, name) = w.rsplit_once(['\\', '/']).map(|(d, n)| (d.to_string(), n.to_string())).unwrap_or((".".into(), w.clone()));
                if wild(&name) {
                    out.push(Target { word: dir, under: true, names: vec![name], spares_git: false });
                } else {
                    out.push(Target { word: w, under: false, names: Vec::new(), spares_git: false });
                }
            }
            return targets(r, out, at, false, facts);
        }
    } else {
        let mut plain = false;
        for a in &c.args {
            if a == "--" && !plain {
                plain = true;
            } else if plain || !a.starts_with('-') {
                words.push(a.clone());
            }
        }
    }
    let mut found = Vec::new();
    let to_refusal = |u: Unclear| unclear(u.0);
    for w in words.iter().filter(|w| !w.trim().is_empty() && !(more && w.contains("{}"))) {
        found.extend(line.named(w, c, at, 0).map_err(to_refusal)?);
    }
    if more || words.is_empty() {
        match &c.up {
            Some(up) => found.extend(line.piped(up, c, at, 0).map_err(to_refusal)?),
            // Nothing named, nothing piped: it deletes nothing.
            None if more => return Err(unclear("what xargs is given")),
            None => return Ok(()),
        }
    }
    for t in &mut found {
        t.names.extend(names.iter().cloned());
        t.spares_git |= skips_git;
    }
    targets(r, found, at, dots, facts)
}

/// Judges what `find` would delete (`-delete`, `-exec rm`).
pub fn judge_find(r: &Rules, line: &Line, args: &[String], at: &Place, facts: &mut Facts) -> Result<(), Refusal> {
    let f = Find::of(args);
    let mut out = Vec::new();
    for w in if f.roots.is_empty() { vec![".".to_string()] } else { f.roots } {
        out.extend(line.words(&w, at).map_err(|u| unclear(u.0))?.into_iter().map(|word| Target { word, under: true, names: f.names.clone(), spares_git: f.skips_git }));
    }
    targets(r, out, at, true, facts)
}

/// Judges paths named outright, as a command's words (`git rm x`, a target of robocopy /MIR).
pub fn judge_words(r: &Rules, line: &Line, words: &[&str], under: bool, at: &Place, facts: &mut Facts) -> Result<(), Refusal> {
    let mut out = Vec::new();
    for w in words {
        out.extend(line.words(w, at).map_err(|u| unclear(u.0))?.into_iter().map(|word| Target { word, under, names: Vec::new(), spares_git: false }));
    }
    targets(r, out, at, true, facts)
}

fn targets(r: &Rules, list: Vec<Target>, at: &Place, dots: bool, facts: &mut Facts) -> Result<(), Refusal> {
    for t in list {
        let word = t.word.trim().trim_matches(['"', '\'']);
        let full = paths::expand(word);
        // Another provider's drive (HKCU:, env:) or a home folder by name.
        if full.starts_with('~') || full.split_once(':').is_some_and(|(d, _)| d.len() > 1 && !d.contains(['\\', '/', '*'])) {
            return Err(unclear(word));
        }
        let rooted = Path::new(&full.replace('/', "\\")).has_root() || full.get(1..2) == Some(":");
        // A `..` after a wildcard leads who knows where.
        if full.split(['/', '\\']).skip_while(|s| !wild(s)).any(|s| s == "..") {
            return Err(unclear(word));
        }
        if at.lost && !rooted {
            return Err(unclear(format!("{word}, after a cd Relay can't follow")));
        }
        let places: &[PathBuf] = if rooted { &at.may[..1.min(at.may.len())] } else { &at.may };
        for p in places {
            check(r, &paths::resolve(p, word), t.under, &t.names, t.spares_git, dots, facts)?;
        }
    }
    Ok(())
}

// ---- deletes in code ------------------------------------------------------------------------

/// Judges the deletes in Python or Node code read before it runs: each one's
/// path must be written out (`fs.rmSync("dist")`, `path.join(__dirname,
/// "out")`). `dir`: where the code is; `cwd`: where it runs.
pub fn judge_code(r: &Rules, node: bool, code: &str, dir: &Path, cwd: &Path, facts: &mut Facts) -> Result<(), Refusal> {
    use std::sync::OnceLock;
    static NODE: OnceLock<regex::Regex> = OnceLock::new();
    static PY: OnceLock<regex::Regex> = OnceLock::new();
    let re = if node {
        NODE.get_or_init(|| {
            regex::Regex::new(r"(?:\b(?:fs|fsp|fse|fsPromises|promises)\s*\.\s*(?:rm|rmSync|unlink|unlinkSync|rmdir|rmdirSync|remove|removeSync|emptyDir|emptyDirSync)|\)\s*\.\s*(?:rm|unlink|rmdir)|\.\s*(?:rmSync|unlinkSync|rmdirSync|removeSync|emptyDirSync)|(?:^|[^\w.$])(?:rm|rmSync|unlinkSync|rmdirSync|unlink|rmdir|removeSync|emptyDirSync|rimraf|rimrafSync)|\brimraf\s*\.\s*\w+|\bDeno\s*\.\s*(?:remove|removeSync))\s*\(").unwrap()
        })
    } else {
        PY.get_or_init(|| regex::Regex::new(r"\b(?:os\s*\.\s*(?:remove|unlink|rmdir|removedirs)|shutil\s*\.\s*rmtree|send2trash)\s*\(|\.\s*(?:unlink|rmdir)\s*\(").unwrap())
    };
    for m in re.find_iter(code) {
        let call = m.as_str().trim_start_matches(')').trim_start_matches(|c: char| !c.is_alphanumeric() && c != '.').trim_end_matches('(').trim();
        // `function rmdir(`: its own function, not a delete.
        let before = code[..m.start()].trim_end();
        if before.ends_with("function") || before.ends_with("def") {
            continue;
        }
        let path = (node || !call.starts_with('.')).then(|| first_path(&code[m.end()..], dir)).flatten();
        let Some(path) = path else {
            return Err(unclear(format!("{call}(…) in the code")));
        };
        let p = paths::resolve(cwd, &path);
        if path.contains(['$', '%', '~']) {
            return Err(unclear(format!("{call}(\"{path}\") in the code")));
        }
        may_delete(r, &p, facts)?;
    }
    Ok(())
}

/// The path a call's first argument spells out: a string, or
/// `path.join(__dirname, "a", "b")`.
fn first_path(args: &str, dir: &Path) -> Option<String> {
    let s = args.trim_start();
    if let Some((text, rest)) = literal(s) {
        return rest.trim_start().starts_with([',', ')']).then_some(text);
    }
    let rest = s.strip_prefix("path.").unwrap_or(s);
    let rest = rest.strip_prefix("join(").or_else(|| rest.strip_prefix("resolve("))?.trim_start();
    let (mut base, mut rest) = match rest.strip_prefix("__dirname").or_else(|| rest.strip_prefix("import.meta.dirname")) {
        Some(r) => (dir.to_path_buf(), r.trim_start()),
        None => (PathBuf::new(), rest),
    };
    if base.as_os_str().is_empty() {
        let (text, r) = literal(rest)?;
        base = PathBuf::from(text);
        rest = r.trim_start();
    }
    loop {
        if rest.starts_with(')') {
            return Some(base.to_string_lossy().into_owned());
        }
        let (text, r) = literal(rest.strip_prefix(',')?.trim_start())?;
        base.push(text);
        rest = r.trim_start();
    }
}

/// A string literal at the start of `s`, and what follows it. None when it's
/// built (`${x}`, an f-string).
fn literal(s: &str) -> Option<(String, &str)> {
    let raw = s.starts_with("r\"") || s.starts_with("r'");
    let s = if raw { &s[1..] } else { s };
    let q = s.chars().next().filter(|c| matches!(c, '"' | '\'' | '`'))?;
    let mut out = String::new();
    let mut chars = s.char_indices().skip(1);
    while let Some((i, c)) = chars.next() {
        match c {
            c if c == q => return (!(q == '`' && out.contains("${"))).then(|| (out, &s[i + 1..])),
            '\\' if !raw => match chars.next()?.1 {
                e @ ('\\' | '/' | '"' | '\'') => out.push(e),
                _ => return None,
            },
            '\n' => return None,
            c => out.push(c),
        }
    }
    None
}

/// The first argument of a .NET call (`[IO.File]::Delete('a.txt')`), as a word.
pub fn member_target(text: &str) -> Option<String> {
    let args = text.rsplit_once("::")?.1.split_once('(')?.1;
    let end = args.find([',', ')'])?;
    let w = args[..end].trim();
    let quoted = w.trim_matches(['"', '\'']);
    (!quoted.is_empty() && (quoted.len() < w.len() || w.starts_with('$'))).then(|| quoted.to_string())
}

#[cfg(test)]
mod tests {
    use super::super::rules::judge_line;
    use super::*;

    /// A folder with a repository and some files, beside another folder.
    struct Fixture {
        root: PathBuf,
        folder: PathBuf,
        credentials: Vec<PathBuf>,
        guard: bool,
    }

    impl Fixture {
        fn new(name: &str) -> Fixture {
            let root = std::env::temp_dir().join(format!("relay-deletes-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            let folder = root.join("site");
            for d in ["site/.git/objects", "site/src", "site/build/sub", "site/dist", "site/vendor/lib/.git", "other"] {
                std::fs::create_dir_all(root.join(d)).unwrap();
            }
            for f in ["site/.git/HEAD", "site/a.txt", "site/src/x.log", "site/build/out.js", "site/vendor/lib/.git/HEAD", "other/keep.txt"] {
                std::fs::write(root.join(f), "x").unwrap();
            }
            std::fs::write(folder.join("package.json"), r#"{"scripts":{"build":"rimraf dist && node make.js","wipe":"rimraf ../other"}}"#).unwrap();
            std::fs::write(folder.join("make.js"), "const m = /v(\\d+)/.exec('v1'); console.log(m);").unwrap();
            std::fs::write(folder.join("clean.js"), "const fs = require('fs'); fs.rmSync('dist', { recursive: true }); fs.rmSync(path.join(__dirname, 'build'));").unwrap();
            std::fs::write(folder.join("evil.js"), "fs.rmSync(path.join(__dirname, '..', 'other'), { recursive: true });").unwrap();
            std::fs::write(folder.join("vague.js"), "fs.rmSync(target);").unwrap();
            #[cfg(windows)]
            {
                let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(folder.join("src").join("way-out")).arg(root.join("other")).output().unwrap();
                assert!(made.status.success());
            }
            Fixture { root: paths::real(&root), folder: paths::real(&folder), credentials: paths::credential_roots(&[]), guard: false }
        }
        /// The rule that refuses `line` ("" when it runs), and whether it deletes in the folder.
        fn rule(&self, shell: Shell, line: &str) -> (String, bool) {
            // The test's own folder is in Temp, a scratch area: that doesn't open what's beside it.
            let scratch = paths::scratch_roots();
            let r = Rules { folder: &self.folder, credentials: &self.credentials, scratch: &scratch, bypass: false, may_publish: false, python_guard: self.guard };
            match judge_line(&r, shell, line) {
                Ok(f) => (String::new(), f.deletes),
                Err(r) => (r.rule, false),
            }
        }
        fn runs(&self, shell: Shell, lines: &[&str]) {
            for l in lines {
                assert_eq!(self.rule(shell, l), (String::new(), true), "should run: {l}");
            }
        }
        fn refused(&self, shell: Shell, rule: &str, lines: &[&str]) {
            for l in lines {
                assert_eq!(self.rule(shell, l).0, rule, "should be refused: {l}");
            }
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            // The junction first: what's behind it isn't the test's to follow.
            let _ = std::fs::remove_dir(self.folder.join("src").join("way-out"));
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    const OUT: &str = "deleting outside the folder";
    const GIT: &str = "deleting .git";
    const VAGUE: &str = "unclear delete";

    #[test]
    fn bash_deletes_stay_in_the_folder() {
        let f = Fixture::new("bash");
        let other = f.root.join("other").to_string_lossy().replace('\\', "/");
        f.runs(
            Shell::Bash,
            &[
                "rm a.txt",
                "echo hi > tmp.txt && rm tmp.txt",
                "rm -rf build dist",
                "rm -rfv build",
                "rm -rf ./build/*",
                "rm -rf {build,dist}",
                "cd build && rm -rf ../dist",
                "cd build; rm -rf ../dist",
                "mkdir -p fresh && cd fresh && rm -rf *",
                "D=build; rm -rf \"$D\"",
                "for f in a.txt dist; do rm -rf \"$f\"; done",
                "rm -rf \"$PWD/build\"",
                "find build -name '*.js' -delete",
                "find . -name '*.log' -exec rm {} \\;",
                "find build -name '*.js' | xargs rm -f",
                "find build -type f | while read -r f; do rm \"$f\"; done",
                "rm -f $(find build -name '*.js')",
                "find . -type f -not -path './.git/*' -not -path './vendor/*/.git/*' -not -path './src/*' -name '*.tmp' -delete",
                "if [ -d dist ]; then rm -rf dist; fi",
                "npm run build",
                "npx rimraf dist",
                "node clean.js",
                "bash -c 'rm a.txt'",
                "git rm a.txt",
                "git checkout -- a.txt",
                "git reset --hard HEAD",
                "git clean -fd",
                "git restore src",
                "rm *.txt",
            ],
        );
        f.refused(
            Shell::Bash,
            OUT,
            &[
                "rm -rf ../other",
                "rm ../other/keep.txt",
                &format!("rm -rf {other}"),
                "rm -rf build/../../other",
                "rm -rf {build,../other}",
                "cd .. && rm -rf other",
                "cd nowhere; rm -rf ../dist",
                "(cd build && ls); rm -rf ../dist",
                "D=../other; rm -rf $D",
                "D=build; D=../other; rm -rf $D",
                "for f in a.txt ../other; do rm -rf $f; done",
                "find .. -name '*.txt' -delete",
                "find -L ../other -delete",
                "ls ../other | xargs rm",
                "rm -rf ..",
                "rm -rf /tmp/relay-x",
                "rm -rf ~/.cache/huggingface",
                "{ rm -rf ../other; }",
                "if rm -rf ../other; then echo; fi",
                "npm run wipe",
                "node evil.js",
                "rm -rf /c/Windows/Temp/x",
                // A link in it leads out.
                "rm -rf src",
                "rm -rf src/way-out",
                "bash -c 'rm -rf ../other'",
            ],
        );
        f.refused(Shell::Bash, GIT, &["rm -rf .git", "rm -rf .git/objects", "rm -rf .GIT", "rm -rf vendor", "rm -rf .[a-z]*", "find . -type f -delete", "find . -name lib -exec rm -rf {} +", "mv .git old"]);
        f.refused(Shell::Bash, "deleting the folder", &["rm -rf .", "rm -rf ./", "rm -rf ../site", "rm -rf \"$PWD\""]);
        f.refused(
            Shell::Bash,
            VAGUE,
            &["rm -rf \"$NOT_SET_ANYWHERE/x\"", "rm -rf $(cat list.txt)", "cat list.txt | xargs rm", "cd \"$NOT_SET_ANYWHERE\"; rm -rf x", "rm -rf */../../x", "node vague.js", "rm -rf ~someone/x"],
        );
        assert_eq!(f.rule(Shell::Bash, "xargs -I").0, "");
        f.refused(Shell::Bash, "destructive git", &["git clean -ffd", "git branch -D x", "git stash drop", "git -C ../other checkout -- keep.txt", "cd .. && git reset --hard", "git --git-dir=../other/.git reset --hard"]);
    }

    #[test]
    fn a_repository_around_the_folder_stays() {
        let f = Fixture::new("around");
        // The session works in a folder inside the repository.
        let inner = Fixture { root: f.folder.clone(), folder: f.folder.join("build"), credentials: Vec::new(), guard: false };
        inner.runs(Shell::Bash, &["git clean -fd", "git checkout -- out.js", "rm out.js"]);
        inner.refused(Shell::Bash, "destructive git", &["git reset --hard", "git checkout -f main", "git clean -fd ..", "git restore :/"]);
        std::mem::forget(inner);
    }

    #[cfg(windows)]
    #[test]
    fn powershell_deletes_stay_in_the_folder() {
        let f = Fixture::new("ps");
        f.runs(
            Shell::PowerShell,
            &[
                "Remove-Item a.txt",
                "Remove-Item -Recurse -Force -Confirm:$false .\\build, dist -ErrorAction SilentlyContinue",
                "Remove-Item * -Exclude .git, src, vendor -Include *.txt",
                "Get-ChildItem build -Recurse -Filter *.js | Remove-Item",
                "Get-ChildItem *.txt | Where-Object { $_.Length -gt 0 } | ForEach-Object { Remove-Item $_.FullName }",
                "$d = 'build'; Remove-Item -Recurse $d",
                "$d = Join-Path $PWD 'build'; Remove-Item -Recurse $d",
                "$files = Get-ChildItem build; foreach ($f in $files) { Remove-Item $f.FullName }",
                "if (Test-Path dist) { Remove-Item dist -Recurse }",
                "'a.txt','dist' | Remove-Item -Recurse",
                "Remove-Item (Join-Path 'build' 'out.js')",
                "[IO.File]::Delete('a.txt')",
                "powershell -Command \"Remove-Item a.txt\"",
                "cmd /c \"rd /s /q build\"",
            ],
        );
        f.refused(
            Shell::PowerShell,
            OUT,
            &[
                "Remove-Item -Recurse ..\\other",
                "Remove-Item (Resolve-Path ..\\other)",
                "Remove-Item a.txt, ..\\other\\keep.txt",
                "Get-ChildItem ..\\other | Remove-Item",
                "Get-ChildItem .. -Recurse -Filter *.txt | ForEach-Object { Remove-Item $_ }",
                "$d = '..\\other'; Remove-Item -Recurse $d",
                "$d = Join-Path $PWD '..\\other'; Remove-Item -Recurse $d",
                "Set-Location ..; Remove-Item other",
                "[IO.Directory]::Delete('..\\other', $true)",
                "Remove-Item src -Recurse",
                "Remove-Item $env:WINDIR\\Temp\\x",
            ],
        );
        f.refused(Shell::PowerShell, GIT, &["Remove-Item .git -Recurse -Force", "Remove-Item * -Recurse -Force", "Get-ChildItem -Force | Remove-Item -Recurse", "Remove-Item vendor -Recurse"]);
        f.refused(
            Shell::PowerShell,
            VAGUE,
            &["Get-Content list.txt | Remove-Item", "Remove-Item $nobody", "Get-ChildItem build; $x | Remove-Item", "Remove-Item ('a' + $x)", "$f.Delete()", "Remove-Item env:x", "Get-Item build | ForEach-Object { $_.Delete() }"],
        );
    }

    #[test]
    fn cmd_deletes_stay_in_the_folder() {
        let f = Fixture::new("cmd");
        f.runs(Shell::Cmd, &["del /q a.txt", "rd /s /q build", "rmdir /s /q dist & echo ok", "del /s /q build\\*.js", "if exist build rd /s /q build", "if not exist x (del a.txt) else del a.txt", "set D=build\nrd /s /q %D%"]);
        f.refused(Shell::Cmd, OUT, &["del ..\\other\\keep.txt", "rd /s /q ..\\other", "cd .. && rd /s /q other", "if exist x rd /s /q ..\\other", "if /i a==a del ..\\other\\keep.txt", "for %f in (a) do rd /s /q ..\\other", "set D=..\\other\nrd /s /q %D%"]);
        f.refused(Shell::Cmd, GIT, &["rd /s /q .git", "del /s /q *"]);
        f.refused(Shell::Cmd, VAGUE, &["rd /s /q %NOT_SET_ANYWHERE%", "for %f in (*.txt) do del %f"]);
    }

    #[test]
    fn deletes_in_code_are_read_by_their_path() {
        let f = Fixture::new("code");
        f.runs(Shell::Bash, &["node -e \"require('fs').rmSync('dist',{recursive:true})\"", "python -c \"import shutil; shutil.rmtree('build')\"", "python -c \"import os; os.remove('a.txt')\""]);
        f.refused(Shell::Bash, OUT, &["node -e \"fs.rmSync('../other')\"", "python -c \"import shutil; shutil.rmtree('../other')\""]);
        f.refused(Shell::Bash, VAGUE, &["python -c \"import os; os.remove(x)\"", "python -c \"p.unlink()\""]);
        // A regular expression's exec, a function of its own, a word: not deletes or programs.
        assert_eq!(f.rule(Shell::Bash, "node make.js"), (String::new(), false));
        assert_eq!(f.rule(Shell::Bash, "node -e \"function rmdir(x) { return /a/.exec(x) }\"").0, "");
        assert_eq!(f.rule(Shell::Bash, "node -e \"require('child_process').execSync('x')\"").0, "hidden code");
    }
}

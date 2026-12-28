//! Which commands run without asking in Ask every time and Accept edits:
//! the ones that only look at things in the folder, and the kinds the user
//! chose "Always allow" for in this folder. Anything Relay isn't sure about
//! asks; anything Auto would refuse asks every time.

use super::deletes::{Line, Place};
use super::paths::{self, Zone};
use super::rules::{base_name, parse_line, Cmd, Parsed, Rules};
use super::shell::Shell;

/// Commands that only read, whatever their arguments (their paths are checked).
const LOOK: &[&str] = &[
    "ls", "dir", "pwd", "cat", "type", "head", "tail", "wc", "grep", "egrep", "fgrep", "findstr", "cut", "tr", "echo", "printf", "which", "where", "stat", "file", "tree", "du",
    "df", "basename", "dirname", "realpath", "readlink", "diff", "cmp", "true", "false", "test", "[", "[[", "nl", "column", "whoami", "md5sum", "sha256sum", "get-childitem", "get-content", "select-string",
    "get-item", "test-path", "resolve-path", "measure-object", "select-object", "sort-object", "where-object", "foreach-object", "group-object", "compare-object", "format-table", "format-list",
    "format-wide", "out-string", "out-null", "out-host", "get-location", "write-output", "write-host", "get-date", "get-command", "split-path", "join-path", "convertfrom-json", "convertto-json",
    "convertfrom-csv", "import-csv", "get-filehash", "get-member",
];

/// `git` subcommands that only read (with the flags `git_looks` rules out).
const GIT_LOOK: &[&str] = &["status", "diff", "log", "show", "rev-parse", "ls-files", "ls-tree", "blame", "describe", "shortlog", "cat-file", "rev-list", "name-rev", "merge-base", "diff-tree", "grep"];

fn unsure(w: &str) -> bool {
    w.contains(['$', '%', '`', '…'])
}

/// Every path it names is in the folder.
fn stays<'a>(r: &Rules, at: &Place, mut words: impl Iterator<Item = &'a String>) -> bool {
    words.all(|w| !unsure(w) && at.folders().iter().all(|p| paths::zone(&paths::resolve(p, w), r.folder, r.credentials, r.scratch) == Zone::Folder))
}

fn git_looks(args: &[String]) -> bool {
    let Some(sub) = args.first() else { return false };
    let rest = &args[1..];
    if rest.iter().any(|a| a.starts_with("--output") || a.starts_with("--ext-diff") || a.starts_with("--textconv") || a.starts_with("-O") || a.starts_with("--open-files") || a.starts_with("--filters")) {
        return false;
    }
    let listing = |ok: &[&str]| rest.iter().all(|a| ok.contains(&a.as_str()));
    match sub.as_str() {
        s if GIT_LOOK.contains(&s) => true,
        "branch" => listing(&["-a", "-r", "-v", "-vv", "--list", "--all", "--show-current"]),
        "remote" => listing(&["-v"]),
        "tag" => listing(&["-l", "--list"]),
        "stash" => rest.first().is_some_and(|a| a == "list" || a == "show"),
        "--version" => true,
        _ => false,
    }
}

/// One command that only looks at things in the folder. Follows `cd`.
fn looks(r: &Rules, line: &Line, at: &mut Place, c: &Cmd, subshell: bool) -> bool {
    // PowerShell's other drives (env:, variable:) hold more than files.
    if line.shell == Shell::PowerShell && c.name != "git" && c.args.iter().any(|a| a.contains(':') && !a.starts_with('{')) {
        return false;
    }
    let quiet = |w: &String| matches!(w.to_lowercase().as_str(), "$null" | "nul" | "/dev/null");
    if c.dynamic || !c.writes.iter().all(quiet) || at.lost() || !stays(r, at, c.reads.iter().filter(|w| !quiet(w))) {
        return false;
    }
    // A program of that name from somewhere else isn't the one Relay knows.
    if c.raw.contains(['/', '\\']) {
        return false;
    }
    let words = || c.args.iter().filter(|a| !a.starts_with('-') && !(line.shell == Shell::Cmd && a.starts_with('/')));
    let version = matches!(c.args.as_slice(), [a] if matches!(a.as_str(), "--version" | "-v" | "-V" | "version" | "-version"));
    match c.name.as_str() {
        "" => true,
        "cd" | "set-location" | "chdir" => match c.args.as_slice() {
            [dir] if stays(r, at, std::iter::once(dir)) => {
                at.go(line, dir, subshell);
                true
            }
            _ => false,
        },
        // Not `echo $TOKEN`.
        "echo" | "printf" | "write-output" | "write-host" | "out-null" | "true" | "false" | "which" | "where" | "get-command" | "tr" => c.args.iter().all(|a| !unsure(a) || a.starts_with("$_")),
        // Blocks ({ $_.Length -gt 5 }) are read as commands of their own.
        "where-object" | "foreach-object" | "select-object" | "sort-object" | "group-object" | "measure-object" | "format-table" | "format-list" => c.args.iter().all(|a| a.starts_with('{') || !unsure(a) || a.starts_with("$_")),
        "rg" => !c.args.iter().any(|a| a.starts_with("--pre") || a.starts_with("--hostname-bin") || a == "-z") && stays(r, at, words()),
        "sort" => !c.args.iter().any(|a| a.starts_with("-o") || a.starts_with("--o") || a.starts_with("--compress") || a.to_lowercase().starts_with("/o") || a.starts_with("-T")) && stays(r, at, words()),
        "uniq" => words().count() <= 1 && stays(r, at, words()),
        // Only `sed -n '10,20p'`: other scripts can write and run things.
        "sed" => matches!(c.args.split_first(), Some((n, rest)) if n == "-n" && rest.first().is_some_and(|s| s.chars().all(|x| x.is_ascii_digit() || matches!(x, ',' | 'p' | '$' | ';'))) && stays(r, at, rest[1..].iter()) && !rest.iter().any(|a| a.starts_with('-'))),
        "find" => line.shell == Shell::Bash && !c.args.iter().any(|a| a.starts_with("-exec") || a.starts_with("-ok") || a.starts_with("-delete") || a.starts_with("-fprint") || a.starts_with("-fls")) && stays(r, at, words()),
        "git" => git_looks(&c.args) && stays(r, at, words()) && stays(r, at, std::iter::once(&".".to_string())),
        "node" | "python" | "python3" | "py" | "npm" | "pnpm" | "yarn" | "bun" | "deno" | "cargo" | "rustc" | "go" | "dotnet" | "java" | "tsc" | "pip" | "uv" | "docker" | "gh" => version,
        n if LOOK.contains(&n) => stays(r, at, words()),
        _ => false,
    }
}

/// Reads a line into its commands, when all of it can be followed.
fn parsed(shell: Shell, text: &str) -> Option<Parsed> {
    parse_line(shell, text).ok().filter(|p| !p.cmds.is_empty())
}

/// It only looks at things in the folder (blocking, like `judge_line`).
pub fn read_only(r: &Rules, shell: Shell, text: &str) -> bool {
    // Values shown on their own (`$env:TOKEN; ls`) aren't commands to the parser.
    if shell == Shell::PowerShell && text.to_lowercase().contains("env") {
        return false;
    }
    let Some(p) = parsed(shell, text) else { return false };
    let line = Line { cmds: &p.cmds, vars: &p.vars, shell };
    let mut at = Place::new(r.folder);
    p.members.is_empty() && p.vars.is_empty() && p.cmds.iter().all(|c| looks(r, &line, &mut at, c, p.subshell))
}

/// What "Always allow" would cover for a line: the kinds of its commands that
/// aren't plain looking ("npm test", "git commit"). None when it can't be
/// said in a few words (code on the line, variables, files written).
pub fn kinds(r: &Rules, shell: Shell, text: &str) -> Option<Vec<String>> {
    let p = parsed(shell, text)?;
    if !p.members.is_empty() || !p.vars.is_empty() {
        return None;
    }
    let line = Line { cmds: &p.cmds, vars: &p.vars, shell };
    let mut at = Place::new(r.folder);
    let mut out: Vec<String> = Vec::new();
    for c in &p.cmds {
        if looks(r, &line, &mut at, c, p.subshell) {
            continue;
        }
        if !c.writes.is_empty() || !c.reads.is_empty() {
            return None;
        }
        let k = kind(c)?;
        if !out.contains(&k) {
            out.push(k);
        }
    }
    (1..=3).contains(&out.len()).then_some(out)
}

/// The kind of one command: its name, and what makes it that command.
fn kind(c: &Cmd) -> Option<String> {
    if c.dynamic || c.name.is_empty() {
        return None;
    }
    let raw = c.raw.trim_matches(['"', '\'']);
    let name = if raw.contains(['/', '\\']) { raw.to_string() } else { c.name.clone() };
    let word = |i: usize| c.args.get(i).filter(|a| !a.starts_with(['-', '/']) && !unsure(a) && a.len() <= 80 && !a.contains(['\n', '"'])).cloned();
    match base_name(raw).as_str() {
        // What they run is on the line, or somebody else's.
        "sudo" | "env" | "xargs" | "nohup" | "time" | "timeout" | "nice" | "call" | "start" | "start-process" | "saps" | "eval" | "source" | "." | "invoke-expression" | "iex" | "cmd" | "powershell" | "pwsh" | "wsl"
        | "invoke-command" | "find" | "awk" | "perl" | "exec" | "command" | "builtin" => None,
        "git" | "npm" | "pnpm" | "yarn" | "bun" | "cargo" | "go" | "dotnet" | "docker" | "gh" | "pip" | "pip3" | "uv" | "poetry" | "npx" | "bunx" | "conda" | "make" | "gradle" | "gradlew" | "mvn" | "just" | "flutter" => {
            if c.args.is_empty() {
                return Some(name);
            }
            let sub = word(0)?;
            // npm run build, docker compose up, uv pip install
            if matches!(sub.as_str(), "run" | "run-script" | "exec" | "x" | "dlx" | "compose" | "pip" | "tool" | "pr" | "issue" | "repo") {
                return Some(format!("{name} {sub} {}", word(1)?));
            }
            Some(format!("{name} {sub}"))
        }
        "python" | "python3" | "py" | "node" | "deno" | "tsx" | "ts-node" | "ruby" | "php" | "bash" | "sh" => match c.args.first().map(String::as_str) {
            Some("-m") => Some(format!("{name} -m {}", word(1)?)),
            _ => Some(format!("{name} {}", word(0)?)),
        },
        _ => Some(name),
    }
}

/// The folder's allowed kinds cover all of it.
pub fn covered(kinds: &[String], allowed: &[String]) -> bool {
    !kinds.is_empty() && kinds.iter().all(|k| allowed.iter().any(|a| a.eq_ignore_ascii_case(k)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn with(f: impl Fn(&Rules)) {
        let folder: PathBuf = std::env::temp_dir().join(format!("relay-approve-{}-{:?}", std::process::id(), std::thread::current().id()));
        std::fs::create_dir_all(folder.join("src")).unwrap();
        let folder = paths::real(&folder);
        let creds = paths::credential_roots(&[]);
        f(&Rules { folder: &folder, credentials: &creds, scratch: &[], bypass: false, may_publish: false, python_guard: false });
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn looking_runs_and_the_rest_asks() {
        with(|r| {
            for l in ["git status", "ls -la", "cat README.md | head -5", "git status --short; ls", "cd src && ls", "git diff HEAD~1 -- src", "grep -rn todo src 2>/dev/null", "find . -name '*.js'", "node --version", "sed -n '1,20p' a.txt", "git log --oneline | head -3", "wc -l < a.txt"] {
                assert!(read_only(r, Shell::Bash, l), "looks: {l}");
            }
            for l in [
                "npm test", "cat ../x", "cat ~/.ssh/id_rsa", "ls > out.txt", "cd .. && ls", "echo $(rm x)", "find . -delete", "find . -exec rm {} \\;", "git branch new", "git diff --output=x", "sort -o a b", "sed -i s/a/b/ x", "sed -n 'w x' a",
                "cat $X", "node -e 1", "PATH=. git status", "./ls", "git -C .. status", "uniq a b", "cat a && rm a", "echo hi | sh", "rg --pre sh x", "ls & del x", "echo $GITHUB_TOKEN", "env", "printenv",
            ] {
                assert!(!read_only(r, Shell::Bash, l), "asks: {l}");
            }
            for l in ["type README.md", "dir /b src"] {
                assert!(read_only(r, Shell::Cmd, l), "looks: {l}");
            }
        });
    }

    #[cfg(windows)]
    #[test]
    fn powershell_looking() {
        with(|r| {
            for l in ["Get-ChildItem -Recurse -Filter *.js | ForEach-Object { $_.Name }", "Get-Content README.md | Select-Object -First 5", "gci | ? { $_.Length -gt 5 } | sort Length", "git status"] {
                assert!(read_only(r, Shell::PowerShell, l), "looks: {l}");
            }
            for l in ["Get-Content ..\\x", "gci | % { Remove-Item $_ }", "Get-Content a | Set-Content b", "[IO.File]::ReadAllText('a')", "$x = 1; ls", "gci > a.txt", "gci | % { $_.Delete() }", "ls | % { & $_ }", "$env:TOKEN; ls", "Get-ChildItem env:", "gci variable:", "Write-Output $token"] {
                assert!(!read_only(r, Shell::PowerShell, l), "asks: {l}");
            }
        });
    }

    #[test]
    fn always_allow_names_the_kind() {
        with(|r| {
            let k = |l: &str| kinds(r, Shell::Bash, l).map(|k| k.join(" + "));
            for (l, want) in [
                ("npm test -- --watch", Some("npm test")),
                ("npm run build && npm test", Some("npm run build + npm test")),
                ("cd src && git commit -m 'x y'", Some("git commit")),
                ("python tools/make.py --fast", Some("python tools/make.py")),
                ("python -m pytest -q", Some("python -m pytest")),
                ("./gradlew build", Some("./gradlew build")),
                ("tsc --noEmit | head", Some("tsc")),
                ("python -c 'print(1)'", None),
                ("bash -c 'npm test'", None),
                ("npm test > out.txt", None),
                ("sudo npm test", None),
                ("X=1 npm test", None),
                ("npm --prefix .. test", None),
                ("git status", None),
            ] {
                assert_eq!(k(l).as_deref(), want, "{l}");
            }
            let allowed = vec!["npm test".to_string()];
            assert!(covered(&["NPM test".into()], &allowed));
            assert!(!covered(&["npm test".into(), "npm publish".into()], &allowed) && !covered(&[], &allowed));
        });
    }
}

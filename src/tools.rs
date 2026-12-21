//! The two tools Claude can call: a shell and a file editor.

use std::{
    env, fs,
    io::{self, Write},
    path::{Component, Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use serde::Deserialize;
use tokio::{io::AsyncReadExt, process::Command, time::timeout};

use crate::{DIM, RESET, clean, config};

/// Asks the user to approve an action. `always_ask` ignores an earlier "always" answer.
pub type Approve<'a> = dyn FnMut(&str, bool) -> bool + 'a;

const DECLINED: &str = "The user declined this action. Ask what they want instead.";
const MAX_OUTPUT: usize = 30_000;
const MAX_VIEW: usize = 100_000;
const BASH_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Deserialize)]
pub struct BashInput {
    command: Option<String>,
}

#[derive(Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum EditInput {
    View {
        path: String,
        view_range: Option<(usize, i64)>,
    },
    Create {
        path: String,
        file_text: String,
    },
    StrReplace {
        path: String,
        old_str: String,
        new_str: Option<String>,
    },
    Insert {
        path: String,
        insert_line: usize,
        insert_text: String,
    },
}

// shortcut: each command gets a fresh shell, so `cd` and `export` do not carry over; keep one
// bash process alive if that becomes a problem.
pub async fn bash(root: &Path, input: BashInput, approve: &mut Approve<'_>) -> Result<String, String> {
    let Some(command) = input.command else {
        return Ok("Each command already runs in a fresh shell.".into());
    };
    if !approve(&format!("run: {command}"), false) {
        return Err(DECLINED.into());
    }
    run_bash(root, &command, BASH_TIMEOUT).await
}

/// Finds bash. A plain `bash` on Windows can start WSL, which sees other files, so look for Git Bash.
fn bash_path() -> Result<PathBuf, String> {
    if !cfg!(windows) {
        return Ok("bash".into());
    }
    let path = env::var_os("PATH").unwrap_or_default();
    // Git puts its `cmd` folder on the PATH, and `bin` is next to it.
    let on_path = env::split_paths(&path)
        .filter(|dir| dir.join("git.exe").exists())
        .map(|dir| dir.join(".."));
    let usual = env::var_os("ProgramFiles").map(|dir| Path::new(&dir).join("Git"));
    on_path
        .chain(usual)
        .map(|git| git.join("bin").join("bash.exe"))
        .find(|bash| bash.exists())
        .ok_or_else(|| "no Git Bash found: the user must install Git for Windows from https://git-scm.com".into())
}

// shortcut: outside Windows, a timeout kills bash but not processes it left in the background; use a process group
// if long-running servers become common.
async fn run_bash(root: &Path, command: &str, limit: Duration) -> Result<String, String> {
    let mut child = Command::new(bash_path()?)
        .arg("-c")
        .arg(format!("exec 2>&1\n{command}"))
        .current_dir(root)
        // Commands written by the model have no need for the user's API credentials.
        .env_remove("ANTHROPIC_API_KEY")
        .env_remove("ANTHROPIC_AUTH_TOKEN")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("cannot start bash: {e}"))?;
    let mut pipe = child.stdout.take().expect("stdout is piped");

    let (mut out, mut cut) = (Vec::new(), false);
    let finished = timeout(limit, async {
        // Keep only the end of the output, so a noisy command cannot fill memory.
        while pipe.read_buf(&mut out).await? > 0 {
            if out.len() > 2 * MAX_OUTPUT {
                out.drain(..out.len() - MAX_OUTPUT);
                cut = true;
            }
        }
        child.wait().await
    })
    .await;

    // On Windows, Git's bash.exe only starts the real shell, so end everything under it.
    if finished.is_err()
        && cfg!(windows)
        && let Some(pid) = child.id()
    {
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid.to_string()])
            .output()
            .await;
    }

    if out.len() > MAX_OUTPUT {
        out.drain(..out.len() - MAX_OUTPUT);
        cut = true;
    }
    let mut text = String::from_utf8_lossy(&out).into_owned();
    if cut {
        text.insert_str(0, "[earlier output cut]\n");
    }
    match finished {
        Err(_) => Err(format!("{text}\n[killed after {}s]", limit.as_secs())),
        Ok(Err(e)) => Err(format!("{text}\n[error: {e}]")),
        Ok(Ok(status)) if status.success() && text.is_empty() => Ok("[no output]".into()),
        Ok(Ok(status)) if status.success() => Ok(text),
        Ok(Ok(status)) => Err(format!("{text}\n[{status}]")),
    }
}

pub fn edit(root: &Path, input: EditInput, approve: &mut Approve<'_>) -> Result<String, String> {
    match input {
        EditInput::View { path, view_range } => {
            let file = resolve(root, &path)?;
            println!("{DIM}read {}{RESET}", clean(&shown(&file)));
            view(&file, view_range)
        }
        EditInput::Create { path, file_text } => {
            let file = resolve(root, &path)?;
            let exists = file.exists();
            let verb = if exists { "OVERWRITE" } else { "create" };
            let preview = marked('+', &file_text);
            // Replacing a whole file can lose work, so "always" does not cover it.
            if !approve(&format!("{verb} {}\n{preview}", shown(&file)), exists) {
                return Err(DECLINED.into());
            }
            if let Some(dir) = file.parent() {
                fs::create_dir_all(dir).map_err(err)?;
            }
            // If the file appeared while the user was deciding, `create_new` fails and keeps it.
            let open = if exists { fs::File::create } else { fs::File::create_new };
            open(&file)
                .and_then(|mut file| file.write_all(file_text.as_bytes()))
                .map_err(err)?;
            Ok(format!("Wrote {}", shown(&file)))
        }
        EditInput::StrReplace { path, old_str, new_str } => {
            let file = resolve(root, &path)?;
            let new_str = new_str.unwrap_or_default();
            let old = fs::read_to_string(&file).map_err(err)?;
            let new = replace_once(&old, &old_str, &new_str)?;
            let diff = marked('-', &old_str) + &marked('+', &new_str);
            save_edit(&file, &old, &new, &diff, approve)
        }
        EditInput::Insert {
            path,
            insert_line,
            insert_text,
        } => {
            let file = resolve(root, &path)?;
            let old = fs::read_to_string(&file).map_err(err)?;
            let new = insert_after(&old, insert_line, &insert_text)?;
            let diff = format!("after line {insert_line}\n{}", marked('+', &insert_text));
            save_edit(&file, &old, &new, &diff, approve)
        }
    }
}

fn save_edit(file: &Path, old: &str, new: &str, diff: &str, approve: &mut Approve<'_>) -> Result<String, String> {
    if !approve(&format!("edit {}\n{diff}", shown(file)), false) {
        return Err(DECLINED.into());
    }
    if fs::read_to_string(file).map_err(err)? != old {
        return Err("the file changed while the user was deciding; view it again".into());
    }
    fs::write(file, new).map_err(err)?;
    Ok(format!("Edited {}", shown(file)))
}

fn err(e: io::Error) -> String {
    e.to_string()
}

/// Windows adds `\\?\` to real paths, which few programs accept.
fn shown(path: &Path) -> String {
    path.display().to_string().trim_start_matches(r"\\?\").to_owned()
}

fn marked(sign: char, text: &str) -> String {
    text.lines().map(|line| format!("{sign} {line}\n")).collect()
}

/// Turns a path from the model into a real path, and refuses any that leaves `root`.
fn resolve(root: &Path, path: &str) -> Result<PathBuf, String> {
    let mut existing = root.join(path);
    let root = &root.canonicalize().map_err(err)?;
    let mut missing = Vec::new();
    let mut full = loop {
        match existing.canonicalize() {
            Ok(real) => break real,
            // A dangling symlink also reports NotFound, but writing to it would follow the link.
            Err(e) if e.kind() == io::ErrorKind::NotFound && !existing.is_symlink() => {
                match existing.components().next_back() {
                    Some(Component::Normal(name)) => missing.push(name.to_owned()),
                    _ => return Err(format!("invalid path: {path}")),
                }
                existing.pop();
            }
            Err(e) => return Err(format!("{path}: {e}")),
        }
    };
    full.extend(missing.iter().rev());
    if full
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case(config::FILE_NAME))
    {
        return Err("that file holds the user's API key".into());
    }
    if full.starts_with(root) {
        Ok(full)
    } else {
        Err(format!("{path} is outside the project folder {}", shown(root)))
    }
}

fn view(path: &Path, range: Option<(usize, i64)>) -> Result<String, String> {
    if path.is_dir() {
        let mut names = Vec::new();
        for entry in fs::read_dir(path).map_err(err)? {
            let entry = entry.map_err(err)?;
            let slash = if entry.path().is_dir() { "/" } else { "" };
            names.push(format!("{}{slash}", entry.file_name().to_string_lossy()));
        }
        names.sort();
        return Ok(if names.is_empty() {
            "[empty folder]".into()
        } else {
            names.join("\n")
        });
    }
    let text = fs::read_to_string(path).map_err(err)?;
    // The end of the range is inclusive, and -1 means the end of the file.
    let (start, end) = range.unwrap_or((1, -1));
    let end = usize::try_from(end).unwrap_or(usize::MAX);
    let mut out = String::new();
    for (i, line) in text
        .lines()
        .enumerate()
        .skip(start.saturating_sub(1))
        .take_while(|(i, _)| *i < end)
    {
        if out.len() + line.len() > MAX_VIEW {
            out += &format!("[cut at line {}; use view_range, or bash for very long lines]", i + 1);
            break;
        }
        out += &format!("{}\t{line}\n", i + 1);
    }
    Ok(if out.is_empty() { "[no lines]".into() } else { out })
}

/// Gives `new` the line breaks of the file it goes into. Claude sees and writes plain `\n`.
fn match_breaks(file: &str, new: &str) -> String {
    let new = new.replace("\r\n", "\n");
    if file.contains("\r\n") {
        new.replace('\n', "\r\n")
    } else {
        new
    }
}

fn replace_once(text: &str, old: &str, new: &str) -> Result<String, String> {
    let (old, new) = (&*match_breaks(text, old), &*match_breaks(text, new));
    if old.is_empty() {
        return Err("old_str is empty".into());
    }
    match text.matches(old).count() {
        1 => Ok(text.replacen(old, new, 1)),
        0 => Err("old_str was not found".into()),
        n => Err(format!(
            "old_str matches {n} places; add surrounding lines to make it unique"
        )),
    }
}

fn insert_after(text: &str, line: usize, new: &str) -> Result<String, String> {
    let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
    if line > lines.len() {
        return Err(format!("insert_line {line} is past the end ({} lines)", lines.len()));
    }
    let mut new = match_breaks(text, new);
    let line_break = match_breaks(text, "\n");
    if line < lines.len() && !new.ends_with('\n') {
        new.push_str(&line_break);
    }
    // The last line of a file may have no line break.
    if line > 0 && !lines[line - 1].ends_with('\n') {
        new.insert_str(0, &line_break);
    }
    lines.insert(line, &new);
    Ok(lines.concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tinycode-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("root")).unwrap();
        dir.canonicalize().unwrap()
    }

    #[test]
    fn hides_the_windows_path_prefix() {
        assert_eq!(shown(Path::new(r"\\?\C:\a\b")), r"C:\a\b");
        assert_eq!(shown(Path::new("/a/b")), "/a/b");
    }

    #[cfg(unix)]
    #[test]
    fn paths_stay_inside_the_root() {
        let dir = temp("paths");
        let root = dir.join("root");
        fs::write(dir.join("secret"), "x").unwrap();
        fs::write(root.join("a"), "x").unwrap();
        std::os::unix::fs::symlink(dir.join("secret"), root.join("link")).unwrap();
        std::os::unix::fs::symlink(dir.join("new"), root.join("dangling")).unwrap();
        std::os::unix::fs::symlink(&dir, root.join("up")).unwrap();

        assert_eq!(resolve(&root, "a").unwrap(), root.join("a"));
        assert_eq!(resolve(&root, ".").unwrap(), root);
        assert_eq!(resolve(&root, "x/y.rs").unwrap(), root.join("x/y.rs"));
        assert_eq!(
            resolve(&root, root.join("b").to_str().unwrap()).unwrap(),
            root.join("b")
        );
        for bad in [
            "../secret",
            "/etc/passwd",
            "link",
            "dangling",
            "up/new",
            "x/../../secret",
            "../root2",
            ".tinycode.conf",
        ] {
            assert!(resolve(&root, bad).is_err(), "{bad} was allowed");
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn edits_need_exactly_one_match() {
        assert_eq!(replace_once("a b c", "b", "x").unwrap(), "a x c");
        assert!(replace_once("a b b", "b", "x").is_err());
        assert!(replace_once("a", "z", "x").is_err());
        assert!(replace_once("a", "", "x").is_err());
    }

    #[test]
    fn inserts_keep_line_breaks() {
        assert_eq!(insert_after("a\nb\n", 0, "x").unwrap(), "x\na\nb\n");
        assert_eq!(insert_after("a\nb\n", 1, "x\n").unwrap(), "a\nx\nb\n");
        assert_eq!(insert_after("a\nb", 2, "x").unwrap(), "a\nb\nx");
        assert_eq!(insert_after("", 0, "x").unwrap(), "x");
        assert!(insert_after("a\n", 2, "x").is_err());
        // Files with Windows line breaks keep them.
        assert_eq!(insert_after("a\r\nb", 2, "x\ny").unwrap(), "a\r\nb\r\nx\r\ny");
        assert_eq!(replace_once("a\r\nb\r\nc", "a\nb", "x\ny").unwrap(), "x\r\ny\r\nc");
    }

    #[test]
    fn views_a_range() {
        let dir = temp("view");
        fs::write(dir.join("f"), "a\nb\nc\n").unwrap();
        assert_eq!(view(&dir.join("f"), Some((2, -1))).unwrap(), "2\tb\n3\tc\n");
        assert_eq!(view(&dir.join("f"), Some((1, 2))).unwrap(), "1\ta\n2\tb\n");
        assert_eq!(view(&dir, None).unwrap(), "f\nroot/");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn declined_or_overwriting_writes_ask() {
        let dir = temp("ask");
        let create = |text: &str| EditInput::Create {
            path: "f".into(),
            file_text: text.into(),
        };
        assert!(edit(&dir, create("1"), &mut |_, _| false).is_err());
        assert!(!dir.join("f").exists());
        edit(&dir, create("1"), &mut |_, always_ask| !always_ask).unwrap();
        // This approver says yes only when "always" would do, and an overwrite must not accept that.
        assert!(edit(&dir, create("2"), &mut |_, always_ask| !always_ask).is_err());
        assert_eq!(fs::read_to_string(dir.join("f")).unwrap(), "1");

        // The user saves the file while the question is open.
        let replace = EditInput::StrReplace {
            path: "f".into(),
            old_str: "1".into(),
            new_str: Some("2".into()),
        };
        let save = |text: &str, file: &str| fs::write(dir.join(file), text).is_ok();
        assert!(edit(&dir, replace, &mut |_, _| save("1 mine", "f")).is_err());
        assert_eq!(fs::read_to_string(dir.join("f")).unwrap(), "1 mine");
        let create = EditInput::Create {
            path: "g".into(),
            file_text: "2".into(),
        };
        assert!(edit(&dir, create, &mut |_, _| save("mine", "g")).is_err());
        assert_eq!(fs::read_to_string(dir.join("g")).unwrap(), "mine");
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn bash_reports_output_errors_and_limits() {
        let root = std::env::temp_dir();
        let limit = Duration::from_secs(10);
        assert_eq!(run_bash(&root, "echo a; echo b >&2", limit).await.unwrap(), "a\nb\n");
        assert!(
            run_bash(&root, "echo no; exit 3", limit)
                .await
                .unwrap_err()
                .contains("exit status: 3")
        );
        let long = run_bash(&root, "seq 1 100000", limit).await.unwrap();
        assert!(long.starts_with("[earlier output cut]") && long.ends_with("100000\n"));
        assert!(long.len() < MAX_OUTPUT + 100);
        let slow = run_bash(&root, "echo hi; sleep 5", Duration::from_millis(500))
            .await
            .unwrap_err();
        assert!(slow.contains("hi") && slow.contains("killed"));
    }
}

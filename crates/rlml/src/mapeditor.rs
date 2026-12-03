//! `rlml mapeditor GAME [MAP] [--editor EDITOR]` (RLML-kartografi.md K11,
//! step 8a): the editor is `--editor`, then `RLML_MAPEDITOR`, then
//! `kartografi`. A text editor edits one map as `git commit` edits its
//! message: the map's block goes to a temporary file, the editor opens it,
//! and the block that comes back is checked with the whole game and put in
//! place of the old one, so the rest of the file stays as it was.

use std::io::{BufRead, IsTerminal, Write};
use std::path::Path;
use std::process::ExitCode;

use rlml_core::carto;
use rlml_core::load::{Files, Root};

/// Which editor `mapeditor` opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Editor {
    /// Kartografi in the browser (step 8b).
    Kartografi,
    /// Kartografi in the terminal (step 12).
    KartografiTerm,
    /// A text editor's command and its arguments.
    Text(Vec<String>),
}

/// The editor from `--editor` or `RLML_MAPEDITOR`; `text` is `$VISUAL`,
/// `$EDITOR` or `vi`, and any other word is a command.
pub fn choose(flag: Option<&str>, env: impl Fn(&str) -> Option<String>) -> Result<Editor, String> {
    let set = |v: Option<String>| v.filter(|s| !s.trim().is_empty());
    let name = flag
        .map(String::from)
        .or_else(|| set(env("RLML_MAPEDITOR")))
        .unwrap_or_else(|| "kartografi".into());
    Ok(match name.trim() {
        "kartografi" => Editor::Kartografi,
        "kartografi-term" => Editor::KartografiTerm,
        "text" => {
            let cmd = set(env("VISUAL"))
                .or_else(|| set(env("EDITOR")))
                .unwrap_or_else(|| "vi".into());
            Editor::Text(split(&cmd)?)
        }
        other => Editor::Text(split(other)?),
    })
}

/// A command split into words as a shell does: spaces separate, quotes
/// group and a backslash takes the next character as it is.
pub fn split(cmd: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut has = false;
    let mut quote: Option<char> = None;
    let mut chars = cmd.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('"'), '\\') | (None, '\\') => {
                if let Some(n) = chars.next() {
                    word.push(n);
                }
            }
            (Some(_), c) => word.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                has = true;
            }
            (None, c) if c.is_whitespace() => {
                if has || !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                    has = false;
                }
            }
            (None, c) => word.push(c),
        }
    }
    if quote.is_some() {
        return Err(format!("the editor command `{cmd}` has an unclosed quote"));
    }
    if has || !word.is_empty() {
        out.push(word);
    }
    if out.is_empty() {
        return Err("the editor command is empty".into());
    }
    Ok(out)
}

/// The game's files with one file read from memory: a check sees the map
/// as edited before it is written.
struct Overlay<'a> {
    inner: &'a dyn Files,
    path: String,
    text: String,
}

impl Files for Overlay<'_> {
    fn read(&self, root: Root, path: &str) -> Option<String> {
        if root == Root::Game && path == self.path {
            return Some(self.text.clone());
        }
        self.inner.read(root, path)
    }

    fn list(&self, root: Root, dir: &str) -> Option<Vec<String>> {
        let mut out = self.inner.list(root, dir);
        // a new file is listed in its folder, for wildcard includes
        if root == Root::Game {
            let (parent, name) = self
                .path
                .rsplit_once('/')
                .unwrap_or(("", self.path.as_str()));
            if parent == dir.trim_end_matches('/') {
                let list = out.get_or_insert_with(Vec::new);
                if !list.iter().any(|n| n == name) {
                    list.push(name.to_string());
                }
            }
        }
        out
    }
}

/// What to do with a map whose check failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    Edit,
    Discard,
    Save,
}

fn ask(question: &str) -> Option<String> {
    if !std::io::stdin().is_terminal() {
        return None;
    }
    print!("{question}");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    std::io::stdin().lock().read_line(&mut answer).ok()?;
    Some(answer.trim().to_string())
}

/// Runs `mapeditor` with a text editor on the game in `root`.
pub fn run(
    files: &dyn Files,
    root: &Path,
    main: &str,
    map: Option<&str>,
    new: Option<NewMap>,
    editor: Editor,
) -> ExitCode {
    let cmd = match editor {
        Editor::Kartografi => {
            eprintln!(
                "the editor `kartografi` is not here yet (RLML-kartografi.md step 8b); \
                 --editor text edits one map in a text editor"
            );
            return ExitCode::from(2);
        }
        Editor::KartografiTerm => {
            eprintln!(
                "the editor `kartografi-term` is not here yet (RLML-kartografi.md step 12); \
                 --editor text edits one map in a text editor"
            );
            return ExitCode::from(2);
        }
        Editor::Text(cmd) => cmd,
    };
    if let Some(new) = new {
        if map.is_some() {
            eprintln!("--new makes a map; give either MAP or --new NAME");
            return ExitCode::from(2);
        }
        return create(files, root, main, &new, &cmd);
    }
    let (maps, report) = carto::project(files, main);
    if report.has_errors() {
        for d in report.errors() {
            eprintln!("{d}");
        }
        eprintln!("the game has load errors; fix them first, or edit the file itself");
        return ExitCode::FAILURE;
    }
    let editable: Vec<&carto::MapEntry> = maps.iter().filter(|m| m.kind != "generated").collect();
    let entry = match map {
        Some(name) => {
            let found: Vec<&carto::MapEntry> = maps
                .iter()
                .filter(|m| m.name == name || m.name.rsplit('.').next() == Some(name))
                .collect();
            match found.as_slice() {
                [m] if m.kind == "generated" => {
                    eprintln!(
                        "`{}` is generated by a generator in {}; edit the generator instead",
                        m.name, m.file
                    );
                    return ExitCode::FAILURE;
                }
                [m] => *m,
                [] => {
                    eprintln!("the game has no map `{name}`; its maps:");
                    for m in &editable {
                        eprintln!("  {}", m.name);
                    }
                    return ExitCode::FAILURE;
                }
                many => {
                    eprintln!("`{name}` is more than one map; give the full name:");
                    for m in many {
                        eprintln!("  {}", m.name);
                    }
                    return ExitCode::FAILURE;
                }
            }
        }
        None => {
            if editable.is_empty() {
                eprintln!("the game has no maps to edit");
                return ExitCode::FAILURE;
            }
            for (i, m) in editable.iter().enumerate() {
                println!(
                    "{:>3}  {:<24} {}x{}  {}:{}",
                    i + 1,
                    m.name,
                    m.width,
                    m.height,
                    m.file,
                    m.first
                );
            }
            let Some(answer) = ask("map number: ") else {
                eprintln!("give the map: rlml mapeditor GAME MAP --editor text");
                return ExitCode::from(2);
            };
            match answer.parse::<usize>() {
                Ok(n) if (1..=editable.len()).contains(&n) => editable[n - 1],
                _ => {
                    eprintln!("no map number `{answer}`");
                    return ExitCode::from(2);
                }
            }
        }
    };
    edit(files, root, main, entry, &cmd)
}

/// One map to edit: an existing block, or a new map for the end of a file.
struct Target {
    /// The game file, relative to the game's folder.
    file: String,
    name: String,
    /// The file's text when the editor opens; empty for a new file.
    src: String,
    /// Whether the file was there when the editor opened.
    existed: bool,
    /// The block the editor opens with.
    text: String,
    new: bool,
}

impl Target {
    /// The file's text with the edited block in it.
    fn compose(&self, edited: &str) -> Result<String, String> {
        if self.new {
            carto::add_map(&self.file, &self.src, &self.name, edited)
        } else {
            carto::patch_map(&self.file, &self.src, &self.name, edited)
        }
    }
}

fn edit(
    files: &dyn Files,
    root: &Path,
    main: &str,
    entry: &carto::MapEntry,
    cmd: &[String],
) -> ExitCode {
    let path = root.join(&entry.file);
    let Ok(src) = std::fs::read_to_string(&path) else {
        eprintln!("{}: cannot read", path.display());
        return ExitCode::FAILURE;
    };
    let text = match carto::map_text(&entry.file, &src, &entry.name) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let t = Target {
        file: entry.file.clone(),
        name: entry.name.clone(),
        src,
        existed: true,
        text,
        new: false,
    };
    session(files, root, main, &t, cmd)
}

/// A new map: `--new NAME [--size WxH] [--file PATH]`.
pub struct NewMap {
    pub name: String,
    pub size: (usize, usize),
    pub file: Option<String>,
}

fn create(files: &dyn Files, root: &Path, main: &str, new: &NewMap, cmd: &[String]) -> ExitCode {
    let name = new.name.as_str();
    if !rlml_core::names::is_name(name) {
        eprintln!(
            "`{name}` is not a name: upper-case parts joined with dots, such as CELLAR (D 2.1)"
        );
        return ExitCode::from(2);
    }
    let (m, report) = rlml_core::check_game(files, main);
    if report.has_errors() {
        for d in report.errors() {
            eprintln!("{d}");
        }
        eprintln!("the game has load errors; fix them first, or edit the file itself");
        return ExitCode::FAILURE;
    }
    if let Some(d) = m.defs.get(name) {
        eprintln!("`{name}` is already a {} in {}:{}", d.kind, d.file, d.line);
        return ExitCode::FAILURE;
    }
    let file = new.file.clone().unwrap_or_else(|| {
        let base = name.rsplit('.').next().unwrap_or(name).to_lowercase();
        format!("maps/{base}.rlml")
    });
    if file.starts_with('/') || file.split('/').any(|p| p == "..") {
        eprintln!("--file takes a path in the game's folder, not `{file}`");
        return ExitCode::from(2);
    }
    let path = root.join(&file);
    let (src, existed) = match std::fs::read_to_string(&path) {
        Ok(s) => (s, true),
        Err(_) if !path.exists() => (String::new(), false),
        Err(e) => {
            eprintln!("{}: {e}", path.display());
            return ExitCode::FAILURE;
        }
    };
    let (wall, floor) = carto::wall_and_floor(&m);
    let text = carto::new_map(name, new.size.0, new.size.1, &wall, &floor);
    let t = Target {
        file,
        name: name.to_string(),
        src,
        existed,
        text,
        new: true,
    };
    // the game must load the file: with the bare template in it, the map
    // has to be among the game's maps
    let Ok(out) = t.compose(&t.text) else {
        eprintln!("{}: cannot add the map", t.file);
        return ExitCode::FAILURE;
    };
    let overlay = Overlay {
        inner: files,
        path: t.file.clone(),
        text: out,
    };
    let (maps, _) = carto::project(&overlay, main);
    if !maps.iter().any(|e| e.name == name) {
        let dir = t.file.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
        let hint = if dir.is_empty() {
            format!("include {}", t.file)
        } else {
            format!("include {dir}/*")
        };
        eprintln!(
            "the game does not load {}: add `{hint}` to {main}, or give --file a file it loads",
            t.file
        );
        return ExitCode::FAILURE;
    }
    session(files, root, main, &t, cmd)
}

fn session(files: &dyn Files, root: &Path, main: &str, t: &Target, cmd: &[String]) -> ExitCode {
    let path = root.join(&t.file);
    let dir = std::env::temp_dir().join(format!("rlml-mapeditor-{}", std::process::id()));
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("{}: {e}", dir.display());
        return ExitCode::FAILURE;
    }
    let tmp = dir.join(format!("{}.rlml.md", t.name));
    if let Err(e) = std::fs::write(&tmp, &t.text) {
        eprintln!("{}: {e}", tmp.display());
        return ExitCode::FAILURE;
    }
    let keep = |why: &str| {
        eprintln!("{why}; the edited map is kept in {}", tmp.display());
        ExitCode::FAILURE
    };
    loop {
        let status = std::process::Command::new(&cmd[0])
            .args(&cmd[1..])
            .arg(&tmp)
            .status();
        match status {
            Ok(s) if s.success() => {}
            Ok(s) => return keep(&format!("the editor ended with {s}; nothing was written")),
            Err(e) => {
                let _ = std::fs::remove_dir_all(&dir);
                eprintln!("cannot run the editor `{}`: {e}", cmd.join(" "));
                return ExitCode::FAILURE;
            }
        }
        let Ok(edited) = std::fs::read_to_string(&tmp) else {
            return keep("the edited map cannot be read");
        };
        // an unchanged new map is still made: the template was asked for
        if edited == t.text && !t.new {
            let _ = std::fs::remove_dir_all(&dir);
            println!("{}: no change", t.name);
            return ExitCode::SUCCESS;
        }
        // the edited block in its file, checked with the whole game
        let checked = t.compose(&edited).and_then(|out| {
            let overlay = Overlay {
                inner: files,
                path: t.file.clone(),
                text: out.clone(),
            };
            let (_, report) = rlml_core::check_game(&overlay, main);
            let errors: Vec<String> = report.errors().map(|d| d.to_string()).collect();
            if errors.is_empty() {
                Ok(out)
            } else {
                Err(errors.join("\n"))
            }
        });
        let out = match checked {
            Ok(out) => out,
            Err(e) => {
                eprintln!("{e}");
                let answer = match ask("[e]dit again, [d]iscard or [s]ave anyway? ") {
                    None => Answer::Discard,
                    Some(a) => match a.as_str() {
                        "e" | "E" | "m" | "M" => Answer::Edit,
                        "s" | "S" | "t" | "T" => Answer::Save,
                        _ => Answer::Discard,
                    },
                };
                match answer {
                    Answer::Edit => continue,
                    Answer::Discard => return keep("the map has errors; nothing was written"),
                    Answer::Save => match t.compose(&edited) {
                        Ok(out) => out,
                        // a block that does not even read as one map is
                        // never written
                        Err(e) => {
                            eprintln!("{e}");
                            return keep("the map cannot be put in its file");
                        }
                    },
                }
            }
        };
        // the file must be as it was when the editor opened
        let now = std::fs::read_to_string(&path);
        let same = match (&now, t.existed) {
            (Ok(now), true) => *now == t.src,
            (Err(_), false) => !path.exists(),
            _ => false,
        };
        if !same {
            return keep(&format!(
                "{} changed meanwhile; nothing was written",
                t.file
            ));
        }
        if let Some(parent) = path.parent()
            && let Err(e) = std::fs::create_dir_all(parent)
        {
            return keep(&format!("{}: {e}", parent.display()));
        }
        if let Err(e) = std::fs::write(&path, &out) {
            return keep(&format!("{}: {e}", path.display()));
        }
        let _ = std::fs::remove_dir_all(&dir);
        let (first, last) = carto::find(&t.file, &out, &t.name).unwrap_or((0, 0));
        let verb = if t.new { "added" } else { "wrote" };
        println!("{}: {verb} map {} (lines {first}-{last})", t.file, t.name);
        return ExitCode::SUCCESS;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_splits_as_in_a_shell() {
        assert_eq!(split("vi").unwrap(), vec!["vi"]);
        assert_eq!(split("code --wait").unwrap(), vec!["code", "--wait"]);
        assert_eq!(
            split(r#"'/Applications/My Editor' -n "a b" c\ d ''"#).unwrap(),
            vec!["/Applications/My Editor", "-n", "a b", "c d", ""]
        );
        assert!(split("vi 'open").is_err());
        assert!(split("  ").is_err());
    }

    #[test]
    fn the_editor_is_the_flag_then_the_variable_then_kartografi() {
        let none = |_: &str| None;
        assert_eq!(choose(None, none).unwrap(), Editor::Kartografi);
        let env = |k: &str| match k {
            "RLML_MAPEDITOR" => Some("text".to_string()),
            "EDITOR" => Some("nano -w".to_string()),
            _ => None,
        };
        assert_eq!(
            choose(None, env).unwrap(),
            Editor::Text(vec!["nano".into(), "-w".into()])
        );
        assert_eq!(
            choose(Some("kartografi-term"), env).unwrap(),
            Editor::KartografiTerm
        );
        assert_eq!(
            choose(Some("code --wait"), env).unwrap(),
            Editor::Text(vec!["code".into(), "--wait".into()])
        );
        let visual = |k: &str| match k {
            "VISUAL" => Some("emacs".to_string()),
            "EDITOR" => Some("nano".to_string()),
            _ => None,
        };
        assert_eq!(
            choose(Some("text"), visual).unwrap(),
            Editor::Text(vec!["emacs".into()])
        );
        assert_eq!(
            choose(Some("text"), none).unwrap(),
            Editor::Text(vec!["vi".into()])
        );
    }
}

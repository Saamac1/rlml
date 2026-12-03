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
        self.inner.list(root, dir)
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
    let dir = std::env::temp_dir().join(format!("rlml-mapeditor-{}", std::process::id()));
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("{}: {e}", dir.display());
        return ExitCode::FAILURE;
    }
    let tmp = dir.join(format!("{}.rlml.md", entry.name));
    if let Err(e) = std::fs::write(&tmp, &text) {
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
        if edited == text {
            let _ = std::fs::remove_dir_all(&dir);
            println!("{}: no change", entry.name);
            return ExitCode::SUCCESS;
        }
        // the edited block in its file, checked with the whole game
        let checked = carto::patch_map(&entry.file, &src, &entry.name, &edited).and_then(|out| {
            let overlay = Overlay {
                inner: files,
                path: entry.file.clone(),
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
                    Answer::Save => match carto::patch_map(&entry.file, &src, &entry.name, &edited)
                    {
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
        match std::fs::read_to_string(&path) {
            Ok(now) if now == src => {}
            _ => {
                return keep(&format!(
                    "{} changed meanwhile; nothing was written",
                    entry.file
                ));
            }
        }
        if let Err(e) = std::fs::write(&path, &out) {
            return keep(&format!("{}: {e}", path.display()));
        }
        let _ = std::fs::remove_dir_all(&dir);
        let (first, last) = carto::find(&entry.file, &out, &entry.name).unwrap_or((entry.first, 0));
        println!(
            "{}: wrote map {} (lines {first}-{last})",
            entry.file, entry.name
        );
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

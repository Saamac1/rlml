//! The checker and the runtime agree on operators (RS 5.3): for every
//! operator and every pair of value types, an expression the checker
//! accepts runs, and one it rejects fails when it runs.

use std::path::Path;

use rlml_core::load::MemFiles;
use rlml_core::rt::eval::{BodyKind, Env};

fn read_tree(root: &Path, dir: &Path, out: &mut std::collections::BTreeMap<String, String>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        // sound files are not text
        if p.extension().is_some_and(|x| x == "mid") {
            continue;
        }
        if e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if p.is_dir() {
            read_tree(root, &p, out);
        } else {
            out.insert(
                p.strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
                std::fs::read_to_string(&p).unwrap(),
            );
        }
    }
}

const HEAD: &str = r#"game T
- start HALL

include lib/std.rlml

settings
- style ascii
- language fi

map HALL

```
#####
#S..#
#####
```

legend:
- # WALL
- . FLOOR
- S FLOOR as START

```roguescript
"#;

/// A value of each type, as written.
const SAMPLES: &[(&str, &str)] = &[
    ("number", "3"),
    ("percent", "40%"),
    ("dice", "1d6"),
    ("range", "2..4"),
    ("text", "\"a\""),
    ("bool", "true"),
    ("name", "FLOOR"),
    ("dir", "north"),
    ("pos", "pos(1, 1)"),
    ("area", "near(pos(1, 1), 1)"),
    ("list", "[1, 2]"),
    ("route", "[pos(1, 1), pos(2, 1)]"),
    ("none", "none"),
];

const BINARY: &[&str] = &[
    "+", "-", "*", "/", "%", "<", "<=", ">", ">=", "==", "!=", "and", "or",
];

/// Each case: (the expression, the checker accepts it, it runs).
fn cases() -> Vec<(String, bool, Result<(), String>)> {
    let mut exprs: Vec<String> = vec![];
    for (_, a) in SAMPLES {
        exprs.push(format!("-({a})"));
        exprs.push(format!("not ({a})"));
        for op in BINARY {
            for (_, b) in SAMPLES {
                exprs.push(format!("({a}) {op} ({b})"));
            }
        }
    }
    let mut src = HEAD.to_string();
    let first = src.lines().count() + 1;
    for (i, e) in exprs.iter().enumerate() {
        src.push_str(&format!("fn CASE_{i}():\n    x = {e}\n"));
    }
    src.push_str("```\n");
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    f.game.insert("game.rlml".into(), src);
    let (m, r) = rlml_core::check_game(&f, "game.rlml");
    // the line of case i's expression
    let rejected: std::collections::BTreeSet<usize> = r
        .errors()
        .filter(|d| d.file.ends_with("game.rlml"))
        .filter_map(|d| d.line.checked_sub(first + 1))
        .filter(|l| l % 2 == 0)
        .map(|l| l / 2)
        .collect();
    let mut w = rlml_core::rt::world::World::new_record(&m, 1, None, None).unwrap();
    let hall = w.load_map("HALL").unwrap();
    exprs
        .into_iter()
        .enumerate()
        .map(|(i, e)| {
            let mut env = Env::new(BodyKind::Handler, "test", None, "test");
            env.map = Some(hall);
            let ran = w
                .call_function(&format!("CASE_{i}"), vec![], &mut env)
                .map(|_| ());
            (e, !rejected.contains(&i), ran)
        })
        .collect()
}

#[test]
fn the_checker_and_the_runtime_agree_on_operators() {
    let mut lax = vec![];
    let mut strict = vec![];
    for (e, accepted, ran) in cases() {
        match (accepted, ran) {
            (true, Err(m)) => lax.push(format!("{e}  →  {m}")),
            // `true or x` runs without reading `x`; the checker rejects
            // a non-truth `x` all the same, as `true and x` fails
            (false, Ok(())) if e.starts_with("(true) or ") => {}
            (false, Ok(())) => strict.push(e),
            _ => {}
        }
    }
    assert!(
        lax.is_empty() && strict.is_empty(),
        "the checker accepts but the run fails ({}):\n{}\n\nthe checker rejects but the run works ({}):\n{}",
        lax.len(),
        lax.join("\n"),
        strict.len(),
        strict.join("\n")
    );
}

/// The combinations the runtime accepts, for writing the checker's rules:
/// `cargo test --test check_vs_run list_what_runs -- --ignored --nocapture`.
#[test]
#[ignore]
fn list_what_runs() {
    for (e, _, ran) in cases() {
        if ran.is_ok() {
            println!("OK {e}");
        }
    }
}

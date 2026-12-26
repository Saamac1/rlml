//! Generators' syntax and checks (RS 2.5, RS 2.6, RS 8.5, M 6.5.1,
//! RLML-generointi.md step 0): attempts and seed in the header, `require`
//! and `prefer`, a parameter's range, the field type and the keys of the
//! random kernels. Running generators comes later.

use std::path::Path;

use rlml_core::load::MemFiles;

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

const GAME: &str = r#"game T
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

entity WALKER

```roguescript
map MARSH_MAP generate MARSH(wet: 60%)

generator MARSH(wet: percent = 55%, rivers: number in 0..3 = 1) size 64x30 attempts 20 best 3 else best seed key(wet):
    damp = blend(value_noise(scale: 11, octaves: 3, key: "wet"), value_noise(scale: 4, key: "relief"), 25%)
    water = damp.above(lerp(80%, 50%, wet))
    BODY
    carve(tiles(), FLOOR)
    carve(water, WALL)
    start = edge(west).choose()
    exit = edge(east).choose()
    tile(start, FLOOR, label: START)
    tile(exit, FLOOR, label: GOAL)
    require (path(start, exit, cost: field_of(water, 40%)) and water).count < 10
    prefer path(start, exit).count
```
"#;

fn errors(body: &str) -> Vec<String> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    f.game
        .insert("game.rlml".into(), GAME.replace("BODY", body));
    let (_, r) = rlml_core::check_game(&f, "game.rlml");
    r.errors().map(|d| d.to_string()).collect()
}

#[test]
fn a_generator_with_attempts_conditions_and_fields_checks() {
    let e = errors(
        "trees = sprinkle(tiles() - water, share: 30%, density: damp, spaced: true)\n    \
         for isle in components(tiles() - water):\n        \
         name_area(isle, ISLE, text: \"Saari\")\n    \
         top = damp.above(quantile(damp, tiles(), 90%))\n    \
         peaks = cells(12, key: \"peaks\")\n    \
         flow = downhill(peaks[0], damp, until: water)",
    );
    assert!(e.is_empty(), "{e:#?}");
}

#[test]
fn a_random_kernel_needs_a_key() {
    let e = errors("carve(sprinkle(tiles(), share: 30%), FLOOR)");
    assert!(
        e.iter().any(|e| e.contains("`sprinkle` needs a key")),
        "{e:#?}"
    );
}

#[test]
fn require_belongs_to_a_generator_and_takes_a_bool() {
    let e = errors("require 3");
    assert!(
        e.iter().any(|e| e.contains("`require` takes a `bool`")),
        "{e:#?}"
    );
    let game = GAME.replace("BODY", "").replace(
        "```roguescript\n",
        "```roguescript\nfn OUTSIDE():\n    require true\n\n",
    );
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    f.game.insert("game.rlml".into(), game);
    let (_, r) = rlml_core::check_game(&f, "game.rlml");
    assert!(
        r.errors()
            .any(|d| d.to_string().contains("`require` belongs to a generator")),
        "{:#?}",
        r.errors().map(|d| d.to_string()).collect::<Vec<_>>()
    );
}

#[test]
fn a_field_reads_as_a_percent() {
    let e = errors("x = damp[pos(1, 1)] + 5%\n    require x > 10%");
    assert!(e.is_empty(), "{e:#?}");
}

#[test]
fn the_seed_key_is_a_value() {
    let game = GAME
        .replace("BODY", "")
        .replace("seed key(wet)", "seed key(wet, game.turn, tiles())");
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    f.game.insert("game.rlml".into(), game);
    let (_, r) = rlml_core::check_game(&f, "game.rlml");
    assert!(
        r.errors()
            .any(|d| d.to_string().contains("`seed key(…)` takes numbers")),
        "{:#?}",
        r.errors().map(|d| d.to_string()).collect::<Vec<_>>()
    );
}

/// The paper presentation's sections (D 9.6) load and are left to tools;
/// with another style word they are errors.
#[test]
fn paper_sections_load_and_other_styles_are_errors() {
    let paper = "\n\nmaps.theme paper\n- default sea\n- HALL cave\n\ntiles.glyphs paper\n- KRAKEN kraken symbol kuvat/k.svg anchor center\n- WALKER symbol kuvat/w.svg\n\nareas.labels paper\n- level 0 size 11 spacing wide\n";
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    f.game.insert(
        "game.rlml".into(),
        GAME.replace("BODY", "").replace(
            "include lib/std.rlml\n",
            &format!("include lib/std.rlml\n{paper}"),
        ),
    );
    let (_, r) = rlml_core::check_game(&f, "game.rlml");
    let errors: Vec<String> = r.errors().map(|d| d.to_string()).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let ascii = GAME.replace("BODY", "").replace(
        "include lib/std.rlml\n",
        "include lib/std.rlml\n\nmaps.theme ascii\n- default sea\n",
    );
    f.game.insert("game.rlml".into(), ascii);
    let (_, r) = rlml_core::check_game(&f, "game.rlml");
    assert!(
        r.errors().any(|d| d
            .to_string()
            .contains("`maps.theme` belongs to the paper presentation")),
        "{:#?}",
        r.errors().map(|d| d.to_string()).collect::<Vec<_>>()
    );
}

// the generator's header with another size
fn size_errors(size: &str) -> Vec<String> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut f = MemFiles::default();
    read_tree(&repo, &repo.join("lib"), &mut f.engine);
    let game = GAME.replace("BODY", "").replace(
        "rivers: number in 0..3 = 1) size 64x30",
        &format!("rivers: number in 0..3 = 1, w: number = 40) size {size}"),
    );
    f.game.insert("game.rlml".into(), game);
    let (_, r) = rlml_core::check_game(&f, "game.rlml");
    r.errors().map(|d| d.to_string()).collect()
}

#[test]
fn the_size_may_name_number_parameters() {
    assert!(
        size_errors("w x 30").is_empty(),
        "{:#?}",
        size_errors("w x 30")
    );
    assert!(size_errors("w x rivers").is_empty());
    let e = size_errors("w x depth");
    assert!(
        e.iter().any(|e| e.contains("no parameter `depth`")),
        "{e:#?}"
    );
    let e = size_errors("wet x 30");
    assert!(
        e.iter().any(|e| e.contains("takes a `number` parameter")),
        "{e:#?}"
    );
    let e = size_errors("w by 30");
    assert!(e.iter().any(|e| e.contains("`size` takes")), "{e:#?}");
}

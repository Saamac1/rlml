//! Kartografi's local server (RLML-kartografi.md step 8b): the token,
//! the host check, the maps through the API, a stale or broken map, a new
//! map, the game's files and Kartografi's own.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

const GAME: &str = "game T
- start HALL

include lib/std.rlml

settings
- style ascii
- language fi

include maps/*

> The hall.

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
";

struct Served {
    child: Child,
    /// The server's stdout, kept open as a terminal would be.
    _out: Option<BufReader<std::process::ChildStdout>>,
    port: u16,
    token: String,
    dir: PathBuf,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn serve(name: &str) -> Served {
    let dir = std::env::temp_dir().join(format!("rlml-server-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("game/maps")).unwrap();
    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(dir.join("game/game.rlml"), GAME).unwrap();
    std::fs::write(dir.join("app/index.html"), "<title>Kartografi</title>").unwrap();
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut child = Command::new(env!("CARGO_BIN_EXE_rlml"))
        .arg("mapeditor")
        .arg(dir.join("game"))
        .args(["--port", "0", "--no-open", "--app"])
        .arg(dir.join("app"))
        .arg("--lib")
        .arg(&lib)
        .env_remove("RLML_MAPEDITOR")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    out.read_line(&mut line).unwrap();
    // Kartografi: http://127.0.0.1:PORT/?token=TOKEN
    let url = line
        .trim()
        .strip_prefix("Kartografi: ")
        .expect(&line)
        .to_string();
    let rest = url.strip_prefix("http://127.0.0.1:").unwrap();
    let (port, token) = rest.split_once("/?token=").unwrap();
    Served {
        child,
        _out: Some(out),
        port: port.parse().unwrap(),
        token: token.to_string(),
        dir,
    }
}

/// A request; returns the status, the headers and the body.
fn http(
    s: &Served,
    method: &str,
    target: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (u16, String, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", s.port)).unwrap();
    let mut req = format!(
        "{method} {target} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Length: {}\r\n",
        s.port,
        body.len()
    );
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    req.push_str("\r\n");
    req.push_str(body);
    stream.write_all(req.as_bytes()).unwrap();
    let mut out = String::new();
    stream.read_to_string(&mut out).unwrap();
    let (head, body) = out.split_once("\r\n\r\n").unwrap();
    let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, head.to_string(), body.to_string())
}

fn cookie(s: &Served) -> String {
    format!("rlml_token={}", s.token)
}

/// A JSON string field's value, simply.
fn field(json: &str, name: &str) -> String {
    let key = format!("\"{name}\":\"");
    let start = json
        .find(&key)
        .unwrap_or_else(|| panic!("{name} in {json}"))
        + key.len();
    let mut out = String::new();
    let mut chars = json[start..].chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some(c) => out.push(c),
                None => break,
            },
            c => out.push(c),
        }
    }
    out
}

#[test]
fn the_token_opens_the_page_and_the_cookie_the_rest() {
    let s = serve("token");
    let (status, _, _) = http(&s, "GET", "/", &[], "");
    assert_eq!(status, 403);
    let (status, head, body) = http(&s, "GET", &format!("/?token={}", s.token), &[], "");
    assert_eq!(status, 200);
    assert!(body.contains("Kartografi"));
    assert!(
        head.contains(&format!(
            "Set-Cookie: rlml_token={}; Path=/; HttpOnly; SameSite=Strict",
            s.token
        )),
        "{head}"
    );
    let c = cookie(&s);
    let (status, _, body) = http(&s, "GET", "/api/project", &[("Cookie", &c)], "");
    assert_eq!(status, 200);
    assert!(body.contains("\"name\":\"HALL\""), "{body}");
    // another host is refused even with the cookie
    let mut stream = TcpStream::connect(("127.0.0.1", s.port)).unwrap();
    write!(
        stream,
        "GET /api/project HTTP/1.1\r\nHost: evil.example:{}\r\nCookie: {c}\r\n\r\n",
        s.port
    )
    .unwrap();
    let mut out = String::new();
    stream.read_to_string(&mut out).unwrap();
    assert!(out.starts_with("HTTP/1.1 403"), "{out}");
}

#[test]
fn a_map_is_read_and_written_in_place() {
    let s = serve("map");
    let c = cookie(&s);
    let (status, _, body) = http(&s, "GET", "/api/map?name=HALL", &[("Cookie", &c)], "");
    assert_eq!(status, 200, "{body}");
    let text = field(&body, "text");
    let hash = field(&body, "hash");
    assert!(text.starts_with("map HALL\n"), "{text}");
    // a stale hash is refused
    let new = text.replace("#S..#", "#S.##");
    let (status, _, _) = http(
        &s,
        "PUT",
        "/api/map?name=HALL",
        &[("Cookie", &c), ("If-Match", "0")],
        &new,
    );
    assert_eq!(status, 409);
    // a broken map is refused with the game's errors
    let broken = text.replace("#S..#", "#S.?#");
    let (status, _, body) = http(
        &s,
        "PUT",
        "/api/map?name=HALL",
        &[("Cookie", &c), ("If-Match", &hash)],
        &broken,
    );
    assert_eq!(status, 422);
    assert!(body.contains("not in the legend"), "{body}");
    // a dry run checks without writing
    let (status, _, body) = http(
        &s,
        "PUT",
        "/api/map?name=HALL&dry=1",
        &[("Cookie", &c), ("If-Match", &hash)],
        &new,
    );
    assert_eq!(status, 200);
    assert!(body.contains("\"written\":false"), "{body}");
    let file = s.dir.join("game/game.rlml");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), GAME);
    let (status, _, body) = http(
        &s,
        "PUT",
        "/api/map?name=HALL",
        &[("Cookie", &c), ("If-Match", &hash)],
        &new,
    );
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("\"written\":true"), "{body}");
    let now = std::fs::read_to_string(&file).unwrap();
    let diff: Vec<(&str, &str)> = GAME
        .lines()
        .zip(now.lines())
        .filter(|(a, b)| a != b)
        .collect();
    assert_eq!(diff, vec![("#S..#", "#S.##")]);
}

#[test]
fn a_new_map_goes_to_a_file_the_game_loads() {
    let s = serve("new");
    let c = cookie(&s);
    let (status, _, body) = http(
        &s,
        "GET",
        "/api/template?name=CELLAR&width=5&height=3",
        &[("Cookie", &c)],
        "",
    );
    assert_eq!(status, 200);
    let text = field(&body, "text");
    assert!(text.contains("#####\n#...#\n#####"), "{text}");
    let (status, _, body) = http(&s, "POST", "/api/map?name=CELLAR", &[("Cookie", &c)], &text);
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        std::fs::read_to_string(s.dir.join("game/maps/cellar.rlml")).unwrap(),
        text
    );
    // a taken name, and a file the game does not load
    let (status, _, body) = http(&s, "POST", "/api/map?name=HALL", &[("Cookie", &c)], &text);
    assert_eq!(status, 409, "{body}");
    let attic = text.replace("CELLAR", "ATTIC");
    let (status, _, body) = http(
        &s,
        "POST",
        "/api/map?name=ATTIC&file=other/ullakko.rlml",
        &[("Cookie", &c)],
        &attic,
    );
    assert_eq!(status, 422, "{body}");
    assert!(body.contains("does not load other/ullakko.rlml"), "{body}");
    assert!(!s.dir.join("game/other").exists());
}

#[test]
fn files_stay_in_the_game_and_writes_take_only_some_kinds() {
    let s = serve("files");
    let c = cookie(&s);
    let (status, head, body) = http(&s, "GET", "/api/file?path=game.rlml", &[("Cookie", &c)], "");
    assert_eq!(status, 200);
    assert_eq!(body, GAME);
    let etag = head
        .lines()
        .find_map(|l| l.strip_prefix("ETag: "))
        .unwrap()
        .trim_matches('"')
        .to_string();
    let (status, _, _) = http(
        &s,
        "GET",
        "/api/file?path=../app/index.html",
        &[("Cookie", &c)],
        "",
    );
    assert_eq!(status, 400);
    let (status, _, _) = http(
        &s,
        "PUT",
        "/api/file?path=run.sh",
        &[("Cookie", &c), ("If-None-Match", "*")],
        "echo",
    );
    assert_eq!(status, 403);
    let (status, _, _) = http(
        &s,
        "PUT",
        "/api/file?path=kuvat/kraken.svg",
        &[("Cookie", &c), ("If-None-Match", "*")],
        "<svg/>",
    );
    assert_eq!(status, 200);
    assert_eq!(
        std::fs::read_to_string(s.dir.join("game/kuvat/kraken.svg")).unwrap(),
        "<svg/>"
    );
    // a write over a file needs its hash
    let (status, _, _) = http(
        &s,
        "PUT",
        "/api/file?path=game.rlml",
        &[("Cookie", &c)],
        "x",
    );
    assert_eq!(status, 409);
    let (status, _, _) = http(
        &s,
        "PUT",
        "/api/file?path=game.rlml",
        &[("Cookie", &c), ("If-Match", &etag)],
        GAME,
    );
    assert_eq!(status, 200);
    // generation reads only: `GET /api/gen` (the projects' generators below)
    let (status, _, _) = http(&s, "POST", "/api/gen", &[("Cookie", &c)], "");
    assert_eq!(status, 404);
}

/// A tool may read the address and close the server's stdout: the server
/// goes on. A broken pipe once stopped it, and the requests that waited
/// were reset.
#[test]
fn a_closed_stdout_does_not_stop_the_server() {
    let mut s = serve("stdout");
    s._out = None;
    std::thread::sleep(std::time::Duration::from_millis(300));
    let c = cookie(&s);
    for _ in 0..3 {
        let (status, _, _) = http(&s, "GET", "/api/project", &[("Cookie", &c)], "");
        assert_eq!(status, 200);
    }
}

/// Where the game's paper style is, or where a new one would go: a file
/// the game loads (D 9.6, Kartografi's images and style rows).
#[test]
fn the_paper_style_is_found_or_placed_where_the_game_loads_it() {
    let s = serve("paper");
    let c = cookie(&s);
    let (status, _, body) = http(&s, "GET", "/api/paper", &[("Cookie", &c)], "");
    assert_eq!(status, 200);
    assert_eq!(
        body, "{\"files\":[],\"new\":null}",
        "the game loads no style folder"
    );
    let main = s.dir.join("game/game.rlml");
    std::fs::write(&main, format!("{GAME}\ninclude style/*\n")).unwrap();
    let (_, _, body) = http(&s, "GET", "/api/paper", &[("Cookie", &c)], "");
    assert_eq!(body, "{\"files\":[],\"new\":\"style/paper.rlml\"}");
    std::fs::create_dir_all(s.dir.join("game/style")).unwrap();
    std::fs::write(
        s.dir.join("game/style/paper.rlml"),
        "tiles.glyphs paper\n- KRAKEN kraken symbol kuvat/k.svg\n",
    )
    .unwrap();
    let (_, _, body) = http(&s, "GET", "/api/paper", &[("Cookie", &c)], "");
    assert_eq!(body, "{\"files\":[\"style/paper.rlml\"],\"new\":null}");
}

/// The project's own generators for Kartografi (RLML-kartografi.md): the
/// generated map names its generator, the generators have their knobs,
/// and `/api/gen` makes a map as `rlml gen --json` does.
#[test]
fn the_projects_generators_run_on_the_server() {
    let s = serve("gen");
    let c = cookie(&s);
    std::fs::write(
        s.dir.join("game/maps/luola.rlml"),
        "```roguescript\nmap DEEP generate CAVE(fill: 40%)\n\ngenerator CAVE(fill: percent = 45%) size 30x12:\n    carve(tiles(), WALL)\n    scatter_tiles(FLOOR, fill)\n    floor = at(FLOOR)\n    tile(pos(1, 1), FLOOR, label: START)\n```\n",
    )
    .unwrap();
    let (status, _, body) = http(&s, "GET", "/api/project", &[("Cookie", &c)], "");
    assert_eq!(status, 200);
    assert!(
        body.contains("{\"name\":\"DEEP\",\"kind\":\"generated\",\"file\":\"maps/luola.rlml\",\"first\":0,\"last\":0,\"width\":30,\"height\":12,\"generator\":\"CAVE\"}"),
        "{body}"
    );
    let (status, _, body) = http(&s, "GET", "/api/generators", &[("Cookie", &c)], "");
    assert_eq!(status, 200);
    assert!(
        body.contains("{\"name\":\"CAVE\",\"file\":\"maps/luola.rlml\"")
            && body.contains(
                "{\"name\":\"fill\",\"type\":\"percent\",\"default\":\"45%\",\"in\":null}"
            ),
        "{body}"
    );
    // the map by its name, a knob in place of its line's argument, a local
    let (status, _, body) = http(
        &s,
        "GET",
        "/api/gen?name=DEEP&seed=3&arg=fill=60%25&show=floor",
        &[("Cookie", &c)],
        "",
    );
    assert_eq!(status, 200, "{body}");
    assert!(
        field(&body, "map").starts_with("map DEEP size 30x12\n"),
        "{body}"
    );
    assert!(
        body.contains("\"shown\":{\"floor\":{\"kind\":\"area\",\"cells\":[["),
        "{body}"
    );
    // the same as the command line
    let lib = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cli = Command::new(env!("CARGO_BIN_EXE_rlml"))
        .args(["gen"])
        .arg(s.dir.join("game"))
        .args([
            "DEEP", "--seed", "3", "--set", "fill=60%", "--show", "floor", "--json", "--lib",
        ])
        .arg(&lib)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&cli.stdout).trim(), body.trim());
    // a wrong knob is the game's error
    let (status, _, body) = http(
        &s,
        "GET",
        "/api/gen?name=CAVE&arg=wet=1",
        &[("Cookie", &c)],
        "",
    );
    assert_eq!(status, 422);
    assert!(body.contains("no parameter `wet`"), "{body}");
}

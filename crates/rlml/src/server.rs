//! Kartografi's local server (RLML-kartografi.md K4, K11, step 8b):
//! `rlml mapeditor GAME` with the editor `kartografi` serves Kartografi's
//! files and an API on the game's maps, on 127.0.0.1 only.
//!
//! * A token made at start is in the address the command prints. The page
//!   gets it as a cookie (`HttpOnly`, `SameSite=Strict`), and every request
//!   needs it; the `Host` must be this server, against DNS rebinding.
//! * Paths stay in the game's folder, and only `.rlml`, `.md`, `.svg` and
//!   `.png` files are written.
//! * A map is written only when its file is as it was read (`If-Match`
//!   with the file's hash), and after the whole game is checked with it.
//!
//! | Request | Does |
//! | --- | --- |
//! | `GET /api/project` | the maps and the load report |
//! | `GET /api/map?name=` | the map's block, its lines and its file's hash |
//! | `PUT /api/map?name=[&dry=1][&force=1]` | puts the body in place of the block |
//! | `POST /api/map?name=&file=[&dry=1][&force=1]` | adds a new map to the end of a file |
//! | `GET /api/template?name=[&width=&height=]` | a new map's template |
//! | `GET`, `PUT /api/file?path=` | a file of the game, as it is |
//! | `GET /api/paper` | the game's files with a paper style, and where a new one would go |
//! | `GET /api/check` | the load report |
//! | `GET /api/generators` | the generators and their knobs |
//! | `GET /api/gen?name=[&seed=][&arg=NAME=VALUE…][&show=]` | runs a generator: the JSON of `rlml gen --json`, 422 on an error |
//!
//! Everything else is a file of Kartografi's folder.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use rlml_core::carto::{self, json_str};
use rlml_core::load::Files;

use crate::mapeditor::Overlay;

/// The server's settings.
pub struct Setup {
    pub port: u16,
    /// Kartografi's folder.
    pub app: PathBuf,
    /// The map to open first.
    pub map: Option<String>,
    /// Whether to open the address in the browser.
    pub open: bool,
}

struct Server<'a> {
    files: &'a dyn Files,
    root: PathBuf,
    main: String,
    app: PathBuf,
    token: String,
    port: u16,
}

struct Request {
    method: String,
    path: String,
    query: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn param(&self, name: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// Every value of a parameter that may come more than once.
    fn params(&self, name: &str) -> Vec<&str> {
        self.query
            .iter()
            .filter(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
            .collect()
    }

    fn flag(&self, name: &str) -> bool {
        self.param(name).is_some_and(|v| v == "1" || v == "true")
    }
}

struct Response {
    status: u16,
    content_type: String,
    body: Vec<u8>,
    headers: Vec<(String, String)>,
}

impl Response {
    fn json(status: u16, body: String) -> Response {
        Response {
            status,
            content_type: "application/json; charset=utf-8".into(),
            body: body.into_bytes(),
            headers: vec![],
        }
    }

    fn error(status: u16, msg: &str) -> Response {
        Response::json(status, format!("{{\"error\":{}}}", json_str(msg)))
    }
}

/// The file's hash for `If-Match`: FNV-1a, 64 bits, in hex.
pub fn hash(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

fn token() -> String {
    let mut out = String::new();
    for i in 0..2u32 {
        let mut h = RandomState::new().build_hasher();
        h.write_u32(std::process::id());
        h.write_u32(i);
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default(),
        );
        out.push_str(&format!("{:016x}", h.finish()));
    }
    out
}

/// `%XX` and `+` decoded.
fn decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => match (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                (Some(h), Some(l)) => {
                    out.push(h * 16 + l);
                    i += 2;
                }
                _ => out.push(b'%'),
            },
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into()
}

/// A relative path in a folder: no root, no `..`, no backslash.
pub fn safe_path(path: &str) -> Option<String> {
    let p = path.trim_start_matches('/');
    let ok = !p.is_empty()
        && !p.contains('\\')
        && !p.contains('\0')
        && p.split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..");
    ok.then(|| p.to_string())
}

fn writable(path: &str) -> bool {
    [".rlml", ".md", ".svg", ".png"]
        .iter()
        .any(|e| path.ends_with(e))
}

fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "webmanifest" => "application/manifest+json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "wasm" => "application/wasm",
        "md" | "rlml" | "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    let mut headers = Vec::new();
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h).ok()? == 0 {
            break;
        }
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    let len: usize = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);
    if len > 32 << 20 {
        return None;
    }
    let mut body = vec![0; len];
    reader.read_exact(&mut body).ok()?;
    let (path, q) = target.split_once('?').unwrap_or((target.as_str(), ""));
    let query = q
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (decode(k), decode(v))
        })
        .collect();
    Some(Request {
        method,
        path: decode(path),
        query,
        headers,
        body,
    })
}

fn write_response(stream: &mut TcpStream, r: &Response) {
    let reason = match r.status {
        200 => "OK",
        201 => "Created",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        422 => "Unprocessable Content",
        501 => "Not Implemented",
        _ => "Error",
    };
    let mut head = format!(
        "HTTP/1.1 {} {reason}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n",
        r.status,
        r.content_type,
        r.body.len()
    );
    for (k, v) in &r.headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&r.body);
    let _ = stream.flush();
}

impl Server<'_> {
    fn cookie(&self, req: &Request) -> bool {
        req.header("cookie").is_some_and(|c| {
            c.split(';')
                .any(|p| p.trim() == format!("rlml_token={}", self.token))
        })
    }

    fn handle(&self, req: &Request) -> Response {
        // only this server's own name: no DNS rebinding
        let host_ok = req.header("host").is_some_and(|h| {
            h == format!("127.0.0.1:{}", self.port) || h == format!("localhost:{}", self.port)
        });
        if !host_ok {
            return Response::error(403, "wrong host");
        }
        let by_query = req.param("token") == Some(self.token.as_str());
        if !by_query && !self.cookie(req) {
            return Response::error(403, "open the address that rlml mapeditor printed");
        }
        let mut r = if req.path.starts_with("/api/") {
            self.api(req)
        } else if req.method == "GET" {
            self.static_file(&req.path)
        } else {
            Response::error(405, "only GET for Kartografi's files")
        };
        if by_query {
            r.headers.push((
                "Set-Cookie".into(),
                format!(
                    "rlml_token={}; Path=/; HttpOnly; SameSite=Strict",
                    self.token
                ),
            ));
        }
        r
    }

    fn static_file(&self, path: &str) -> Response {
        let rel = if path == "/" {
            "index.html".to_string()
        } else {
            match safe_path(path) {
                Some(p) => p,
                None => return Response::error(404, "no such file"),
            }
        };
        match std::fs::read(self.app.join(&rel)) {
            Ok(body) => Response {
                status: 200,
                content_type: mime(&rel).into(),
                body,
                headers: vec![],
            },
            Err(_) => Response::error(404, &format!("no file {rel} in Kartografi's folder")),
        }
    }

    fn read_game(&self, file: &str) -> Option<String> {
        std::fs::read_to_string(self.root.join(file)).ok()
    }

    /// The game's report with `file` as `text`: its errors, if any.
    fn check_with(&self, file: &str, text: &str) -> (String, bool) {
        let overlay = Overlay {
            inner: self.files,
            path: file.to_string(),
            text: text.to_string(),
        };
        let (_, report) = rlml_core::check_game(&overlay, &self.main);
        (carto::diagnostics_json(&report), report.has_errors())
    }

    fn api(&self, req: &Request) -> Response {
        match (req.method.as_str(), req.path.as_str()) {
            ("GET", "/api/project") => {
                Response::json(200, carto::project_json(self.files, &self.main))
            }
            ("GET", "/api/paper") => self.paper(),
            ("GET", "/api/check") => Response::json(200, carto::check_json(self.files, &self.main)),
            ("GET", "/api/map") => self.get_map(req),
            ("PUT", "/api/map") => self.put_map(req),
            ("POST", "/api/map") => self.post_map(req),
            ("GET", "/api/template") => self.template(req),
            ("GET", "/api/file") => self.get_file(req),
            ("PUT", "/api/file") => self.put_file(req),
            ("GET", "/api/generators") => {
                Response::json(200, carto::generators_json(self.files, &self.main))
            }
            ("GET", "/api/gen") => self.generate(req),
            _ => Response::error(404, "no such request"),
        }
    }

    /// `name=` a generator or a generated map, `seed=`, `arg=NAME=VALUE`
    /// for each knob and `show=NAME` for each local: the JSON of `rlml gen
    /// --json` (RLML-kartografi.md step 3b).
    fn generate(&self, req: &Request) -> Response {
        let Some(name) = req.param("name") else {
            return Response::error(400, "name= is a generator or a generated map");
        };
        let seed = match req.param("seed").map(str::parse::<u64>) {
            None => 1,
            Some(Ok(n)) => n,
            Some(Err(_)) => return Response::error(400, "seed= is a number"),
        };
        let mut args = vec![];
        for a in req.params("arg") {
            let Some((k, v)) = a.split_once('=') else {
                return Response::error(400, "arg= is NAME=VALUE");
            };
            args.push((k.to_string(), v.to_string()));
        }
        let show: Vec<String> = req.params("show").into_iter().map(str::to_string).collect();
        let out = carto::generate_json(self.files, &self.main, name, &args, seed, &show);
        let status = if out.starts_with("{\"error\"") {
            422
        } else {
            200
        };
        Response::json(status, out)
    }

    /// The game's files that hold a paper style (D 9.6), in load order,
    /// and the file a new one would go to: the first of `style/paper.rlml`
    /// and `paper.rlml` that the game would load.
    fn paper(&self) -> Response {
        let is_paper = |text: &str| {
            text.lines().any(|l| {
                let t = l.trim();
                ["tiles.glyphs", "maps.theme", "areas.labels"]
                    .iter()
                    .any(|h| t.strip_prefix(h).is_some_and(|r| r.trim() == "paper"))
            })
        };
        let (loaded, _) = rlml_core::load::load(self.files, &self.main);
        let files: Vec<String> = loaded
            .files
            .iter()
            .filter(|p| p.root == rlml_core::load::Root::Game)
            .filter(|p| self.read_game(&p.path).is_some_and(|t| is_paper(&t)))
            .map(|p| json_str(&p.path))
            .collect();
        let new = ["style/paper.rlml", "paper.rlml"].into_iter().find(|cand| {
            if self.root.join(cand).exists() {
                return false;
            }
            let overlay = Overlay {
                inner: self.files,
                path: cand.to_string(),
                text: "tiles.glyphs paper\n".into(),
            };
            let (l, _) = rlml_core::load::load(&overlay, &self.main);
            l.files
                .iter()
                .any(|p| p.root == rlml_core::load::Root::Game && p.path == *cand)
        });
        Response::json(
            200,
            format!(
                "{{\"files\":[{}],\"new\":{}}}",
                files.join(","),
                new.map(json_str).unwrap_or_else(|| "null".into())
            ),
        )
    }

    fn entry(&self, name: &str) -> Result<carto::MapEntry, Response> {
        let (maps, _) = carto::project(self.files, &self.main);
        let found: Vec<carto::MapEntry> = maps
            .into_iter()
            .filter(|m| m.name == name || m.name.rsplit('.').next() == Some(name))
            .collect();
        match found.len() {
            1 if found[0].kind == "generated" => Err(Response::error(
                400,
                &format!(
                    "`{name}` is generated; edit its generator in {}",
                    found[0].file
                ),
            )),
            1 => Ok(found.into_iter().next().unwrap()),
            0 => Err(Response::error(
                404,
                &format!("the game has no map `{name}`"),
            )),
            _ => Err(Response::error(
                400,
                &format!("`{name}` is more than one map; give the full name"),
            )),
        }
    }

    fn get_map(&self, req: &Request) -> Response {
        let Some(name) = req.param("name") else {
            return Response::error(400, "name= is missing");
        };
        let e = match self.entry(name) {
            Ok(e) => e,
            Err(r) => return r,
        };
        let Some(src) = self.read_game(&e.file) else {
            return Response::error(404, &format!("{}: cannot read", e.file));
        };
        match carto::map_text(&e.file, &src, &e.name) {
            Ok(text) => Response::json(
                200,
                format!(
                    "{{\"map\":{},\"text\":{},\"hash\":{}}}",
                    carto::entry_json(&e),
                    json_str(&text),
                    json_str(&hash(src.as_bytes()))
                ),
            ),
            Err(err) => Response::error(400, &err),
        }
    }

    /// Checks and writes `out` as `file`, which was `src` when read.
    fn write_map(
        &self,
        req: &Request,
        file: &str,
        name: &str,
        src: Option<&str>,
        out: String,
    ) -> Response {
        let (diagnostics, errors) = self.check_with(file, &out);
        if errors && !req.flag("force") {
            return Response::json(
                422,
                format!(
                    "{{\"error\":\"the game has errors with this map\",\"diagnostics\":{diagnostics}}}"
                ),
            );
        }
        if req.flag("dry") {
            return Response::json(
                200,
                format!("{{\"written\":false,\"diagnostics\":{diagnostics}}}"),
            );
        }
        // the file must still be as it was read
        let now = self.read_game(file);
        if now.as_deref() != src {
            return Response::error(409, &format!("{file} changed meanwhile; read it again"));
        }
        let path = self.root.join(file);
        if let Some(dir) = path.parent()
            && let Err(e) = std::fs::create_dir_all(dir)
        {
            return Response::error(500, &e.to_string());
        }
        if let Err(e) = std::fs::write(&path, &out) {
            return Response::error(500, &e.to_string());
        }
        let (first, last) = carto::find(file, &out, name).unwrap_or((0, 0));
        Response::json(
            200,
            format!(
                "{{\"written\":true,\"file\":{},\"first\":{first},\"last\":{last},\"hash\":{},\"diagnostics\":{diagnostics}}}",
                json_str(file),
                json_str(&hash(out.as_bytes()))
            ),
        )
    }

    fn put_map(&self, req: &Request) -> Response {
        let Some(name) = req.param("name") else {
            return Response::error(400, "name= is missing");
        };
        let e = match self.entry(name) {
            Ok(e) => e,
            Err(r) => return r,
        };
        let Some(src) = self.read_game(&e.file) else {
            return Response::error(404, &format!("{}: cannot read", e.file));
        };
        if req.header("if-match") != Some(hash(src.as_bytes()).as_str()) {
            return Response::error(
                409,
                &format!("{} changed since it was read; read it again", e.file),
            );
        }
        let text = String::from_utf8_lossy(&req.body);
        match carto::patch_map(&e.file, &src, &e.name, &text) {
            Ok(out) => self.write_map(req, &e.file, &e.name, Some(&src), out),
            Err(err) => Response::error(422, &err),
        }
    }

    fn post_map(&self, req: &Request) -> Response {
        let Some(name) = req.param("name") else {
            return Response::error(400, "name= is missing");
        };
        if !rlml_core::names::is_name(name) {
            return Response::error(
                400,
                &format!("`{name}` is not a name, such as CELLAR (D 2.1)"),
            );
        }
        let (m, _) = rlml_core::check_game(self.files, &self.main);
        if let Some(d) = m.defs.get(name) {
            return Response::error(
                409,
                &format!("`{name}` is already a {} in {}:{}", d.kind, d.file, d.line),
            );
        }
        let default = format!(
            "maps/{}.rlml",
            name.rsplit('.').next().unwrap_or(name).to_lowercase()
        );
        let Some(file) = safe_path(req.param("file").unwrap_or(&default)).filter(|f| writable(f))
        else {
            return Response::error(
                400,
                "file= must be a .rlml or .md path in the game's folder",
            );
        };
        let src = self.read_game(&file);
        let text = String::from_utf8_lossy(&req.body);
        let out = match carto::add_map(&file, src.as_deref().unwrap_or(""), name, &text) {
            Ok(out) => out,
            Err(err) => return Response::error(422, &err),
        };
        // the game must load the file
        let overlay = Overlay {
            inner: self.files,
            path: file.clone(),
            text: out.clone(),
        };
        let (maps, _) = carto::project(&overlay, &self.main);
        if !maps.iter().any(|e| e.name == name) {
            return Response::error(
                422,
                &format!(
                    "the game does not load {file}: add an include row to {}",
                    self.main
                ),
            );
        }
        self.write_map(req, &file, name, src.as_deref(), out)
    }

    fn template(&self, req: &Request) -> Response {
        let Some(name) = req.param("name") else {
            return Response::error(400, "name= is missing");
        };
        let size = |k: &str, d: usize| {
            req.param(k)
                .and_then(|v| v.parse().ok())
                .filter(|n: &usize| (3..=1000).contains(n))
                .unwrap_or(d)
        };
        let (m, _) = rlml_core::check_game(self.files, &self.main);
        let (wall, floor) = carto::wall_and_floor(&m);
        let text = carto::new_map(name, size("width", 20), size("height", 10), &wall, &floor);
        Response::json(200, format!("{{\"text\":{}}}", json_str(&text)))
    }

    fn get_file(&self, req: &Request) -> Response {
        let Some(path) = req.param("path").and_then(safe_path) else {
            return Response::error(400, "path= must be a path in the game's folder");
        };
        match std::fs::read(self.root.join(&path)) {
            Ok(body) => Response {
                status: 200,
                content_type: mime(&path).into(),
                headers: vec![("ETag".into(), format!("\"{}\"", hash(&body)))],
                body,
            },
            Err(_) => Response::error(404, &format!("no file {path}")),
        }
    }

    fn put_file(&self, req: &Request) -> Response {
        let Some(path) = req.param("path").and_then(safe_path) else {
            return Response::error(400, "path= must be a path in the game's folder");
        };
        if !writable(&path) {
            return Response::error(403, "only .rlml, .md, .svg and .png files are written");
        }
        let full = self.root.join(&path);
        let now = std::fs::read(&full).ok();
        // If-Match is the file's hash, or `*`-less If-None-Match for a new file
        let fresh = match (&now, req.header("if-match"), req.header("if-none-match")) {
            (Some(b), Some(m), _) => m.trim_matches('"') == hash(b),
            (None, None, Some("*")) => true,
            _ => false,
        };
        if !fresh {
            return Response::error(409, &format!("{path} is not as it was read; read it again"));
        }
        if let Some(dir) = full.parent()
            && let Err(e) = std::fs::create_dir_all(dir)
        {
            return Response::error(500, &e.to_string());
        }
        match std::fs::write(&full, &req.body) {
            Ok(()) => Response::json(
                200,
                format!(
                    "{{\"written\":true,\"hash\":{}}}",
                    json_str(&hash(&req.body))
                ),
            ),
            Err(e) => Response::error(500, &e.to_string()),
        }
    }
}

/// Kartografi's folder: `--app`, `RLML_KARTOGRAFI` or `kartografi` next
/// to this workspace.
pub fn app_dir(flag: Option<PathBuf>) -> Option<PathBuf> {
    flag.or_else(|| std::env::var_os("RLML_KARTOGRAFI").map(PathBuf::from))
        .or_else(|| {
            Some(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../kartografi"))
                .filter(|p| p.is_dir())
        })
}

fn open_browser(url: &str) {
    let cmd = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(cmd)
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

/// Serves until the process is stopped.
pub fn run(files: &dyn Files, root: &Path, main: &str, setup: Setup) -> ExitCode {
    if !setup.app.join("index.html").is_file() {
        eprintln!(
            "{}: no Kartografi here (index.html is missing); give --app DIR or RLML_KARTOGRAFI, \
             or use --editor text",
            setup.app.display()
        );
        return ExitCode::from(2);
    }
    let listener = match TcpListener::bind(("127.0.0.1", setup.port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("127.0.0.1:{}: {e}", setup.port);
            return ExitCode::FAILURE;
        }
    };
    let port = listener
        .local_addr()
        .map(|a| a.port())
        .unwrap_or(setup.port);
    let server = Server {
        files,
        root: root.to_path_buf(),
        main: main.to_string(),
        app: setup.app.clone(),
        token: token(),
        port,
    };
    let mut url = format!("http://127.0.0.1:{port}/?token={}", server.token);
    if let Some(m) = &setup.map {
        url.push_str(&format!("#map={m}"));
    }
    // a closed stdout (a tool that read the address and went) must not
    // stop the server: println! would panic on the broken pipe
    let mut out = std::io::stdout().lock();
    let _ = write!(out, "Kartografi: {url}\nctrl+c stops the server\n");
    let _ = out.flush();
    drop(out);
    if setup.open {
        open_browser(&url);
    }
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
        let Some(req) = read_request(&mut stream) else {
            continue;
        };
        let r = server.handle(&req);
        write_response(&mut stream, &r);
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_stay_in_the_folder() {
        assert_eq!(safe_path("maps/a.rlml").as_deref(), Some("maps/a.rlml"));
        assert_eq!(safe_path("/index.html").as_deref(), Some("index.html"));
        for bad in ["../x", "maps/../../x", "a\\b", "", "a//b", "./a"] {
            assert_eq!(safe_path(bad), None, "{bad}");
        }
    }

    #[test]
    fn queries_decode() {
        assert_eq!(decode("a%20b+c%2Fd"), "a b c/d");
        assert_eq!(decode("100%"), "100%");
    }

    #[test]
    fn the_hash_is_stable() {
        assert_eq!(hash(b""), "cbf29ce484222325");
        assert_ne!(hash(b"a"), hash(b"b"));
    }
}

//! Load-time checks that read RogueScript bodies (RS 2.4, RS 4, RS 5.1,
//! RS 12, M 2.5, M 9), with type inference (RS 2.6, RS 3.3, RS 5.3).
//!
//! * Upper-case names resolve like data names (D 4.4) and are checked by
//!   kind after lookup: a call is a function, query, command, ai,
//!   generator, scene, entity (a card) or component (a value), `emit`
//!   takes an event and `has` a component.
//! * A lower-case word is a local name, a context name, a direction or,
//!   when called, an engine function (M 9.3).
//! * `wait` and `open` belong to commands and coroutine scenes; a `query`
//!   or `present fn` does not change the game's state (M 9.2).
//! * Every expression has a type. A type that cannot be inferred is
//!   `Unknown` and never causes an error (see [`super::types`]). A local
//!   name takes its type from its first assignment.

use std::collections::{BTreeMap, BTreeSet};

use super::ast::*;
use super::sigs::{self, FnKind, Ret, Sig};
use super::types::{self, Member, Ty};
use crate::error::{Diagnostic, Report};
use crate::fields::{DIRS, SIDES, component_fields};
use crate::model::{Def, Kind, Model, Source as DefSource};
use crate::names;
use crate::rogue::Decl;

/// An engine function's kind (M 9.2); see [`super::sigs`].
pub fn engine_function(name: &str) -> Option<FnKind> {
    sigs::kind_of(name)
}

/// Context names (RS 2.4).
const CONTEXT: &[&str] = &[
    "self", "holder", "actor", "it", "player", "players", "game", "map", "camera", "profile",
];

/// Engine component names usable as values in calls (`ai(behavior: …)`).
const ENGINE_COMPONENTS: &[&str] = &[
    "render", "movement", "ai", "sight", "light", "facing", "interior", "shape", "label", "wire",
    "blocks", "hearing", "sound", "name", "revealed", "seat", "voice",
];

/// Vocabulary values: `blocks(it, move, …)`, `via: line`, `delete_save(all)`.
const VALUES: &[&str] = &["move", "sight", "path", "line", "checkpoint", "auto", "all"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ctx {
    Function,
    Query,
    Present,
    Command,
    Handler { before: bool },
    Ai,
    Generator,
    Scene,
    Timeline,
}

impl Ctx {
    fn waits(self) -> bool {
        matches!(self, Ctx::Command | Ctx::Scene | Ctx::Timeline)
    }

    fn pure(self) -> bool {
        matches!(self, Ctx::Query | Ctx::Present)
    }
}

struct Body<'a> {
    m: &'a Model,
    decl: &'a Decl,
    ctx: Ctx,
    ret: bool,
    /// What `return` may give (RS 5.1, RS 7.1, RS 7.2).
    ret_ty: Ty,
    /// Parameters and locals with their types.
    locals: BTreeMap<String, Ty>,
    /// Locals assigned in the body (not parameters): a query may change them.
    own: BTreeSet<String>,
    /// The member type of each enclosing `where`; the last is `it`.
    it: Vec<Ty>,
    texts: &'a BTreeSet<String>,
    errors: Vec<Diagnostic>,
    tiles: &'a mut BTreeSet<String>,
    /// Examples: an undefined upper-case name is `Unknown`, not an error.
    lenient: bool,
    /// The position of a call whose value a statement assigns to a local
    /// name: a keyed kernel there takes the name as its key (M 6.5.1).
    keyed: Option<Pos>,
}

/// Among the names `check` returns: the logic calls `pace` (M 6.1.2).
pub const CALLS_PACE: &str = "<pace()>";

/// Checks every RogueScript body; returns the tiles the logic names, and
/// `CALLS_PACE` when it calls `pace`.
pub fn check(m: &Model, r: &mut Report) -> BTreeSet<String> {
    let texts = text_keys(m);
    let mut tiles = BTreeSet::new();
    for decl in &m.code {
        check_decl(m, decl, &texts, &mut tiles, r, false);
    }
    tiles
}

/// Checks documentation examples, which name things they do not define:
/// an undefined upper-case name is `Unknown` instead of an error, and the
/// other checks, types included, hold.
pub fn check_examples(m: &Model, r: &mut Report) {
    let texts = text_keys(m);
    let mut tiles = BTreeSet::new();
    for decl in &m.code {
        check_decl(m, decl, &texts, &mut tiles, r, true);
    }
}

/// The inferred types of a declaration's parameters and locals, for tests
/// and tools.
pub fn local_types(m: &Model, decl: &Decl) -> BTreeMap<String, Ty> {
    let texts = text_keys(m);
    let mut tiles = BTreeSet::new();
    let mut r = Report::default();
    check_decl(m, decl, &texts, &mut tiles, &mut r, false)
}

fn text_keys(m: &Model) -> BTreeSet<String> {
    m.languages
        .iter()
        .flat_map(|f| {
            f.texts
                .iter()
                .map(move |t| names::qualify(f.namespace.as_deref(), t.key()))
        })
        .collect()
}

/// Checks one declaration; returns the locals of its (last) body.
fn check_decl(
    m: &Model,
    decl: &Decl,
    texts: &BTreeSet<String>,
    tiles: &mut BTreeSet<String>,
    r: &mut Report,
    lenient: bool,
) -> BTreeMap<String, Ty> {
    let item = decl.item.clone();
    let mut last = BTreeMap::new();
    let mut run = |ctx: Ctx, ret: bool, f: &mut dyn FnMut(&mut Body)| {
        let ret_ty = match ctx {
            Ctx::Command => Ty::Union(vec![Ty::Command, Ty::Bool, Ty::None]),
            Ctx::Ai => Ty::Union(vec![Ty::Command, Ty::None]),
            _ => Ty::Unknown,
        };
        let mut b = Body {
            m,
            decl,
            ctx,
            ret,
            ret_ty,
            locals: BTreeMap::new(),
            own: BTreeSet::new(),
            it: vec![],
            texts,
            errors: vec![],
            tiles: &mut *tiles,
            lenient,
            keyed: None,
        };
        f(&mut b);
        for e in b.errors {
            r.push(e);
        }
        last = b.locals;
    };
    match &item.kind {
        ItemKind::Component { fields, handlers } => {
            run(Ctx::Function, false, &mut |b| {
                b.params(fields);
                // a field is a value of generation, not state (RS 2.6)
                for f in fields.iter().filter(|f| f.ty.to_string() == "field") {
                    b.error(f.pos, format!("`{}`: a `field` is not state and cannot be a component's field (RS 2.6)", f.name));
                }
            });
            for h in handlers {
                // a component's handlers see its fields by name (RS 3.1)
                run(
                    Ctx::Handler {
                        before: h.phase == Phase::Before,
                    },
                    false,
                    &mut |b| {
                        b.params(fields);
                        b.handler(h, true);
                    },
                );
            }
        }
        ItemKind::Event { params } => run(Ctx::Function, false, &mut |b| b.params(params)),
        ItemKind::Handler(h) => run(
            Ctx::Handler {
                before: h.phase == Phase::Before,
            },
            false,
            &mut |b| b.handler(h, false),
        ),
        ItemKind::Function {
            present,
            query,
            params,
            ret,
            body,
        } => {
            let ctx = if *query {
                Ctx::Query
            } else if *present {
                Ctx::Present
            } else {
                Ctx::Function
            };
            run(ctx, ret.is_some(), &mut |b| {
                b.ret_ty = match ret {
                    Some(ReturnType::Type(t)) => b.written_type(item.pos, &t.to_string()),
                    Some(ReturnType::NameOrText) => Ty::Union(vec![Ty::Name, Ty::Text]),
                    Option::None => Ty::None,
                };
                b.params(params);
                b.body(body);
            });
        }
        ItemKind::Command {
            params,
            body,
            cost,
            anytime,
            ..
        } => run(Ctx::Command, true, &mut |b| {
            // without a turn a command takes no time and asks nothing (RS 7.1)
            if *anytime && *cost != Some(0) {
                b.error(item.pos, "an `anytime` command is `cost 0` (RS 7.1)");
            }
            if *anytime && let Some(p) = params.first() {
                b.error(p.pos, "an `anytime` command takes no parameters (RS 7.1)");
            }
            b.params(params);
            let counts = params
                .iter()
                .filter(|p| matches!(p.source, Some(Source::Count)))
                .collect::<Vec<_>>();
            if counts.len() > 1 {
                b.error(
                    counts[1].pos,
                    "a command has at most one `count` parameter (RS 12.1)",
                );
            }
            for p in counts.iter().filter(|p| p.ty.base != "number") {
                b.error(
                    p.pos,
                    format!("`count` is only for a `number` parameter, not `{}`", p.ty),
                );
            }
            // a click fills a parameter after those its source names (M 8.1)
            if let Some(ring) = crate::rt::verbs::source_ring(params)
                && let Some(first) = params.iter().find(|p| p.name == ring[0])
            {
                b.error(
                    first.pos,
                    format!(
                        "the sources of `{}` name each other in a ring (M 2.5)",
                        ring.join("`, `")
                    ),
                );
            }
            b.body(body);
        }),
        ItemKind::CommandAlias(call) => run(Ctx::Command, true, &mut |b| {
            if let ExprKind::Call(f, args) = &call.kind
                && let ExprKind::Name { name, root } = &f.kind
            {
                let def = b.name(f.pos, name, *root, &[Kind::Command]).cloned();
                let tys: Vec<Ty> = args.iter().map(|a| b.expr(&a.value)).collect();
                if let Some(d) = def {
                    b.upper_call(f.pos, &d, args, &tys);
                }
            }
        }),
        ItemKind::Ai { body } => run(Ctx::Ai, true, &mut |b| b.body(body)),
        ItemKind::Generator {
            params,
            size,
            body,
            tries,
        } => {
            run(Ctx::Generator, false, &mut |b| {
                b.params(params);
                // `size width x height` names `number` parameters (RS 8.1)
                for side in size.iter().flat_map(|(w, h)| [w, h]) {
                    if let Side::Param(n) = side {
                        match params.iter().find(|p| &p.name == n) {
                        Some(p) if p.ty.base == "number" => {}
                        Some(p) => b.error(
                            p.pos,
                            format!("`size` takes a `number` parameter, but `{n}` is a `{}` (RS 8.1)", p.ty),
                        ),
                        None => b.error(
                            item.pos,
                            format!("`size`: the generator has no parameter `{n}` (RS 8.1)"),
                        ),
                    }
                    }
                }
                // `seed key(…)` is read when the generation starts (RS 8.5)
                for k in tries.key.iter().flatten() {
                    let t = b.expr(k);
                    if matches!(t, Ty::Field | Ty::Area | Ty::Deck | Ty::Collection(_)) {
                        b.error(k.pos, format!("`seed key(…)` takes numbers, percents, names and texts, not a `{t}` (RS 8.5)"));
                    }
                }
                b.body(body);
            })
        }
        ItemKind::Map { generate, .. } => run(Ctx::Function, false, &mut |b| {
            if let ExprKind::Call(f, args) = &generate.kind
                && let ExprKind::Name { name, root } = &f.kind
            {
                let def = b.name(f.pos, name, *root, &[Kind::Generator]).cloned();
                let tys: Vec<Ty> = args.iter().map(|a| b.expr(&a.value)).collect();
                if let Some(ps) = def.as_ref().and_then(|d| b.user_params(d)) {
                    b.check_args(f.pos, &format!("`{name}`"), &ps, false, args, &tys);
                }
            } else {
                b.error(generate.pos, "`generate` takes a generator call");
            }
        }),
        ItemKind::Scene { params, body } => run(Ctx::Scene, false, &mut |b| {
            b.params(params);
            b.body(body);
        }),
        ItemKind::Timeline { params, timeline } => run(Ctx::Timeline, false, &mut |b| {
            b.params(params);
            for t in &timeline.tracks {
                b.rows(&t.rows);
                let len = t.looped.as_ref().map(literal_ms);
                b.timeline_rows(&t.rows, len, !timeline.background);
            }
            b.rows(&timeline.rows);
            b.timeline_rows(&timeline.rows, None, !timeline.background);
            if timeline.background {
                let all =
                    std::iter::once(&timeline.rows).chain(timeline.tracks.iter().map(|t| &t.rows));
                for rows in all {
                    b.background_rows(rows, timeline.realtime);
                }
                for t in &timeline.tracks {
                    if let Some(len) = &t.looped {
                        b.time_unit(len, timeline.realtime);
                    }
                }
            }
        }),
    }
    last
}

impl Body<'_> {
    fn error(&mut self, pos: Pos, msg: impl Into<String>) {
        self.errors.push(Diagnostic::error(
            &self.decl.file,
            pos.line,
            format!("column {}: {}", pos.col, msg.into()),
        ));
    }

    fn ns(&self) -> Option<&str> {
        self.decl.namespace.as_deref()
    }

    fn is_component(&self, name: &str) -> bool {
        self.m
            .resolve(self.ns(), name)
            .is_ok_and(|d| d.kind == Kind::Component)
    }

    /// A type as written; a bad type is reported once and is `Unknown`.
    fn written_type(&mut self, pos: Pos, text: &str) -> Ty {
        match types::parse(text, &|n| self.is_component(n)) {
            Ok(t) => t,
            Err(e) => {
                self.error(pos, e);
                Ty::Unknown
            }
        }
    }

    /// Declares parameters (or a component's fields) as typed locals.
    fn params(&mut self, params: &[Param]) {
        for p in params {
            let ty = self.written_type(p.pos, &p.ty.to_string());
            self.locals.insert(p.name.clone(), ty.clone());
            if let Some(d) = &p.default {
                self.expr(d);
            }
            // `in a..b` is a tool's range for a number or percent (RS 2.5)
            if let Some(w) = &p.within {
                let wt = self.expr(w);
                let ranged = matches!(ty, Ty::Number | Ty::Percent);
                let literal = matches!(&w.kind, ExprKind::Range(_, Some(_)));
                if !ranged || !literal {
                    self.error(p.pos, format!("`{} in …` takes a closed range such as `1..5` or `0%..100%` for a `number` or `percent` parameter, not `{w}` ({wt})", p.name));
                }
            }
            match &p.source {
                Some(Source::From(e)) | Some(Source::Ask(Some(e))) => {
                    self.expr(e);
                }
                Some(Source::Aim { range, at }) => {
                    self.expr(range);
                    if let Some(at) = at {
                        self.expr(at);
                    }
                }
                _ => {}
            }
        }
    }

    /// The parameter types of an event: an engine event's from M 9.6, a
    /// game event's from its declaration. A component's handler leaves out
    /// the subject.
    fn event_params(&self, event: &str, in_component: bool) -> Vec<Ty> {
        let mut tys: Vec<Ty> = if names::is_vocabulary(event) {
            sigs::engine_event(event)
                .map(|ps| ps.into_iter().map(|(_, t)| t).collect())
                .unwrap_or_default()
        } else {
            match self.m.resolve(self.ns(), event).map(|d| &d.source) {
                Ok(DefSource::Decl(d)) => match &d.item.kind {
                    ItemKind::Event { params } => params
                        .iter()
                        .map(|p| {
                            types::parse(&p.ty.to_string(), &|n| self.is_component(n))
                                .unwrap_or(Ty::Unknown)
                        })
                        .collect(),
                    _ => vec![],
                },
                _ => vec![],
            }
        };
        if in_component && !tys.is_empty() {
            tys.remove(0);
        }
        tys
    }

    fn handler(&mut self, h: &Handler, in_component: bool) {
        let engine = names::is_vocabulary(&h.event);
        if engine {
            if !crate::check::ENGINE_EVENTS.contains(&h.event.as_str()) {
                self.error(h.pos, format!("unknown engine event `{}`", h.event));
            } else if h.phase == Phase::Before {
                self.error(
                    h.pos,
                    format!("engine event `{}` has no `before` phase (RS 4.1)", h.event),
                );
            }
        } else if in_component
            && !self.lenient
            && let Err(e) = self.m.resolve_kind(self.ns(), &h.event, &[Kind::Event])
        {
            // top-level handlers' events are checked with the declarations (check.rs)
            self.error(h.pos, e);
        }
        let tys = self.event_params(&h.event, in_component);
        for (i, n) in h.names.iter().enumerate() {
            self.locals
                .insert(n.clone(), tys.get(i).cloned().unwrap_or(Ty::Unknown));
        }
        if let Some(w) = &h.when {
            self.cond(w);
        }
        self.body(&h.body);
    }

    fn body(&mut self, body: &[Stmt]) {
        let mut assigned = BTreeSet::new();
        collect_assigned(body, &mut assigned);
        for n in &assigned {
            self.locals.entry(n.clone()).or_insert(Ty::Unknown);
        }
        self.own.extend(assigned);
        for s in body {
            self.stmt(s);
        }
    }

    /// Gives a local its type at an assignment (RS 2.6): the first known
    /// type sticks, and an empty list takes its member type from its use.
    fn bind(&mut self, pos: Pos, name: &str, ty: Ty) {
        let old = self.locals.get(name).cloned().unwrap_or(Ty::Unknown);
        let new = match (&old, &ty) {
            (Ty::Unknown, _) | (Ty::None, _) => ty,
            (Ty::List(m), Ty::List(n)) if !m.is_known() => Ty::List(n.clone()),
            (_, Ty::Unknown) | (_, Ty::None) => old,
            (o, n) if types::fits(n, o) => old.clone(),
            // a number local may hold dice or a percentage's product
            (o, n) => {
                self.error(
                    pos,
                    format!(
                        "`{name}` has the type `{o}`; a `{n}` cannot be assigned to it (RS 2.6)"
                    ),
                );
                old.clone()
            }
        };
        self.locals.insert(name.to_string(), new);
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Assign { target, op, value } => {
                if self.ctx.pure() {
                    let root = root_word(target);
                    if !root.is_some_and(|r| self.own.contains(r)) {
                        let what = if self.ctx == Ctx::Query {
                            "a `query`"
                        } else {
                            "a `present fn`"
                        };
                        self.error(s.pos, format!("{what} does not change the game's state; `{target}` is not a local name of its own (M 9.2)"));
                    }
                }
                if let (ExprKind::Word(_), AssignOp::Set) = (&target.kind, op) {
                    self.keyed = Some(value.pos);
                }
                let vt = self.expr(value);
                self.keyed = None;
                match (&target.kind, op) {
                    (ExprKind::Word(w), AssignOp::Set) => self.bind(s.pos, w, vt),
                    (ExprKind::Word(w), AssignOp::Add) => {
                        // `l += v` adds to a list (RS 2.6)
                        if let Some(Ty::List(m)) = self.locals.get(w).cloned() {
                            if !m.is_known() {
                                self.locals.insert(w.clone(), Ty::list(vt));
                            } else if !types::fits(&vt, &m)
                                && !types::fits(&vt, &Ty::list((*m).clone()))
                            {
                                self.error(s.pos, format!("`{w}` has the type `list {m}`; a `{vt}` cannot be added to it (RS 2.6)"));
                            }
                        }
                    }
                    (ExprKind::Word(_), AssignOp::Sub) => {}
                    _ => self.assign_field(s.pos, target, *op, &vt),
                }
            }
            StmtKind::WaitInput { name, kind, arg } => {
                self.waits(s.pos, "`wait`");
                self.expr(arg);
                self.bind(
                    s.pos,
                    name,
                    if kind == "number" {
                        Ty::Number
                    } else {
                        Ty::Text
                    },
                );
            }
            StmtKind::OpenValue { call, .. } => {
                self.waits(s.pos, "`open`");
                self.open(call);
            }
            StmtKind::If { arms, otherwise } => {
                for (c, b) in arms {
                    self.cond(c);
                    self.stmts(b);
                }
                if let Some(b) = otherwise {
                    self.stmts(b);
                }
            }
            StmtKind::For { var, iter, body } => {
                self.open_range(iter, "`for`");
                let it = self.expr(iter);
                self.bind(s.pos, var, it.member());
                self.stmts(body);
            }
            StmtKind::Repeat { count, body } => {
                self.expr(count);
                self.stmts(body);
            }
            StmtKind::While { cond, body } => {
                self.cond(cond);
                self.stmts(body);
            }
            StmtKind::Break => {}
            StmtKind::Match { subject, cases } => {
                self.expr(subject);
                for (c, b) in cases {
                    if let Some(c) = c {
                        self.expr(c);
                    }
                    self.stmts(b);
                }
            }
            StmtKind::Choice(options) => {
                if !self.ctx.waits() {
                    self.error(s.pos, "`choice` belongs to a scene (RS 9.7)");
                }
                for o in options {
                    for a in &o.args {
                        self.expr(&a.value);
                    }
                    for e in o.hide.iter().chain(o.disabled.iter()) {
                        self.cond(e);
                    }
                    match &o.body {
                        OptionBody::Block(b) => self.stmts(b),
                        OptionBody::Adjust {
                            target,
                            range,
                            pool,
                        } => {
                            self.expr(target);
                            self.expr(range);
                            if let Some(p) = pool {
                                self.expr(p);
                            }
                        }
                    }
                }
            }
            StmtKind::Emit(call) => {
                if self.ctx.pure() {
                    self.error(s.pos, "`emit` changes the game's state and is not allowed in a `query` or `present fn` (M 9.2)");
                }
                match &call.kind {
                    ExprKind::Call(f, args) => {
                        let def = match &f.kind {
                            ExprKind::Name { name, root } => {
                                self.name(f.pos, name, *root, &[Kind::Event]).cloned()
                            }
                            _ => {
                                self.error(call.pos, "`emit` takes an event call such as `emit HIT(target, attacker, 1)`");
                                Option::None
                            }
                        };
                        let tys: Vec<Ty> = args.iter().map(|a| self.expr(&a.value)).collect();
                        if let Some(d) = def.filter(|d| d.kind == Kind::Event)
                            && let Some(ps) = self.user_params(&d)
                        {
                            self.check_args(
                                f.pos,
                                &format!("event `{}`", d.full),
                                &ps,
                                false,
                                args,
                                &tys,
                            );
                        }
                    }
                    _ => {
                        self.expr(call);
                    }
                }
            }
            StmtKind::Wait(arg) => {
                self.waits(s.pos, "`wait`");
                self.wait_arg(arg);
            }
            StmtKind::Open(call) => {
                self.waits(s.pos, "`open`");
                self.open(call);
            }
            StmtKind::Return(value) => match (value, self.ret) {
                (Some(_), false) => {
                    let msg = match self.ctx {
                        Ctx::Function | Ctx::Present => {
                            "a `fn` without a return type returns no value: add `-> type` or write `return` (RS 5.1)"
                        }
                        _ => "`return` takes no value here",
                    };
                    self.error(s.pos, msg);
                    self.expr(value.as_ref().unwrap());
                }
                (None, true) if matches!(self.ctx, Ctx::Query | Ctx::Ai) => {
                    self.error(s.pos, "a `query` or `ai` returns a value")
                }
                (Some(v), _) => {
                    let want = self.ret_ty.clone();
                    let t = self.typed(v, &want);
                    if !types::fits(&t, &want) {
                        self.error(
                            v.pos,
                            format!("`return {v}` gives a `{t}`; this returns `{want}`"),
                        );
                    }
                }
                _ => {}
            },
            StmtKind::Cancel => {
                if !matches!(self.ctx, Ctx::Handler { before: true }) {
                    self.error(s.pos, "`cancel` belongs to a `before` handler (RS 4)");
                }
            }
            StmtKind::Require(e) | StmtKind::Prefer(e) => {
                let word = if matches!(s.kind, StmtKind::Require(_)) {
                    "require"
                } else {
                    "prefer"
                };
                if self.ctx != Ctx::Generator {
                    self.error(s.pos, format!("`{word}` belongs to a generator (RS 8.5)"));
                }
                let t = self.expr(e);
                let ok = if word == "require" {
                    types::fits(&t, &Ty::Bool)
                } else {
                    types::fits(&t, &Ty::Number) || types::fits(&t, &Ty::Percent)
                };
                if !ok {
                    let want = if word == "require" {
                        "a `bool`"
                    } else {
                        "a `number` or `percent`"
                    };
                    self.error(
                        s.pos,
                        format!("`{word}` takes {want}, not a `{t}` (RS 8.5)"),
                    );
                }
            }
            StmtKind::Call(e) => {
                self.expr(e);
            }
        }
    }

    fn stmts(&mut self, b: &[Stmt]) {
        for s in b {
            self.stmt(s);
        }
    }

    fn waits(&mut self, pos: Pos, what: &str) {
        if !self.ctx.waits() {
            self.error(
                pos,
                format!(
                    "{what} is allowed only in a command or a coroutine scene (RS 5.1, M 6.1.6)"
                ),
            );
        }
    }

    fn wait_arg(&mut self, arg: &WaitArg) {
        match arg {
            WaitArg::Time(e) | WaitArg::Input { arg: e, .. } => {
                self.expr(e);
            }
            WaitArg::Scene(call) => {
                if let ExprKind::Call(f, args) = &call.kind {
                    if let ExprKind::Name { name, root } = &f.kind {
                        self.name(f.pos, name, *root, &[Kind::Scene]);
                    }
                    for a in args {
                        self.expr(&a.value);
                    }
                }
            }
            WaitArg::Confirm => {}
        }
    }

    fn open(&mut self, call: &Expr) {
        let (target, args) = match &call.kind {
            ExprKind::Call(f, args) => (f.as_ref(), args.as_slice()),
            _ => (call, &[][..]),
        };
        if let ExprKind::Name { name, root } = &target.kind {
            self.name(target.pos, name, *root, &[Kind::Menu, Kind::Panel]);
        } else {
            self.error(call.pos, "`open` takes a menu or a panel");
        }
        for a in args {
            self.expr(&a.value);
        }
    }

    /// RS 9.1–9.3: a duration takes a call that shows or changes cells a
    /// step at a time; a loop track has no marks, and its rows start and
    /// end within its length; a state change in a loop is warned of, as a
    /// skip leaves a foreground scene's loops out (RS 9.8). `looped` is the
    /// loop's length when it is written as a time, else `Some(None)`.
    fn timeline_rows(&mut self, rows: &[Row], looped: Option<Option<i64>>, fore: bool) {
        for r in rows {
            match r {
                Row::Mark { pos, .. } if looped.is_some() => {
                    self.error(*pos, "a loop track has no marks (RS 9.2)");
                }
                Row::Action {
                    time,
                    span,
                    action: Action::Call(c),
                    pos,
                    ..
                } => {
                    if span.is_some() && !self.shows(c) {
                        self.error(*pos, format!("`{c}` has nothing to show over a duration: a duration takes a presentation call, `move`, `tile`, `carve`, `spawn` or `destroy` (RS 9.1)"));
                    }
                    let Some(len) = looped else { continue };
                    let start = match time {
                        Some(Time::At(e)) => literal_ms(e),
                        _ => None,
                    };
                    let span_ms = span.as_ref().map(literal_ms).unwrap_or(Some(0));
                    if let (Some(len), Some(start), Some(span_ms)) = (len, start, span_ms)
                        && (start >= len || start + span_ms > len)
                    {
                        self.error(*pos, format!("the row goes over its loop's length ({len}ms): it starts before the length and ends at it at the latest (RS 9.3)"));
                    }
                    if fore
                        && let ExprKind::Call(f, _) = &c.kind
                        && let ExprKind::Word(n) = &f.kind
                        && matches!(sigs::kind_of(n), Some(sigs::FnKind::Changes))
                    {
                        self.errors.push(Diagnostic::warning(
                            &self.decl.file,
                            pos.line,
                            format!("column {}: `{n}` changes the state in a loop track, and a skip leaves loops out (RS 9.8)", pos.col),
                        ));
                    }
                }
                Row::When {
                    rows, otherwise, ..
                } => {
                    self.timeline_rows(rows, looped, fore);
                    self.timeline_rows(otherwise, looped, fore);
                }
                _ => {}
            }
        }
    }

    /// RS 9.9: a background scene's clock is rounds, written as bare
    /// numbers, or with `realtime` presentation time in `ms` and `s`; a
    /// realtime scene neither changes the state nor says a line.
    fn background_rows(&mut self, rows: &[Row], realtime: bool) {
        for r in rows {
            match r {
                Row::Action {
                    time,
                    span,
                    action,
                    pos,
                    ..
                } => {
                    if let Some(Time::At(e) | Time::After(e)) = time {
                        self.time_unit(e, realtime);
                    }
                    if let Some(e) = span {
                        self.time_unit(e, realtime);
                    }
                    let Action::Call(c) = action else { continue };
                    if realtime && !self.presents(c) {
                        self.error(*pos, format!("`{c}` changes the state or the log, and a realtime background scene only presents (RS 9.9)"));
                    }
                }
                Row::When {
                    rows, otherwise, ..
                } => {
                    self.background_rows(rows, realtime);
                    self.background_rows(otherwise, realtime);
                }
                Row::Mark { .. } => {}
            }
        }
    }

    fn time_unit(&mut self, e: &Expr, realtime: bool) {
        match (&e.kind, realtime) {
            (ExprKind::Time(_, t), false) => self.error(e.pos, format!("`{t}`: a background scene counts rounds as bare numbers; presentation time is for `background realtime` (RS 9.9)")),
            (ExprKind::Int(n), true) => self.error(e.pos, format!("`{n}`: a realtime background scene counts presentation time in `ms` or `s` (RS 9.9)")),
            _ => {}
        }
    }

    /// Is a call presentation only (RS 9.9)? `say` waits for the player,
    /// and `log` writes the game's log, which a save keeps.
    fn presents(&self, c: &Expr) -> bool {
        let ExprKind::Call(f, _) = &c.kind else {
            return false;
        };
        match &f.kind {
            ExprKind::Word(n) => {
                !matches!(n.as_str(), "say" | "log") && sigs::kind_of(n) == Some(sigs::FnKind::Present)
            }
            ExprKind::Name { name, .. } => self
                .m
                .resolve(self.decl.namespace.as_deref(), name)
                .ok()
                .is_some_and(|d| {
                    matches!(&d.source, DefSource::Decl(x) if matches!(x.item.kind, ItemKind::Function { present: true, .. }))
                }),
            _ => false,
        }
    }

    /// Does a call show something, or change cells a step at a time, over
    /// a timeline row's duration (RS 9.1)?
    fn shows(&self, c: &Expr) -> bool {
        let ExprKind::Call(f, _) = &c.kind else {
            return false;
        };
        match &f.kind {
            ExprKind::Word(n) => {
                // `say` and `log` take no duration (RS 9.6)
                matches!(n.as_str(), "move" | "tile" | "carve" | "spawn" | "destroy")
                    || (sigs::kind_of(n) == Some(sigs::FnKind::Present) && !matches!(n.as_str(), "say" | "log"))
            }
            ExprKind::Name { name, .. } => self
                .m
                .resolve(self.decl.namespace.as_deref(), name)
                .ok()
                .is_some_and(|d| {
                    matches!(&d.source, DefSource::Decl(x) if matches!(x.item.kind, ItemKind::Function { present: true, .. }))
                }),
            _ => false,
        }
    }

    fn rows(&mut self, rows: &[Row]) {
        for r in rows {
            match r {
                Row::Action { when, action, .. } => {
                    if let Some(w) = when {
                        self.cond(w);
                    }
                    match action {
                        Action::Call(c) => {
                            self.expr(c);
                        }
                        Action::Wait(w) => self.wait_arg(w),
                    }
                }
                Row::When {
                    cond,
                    rows,
                    otherwise,
                    ..
                } => {
                    self.cond(cond);
                    self.rows(rows);
                    self.rows(otherwise);
                }
                Row::Mark { .. } => {}
            }
        }
    }

    /// Resolves an upper-case name and checks its kind; `kinds` empty takes
    /// any kind, also text keys.
    fn name(&mut self, pos: Pos, name: &str, root: bool, kinds: &[Kind]) -> Option<&Def> {
        let written = if root {
            format!(".{name}")
        } else {
            name.to_string()
        };
        let m = self.m;
        match m.resolve(self.ns(), &written) {
            Ok(def) => {
                if def.kind == Kind::Tile {
                    self.tiles.insert(def.full.clone());
                }
                if !kinds.is_empty() && !kinds.contains(&def.kind) {
                    let want: Vec<String> = kinds.iter().map(|k| k.to_string()).collect();
                    let msg = format!(
                        "`{}` is a {} ({}), not a {}",
                        def.full,
                        def.kind,
                        def.place(),
                        want.join(" or ")
                    );
                    self.error(pos, msg);
                }
                Some(def)
            }
            Err(e) => {
                if self.lenient
                    || (kinds.is_empty()
                        && names::candidates(self.ns(), &written)
                            .iter()
                            .any(|c| self.texts.contains(c)))
                {
                    return None;
                }
                self.error(pos, e);
                None
            }
        }
    }

    /// The type of a bare upper-case name (RS 2.6): a constant has its
    /// value's type, a deck or table is a source, and other definitions are
    /// names.
    fn name_ty(&self, def: Option<&Def>) -> Ty {
        let Some(def) = def else { return Ty::Name };
        match def.kind {
            Kind::Deck => Ty::Deck,
            Kind::Table => Ty::Table,
            Kind::Constant => match &def.source {
                DefSource::Row(row) => literal_ty(row.rest(1)),
                _ => Ty::Unknown,
            },
            _ => Ty::Name,
        }
    }

    fn expr(&mut self, e: &Expr) -> Ty {
        use ExprKind::*;
        match &e.kind {
            Int(_) => Ty::Number,
            Dice(..) => Ty::Dice,
            Time(..) => Ty::Time,
            Percent(_) => Ty::Percent,
            Size(..) => Ty::Size,
            Str(_) => Ty::Text,
            Bool(_) => Ty::Bool,
            None => Ty::None,
            All => Ty::All,
            EmptyDict => Ty::Dict(Box::new(Ty::Unknown), Box::new(Ty::Unknown)),
            Name { name, root } => {
                let def = self.name(e.pos, name, *root, &[]).cloned();
                if def.is_none() && self.lenient {
                    return Ty::Unknown;
                }
                self.name_ty(def.as_ref())
            }
            Word(w) => self.word(e.pos, w),
            Wild { name, root, .. } => {
                let prefix = format!("{}{name}.", if *root { "." } else { "" });
                let hits = names::candidates(self.ns(), name).iter().any(|c| {
                    let p = format!("{c}.");
                    self.m.defs.keys().any(|k| k.starts_with(&p))
                        || self.texts.iter().any(|k| k.starts_with(&p))
                });
                if !hits {
                    self.error(e.pos, format!("wildcard `{prefix}*` matches no names"));
                }
                Ty::Collection(Member::Name)
            }
            List(items) => {
                let mut member = Ty::Unknown;
                for i in items {
                    let t = self.expr(i);
                    if !member.is_known() {
                        member = t;
                    } else if t.is_known() && !types::fits(&t, &member) && !types::fits(&member, &t)
                    {
                        self.error(i.pos, format!("a list holds one type: `{i}` is a `{t}` among `{member}` members (RS 2.6)"));
                    }
                }
                Ty::list(member)
            }
            Field(..) => self.path(e),
            TileIndex(base, _) => {
                self.expr(base);
                Ty::Name
            }
            Call(f, args) => self.call(e, f, args),
            Subscript(a, i) => {
                let at = self.expr(a);
                self.expr(i);
                match at {
                    Ty::List(m) => *m,
                    Ty::Dict(_, v) => *v,
                    // a field's value at a cell (RS 2.6)
                    Ty::Field => Ty::Percent,
                    _ => Ty::Unknown,
                }
            }
            Binary(op, a, b) => {
                // `game.choice` compares with an item of the `title` menu
                // written bare (D 3.3)
                if matches!(op, BinOp::Eq | BinOp::Ne) {
                    for (x, y) in [(a, b), (b, a)] {
                        if is_game_choice(x)
                            && let Some(name) = self.bare_label(y)
                        {
                            let keys = self.title_keys();
                            if !keys.iter().any(|k| k == name) {
                                let msg = format!(
                                    "`{name}` is not an item of the game's `title` menu (`game.choice`, D 3.3){}",
                                    if keys.is_empty() {
                                        ": the game has no `title`".to_string()
                                    } else {
                                        format!(": {}", keys.join(", "))
                                    }
                                );
                                self.error(y.pos, msg);
                            }
                            return Ty::Bool;
                        }
                    }
                }
                // a label compares with a label value (RS 2.6)
                let (ta, tb) = if matches!(op, BinOp::Eq | BinOp::Ne) {
                    if self.bare_label(a).is_some() {
                        let tb = self.expr(b);
                        (self.typed(a, &tb), tb)
                    } else {
                        let ta = self.expr(a);
                        (ta.clone(), self.typed(b, &ta))
                    }
                } else {
                    (self.expr(a), self.expr(b))
                };
                binary_ty(*op, &ta, &tb).unwrap_or_else(|m| {
                    self.error(e.pos, m);
                    Ty::Unknown
                })
            }
            In(a, b) => {
                // an item of the menus from `title` to `new_game`, written
                // bare (D 3.3)
                if is_game_field(b, "choices")
                    && let Some(name) = self.bare_label(a)
                {
                    let keys = self.title_flow_keys();
                    if !keys.iter().any(|k| k == name) {
                        self.error(
                            a.pos,
                            format!(
                                "`{name}` is not an item of the menus the game's `title` opens (`game.choices`, D 3.3)"
                            ),
                        );
                    }
                    return Ty::Bool;
                }
                self.expr(a);
                self.expr(b);
                Ty::Bool
            }
            Is(a, b) => {
                self.expr(a);
                self.expr(b);
                Ty::Bool
            }
            Neg(a) => match self.expr(a) {
                // a die rolls before it turns (RS 5.3)
                Ty::Dice => Ty::Number,
                t @ (Ty::Number | Ty::Percent | Ty::Dir | Ty::Side) => t,
                t if known(&t) => {
                    self.error(
                        e.pos,
                        format!(
                            "`-` takes a number, a percent or a direction, not a `{t}` (RS 5.3)"
                        ),
                    );
                    Ty::Unknown
                }
                _ => Ty::Unknown,
            },
            Not(a) => {
                let t = self.expr(a);
                if known(&t) && t != Ty::Bool {
                    self.error(
                        e.pos,
                        format!("`not` takes a truth value, not a `{t}` (RS 5.3)"),
                    );
                }
                Ty::Bool
            }
            Range(a, b) => {
                let index = matches!(a.kind, TileIndex(..));
                self.expr(a);
                if let Some(b) = b {
                    self.expr(b);
                }
                // a tile index range is a set of tile names (RS 2.6)
                if index {
                    Ty::Collection(Member::Name)
                } else {
                    Ty::Range
                }
            }
            Has {
                subject, component, ..
            } => {
                self.expr(subject);
                if names::is_vocabulary(component) {
                    if !ENGINE_COMPONENTS.contains(&component.as_str()) {
                        self.error(
                            e.pos,
                            format!("`has {component}`: no engine component `{component}`"),
                        );
                    }
                } else {
                    self.name(e.pos, component, false, &[Kind::Component]);
                }
                Ty::Bool
            }
            Where(a, b) => {
                let ta = self.expr(a);
                self.it.push(ta.member());
                self.cond(b);
                self.it.pop();
                ta
            }
        }
    }

    fn word(&mut self, pos: Pos, w: &str) -> Ty {
        if w == "it" {
            return match self.it.last() {
                Some(t) => t.clone(),
                Option::None => {
                    self.error(pos, "`it` is the member inside `where` (RS 5.3)");
                    Ty::Unknown
                }
            };
        }
        if let Some(t) = self.locals.get(w) {
            return t.clone();
        }
        match w {
            "self" | "holder" | "actor" | "player" => return Ty::Entity,
            "camera" => return Ty::Camera,
            "players" => return Ty::Collection(Member::Entity),
            _ => {}
        }
        if CONTEXT.contains(&w) || VALUES.contains(&w) {
            return Ty::Unknown;
        }
        // an engine component's name, as in `remove(e, seat)` (M 9.5); an
        // engine function of the same name (`label`, `light`) still needs
        // its call
        if ENGINE_COMPONENTS.contains(&w) && engine_function(w).is_none() {
            return Ty::Name;
        }
        if DIRS.contains(&w) {
            return Ty::Dir;
        }
        if SIDES.contains(&w) {
            return Ty::Side;
        }
        if engine_function(w).is_some() {
            self.error(
                pos,
                format!("`{w}` is an engine function: call it with `{w}(…)`"),
            );
        } else {
            self.error(
                pos,
                format!("unknown name `{w}`: not a parameter, a local name or a context name"),
            );
        }
        Ty::Unknown
    }

    /// A field path such as `target.HP.now`, `game.KING_QUEST`, `p.x` or
    /// `w.range` (RS 3.3): upper-case parts match the longest component
    /// name, the rest are fields.
    fn path(&mut self, e: &Expr) -> Ty {
        let mut parts = Vec::new();
        let mut root = e;
        while let ExprKind::Field(base, part) = &root.kind {
            parts.push(part.as_str());
            root = base;
        }
        parts.reverse();
        // a tile variant: `GATE.open`, `STAIR.down`
        if let ExprKind::Name { name, root: r } = &root.kind {
            let def = self.name(root.pos, name, *r, &[]).cloned();
            if def.as_ref().is_some_and(|d| d.kind == Kind::Tile)
                && parts.iter().all(|p| names::is_vocabulary(p))
            {
                return Ty::Name;
            }
            return Ty::Unknown;
        }
        let record = match &root.kind {
            ExprKind::Word(w)
                if ["game", "profile", "map"].contains(&w.as_str())
                    && !self.locals.contains_key(w) =>
            {
                Some(w.as_str())
            }
            _ => Option::None,
        };
        let mut cur = match record {
            Some(_) => Ty::Unknown,
            Option::None => self.expr(root),
        };
        let mut i = 0;
        if let Some(rec) = record {
            match parts.first() {
                Some(p) if rec == "game" && names::is_vocabulary(p) => {
                    cur = sigs::game_field(p).unwrap_or(Ty::Unknown);
                    i = 1;
                }
                // map variables are set by generators (D 8.4)
                _ if rec == "map" => return Ty::Unknown,
                Some(_) => cur = Ty::Entity,
                Option::None => return Ty::Unknown,
            }
        }
        while i < parts.len() {
            let p = parts[i];
            let next = match &cur {
                Ty::Entity if names::is_part(p) => {
                    // the longest run of upper-case parts that is a component
                    let upper = parts[i..].iter().take_while(|q| names::is_part(q)).count();
                    let found = (1..=upper).rev().find_map(|n| {
                        let name = parts[i..i + n].join(".");
                        self.m
                            .resolve(self.ns(), &name)
                            .ok()
                            .filter(|d| d.kind == Kind::Component)
                            .map(|d| (n, d.full.clone()))
                    });
                    match found {
                        Some((n, full)) => {
                            i += n - 1;
                            Ty::Component(Some(full))
                        }
                        Option::None => {
                            if !self.lenient {
                                self.error(e.pos, format!("`{}`: no component `{p}` (RS 3.3)", e));
                            }
                            return Ty::Unknown;
                        }
                    }
                }
                Ty::Entity
                    if ENGINE_COMPONENTS.contains(&p) && sigs::field(&Ty::Entity, p).is_none() =>
                {
                    Ty::Component(Some(p.to_string()))
                }
                Ty::Component(Some(c)) => self.component_field(c, p),
                Ty::Table => {
                    self.error(e.pos, format!("`{e}`: a table has no fields; only `draw` and `spawn` take a table (RS 5.5)"));
                    return Ty::Unknown;
                }
                t => sigs::field(t, p).unwrap_or(Ty::Unknown),
            };
            cur = next;
            i += 1;
        }
        cur
    }

    /// A field's type in a component value (D 5.1, D 5.3).
    fn component_field(&self, component: &str, field: &str) -> Ty {
        if names::is_vocabulary(component) {
            return sigs::engine_component_field(component, field).unwrap_or(Ty::Unknown);
        }
        let Some(def) = self.m.defs.get(component) else {
            return Ty::Unknown;
        };
        let ns = def.full.rsplit_once('.').map(|(n, _)| n.to_string());
        component_fields(def)
            .into_iter()
            .find(|f| f.name == field)
            .map(|f| {
                types::parse(&f.ty, &|n| {
                    self.m
                        .resolve(ns.as_deref(), n)
                        .is_ok_and(|d| d.kind == Kind::Component)
                })
                .unwrap_or(Ty::Unknown)
            })
            .unwrap_or(Ty::Unknown)
    }

    fn call(&mut self, e: &Expr, f: &Expr, args: &[Arg]) -> Ty {
        match &f.kind {
            ExprKind::Name { name, root } => {
                let callable = [
                    Kind::Function,
                    Kind::Query,
                    Kind::Command,
                    Kind::Ai,
                    Kind::Generator,
                    Kind::Scene,
                    Kind::Entity,
                    Kind::Component,
                ];
                let def = self.name(f.pos, name, *root, &callable).cloned();
                if self.ctx.pure()
                    && let Some(def) = &def
                    && let DefSource::Decl(d) = &def.source
                    && let ItemKind::Function {
                        present,
                        query: false,
                        ..
                    } = &d.item.kind
                    && !(*present && self.ctx == Ctx::Present)
                {
                    self.error(f.pos, format!("`{}` is a `fn` that may change the game's state; a `query` or `present fn` calls only queries (M 9.2)", def.full));
                }
                // a label parameter takes a label as written (RS 2.6)
                let ps = def.as_ref().and_then(|d| self.user_params(d));
                let mut next = 0;
                let mut tys = Vec::new();
                for a in args {
                    let want = match (&a.name, &ps) {
                        (Some(n), Some(ps)) => ps.iter().find(|p| &p.0 == n).map(|p| p.1.clone()),
                        (Option::None, Some(ps)) => {
                            next += 1;
                            ps.get(next - 1).map(|p| p.1.clone())
                        }
                        _ => Option::None,
                    };
                    tys.push(self.typed(&a.value, &want.unwrap_or(Ty::Unknown)));
                }
                if let Some(d) = &def {
                    self.upper_call(f.pos, d, args, &tys);
                }
                def.map(|d| self.call_ty(&d)).unwrap_or(Ty::Unknown)
            }
            ExprKind::Word(w) => {
                let w = w.clone();
                if ENGINE_COMPONENTS.contains(&w.as_str()) && engine_function(&w).is_none() {
                    // `ai(behavior: FOLLOWER)` is a component value (M 3.4)
                    return self.engine_component_value(f.pos, &w, args);
                }
                let mut tys = Vec::new();
                for (i, a) in args.iter().enumerate() {
                    // `remove(e, blocks)`, `add(e, blocks(move))`: the
                    // component, though an engine function has its name (M 9.5)
                    if ["add", "remove"].contains(&w.as_str())
                        && (a.name.as_deref() == Some("k") || (i == 1 && a.name.is_none()))
                        && let Some(t) = self.component_arg(a)
                    {
                        tys.push((a.name.clone(), t));
                        continue;
                    }
                    // a label the call makes must not be a general name (D 2.1, D 8.5)
                    if ["tile", "tag", "name_area"].contains(&w.as_str())
                        && self.is_label_arg(&w, a, args)
                        && let ExprKind::Name { name, .. } = &a.value.kind
                        && let Ok(d) = self.m.resolve(self.ns(), name)
                    {
                        let msg = format!(
                            "`{name}` is a {} ({}); a label is not a general name (D 2.1, D 8.5)",
                            d.kind,
                            d.place()
                        );
                        self.error(a.value.pos, msg);
                    }
                    let t = if self.is_label_arg(&w, a, args) {
                        Ty::Unknown
                    } else {
                        self.expr(&a.value)
                    };
                    tys.push((a.name.clone(), t));
                }
                // `palette(GLOW, to: RED)`: both are colors of the style
                // (D 9.1)
                if w == "palette" && !self.lenient {
                    for a in args {
                        if let ExprKind::Name { name, .. } = &a.value.kind
                            && let Err(e) = self.m.resolve_kind(self.ns(), name, &[Kind::Color])
                        {
                            self.error(a.value.pos, e);
                        }
                    }
                }
                if ["choose", "pick", "shuffled"].contains(&w.as_str())
                    && let Some(a) = args.first()
                {
                    self.open_range(&a.value, &format!("`{w}`"));
                }
                if ["say", "log", "text_of"].contains(&w.as_str()) {
                    self.text_args(f.pos, &w, args);
                }
                let arg_exprs: Vec<&Expr> = args.iter().map(|a| &a.value).collect();
                self.engine_call(f.pos, &w, args.first().map(|a| &a.value), &tys, &arg_exprs)
            }
            ExprKind::Field(recv, w) if names::is_vocabulary(w) => {
                // a chain call `x.f(a)` is `f(x, a)` (RS 2.7)
                let mut tys = vec![(Option::None, self.expr(recv))];
                for a in args {
                    let t = self.expr(&a.value);
                    tys.push((a.name.clone(), t));
                }
                if ["choose", "pick", "shuffled"].contains(&w.as_str()) {
                    self.open_range(recv, &format!("`{w}`"));
                }
                let mut arg_exprs: Vec<&Expr> = vec![recv];
                arg_exprs.extend(args.iter().map(|a| &a.value));
                self.engine_call(f.pos, w, Some(recv), &tys, &arg_exprs)
            }
            _ => {
                self.error(e.pos, format!("`{f}` cannot be called"));
                self.expr(f);
                Ty::Unknown
            }
        }
    }

    /// A bare name no lookup finds: a label where the type is `label`.
    /// The keys of the game's `title` menu's items (D 3.3).
    fn title_keys(&self) -> Vec<String> {
        let Some(g) = self.m.named_game() else {
            return vec![];
        };
        let Some(title) = g.items.iter().find(|i| i.key() == "title") else {
            return vec![];
        };
        let Some(word) = title.word(1) else {
            return vec![];
        };
        let Ok(d) = self.m.resolve(g.namespace.as_deref(), word) else {
            return vec![];
        };
        d.block()
            .map(|b| b.items.iter().map(|i| i.key().to_string()).collect())
            .unwrap_or_default()
    }

    /// The items of the `title` menu and of the menus its items open, on
    /// and on: the names `game.choices` holds (D 3.3).
    fn title_flow_keys(&self) -> Vec<String> {
        let Some(g) = self.m.named_game() else {
            return vec![];
        };
        let Some(title) = g
            .items
            .iter()
            .find(|i| i.key() == "title")
            .and_then(|t| t.word(1))
        else {
            return vec![];
        };
        let mut keys = vec![];
        let mut seen = vec![];
        let mut todo = vec![title.to_string()];
        while let Some(menu) = todo.pop() {
            let Ok(d) = self.m.resolve(g.namespace.as_deref(), &menu) else {
                continue;
            };
            if seen.contains(&d.full) {
                continue;
            }
            seen.push(d.full.clone());
            let Some(b) = d.block() else {
                continue;
            };
            for i in &b.items {
                keys.push(i.key().to_string());
                if i.word(1) == Some("open")
                    && let Some(next) = i.word(2)
                {
                    todo.push(next.to_string());
                }
            }
        }
        keys
    }

    fn bare_label<'e>(&self, e: &'e Expr) -> Option<&'e str> {
        match &e.kind {
            ExprKind::Name { name, root: false } if self.m.resolve(self.ns(), name).is_err() => {
                Some(name)
            }
            _ => Option::None,
        }
    }

    /// An expression's type where `want` is expected: where a `label` is
    /// expected, a bare name is a label of the map, not a general name
    /// (RS 2.6, D 8.5).
    fn typed(&mut self, e: &Expr, want: &Ty) -> Ty {
        if *want == Ty::Label && self.bare_label(e).is_some() {
            return Ty::Label;
        }
        self.expr(e)
    }

    /// The type of `NAME(…)` by the name's kind (RS 2.8).
    fn call_ty(&self, def: &Def) -> Ty {
        match def.kind {
            Kind::Command | Kind::Ai => Ty::Command,
            Kind::Scene => Ty::Scene,
            Kind::Component => Ty::Component(Some(def.full.clone())),
            Kind::Entity => Ty::Card,
            Kind::Function | Kind::Query => match &def.source {
                DefSource::Decl(d) => match &d.item.kind {
                    ItemKind::Function {
                        ret: Some(ReturnType::Type(t)),
                        ..
                    } => {
                        let ns = d.namespace.clone();
                        types::parse(&t.to_string(), &|n| {
                            self.m
                                .resolve(ns.as_deref(), n)
                                .is_ok_and(|d| d.kind == Kind::Component)
                        })
                        .unwrap_or(Ty::Unknown)
                    }
                    ItemKind::Function {
                        ret: Some(ReturnType::NameOrText),
                        ..
                    } => Ty::Union(vec![Ty::Name, Ty::Text]),
                    ItemKind::Function {
                        ret: Option::None, ..
                    } => Ty::None,
                    _ => Ty::Unknown,
                },
                _ => Ty::Unknown,
            },
            _ => Ty::Unknown,
        }
    }

    /// An engine component's value: `ai(behavior: FOLLOWER)`, and
    /// `blocks(move, sight)`, whose values are written as in data (M 3.4).
    fn engine_component_value(&mut self, pos: Pos, w: &str, args: &[Arg]) -> Ty {
        if w == "blocks" {
            for a in args {
                if a.name.is_some()
                    || !matches!(a.value.kind, ExprKind::Name { .. } | ExprKind::Word(_))
                {
                    self.error(
                        a.value.pos,
                        "`blocks(…)` takes what it blocks as written: `move`, `sight` or a movement mode (M 3.4)",
                    );
                }
            }
            return Ty::Component(Some(w.to_string()));
        }
        let tys: Vec<Ty> = args
            .iter()
            .map(|a| {
                if self.is_label_arg(w, a, args) {
                    Ty::Unknown
                } else {
                    self.expr(&a.value)
                }
            })
            .collect();
        let fields = crate::fields::engine_component(w).unwrap_or_default();
        let ps: Vec<(String, Ty, bool)> = fields
            .iter()
            .map(|fd| {
                (
                    fd.name.clone(),
                    sigs::engine_component_field(w, &fd.name).unwrap_or(Ty::Unknown),
                    true,
                )
            })
            .collect();
        self.check_args(pos, &format!("`{w}`"), &ps, false, args, &tys);
        Ty::Component(Some(w.to_string()))
    }

    /// `add`'s and `remove`'s component argument: an engine component's
    /// name or value, also where an engine function has the same name
    /// (`blocks`, `label`, `light`; M 9.5).
    fn component_arg(&mut self, a: &Arg) -> Option<Ty> {
        match &a.value.kind {
            ExprKind::Word(w) if ENGINE_COMPONENTS.contains(&w.as_str()) => Some(Ty::Name),
            ExprKind::Call(f, args) => match &f.kind {
                ExprKind::Word(w) if ENGINE_COMPONENTS.contains(&w.as_str()) => {
                    let w = w.clone();
                    Some(self.engine_component_value(f.pos, &w, args))
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// Label arguments are names of the map, not general names (D 8.5), and
    /// movement modes (`mode: MISSILE`, `blocks(p, WALK)`) are not defined
    /// anywhere (D 7.5).
    fn is_label_arg(&self, f: &str, a: &Arg, args: &[Arg]) -> bool {
        let named = |n: &str| a.name.as_deref() == Some(n);
        let first = std::ptr::eq(a, &args[0]);
        let second = args.len() > 1 && std::ptr::eq(a, &args[1]);
        let is_name = matches!(a.value.kind, ExprKind::Name { .. });
        let label = (f == "label" && first)
            || (["tag", "name_area"].contains(&f) && (second || named("n")))
            || (["travel", "spawn"].contains(&f) && named("at"))
            || (f == "travel" && named("align"))
            || (f == "tile" && named("label"));
        let mode = (["ray", "movement"].contains(&f) && named("mode"))
            || (f == "blocks" && (second || named("what")));
        is_name && (label || mode)
    }

    /// Checks an engine call's kind against the body and gives its type
    /// from the version the arguments select (M 9.2).
    fn engine_call(
        &mut self,
        pos: Pos,
        w: &str,
        receiver: Option<&Expr>,
        args: &[(Option<String>, Ty)],
        exprs: &[&Expr],
    ) -> Ty {
        let Some(kind) = engine_function(w) else {
            if self.locals.contains_key(w) {
                self.error(pos, format!("`{w}` is a local name and cannot be called"));
            } else {
                self.error(pos, format!("unknown engine function `{w}` (M 9.3)"));
            }
            return Ty::Unknown;
        };
        // a random kernel's key: `key:` or the local name assigned (M 6.5.1)
        if ["value_noise", "sprinkle", "river", "cells"].contains(&w)
            && !args.iter().any(|(n, _)| n.as_deref() == Some("key"))
            && self.keyed != Some(pos)
        {
            self.error(pos, format!("`{w}` needs a key: assign it to a local name (`wet = {w}(…)`) or give `key: \"…\"` (M 6.5.1)"));
        }
        if w == "external" && self.ctx != Ctx::Generator {
            self.error(pos, "`external` is allowed only in a generator (M 9.3)");
        }
        if w == "pace" {
            self.tiles.insert(CALLS_PACE.to_string());
        }
        // the hurry and the pace run the game's `rest` command (M 6.1.2)
        if (w == "hurry" || w == "pace")
            && crate::rt::travel::TravelFields::read(self.m).rest.is_none()
        {
            self.errors.push(Diagnostic::warning(
                &self.decl.file,
                pos.line,
                format!(
                    "column {}: `{w}` runs the `game` block's `rest` command, and the game has none (M 6.1.2)",
                    pos.col
                ),
            ));
        }
        if self.ctx.pure() {
            let local = receiver.is_some_and(|r| self.local_value(r));
            let bad = match kind {
                FnKind::Changes => true,
                FnKind::ChangesReceiver => {
                    !(local || w == "draw" && receiver.is_some_and(|r| self.is_table(r)))
                }
                FnKind::Present => self.ctx == Ctx::Query && w != "reveal",
                FnKind::Query => false,
            };
            if bad {
                let what = if self.ctx == Ctx::Query {
                    "a `query`"
                } else {
                    "a `present fn`"
                };
                let why = match kind {
                    FnKind::Present => "is presentation",
                    FnKind::ChangesReceiver => {
                        "changes its receiver, which is not a local copy or list"
                    }
                    _ => "changes the game's state",
                };
                self.error(
                    pos,
                    format!("`{w}` {why}; it is not allowed in {what} (M 9.2)"),
                );
            }
        }
        let fitting: Vec<&Sig> = sigs::versions(w)
            .into_iter()
            .filter(|s| fits_version(s, args))
            .collect();
        if fitting.is_empty() {
            self.no_version(pos, w, args, exprs);
            return Ty::Unknown;
        }
        let context = fitting[0].context;
        let allowed = match context {
            sigs::Context::Anywhere => true,
            // a generator's kernels also run in a `fn` it calls, a painter
            // (M 9.3, STD 10.3); the run checks that a generation is on
            sigs::Context::Generator => matches!(self.ctx, Ctx::Generator | Ctx::Function),
            sigs::Context::Coroutine => matches!(self.ctx, Ctx::Scene | Ctx::Timeline),
            sigs::Context::QueryOrPresent => self.ctx.pure(),
        };
        if !allowed && w != "external" {
            let where_ = match context {
                sigs::Context::Coroutine => "a coroutine scene or a timeline",
                sigs::Context::QueryOrPresent => "a `query` or `present fn`",
                _ => "a generator or a `fn` it calls",
            };
            self.error(pos, format!("`{w}` is allowed only in {where_} (M 9.3)"));
        }
        match prefer_exact(&fitting, args) {
            Some(sig) => ret_ty(sig, w, args),
            Option::None => Ty::Unknown,
        }
    }

    /// No version of an engine function takes these arguments: a single
    /// version reports what does not fit, several are listed (M 9.2).
    fn no_version(&mut self, pos: Pos, w: &str, args: &[(Option<String>, Ty)], exprs: &[&Expr]) {
        let versions = sigs::versions(w);
        if let [sig] = versions.as_slice() {
            let ps: Vec<(String, Ty, bool)> = sig
                .params
                .iter()
                .map(|p| (p.name.clone(), p.ty.clone(), p.optional))
                .collect();
            let call_args: Vec<Arg> = args
                .iter()
                .zip(exprs)
                .map(|((n, _), e)| Arg {
                    name: n.clone(),
                    value: (*e).clone(),
                })
                .collect();
            let tys: Vec<Ty> = args.iter().map(|(_, t)| t.clone()).collect();
            let before = self.errors.len();
            self.check_args(pos, &format!("`{w}`"), &ps, sig.rest, &call_args, &tys);
            if self.errors.len() > before {
                return;
            }
        }
        let given: Vec<String> = args
            .iter()
            .map(|(n, t)| match n {
                Some(n) => format!("{n}: {t}"),
                Option::None => t.to_string(),
            })
            .collect();
        let list: Vec<String> = versions
            .iter()
            .map(|s| {
                s.text
                    .split_once(' ')
                    .map(|(_, r)| r.to_string())
                    .unwrap_or_default()
            })
            .collect();
        self.error(
            pos,
            format!(
                "no version of `{w}` takes ({}); versions: {} (M 9.2)",
                given.join(", "),
                list.join(" · ")
            ),
        );
    }

    /// A condition is a truth value.
    fn cond(&mut self, e: &Expr) {
        let t = self.expr(e);
        if !types::fits(&t, &Ty::Bool) {
            self.error(
                e.pos,
                format!("a condition is a `bool`, not a `{t}`: `{e}`"),
            );
        }
    }

    /// A constant open range where a producing use needs both ends (RS 2.6).
    fn open_range(&mut self, e: &Expr, what: &str) {
        if let ExprKind::Range(a, Option::None) = &e.kind
            && !matches!(a.kind, ExprKind::TileIndex(..))
        {
            self.error(e.pos, format!("{what} needs both ends of the range; an open range `{e}` is only for searching (RS 2.6)"));
        }
    }

    /// Parameters of a function, query, command, scene, generator or event:
    /// name, type and whether it may be left out.
    fn user_params(&self, def: &Def) -> Option<Vec<(String, Ty, bool)>> {
        let DefSource::Decl(d) = &def.source else {
            return Option::None;
        };
        let ps = match &d.item.kind {
            ItemKind::Function { params, .. }
            | ItemKind::Command { params, .. }
            | ItemKind::Generator { params, .. }
            | ItemKind::Scene { params, .. }
            | ItemKind::Timeline { params, .. }
            | ItemKind::Event { params } => params,
            _ => return Option::None,
        };
        let ns = d.namespace.clone();
        Some(
            ps.iter()
                .map(|p| {
                    let ty = types::parse(&p.ty.to_string(), &|n| {
                        self.m
                            .resolve(ns.as_deref(), n)
                            .is_ok_and(|d| d.kind == Kind::Component)
                    })
                    .unwrap_or(Ty::Unknown);
                    // a parameter with a source is asked from the player when not given (RS 7.1)
                    (
                        p.name.clone(),
                        ty,
                        p.default.is_some() || p.source.is_some(),
                    )
                })
                .collect(),
        )
    }

    /// Checks arguments against parameters: count, names, required ones and
    /// types (RS 2.5).
    fn check_args(
        &mut self,
        pos: Pos,
        what: &str,
        params: &[(String, Ty, bool)],
        rest: bool,
        args: &[Arg],
        tys: &[Ty],
    ) {
        let mut given = vec![false; params.len()];
        let mut next = 0;
        for (a, t) in args.iter().zip(tys) {
            let i = match &a.name {
                Option::None => {
                    if next >= params.len() {
                        self.error(
                            a.value.pos,
                            format!(
                                "{what} takes {} arguments; `{}` is one too many",
                                params.len(),
                                a.value
                            ),
                        );
                        return;
                    }
                    next += 1;
                    next - 1
                }
                Some(n) => match params.iter().position(|(p, _, _)| p == n) {
                    Some(i) => i,
                    Option::None if rest => continue,
                    Option::None => {
                        let names: Vec<&str> = params.iter().map(|(p, _, _)| p.as_str()).collect();
                        self.error(
                            a.value.pos,
                            format!(
                                "{what} has no parameter `{n}` (parameters: {})",
                                names.join(", ")
                            ),
                        );
                        continue;
                    }
                },
            };
            if given[i] {
                self.error(
                    a.value.pos,
                    format!("{what}: `{}` is given twice", params[i].0),
                );
                continue;
            }
            given[i] = true;
            if !types::fits(t, &params[i].1) {
                self.error(
                    a.value.pos,
                    format!(
                        "{what}: `{}` takes a `{}`, but `{}` is a `{t}`",
                        params[i].0, params[i].1, a.value
                    ),
                );
            }
        }
        for (i, (p, _, optional)) in params.iter().enumerate() {
            if !given[i] && !optional {
                self.error(pos, format!("{what}: missing argument `{p}`"));
            }
        }
    }

    /// Arguments of `NAME(…)` by the name's kind (RS 2.8).
    fn upper_call(&mut self, pos: Pos, def: &Def, args: &[Arg], tys: &[Ty]) {
        match def.kind {
            Kind::Function | Kind::Query | Kind::Command | Kind::Scene | Kind::Generator => {
                if let Some(ps) = self.user_params(def) {
                    self.check_args(pos, &format!("`{}`", def.full), &ps, false, args, tys);
                }
            }
            Kind::Ai => {
                if self.ctx != Ctx::Ai {
                    self.error(
                        pos,
                        format!(
                            "`{}()` runs another ai only inside an `ai` (RS 2.8)",
                            def.full
                        ),
                    );
                }
                if let Some(a) = args.first() {
                    self.error(
                        a.value.pos,
                        format!("an ai takes no arguments: `{}`", def.full),
                    );
                }
            }
            Kind::Entity => self.card_args(pos, def, args, tys),
            Kind::Component => {
                let fields = component_fields(def);
                let ps: Vec<(String, Ty, bool)> = fields
                    .iter()
                    .map(|f| {
                        (
                            f.name.clone(),
                            self.component_field(&def.full, &f.name),
                            true,
                        )
                    })
                    .collect();
                self.check_args(pos, &format!("`{}`", def.full), &ps, false, args, tys);
            }
            _ => {}
        }
    }

    /// A card `NAME(count, COMPONENT: value, engine: value)` (RS 2.8, D 6.4):
    /// a one-field component takes its value directly, a component with
    /// more fields a component value (`HP: HP(now: 3)`).
    fn card_args(&mut self, _pos: Pos, def: &Def, args: &[Arg], tys: &[Ty]) {
        for (i, (a, t)) in args.iter().zip(tys).enumerate() {
            let Some(n) = &a.name else {
                if i > 0 {
                    self.error(
                        a.value.pos,
                        format!(
                            "card `{}`: overrides are named by their component (RS 2.8)",
                            def.full
                        ),
                    );
                } else if !types::fits(t, &Ty::Union(vec![Ty::Number, Ty::Dice, Ty::Range])) {
                    self.error(
                        a.value.pos,
                        format!(
                            "card `{}`: the first bare argument is the count, not a `{t}`",
                            def.full
                        ),
                    );
                }
                continue;
            };
            let (comp, fields): (String, Vec<String>) = if names::is_vocabulary(n) {
                match crate::fields::engine_component(n) {
                    Some(fs) => (n.clone(), fs.into_iter().map(|f| f.name).collect()),
                    Option::None => {
                        self.error(
                            a.value.pos,
                            format!("card `{}`: no engine component `{n}`", def.full),
                        );
                        continue;
                    }
                }
            } else {
                match self.m.resolve_kind(self.ns(), n, &[Kind::Component]) {
                    Ok(c) => (
                        c.full.clone(),
                        component_fields(c).into_iter().map(|f| f.name).collect(),
                    ),
                    Err(e) => {
                        if !self.lenient {
                            self.error(a.value.pos, format!("card `{}`: {e}", def.full));
                        }
                        continue;
                    }
                }
            };
            let value = Ty::Component(Some(comp.clone()));
            let ok = match fields.as_slice() {
                [one] => {
                    types::fits(t, &self.component_field(&comp, one)) || types::fits(t, &value)
                }
                _ => types::fits(t, &value),
            };
            if !ok {
                let want = match fields.as_slice() {
                    [one] => format!("a `{}`", self.component_field(&comp, one)),
                    _ => format!("a component value `{comp}(…)`"),
                };
                self.error(
                    a.value.pos,
                    format!("card `{}`: `{n}` takes {want}, not a `{t}`", def.full),
                );
            }
        }
    }

    /// `say`, `log` and `text_of`: the key is a text key (`log` a declared
    /// message), and its placeholders match the call's text arguments in
    /// every language (D 10, D 11.4, M 7.3).
    fn text_args(&mut self, pos: Pos, w: &str, args: &[Arg]) {
        let Some(first) = args.first().filter(|a| a.name.is_none()) else {
            return;
        };
        let keys: Vec<String> = match &first.value.kind {
            ExprKind::Name { name, root } => {
                let written = if *root {
                    format!(".{name}")
                } else {
                    name.clone()
                };
                match names::candidates(self.ns(), &written)
                    .into_iter()
                    .find(|c| self.texts.contains(c) || self.m.kind(c) == Some(Kind::Message))
                {
                    Some(k) => vec![k],
                    Option::None => return,
                }
            }
            ExprKind::Wild { name, .. } => {
                let mut out = Vec::new();
                for c in names::candidates(self.ns(), name) {
                    let prefix = format!("{c}.");
                    out.extend(
                        self.texts
                            .iter()
                            .filter(|k| k.starts_with(&prefix))
                            .cloned(),
                    );
                }
                out
            }
            _ => return,
        };
        let given: BTreeSet<String> = args
            .iter()
            .filter_map(|a| a.name.clone())
            .filter(|n| names::is_part(n))
            .collect();
        let languages: BTreeSet<String> = self
            .m
            .languages
            .iter()
            .map(|f| f.language.clone())
            .collect();
        for key in &keys {
            if w == "log" {
                match self.m.defs.get(key).filter(|d| d.kind == Kind::Message) {
                    Some(d) => {
                        if let DefSource::Row(row) = &d.source {
                            let params: BTreeSet<String> =
                                row.tokens.iter().skip(1).map(|t| t.text.clone()).collect();
                            if params != given {
                                let list = |s: &BTreeSet<String>| {
                                    s.iter().cloned().collect::<Vec<_>>().join(", ")
                                };
                                self.error(
                                    pos,
                                    format!(
                                        "message `{key}` takes ({}); the call gives ({}) (D 11.4)",
                                        list(&params),
                                        list(&given)
                                    ),
                                );
                            }
                        }
                        continue;
                    }
                    Option::None => {
                        self.error(pos, format!("`log` writes only declared messages; `{key}` is not in a `messages` section (D 11.4)"));
                        continue;
                    }
                }
            }
            let mut used = BTreeSet::new();
            for lang in &languages {
                let texts = self.m.texts(lang);
                let Some(text) = texts.get(key) else { continue };
                for p in crate::check::placeholders(text.rest(1)) {
                    let name = p.split([':', '.']).next().unwrap_or(&p).to_string();
                    if !given.contains(&name) {
                        self.error(pos, format!("text `{key}` ({lang}) shows `{{{p}}}`, but the call gives no `{name}`"));
                    }
                    used.insert(name);
                }
            }
            for g in given.iter().filter(|g| !used.contains(*g)) {
                if languages.iter().any(|l| self.m.texts(l).contains_key(key)) {
                    self.error(pos, format!("text `{key}` has no placeholder `{{{g}}}`"));
                }
            }
        }
    }

    /// An assignment to a field: the engine's own fields are read-only, and
    /// the value fits the field (D 3.3, M 3.4).
    fn assign_field(&mut self, pos: Pos, target: &Expr, op: AssignOp, value: &Ty) {
        let ExprKind::Field(base, last) = &target.kind else {
            self.expr(target);
            return;
        };
        if let ExprKind::Word(w) = &base.kind
            && w == "game"
            && !self.locals.contains_key(w)
            && names::is_vocabulary(last)
        {
            self.error(
                pos,
                format!("`game.{last}` is an engine field and read-only for logic (D 3.3)"),
            );
            return;
        }
        let base_ty = self.expr(base);
        if base_ty == Ty::Component(Some("seat".into())) {
            self.error(pos, format!("`{target}` is read-only: a seat changes with `control` or `add(e, seat(n: …))` (M 6.1.10)"));
            return;
        }
        if sigs::field(&base_ty, last).is_some() {
            self.error(
                pos,
                format!("`{target}` is kept by the engine and read-only for logic (M 3.4)"),
            );
            return;
        }
        let ft = self.expr(target);
        let ok = match op {
            AssignOp::Set => types::fits(value, &ft),
            // `+=` adds to a number or a list (RS 2.6)
            _ => match &ft {
                Ty::List(m) => types::fits(value, m),
                _ => types::fits(value, &Ty::Number) || !ft.is_known(),
            },
        };
        if !ok {
            self.error(
                pos,
                format!("`{target}` has the type `{ft}`; a `{value}` cannot be assigned to it"),
            );
        }
    }

    /// A local value of the body's own: a local name, a list literal or a
    /// copy (`LOOT.RARE.copy()`).
    fn local_value(&self, e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Word(w) => self.own.contains(w),
            ExprKind::List(_) | ExprKind::EmptyDict => true,
            ExprKind::Call(f, _) => {
                matches!(&f.kind, ExprKind::Field(_, w) if w == "copy")
                    || matches!(&f.kind, ExprKind::Word(w) if w == "copy")
            }
            _ => false,
        }
    }

    fn is_table(&self, e: &Expr) -> bool {
        matches!(&e.kind, ExprKind::Name { name, .. } if self.m.resolve(self.ns(), name).is_ok_and(|d| d.kind == Kind::Table))
    }
}

/// The one version of an engine function that the arguments fit, if there
/// is exactly one (M 9.2).
pub fn select(name: &str, args: &[(Option<String>, Ty)]) -> Option<&'static Sig> {
    let fitting: Vec<&Sig> = sigs::versions(name)
        .into_iter()
        .filter(|s| fits_version(s, args))
        .collect();
    prefer_exact(&fitting, args)
}

/// Of several fitting versions, the one whose first parameter is exactly
/// the first argument's type: a bare entity name is a card too, but
/// `spawn(RAT, at: …)` is the name version (M 9.2).
fn prefer_exact(fitting: &[&'static Sig], args: &[(Option<String>, Ty)]) -> Option<&'static Sig> {
    match fitting {
        [one] => Some(*one),
        [] => Option::None,
        many => {
            let first = args.first().map(|(_, t)| t)?;
            let exact = |p: &Ty| {
                p == first
                    || matches!(p, Ty::Union(alts) if alts.contains(first) && alts.len() == 1)
            };
            let hits: Vec<&&Sig> = many
                .iter()
                .filter(|s| s.params.first().is_some_and(|p| exact(&p.ty)))
                .collect();
            match hits.as_slice() {
                [one] => Some(**one),
                _ => Option::None,
            }
        }
    }
}

/// Do the arguments fit a version: positional ones in order, named ones by
/// name, every required parameter given and every type fitting?
pub fn fits_version(sig: &Sig, args: &[(Option<String>, Ty)]) -> bool {
    let mut given = vec![false; sig.params.len()];
    let mut next = 0;
    for (name, ty) in args {
        let i = match name {
            Option::None => {
                if next >= sig.params.len() {
                    return false;
                }
                next += 1;
                next - 1
            }
            Some(n) => match sig
                .params
                .iter()
                .position(|p| !p.positional && &p.name == n)
            {
                Some(i) => i,
                // further named arguments: text parameters of `say` (M 9.3)
                Option::None if sig.rest => continue,
                Option::None => return false,
            },
        };
        if given[i] || !types::fits(ty, &sig.params[i].ty) {
            return false;
        }
        given[i] = true;
    }
    sig.params.iter().zip(&given).all(|(p, g)| *g || p.optional)
}

fn ret_ty(sig: &Sig, name: &str, args: &[(Option<String>, Ty)]) -> Ty {
    let first = args.first().map(|(_, t)| t.clone()).unwrap_or(Ty::Unknown);
    match &sig.ret {
        Ret::Ty(t) => t.clone(),
        Ret::Member => first.member(),
        // `shuffled` and `pick` of an area give positions in drawn order (M 9.3)
        Ret::Same if first == Ty::Area && ["shuffled", "pick"].contains(&name) => Ty::list(Ty::Pos),
        Ret::Same => first,
    }
}

/// Operator types (RS 5.3, RS 6.2), by the runtime's rules: a pair of
/// known types the runtime cannot combine is an error. An unknown type
/// (`Unknown`, a union) passes.
fn binary_ty(op: BinOp, a: &Ty, b: &Ty) -> Result<Ty, String> {
    use BinOp::*;
    // numbers, dice and ranges read as numbers (D 5.2)
    let num = |t: &Ty| matches!(t, Ty::Number | Ty::Dice | Ty::Range);
    let pct = |t: &Ty| *t == Ty::Percent;
    // what reads as an area: an area, a position, an entity, a list of
    // positions or entities, a collection, or `none` (RS 6.2)
    let areaish = |t: &Ty| match t {
        Ty::Area | Ty::Pos | Ty::Entity | Ty::Collection(_) | Ty::None => true,
        Ty::List(m) => matches!(**m, Ty::Pos | Ty::Entity | Ty::Unknown),
        _ => false,
    };
    if !known(a) || !known(b) {
        return Ok(match op {
            Eq | Ne | Lt | Le | Gt | Ge => Ty::Bool,
            And | Or if *a == Ty::Bool || *b == Ty::Bool => Ty::Bool,
            And | Or if areaish(a) || areaish(b) => Ty::Area,
            Add | Sub if pct(a) && pct(b) => Ty::Percent,
            Sub if areaish(a) => Ty::Area,
            _ => Ty::Unknown,
        });
    }
    let ok = match op {
        Eq | Ne => Some(Ty::Bool),
        Lt | Le | Gt | Ge if (num(a) && num(b)) || (pct(a) && pct(b)) => Some(Ty::Bool),
        And | Or if *a == Ty::Bool && *b == Ty::Bool => Some(Ty::Bool),
        And | Or if areaish(a) && areaish(b) => Some(Ty::Area),
        Add if *a == Ty::Pos && *b == Ty::Dir => Some(Ty::Pos),
        Add if *a == Ty::Text && *b == Ty::Text => Some(Ty::Text),
        // two lists of the same members, one after the other
        Add if matches!((a, b), (Ty::List(x), Ty::List(y))
            if x == y || !known(x) || !known(y)) =>
        {
            match (a, b) {
                (Ty::List(x), _) if known(x) => Some(a.clone()),
                _ => Some(b.clone()),
            }
        }
        Add | Sub if pct(a) && pct(b) => Some(Ty::Percent),
        Sub if matches!(a, Ty::Area | Ty::Pos) && areaish(b) => Some(Ty::Area),
        Sub if matches!(a, Ty::List(m) if matches!(**m, Ty::Pos | Ty::Unknown))
            && (matches!(b, Ty::Area | Ty::Pos) || matches!(b, Ty::List(_)) && areaish(b)) =>
        {
            Some(Ty::Area)
        }
        Add | Sub | Mul | Div | Rem if num(a) && num(b) => Some(Ty::Number),
        // a percent of a number (`amount * 50%`)
        Mul if (num(a) && pct(b)) || (pct(a) && num(b)) => Some(Ty::Number),
        _ => None,
    };
    ok.ok_or_else(|| {
        let what = match op {
            Lt | Le | Gt | Ge => "compares two numbers or two percents",
            And | Or => "takes two truth values or two areas",
            Mul => "takes numbers, or a number and a percent",
            Div | Rem => "takes numbers",
            Add => {
                "takes numbers, two percents, two texts, two lists of the same members, \
                 or a position and a direction"
            }
            Sub => "takes numbers, two percents, or areas",
            Eq | Ne => unreachable!(),
        };
        format!("`{}` {what}, not a `{a}` and a `{b}` (RS 5.3)", op.text())
    })
}

/// A type the operator rules know; the rest pass unchecked.
fn known(t: &Ty) -> bool {
    !matches!(t, Ty::Unknown | Ty::Union(_) | Ty::Component(_)) && t.is_known()
}

/// The type of a data value as written (`50`, `1d6`, `25%`, `"x"`).
fn literal_ty(v: &str) -> Ty {
    if crate::fields::is_int(v) {
        Ty::Number
    } else if crate::fields::is_dice(v) {
        Ty::Dice
    } else if crate::fields::is_range(v) {
        Ty::Range
    } else if v.strip_suffix('%').is_some_and(crate::fields::is_int) {
        Ty::Percent
    } else if v == "true" || v == "false" {
        Ty::Bool
    } else if v.starts_with('"') {
        Ty::Text
    } else {
        Ty::Unknown
    }
}

/// The local name at the root of an assignment target (`rooms`, `l[i]`).
fn root_word(e: &Expr) -> Option<&str> {
    match &e.kind {
        ExprKind::Word(w) => Some(w),
        ExprKind::Subscript(a, _) | ExprKind::Field(a, _) => root_word(a),
        _ => Option::None,
    }
}

fn collect_assigned(body: &[Stmt], out: &mut BTreeSet<String>) {
    for s in body {
        match &s.kind {
            StmtKind::Assign {
                target:
                    Expr {
                        kind: ExprKind::Word(w),
                        ..
                    },
                ..
            } => {
                out.insert(w.clone());
            }
            StmtKind::WaitInput { name, .. } | StmtKind::OpenValue { name, .. } => {
                out.insert(name.clone());
            }
            StmtKind::For { var, body, .. } => {
                out.insert(var.clone());
                collect_assigned(body, out);
            }
            StmtKind::If { arms, otherwise } => {
                for (_, b) in arms {
                    collect_assigned(b, out);
                }
                if let Some(b) = otherwise {
                    collect_assigned(b, out);
                }
            }
            StmtKind::Repeat { body, .. } | StmtKind::While { body, .. } => {
                collect_assigned(body, out)
            }
            StmtKind::Match { cases, .. } => {
                for (_, b) in cases {
                    collect_assigned(b, out);
                }
            }
            StmtKind::Choice(options) => {
                for o in options {
                    if let OptionBody::Block(b) = &o.body {
                        collect_assigned(b, out);
                    }
                }
            }
            _ => {}
        }
    }
}

/// A time written as a literal, in milliseconds.
fn literal_ms(e: &Expr) -> Option<i64> {
    match &e.kind {
        ExprKind::Time(ms, _) => Some(*ms as i64),
        _ => None,
    }
}

/// `game.choice` as written (D 3.3).
fn is_game_choice(e: &Expr) -> bool {
    is_game_field(e, "choice")
}

/// `game.FIELD` as written.
fn is_game_field(e: &Expr, field: &str) -> bool {
    matches!(&e.kind, ExprKind::Field(base, f)
        if f == field && matches!(&base.kind, ExprKind::Word(w) if w == "game"))
}

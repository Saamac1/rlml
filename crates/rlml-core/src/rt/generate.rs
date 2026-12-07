//! Generated maps (RS 8, M 6.5): a `map … generate G(args)` line runs its
//! generator when the map is made, on a map that starts empty, with a
//! stream of its own.

use super::eval::{BodyKind, Env};
use super::rng::{Rng, mix, mix_name};
use super::state::MapState;
use super::state::Place;
use super::value::{Area, Card, EntityId, MapId, Pos as Cell, Value};
use super::world::{RtResult, World};
use crate::model::Kind;
use crate::rs::ast::*;
use crate::syntax::RawItem;

/// The generation running now: its map, and the first entity it made;
/// the generator writes only these (M 6.5).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Generating {
    pub map: MapId,
    pub first_entity: EntityId,
    /// The attempt's seed G<sub>k</sub>: keyed kernels mix their key into it
    /// (M 6.5.1).
    pub seed: u64,
    /// `require` lines passed, and the `prefer` score (RS 8.5).
    pub passed: u32,
    pub score: i64,
    /// The line of the `require` that rejected the attempt.
    pub rejected: Option<usize>,
    /// `else best`'s rerun: no `require` rejects.
    pub lenient: bool,
}

/// A generation's figures (RLML-generointi.md step 6): the attempts run,
/// the rejections by `require` line and how the map was chosen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GenStats {
    pub generator: String,
    pub tried: u32,
    pub fails: std::collections::BTreeMap<usize, u32>,
    /// The chosen attempt and its score; `None` for `else MAP` or failure.
    pub chosen: Option<(u32, i64)>,
    /// `else best` chose, `else MAP` loaded, or the generation failed.
    pub fell_back: Option<String>,
}

/// A generator call: what every attempt runs.
struct Call {
    map: MapId,
    seed: u64,
    name: String,
    ns: Option<String>,
    file: String,
    item: std::sync::Arc<Item>,
    args: Vec<(Option<String>, Value)>,
}

/// The game before the first attempt; a rejected attempt goes back to it,
/// leaving no trace and no events (M 6.5.1).
struct Base {
    s: super::state::State,
    created: usize,
    warnings: usize,
    log: usize,
    effects: usize,
}

impl Base {
    fn take(w: &World) -> Base {
        Base {
            s: w.s.clone(),
            created: w.created.len(),
            warnings: w.warnings.len(),
            log: w.log.len(),
            effects: w.effects.len(),
        }
    }

    fn restore(&self, w: &mut World) {
        w.s = self.s.clone();
        w.created.truncate(self.created);
        w.warnings.truncate(self.warnings);
        w.log.truncate(self.log);
        w.effects.truncate(self.effects);
    }
}

impl World<'_> {
    /// The generator of a generated map's line, or `None` for a drawn map.
    pub(crate) fn generator_of(&self, map: &str) -> Option<String> {
        let (item, ns, _) = self.decl_of(map)?;
        let ItemKind::Map { generate, .. } = &item.kind else {
            return None;
        };
        let ExprKind::Call(f, _) = &generate.kind else {
            return None;
        };
        let ExprKind::Name { name, root } = &f.kind else {
            return None;
        };
        let written = if *root {
            format!(".{name}")
        } else {
            name.clone()
        };
        self.m
            .resolve_kind(ns.as_deref(), &written, &[Kind::Generator])
            .ok()
            .map(|d| d.full.clone())
    }

    /// The error for a missing arrival label: a generated map names its
    /// generator, which sets the labels (RS 8.1).
    pub(crate) fn no_label(&self, map: &str, label: &str) -> String {
        match self.generator_of(map) {
            Some(g) => format!(
                "map `{map}` has no label `{label}`: its generator `{g}` sets none (`tile(…, label: {label})`, RS 8.1, M 6.7)"
            ),
            None => format!("map `{map}` has no label `{label}` (M 6.7)"),
        }
    }

    /// Makes the generated map `full` in `slot`, or in a new place
    /// (M 6.5).
    pub(crate) fn generate_map(&mut self, full: &str, slot: Option<MapId>) -> RtResult<MapId> {
        let (line, ns, file) = self
            .decl_of(full)
            .ok_or_else(|| format!("no map `{full}`"))?;
        let ItemKind::Map {
            transient,
            generate,
            ..
        } = &line.kind
        else {
            return Err(format!("`{full}` is not a map"));
        };
        let ExprKind::Call(f, args) = &generate.kind else {
            return Err(format!("map `{full}`: `generate` takes a generator call"));
        };
        let gen_full = self.generator_of(full).ok_or_else(|| {
            format!(
                "{file}:{}: map `{full}`: no such generator `{f}`",
                f.pos.line
            )
        })?;
        // the arguments are constant expressions, computed at the load (RS 8.2)
        let mut aenv = Env::new(BodyKind::Function, full, ns.clone(), &file);
        let mut argv: Vec<(Option<String>, Value)> = Vec::new();
        for a in args {
            argv.push((a.name.clone(), self.eval(&a.value, &mut aenv)?));
        }
        self.run_generator(full, &gen_full, argv, *transient, slot)
    }

    /// Runs the generator `gen_full` with `argv` on a new map `full`: in
    /// `slot`, or in a new place. A tool runs a generator with no map line
    /// (`carto::generate`).
    pub fn run_generator(
        &mut self,
        full: &str,
        gen_full: &str,
        mut argv: Vec<(Option<String>, Value)>,
        transient: bool,
        slot: Option<MapId>,
    ) -> RtResult<MapId> {
        let gen_full = gen_full.to_string();
        let (item, gns, gfile) = self
            .decl_of(&gen_full)
            .ok_or_else(|| format!("no generator `{gen_full}`"))?;
        let ItemKind::Generator {
            params,
            size,
            tries,
            ..
        } = &item.kind
        else {
            return Err(format!("`{gen_full}` is not a generator"));
        };
        let Some(size) = size else {
            return Err(format!(
                "{gfile}:{}: runtime error: generator `{gen_full}` has no `size` (RS 8.1)",
                item.pos.line
            ));
        };

        // development's parameters replace the map line's, by name
        if !self.gen_set.is_empty() {
            let mut named: Vec<(Option<String>, Value)> = vec![];
            let mut k = 0;
            for (n, v) in argv {
                let n = n.or_else(|| {
                    k += 1;
                    params.get(k - 1).map(|p| p.name.clone())
                });
                named.push((n, v));
            }
            for (n, v) in self.gen_set.clone() {
                if !params.iter().any(|p| p.name == n) {
                    return Err(format!("generator `{gen_full}` has no parameter `{n}`"));
                }
                named.retain(|(m, _)| m.as_deref() != Some(n.as_str()));
                named.push((Some(n), v));
            }
            argv = named;
        }
        // the header's parameters: the seed G (M 6.5.1) and the size, which
        // may name parameters (`size width x height`, RS 8.1)
        let mut header = Env::new(BodyKind::Generator, &gen_full, gns.clone(), &gfile);
        self.bind_params(params, argv.clone(), &mut header, gns.as_deref(), item.pos)?;
        let side = |s: &Side| -> RtResult<i32> {
            let n = match s {
                Side::Num(n) => *n as i64,
                Side::Param(p) => match header.locals.get(p) {
                    Some(Value::Number(n)) => *n,
                    v => {
                        return Err(format!(
                            "{gfile}:{}: runtime error: `size` takes a number, but `{p}` is {} (RS 8.1)",
                            item.pos.line,
                            v.map_or("none".to_string(), |v| format!("`{v}`"))
                        ));
                    }
                },
            };
            if !(1..=MAX_SIDE).contains(&n) {
                return Err(format!(
                    "{gfile}:{}: runtime error: generator `{gen_full}`: a side of the map is {n}; it takes 1–{MAX_SIDE} (RS 8.1)",
                    item.pos.line
                ));
            }
            Ok(n as i32)
        };
        let (w, h) = (side(&size.0)?, side(&size.1)?);

        // the empty map: the layers' fills (D 7.2)
        let layers = self.layers();
        let mut map = MapState::new(
            full,
            w,
            h,
            layers.iter().map(|(n, _, _)| n.clone()).collect(),
            self.s.game.time,
        );
        map.transient = transient;
        for (i, (_, _, fill)) in layers.iter().enumerate() {
            if let Some(t) = fill {
                for y in 0..h {
                    for x in 0..w {
                        map.set_tile(i, x, y, Some(t.clone()));
                    }
                }
            }
        }
        let id = match slot {
            Some(id) => {
                self.s.maps[id] = map;
                id
            }
            None => {
                self.s.maps.push(map);
                self.s.maps.len() - 1
            }
        };

        header.map = Some(id);
        let seed = self.generation_seed(full, tries, &mut header)?;
        let call = Call {
            map: id,
            seed,
            name: gen_full.clone(),
            ns: gns,
            file: gfile.clone(),
            item: item.clone(),
            args: argv,
        };

        // attempts (RS 8.5, M 6.5.1): a rejected one leaves no trace
        let base = Base::take(self);
        let max = tries.attempts.unwrap_or(1).max(1);
        let want = tries.best.unwrap_or(1).max(1) as usize;
        let mut accepted: Vec<(u32, i64)> = vec![];
        let mut fails: std::collections::BTreeMap<usize, u32> = Default::default();
        let mut best_failed: Option<(u32, i64, u32)> = None;
        let mut last = None;
        for k in 0..max {
            if last.is_some() {
                base.restore(self);
            }
            let g = self.attempt(&call, k, false)?;
            last = Some(k);
            match g.rejected {
                None => {
                    accepted.push((k, g.score));
                    if accepted.len() >= want {
                        break;
                    }
                }
                Some(line) => {
                    *fails.entry(line).or_default() += 1;
                    if best_failed.is_none_or(|(p, sc, _)| (g.passed, g.score) > (p, sc)) {
                        best_failed = Some((g.passed, g.score, k));
                    }
                }
            }
        }
        let tried = last.map_or(0, |k| k + 1);
        // the highest score; a tie goes to the earlier attempt
        let chosen = accepted
            .iter()
            .fold(None, |b: Option<(u32, i64)>, &(k, sc)| match b {
                Some((_, bs)) if bs >= sc => b,
                _ => Some((k, sc)),
            });
        self.gen_last = Some(GenStats {
            generator: gen_full.clone(),
            tried,
            fails: fails.clone(),
            chosen,
            fell_back: None,
        });
        let fell = |w: &mut World, how: &str| {
            if let Some(s) = w.gen_last.as_mut() {
                s.fell_back = Some(how.to_string());
            }
        };
        match (chosen, &tries.otherwise) {
            (Some((k, _)), _) => {
                if last != Some(k) {
                    base.restore(self);
                    self.attempt(&call, k, false)?;
                }
            }
            (None, Some(Otherwise::Best)) => {
                let (_, _, k) = best_failed.unwrap_or((0, 0, 0));
                base.restore(self);
                let g = self.attempt(&call, k, true)?;
                fell(self, "else best");
                if let Some(s) = self.gen_last.as_mut() {
                    s.chosen = Some((k, g.score));
                }
            }
            (None, Some(Otherwise::Map(m))) => {
                base.restore(self);
                fell(self, &format!("else {m}"));
                let fallback = self
                    .m
                    .resolve_kind(call.ns.as_deref(), m, &[Kind::Map])?
                    .block()
                    .cloned()
                    .ok_or_else(|| {
                        format!("generator `{gen_full}`: `else {m}` takes a drawn map (RS 8.5)")
                    })?;
                let id = self.load_drawn(full, &fallback, Some(id))?;
                self.s.maps[id].transient = transient;
                return Ok(id);
            }
            (None, None) => {
                base.restore(self);
                fell(self, "failed");
                let lines: Vec<String> = fails
                    .iter()
                    .map(|(l, n)| format!("line {l}: {n}/{tried}"))
                    .collect();
                return Err(format!(
                    "{gfile}:{}: runtime error: generator `{gen_full}` rejected all {tried} attempts: {} (RS 8.5)",
                    item.pos.line,
                    lines.join(", ")
                ));
            }
        }
        // a generated map has no drawing to merge with: its changes are
        // not kept apart (M 5.7)
        self.s.maps[id].tracking = false;
        Ok(id)
    }

    /// Runs attempt `k` of a generation: the body on the attempt's stream,
    /// which stands in for the game's, so draws, cards and queries take it
    /// (M 6.5.1). `lenient` lets every `require` pass (`else best`).
    fn attempt(&mut self, call: &Call, k: u32, lenient: bool) -> RtResult<Generating> {
        let ItemKind::Generator { params, body, .. } = &call.item.kind else {
            return Err(format!("`{}` is not a generator", call.name));
        };
        let seed = mix(call.seed, k as u64);
        let game_rng = std::mem::replace(&mut self.rng, Rng::from_seed(seed));
        let before = self.generating.replace(Generating {
            map: call.map,
            first_entity: self.s.entities.len(),
            seed,
            passed: 0,
            score: 0,
            rejected: None,
            lenient,
        });
        let mut env = Env::new(BodyKind::Generator, &call.name, call.ns.clone(), &call.file);
        env.map = Some(call.map);
        let flow = self
            .bind_params(
                params,
                call.args.clone(),
                &mut env,
                call.ns.as_deref(),
                call.item.pos,
            )
            .and_then(|_| self.enter(&env))
            .and_then(|_| {
                let f = self.run_to_end(body, &mut env);
                self.leave();
                f
            });
        let g = std::mem::replace(&mut self.generating, before);
        self.rng = game_rng;
        if let Some(name) = &self.gen_show {
            self.gen_shown = env.locals.get(name).cloned();
        }
        if self.gen_capture {
            self.gen_locals = env.locals.clone().into_iter().collect();
        }
        flow?;
        Ok(g.expect("the attempt's generation"))
    }

    /// The generation's seed G (M 6.5.1): one draw from the game stream,
    /// or `seed key(…)` mixed from the game's seed without drawing.
    fn generation_seed(&mut self, full: &str, tries: &Tries, env: &mut Env) -> RtResult<u64> {
        let Some(keys) = &tries.key else {
            return Ok(self.rng.next_u64());
        };
        let mut h = mix_name(self.s.game.seed, full);
        for k in keys {
            h = match self.eval(k, env)? {
                Value::Number(n) | Value::Percent(n) => mix(h, n as u64),
                Value::Bool(b) => mix(h, b as u64),
                Value::None => mix(h, 0),
                Value::Name(n) | Value::Text(n) => mix_name(h, &n),
                v => {
                    return Err(self.rt_err(
                        env,
                        k.pos,
                        format!(
                            "`seed key(…)` takes numbers, percents, names and texts, not a {} (RS 8.5)",
                            v.type_name()
                        ),
                    ));
                }
            };
        }
        Ok(h)
    }

    /// A generator writes only its own map and the entities it made
    /// (M 6.5); `what` names the write for the error.
    pub(crate) fn gen_may_write(&self, e: Option<EntityId>, what: &str) -> Result<(), String> {
        let Some(g) = self.generating else {
            return Ok(());
        };
        let ok = match e {
            Some(e) => e >= g.first_entity || self.s.at(e).is_some_and(|p| p.map == g.map),
            None => false,
        };
        if ok {
            Ok(())
        } else {
            Err(format!(
                "a generator reads {what} but does not write it; it writes only its own map (M 6.5)"
            ))
        }
    }

    /// A generator's tile writes stay on its own map (M 6.5).
    pub(crate) fn gen_may_write_map(&self, map: MapId) -> Result<(), String> {
        match self.generating {
            Some(g) if g.map != map => Err(format!(
                "a generator writes only its own map, not `{}` (M 6.5)",
                self.s.maps[map].name
            )),
            _ => Ok(()),
        }
    }
}

/// A prefab's drawn cells with their legend rows, and its `at:` rows.
type PrefabCells = (Vec<(Cell, RawItem)>, Vec<RawItem>);

/// Cells of a map in reading order.
fn cell(map: MapId, x: i32, y: i32) -> Cell {
    Cell { map, x, y }
}

impl World<'_> {
    /// The engine's generation functions (M 9.3, M 6.5.3); `None` when
    /// `f` is not one of them.
    pub(crate) fn gen_engine(
        &mut self,
        f: &str,
        args: &[(Option<String>, Value)],
        env: &mut Env,
        pos: Pos,
    ) -> RtResult<Option<Value>> {
        // a generator's kernels run only while a map is generated, also in
        // a `fn` the generator calls (M 9.3)
        const GENERATING: [&str; 10] = [
            "scatter_tiles",
            "smooth",
            "rooms",
            "connect",
            "place",
            "value_noise",
            "sprinkle",
            "river",
            "cells",
            "name_area",
        ];
        if GENERATING.contains(&f) && self.generating.is_none() {
            return Err(self.rt_err(
                env,
                pos,
                format!("`{f}` runs only while a map is generated: in a generator or a `fn` it calls (M 9.3)"),
            ));
        }
        let a0 = args.first().map(|(_, v)| v.clone()).unwrap_or(Value::None);
        let map = env.map;
        let need_map = |w: &World, env: &Env| {
            map.ok_or_else(|| w.rt_err(env, pos, format!("`{f}` needs a map")))
        };
        Ok(Some(match f {
            "rect" => {
                let Value::Pos(k) = a0 else {
                    return Err(self.rt_err(env, pos, "`rect` takes a corner `pos`"));
                };
                let (w, h) = match self.arg(args, 1, "size").cloned() {
                    Some(Value::Size(w, h)) => (w as i64, h as i64),
                    Some(v) => {
                        let w = self.number(v, env, pos)?;
                        let hv = self.arg(args, 2, "height").cloned().unwrap_or(Value::None);
                        (w, self.number(hv, env, pos)?)
                    }
                    None => return Err(self.rt_err(env, pos, "`rect` takes a size")),
                };
                let mut cells = Vec::new();
                for y in 0..h.max(0) as i32 {
                    for x in 0..w.max(0) as i32 {
                        cells.push(cell(k.map, k.x + x, k.y + y));
                    }
                }
                Value::Area(Area::new(cells))
            }
            "edge" => {
                let m = need_map(self, env)?;
                let (w, h) = (self.s.maps[m].width, self.s.maps[m].height);
                let Value::Dir(d) = a0 else {
                    return Err(self.rt_err(env, pos, "`edge` takes a direction"));
                };
                let cells: Vec<Cell> = match d.delta() {
                    (0, -1) => (0..w).map(|x| cell(m, x, 0)).collect(),
                    (0, 1) => (0..w).map(|x| cell(m, x, h - 1)).collect(),
                    (-1, 0) => (0..h).map(|y| cell(m, 0, y)).collect(),
                    (1, 0) => (0..h).map(|y| cell(m, w - 1, y)).collect(),
                    _ => {
                        return Err(self.rt_err(
                            env,
                            pos,
                            "`edge` takes `north`, `east`, `south` or `west`",
                        ));
                    }
                };
                Value::Area(Area::new(cells))
            }
            "region" => {
                let Value::Pos(p) = a0 else {
                    return Err(self.rt_err(env, pos, "`region` takes a `pos`"));
                };
                let of = self.arg(args, 1, "of").cloned().unwrap_or(Value::None);
                let of = self.area(&of, env, pos)?;
                Value::Area(region(p, &of))
            }
            "footprint" => {
                let (name, at) = self.prefab_args(args, env, pos)?;
                match self.footprint(&name, at)? {
                    Some(a) => Value::Area(a),
                    None => Value::None,
                }
            }
            "stamp" => {
                let (name, at) = self.prefab_args(args, env, pos)?;
                self.gen_may_write_map(at.map)
                    .map_err(|m| self.rt_err(env, pos, m))?;
                self.stamp(&name, at)?;
                self.flush_created(env)?;
                Value::None
            }
            "scatter" => self.scatter(args, env, pos)?,
            _ => return self.std_kernel(f, args, env, pos),
        }))
    }

    fn prefab_args(
        &mut self,
        args: &[(Option<String>, Value)],
        env: &mut Env,
        pos: Pos,
    ) -> RtResult<(String, Cell)> {
        let name = match self.arg(args, 0, "p") {
            Some(Value::Name(n)) => n.clone(),
            _ => return Err(self.rt_err(env, pos, "takes a prefab")),
        };
        let at = match self.arg(args, 1, "at") {
            Some(Value::Pos(p)) => *p,
            _ => return Err(self.rt_err(env, pos, "takes `at:` a `pos`")),
        };
        Ok((name, at))
    }

    /// The prefab's drawn cells with its top left corner at `at`; `None`
    /// when a drawn cell falls off the map (M 9.3).
    pub(crate) fn footprint(&self, prefab: &str, at: Cell) -> RtResult<Option<Area>> {
        let (cells, _) = self.prefab_cells(prefab, at)?;
        let m = &self.s.maps[at.map];
        if cells.iter().any(|(c, _)| !m.inside(c.x, c.y)) {
            return Ok(None);
        }
        Ok(Some(Area::new(cells.into_iter().map(|(c, _)| c).collect())))
    }

    /// The prefab's drawn cells and their legend rows; `none` cells are
    /// transparent (D 8.7).
    fn prefab_cells(&self, prefab: &str, at: Cell) -> RtResult<PrefabCells> {
        let def = self
            .m
            .defs
            .get(prefab)
            .filter(|d| d.kind == Kind::Prefab)
            .ok_or_else(|| format!("no prefab `{prefab}`"))?;
        let b = def
            .block()
            .ok_or_else(|| format!("prefab `{prefab}` has no drawing"))?;
        let (drawing, legend, at_rows) = self.map_parts(b)?;
        let mut out = Vec::new();
        for (y, row) in drawing.iter().enumerate() {
            for (x, c) in row.chars().enumerate() {
                if let Some((_, rest)) = legend.iter().find(|(lc, _)| *lc == c)
                    && !(rest.tokens.len() == 1 && rest.tokens[0].is("none"))
                {
                    out.push((cell(at.map, at.x + x as i32, at.y + y as i32), rest.clone()));
                }
            }
        }
        Ok((out, at_rows))
    }

    /// Prints a prefab: tiles of the layers it names, labels, wires and
    /// `with` entities; `as local L` becomes `L.k` for its k-th print on
    /// the map (D 8.6, D 8.7).
    pub(crate) fn stamp(&mut self, prefab: &str, at: Cell) -> RtResult<()> {
        let (cells, at_rows) = self.prefab_cells(prefab, at)?;
        let mut rows: Vec<(Cell, RawItem)> = cells;
        for item in &at_rows {
            let (x, y) = item
                .key()
                .split_once(',')
                .and_then(|(x, y)| Some((x.parse::<i32>().ok()?, y.parse::<i32>().ok()?)))
                .ok_or("bad `at:` row")?;
            rows.push((cell(at.map, at.x + x, at.y + y), item.shift(1)));
        }
        // the local labels, and the print's number: the first k free for all
        let mut locals: Vec<String> = Vec::new();
        for (_, r) in &rows {
            let w: Vec<&str> = r.tokens.iter().map(|t| t.text.as_str()).collect();
            for i in 0..w.len().saturating_sub(2) {
                if w[i] == "as" && w[i + 1] == "local" && !locals.iter().any(|l| l == w[i + 2]) {
                    locals.push(w[i + 2].to_string());
                }
            }
        }
        let m = &self.s.maps[at.map];
        let k = (1..)
            .find(|k| {
                locals
                    .iter()
                    .all(|l| m.label(&format!("{l}.{k}")).is_empty())
            })
            .unwrap_or(1);
        let default_layer = self.default_layer();
        let mut spawns = Vec::new();
        for (c, r) in rows {
            if !self.s.maps[c.map].inside(c.x, c.y) {
                continue;
            }
            let r = if locals.is_empty() {
                r
            } else {
                localize(&r, &locals, k)?
            };
            self.place_row(c, &r, default_layer, &mut spawns)?;
        }
        spawns.sort_by_key(|(p, _)| (p.y, p.x));
        for (p, with) in spawns {
            let card = self.card(&with.tokens, with.namespace.as_deref())?;
            self.spawn_card(&card, &|_| Place::Map(p))?;
        }
        Ok(())
    }

    /// `scatter(x, count:, in:)`: each spawn on a cell of its own, drawn
    /// from the stream; the cells running out leave the rest unspawned
    /// with a warning (M 9.3).
    fn scatter(
        &mut self,
        args: &[(Option<String>, Value)],
        env: &mut Env,
        pos: Pos,
    ) -> RtResult<Value> {
        let x = args.first().map(|(_, v)| v.clone()).unwrap_or(Value::None);
        let card = match &x {
            Value::Card(c) => c.clone(),
            Value::Name(n) | Value::Deck(n) | Value::Table(n) => Card {
                entity: Some(n.clone()),
                count: None,
                overrides: vec![],
            },
            v => {
                return Err(self.rt_err(
                    env,
                    pos,
                    format!(
                        "`scatter` takes a name, card, deck or table, not a {}",
                        v.type_name()
                    ),
                ));
            }
        };
        let count = self
            .arg(args, 1, "count")
            .cloned()
            .unwrap_or(Value::Number(1));
        let count = self.number(count, env, pos)?.max(0);
        let within = self.arg(args, 2, "in").cloned().unwrap_or(Value::None);
        let mut free = self.area(&within, env, pos)?;
        if let Some(first) = free.cells().first() {
            self.gen_may_write_map(first.map)
                .map_err(|m| self.rt_err(env, pos, m))?;
        }
        let mut made = Vec::new();
        for i in 0..count {
            let Some(p) = self.one_cell(&free, env) else {
                self.warnings.push(format!(
                    "{}:{}: `scatter` ran out of cells: {} of {count} spawned (M 9.3)",
                    env.file, pos.line, i
                ));
                break;
            };
            free = free.minus(&Area::one(p));
            made.extend(self.spawn_card(&card, &|_| Place::Map(p))?);
        }
        self.flush_created(env)?;
        Ok(Value::Collection(
            made.into_iter().map(Value::Entity).collect(),
        ))
    }
}

/// The part of `of` that `p` belongs to, 4-connected (M 9.3).
pub(crate) fn region(p: Cell, of: &Area) -> Area {
    region_by(p, &|c| of.contains(c))
}

/// The 4-connected part of the cells for which `open` holds, within a
/// `w` × `h` map, that `p` belongs to.
pub(crate) fn region_where(p: Cell, w: i32, h: i32, open: &dyn Fn(Cell) -> bool) -> Area {
    region_by(p, &|c| {
        (0..w).contains(&c.x) && (0..h).contains(&c.y) && open(c)
    })
}

fn region_by(p: Cell, open: &dyn Fn(Cell) -> bool) -> Area {
    if !open(p) {
        return Area::default();
    }
    let mut seen = std::collections::HashSet::from([(p.x, p.y)]);
    let mut todo = vec![p];
    let mut out = vec![];
    while let Some(c) = todo.pop() {
        out.push(c);
        for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
            let n = cell(c.map, c.x + dx, c.y + dy);
            if open(n) && seen.insert((n.x, n.y)) {
                todo.push(n);
            }
        }
    }
    Area::new(out)
}

/// A prefab row with its local labels and wires numbered (D 8.6).
fn localize(r: &RawItem, locals: &[String], k: usize) -> RtResult<RawItem> {
    let w: Vec<&str> = r.tokens.iter().map(|t| t.text.as_str()).collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < w.len() {
        if w[i] == "as" && w.get(i + 1) == Some(&"local") && i + 2 < w.len() {
            out.push("as".into());
            out.push(format!("{}.{k}", w[i + 2]));
            i += 3;
        } else if w[i] == "wire" && i + 1 < w.len() && locals.iter().any(|l| l == w[i + 1]) {
            out.push("wire".into());
            out.push(format!("{}.{k}", w[i + 1]));
            i += 2;
        } else {
            out.push(w[i].to_string());
            i += 1;
        }
    }
    RawItem::new(&r.file, r.line, r.namespace.clone(), &out.join(" ")).map_err(|d| d.message)
}

/// A field or an area as rows of text (RLML-generointi.md step 6): a
/// field's cell is a digit 0–9 by tenths of 100 %, an area's cells are `#`
/// and the others `.`. Other values have no picture.
/// The longest side of a generated map (RS 8.1).
pub const MAX_SIDE: i64 = 4096;

pub fn picture(v: &Value, size: (i32, i32)) -> Option<Vec<String>> {
    let (w, h) = size;
    match v {
        Value::Field(f) => Some(
            (0..f.height)
                .map(|y| {
                    (0..f.width)
                        .map(|x| char::from(b'0' + (f.at(x, y) as u32 * 10 / 65536) as u8))
                        .collect()
                })
                .collect(),
        ),
        Value::Area(_) | Value::Pos(_) | Value::List(_) => {
            let cells: Vec<Cell> = match v {
                Value::Area(a) => a.cells().to_vec(),
                Value::Pos(p) => vec![*p],
                Value::List(l) => l
                    .iter()
                    .map(|x| match x {
                        Value::Pos(p) => Some(*p),
                        Value::Area(a) => a.cells().first().copied(),
                        _ => None,
                    })
                    .collect::<Option<Vec<_>>>()?,
                _ => vec![],
            };
            // a list of areas shows them all
            let all: Vec<Cell> = match v {
                Value::List(l) if l.iter().all(|x| matches!(x, Value::Area(_))) => l
                    .iter()
                    .flat_map(|x| match x {
                        Value::Area(a) => a.cells().to_vec(),
                        _ => vec![],
                    })
                    .collect(),
                _ => cells,
            };
            let set: std::collections::HashSet<(i32, i32)> =
                all.iter().map(|c| (c.x, c.y)).collect();
            Some(
                (0..h)
                    .map(|y| {
                        (0..w)
                            .map(|x| if set.contains(&(x, y)) { '#' } else { '.' })
                            .collect()
                    })
                    .collect(),
            )
        }
        _ => None,
    }
}

/// A preview that failed: the error, and the figures when the generator
/// ran.
#[derive(Debug, Clone, PartialEq)]
pub struct GenFailure {
    pub message: String,
    pub stats: Option<Box<GenStats>>,
}

/// What `rlml gen` shows of one generation.
#[derive(Debug, Clone, PartialEq)]
pub struct Preview {
    /// The map in the game's ASCII style, entities on it.
    pub map: Vec<String>,
    pub stats: GenStats,
    /// The local asked for, as a picture or its value.
    pub shown: Option<Vec<String>>,
}

/// Makes the map `map` alone in a new game of seed `seed`, with `set`
/// in place of the map line's arguments, and keeps the local `show` of
/// the chosen attempt (RLML-generointi.md step 6).
pub fn preview(
    m: &crate::model::Model,
    map: &str,
    seed: u64,
    set: &[(String, Value)],
    show: Option<&str>,
) -> Result<Preview, GenFailure> {
    let full = m
        .resolve_kind(None, map, &[Kind::Map])
        .map_err(|message| GenFailure {
            message,
            stats: None,
        })?
        .full
        .clone();
    let mut w = World::new_record(m, seed, None, None).map_err(|message| GenFailure {
        message,
        stats: None,
    })?;
    w.gen_set = set.to_vec();
    w.gen_show = show.map(str::to_string);
    let id = match w.load_map(&full) {
        Ok(id) => id,
        Err(message) => {
            return Err(GenFailure {
                message,
                stats: w.gen_last.clone().map(Box::new),
            });
        }
    };
    let size = (w.s.maps[id].width, w.s.maps[id].height);
    let shown = match (show, &w.gen_shown) {
        (None, _) => None,
        (Some(_), Some(v)) => {
            Some(picture(v, size).unwrap_or_else(|| vec![super::inspect::show(v)]))
        }
        (Some(name), None) => match w.s.maps[id].vars.iter().find(|(n, _)| n == name) {
            Some((_, v)) => Some(picture(v, size).unwrap_or_else(|| vec![super::inspect::show(v)])),
            None => Some(vec![format!("no local or map variable `{name}`")]),
        },
    };
    let rows = w.render(id);
    Ok(Preview {
        map: rows,
        stats: w.gen_last.clone().unwrap_or_default(),
        shown,
    })
}

/// A value written on the command line (`--set wet=70%`): a percent, a
/// whole number, a range `a..b`, `true`, `false`, `none`, a name or text.
pub fn literal(m: &crate::model::Model, text: &str) -> Value {
    let t = text.trim();
    if let Some(p) = t.strip_suffix('%').and_then(|p| p.parse().ok()) {
        return Value::Percent(p);
    }
    if let Ok(n) = t.parse() {
        return Value::Number(n);
    }
    if let Some((a, b)) = t.split_once("..")
        && let (Ok(a), Ok(b)) = (a.parse(), b.parse())
    {
        return Value::Range(a, Some(b));
    }
    match t {
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        "none" => Value::None,
        _ if crate::names::is_name(t) => Value::Name(
            m.resolve(None, t)
                .map(|d| d.full.clone())
                .unwrap_or_else(|_| t.to_string()),
        ),
        _ => Value::Text(t.trim_matches('"').to_string()),
    }
}

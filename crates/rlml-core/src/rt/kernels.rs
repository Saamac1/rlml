//! The generation kernels the engine computes (M 6.5.3): the former STD
//! 10.2 algorithms, drawing from the generation's stream in the order of
//! their normative code.

use std::collections::HashSet;

use super::eval::Env;
use super::generate::region_where;
use super::value::{Area, MapId, Pos as Cell, Value};
use super::world::{RtResult, World};
use crate::rs::ast::Pos;

type Args = [(Option<String>, Value)];

impl World<'_> {
    /// `scatter_tiles`, `smooth`, `rooms`, `connect` and `place`; `None`
    /// when `f` is none of them.
    pub(crate) fn std_kernel(
        &mut self,
        f: &str,
        args: &Args,
        env: &mut Env,
        pos: Pos,
    ) -> RtResult<Option<Value>> {
        Ok(Some(match f {
            "scatter_tiles" => {
                let t = self.name_arg(args, 0, "t", f, env, pos)?;
                let share = self.percent_arg(args, 1, "share", env, pos)?;
                let area = self.area_arg(args, 2, "area", env, pos)?;
                let layer = self.write_layer(&area, env, pos)?;
                for c in area.cells() {
                    if self.rng_for(env).chance(share) {
                        self.s.maps[c.map].set_tile(layer, c.x, c.y, Some(t.clone()));
                    }
                }
                Value::None
            }
            "smooth" => {
                let floor = self.name_arg(args, 0, "floor", f, env, pos)?;
                let wall = self.name_arg(args, 1, "wall", f, env, pos)?;
                let area = self.area_arg(args, 2, "area", env, pos)?;
                let layer = self.write_layer(&area, env, pos)?;
                let (mut grow, mut shrink) = (vec![], vec![]);
                for &c in area.cells() {
                    if !(self.cell_has(c, &floor) || self.cell_has(c, &wall)) {
                        continue;
                    }
                    let n = self.floors_around(c, &floor);
                    if n <= 3 {
                        grow.push(c);
                    } else if n >= 5 {
                        shrink.push(c);
                    }
                }
                for c in grow {
                    self.s.maps[c.map].set_tile(layer, c.x, c.y, Some(wall.clone()));
                }
                for c in shrink {
                    self.s.maps[c.map].set_tile(layer, c.x, c.y, Some(floor.clone()));
                }
                Value::None
            }
            "rooms" => self.rooms(args, env, pos)?,
            "connect" => {
                let floor = self.name_arg(args, 0, "floor", f, env, pos)?;
                let with = match self.arg(args, 1, "with") {
                    Some(Value::Name(n)) => n.clone(),
                    _ => floor.clone(),
                };
                let m = env
                    .map
                    .ok_or_else(|| self.rt_err(env, pos, "`connect` needs a map"))?;
                self.gen_may_write_map(m)
                    .map_err(|e| self.rt_err(env, pos, e))?;
                self.connect(m, &floor, &with);
                Value::None
            }
            "place" => {
                let p = match self.arg(args, 0, "p") {
                    Some(Value::Name(n)) => n.clone(),
                    _ => return Err(self.rt_err(env, pos, "`place` takes a prefab")),
                };
                let area = self.area_arg(args, 1, "area", env, pos)?;
                let mut spots = vec![];
                for &c in area.cells() {
                    if let Some(shape) = self.footprint(&p, c)?
                        && shape.cells().iter().all(|q| area.contains(*q))
                    {
                        spots.push(c);
                    }
                }
                let Some(i) = self.rng_for(env).choose(spots.len()) else {
                    return Ok(Some(Value::None));
                };
                let spot = spots[i];
                self.gen_may_write_map(spot.map)
                    .map_err(|e| self.rt_err(env, pos, e))?;
                self.stamp(&p, spot)?;
                self.flush_created(env)?;
                self.footprint(&p, spot)?
                    .map(Value::Area)
                    .unwrap_or(Value::None)
            }
            _ => return self.field_kernel(f, args, env, pos),
        }))
    }

    fn name_arg(
        &self,
        args: &Args,
        i: usize,
        name: &str,
        f: &str,
        env: &Env,
        pos: Pos,
    ) -> RtResult<String> {
        match self.arg(args, i, name) {
            Some(Value::Name(n)) => Ok(n.clone()),
            _ => Err(self.rt_err(env, pos, format!("`{f}` takes `{name}:` a tile"))),
        }
    }

    pub(crate) fn percent_arg(
        &mut self,
        args: &Args,
        i: usize,
        name: &str,
        env: &mut Env,
        pos: Pos,
    ) -> RtResult<i64> {
        match self.arg(args, i, name).cloned() {
            Some(Value::Percent(p)) => Ok(p),
            Some(v) => self.number(v, env, pos),
            None => Err(self.rt_err(env, pos, format!("`{name}:` is missing"))),
        }
    }

    /// An area argument; `tiles()` without it.
    pub(crate) fn area_arg(
        &self,
        args: &Args,
        i: usize,
        name: &str,
        env: &Env,
        pos: Pos,
    ) -> RtResult<Area> {
        match self.arg(args, i, name) {
            Some(v) if *v != Value::None => self.area(v, env, pos),
            _ => Ok(self.tiles(env)),
        }
    }

    /// The default layer, after checking the generator may write there.
    fn write_layer(&self, area: &Area, env: &Env, pos: Pos) -> RtResult<usize> {
        if let Some(c) = area.cells().first() {
            self.gen_may_write_map(c.map)
                .map_err(|e| self.rt_err(env, pos, e))?;
        }
        Ok(self.default_layer())
    }

    /// `floor` cells among the eight around `c` on the map (STD 10.2
    /// `FLOOR_AROUND`).
    fn floors_around(&self, c: Cell, floor: &str) -> usize {
        let m = &self.s.maps[c.map];
        let mut n = 0;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let q = Cell {
                    x: c.x + dx,
                    y: c.y + dy,
                    ..c
                };
                if (dx, dy) != (0, 0) && m.inside(q.x, q.y) && self.cell_has(q, floor) {
                    n += 1;
                }
            }
        }
        n
    }

    /// A range argument drawn as `choose` draws it; a number draws nothing.
    fn draw_range(&mut self, v: Option<Value>, env: &mut Env, pos: Pos) -> RtResult<i64> {
        match v {
            Some(Value::Range(a, Some(b))) => Ok(self.rng_for(env).range(a, b).unwrap_or(0)),
            Some(Value::Number(n)) => Ok(n),
            _ => Err(self.rt_err(env, pos, "`rooms` takes ranges")),
        }
    }

    /// `rooms` (STD 10.2 `ROOMS`): rectangles that do not touch, at most
    /// 20 tries a room.
    fn rooms(&mut self, args: &Args, env: &mut Env, pos: Pos) -> RtResult<Value> {
        let count = self.arg(args, 0, "count").cloned();
        let width = self.arg(args, 1, "width").cloned();
        let height = self.arg(args, 2, "height").cloned();
        let area = self.area_arg(args, 3, "area", env, pos)?;
        let want = self.draw_range(count, env, pos)?;
        let mut rooms: Vec<Value> = vec![];
        let mut taken: HashSet<(MapId, i32, i32)> = HashSet::new();
        let mut tries = 0;
        while (rooms.len() as i64) < want {
            tries += 1;
            if tries > want * 20 {
                break;
            }
            let Some(i) = self.rng_for(env).choose(area.len()) else {
                break;
            };
            let k = area.cells()[i];
            let w = self.draw_range(width.clone(), env, pos)?;
            let h = self.draw_range(height.clone(), env, pos)?;
            let mut cells = Vec::new();
            for y in 0..h.max(0) as i32 {
                for x in 0..w.max(0) as i32 {
                    cells.push(Cell {
                        x: k.x + x,
                        y: k.y + y,
                        ..k
                    });
                }
            }
            let inside = cells.iter().all(|c| area.contains(*c));
            let apart = || {
                cells.iter().all(|c| {
                    (-1..=1)
                        .all(|dy| (-1..=1).all(|dx| !taken.contains(&(c.map, c.x + dx, c.y + dy))))
                })
            };
            if inside && apart() {
                taken.extend(cells.iter().map(|c| (c.map, c.x, c.y)));
                rooms.push(Value::Area(Area::new(cells)));
            }
        }
        Ok(Value::List(rooms))
    }

    /// `connect` (STD 10.2 `CONNECT`): every `floor` cell outside the
    /// joined part gets an L-shaped corridor to its nearest joined cell.
    fn connect(&mut self, m: MapId, floor: &str, with: &str) {
        let layer = self.default_layer();
        let (w, h) = (self.s.maps[m].width, self.s.maps[m].height);
        let cell = |x, y| Cell { map: m, x, y };
        let cells: Vec<Cell> = (0..h)
            .flat_map(|y| (0..w).map(move |x| cell(x, y)))
            .filter(|&c| self.cell_has(c, floor))
            .collect();
        let Some(&first) = cells.first() else {
            return;
        };
        let open = |me: &World, c: Cell| me.cell_has(c, floor) || me.cell_has(c, with);
        let mut joined = region_where(first, w, h, &|c| open(self, c));
        for p in cells {
            if joined.contains(p) {
                continue;
            }
            let mut goal = joined.cells()[0];
            for &q in joined.cells() {
                if q.distance(p) < goal.distance(p) {
                    goal = q;
                }
            }
            let bend = cell(goal.x, p.y);
            for c in super::eval::line(p, bend)
                .into_iter()
                .chain(super::eval::line(bend, goal))
            {
                self.s.maps[m].set_tile(layer, c.x, c.y, Some(with.to_string()));
            }
            joined = region_where(goal, w, h, &|c| open(self, c));
        }
    }
}

/// How a mover crosses tiles: `movement`'s mode, `through` and corners
/// (M 6.5.3 `passable` and `reach`).
#[derive(Debug, Clone, Default)]
pub(crate) struct Mover {
    mode: Option<String>,
    through: Option<String>,
    corners: bool,
}

impl World<'_> {
    /// The mover of an entity, or of an entity definition by its name;
    /// without either, tiles' `blocks move` alone.
    pub(crate) fn mover(&self, v: Option<Value>) -> Mover {
        let name = |v: Option<&Value>| match v {
            Some(Value::Name(n)) => Some(n.clone()),
            _ => None,
        };
        match v {
            Some(Value::Entity(e)) => {
                let mv = self.s.get(e).get("movement");
                Mover {
                    mode: name(mv.and_then(|m| m.get("mode"))),
                    through: name(mv.and_then(|m| m.get("through"))),
                    corners: matches!(mv.and_then(|m| m.get("corners")), Some(Value::Bool(true))),
                }
            }
            Some(Value::Name(n)) => {
                let mut out = Mover::default();
                // the definition and those it extends, the base first
                let mut chain = vec![];
                let mut name = Some(n);
                while let Some(b) = name
                    .as_ref()
                    .and_then(|n| self.m.defs.get(n))
                    .and_then(|d| d.block())
                    .filter(|_| chain.len() < 16)
                {
                    name = b.arg_after("extends").and_then(|base| {
                        self.m
                            .resolve(b.namespace.as_deref(), base)
                            .ok()
                            .map(|d| d.full.clone())
                    });
                    chain.push(b);
                }
                for item in chain
                    .iter()
                    .rev()
                    .flat_map(|b| b.items.iter())
                    .filter(|i| i.key() == "movement")
                {
                    let w: Vec<&str> = item.tokens.iter().map(|t| t.text.as_str()).collect();
                    let ns = item.namespace.as_deref();
                    for i in 1..w.len() {
                        match (w[i], w.get(i + 1)) {
                            ("mode", Some(m)) => out.mode = Some(self.full_name(m, ns)),
                            ("through", Some(t)) => out.through = Some(self.full_name(t, ns)),
                            ("corners", Some(c)) => out.corners = *c == "true",
                            _ => {}
                        }
                    }
                }
                out
            }
            _ => Mover::default(),
        }
    }

    /// Do the cell's tiles stop the mover? Entities do not (M 6.5.3).
    pub(crate) fn mover_blocked(&self, p: Cell, mv: &Mover) -> bool {
        let m = &self.s.maps[p.map];
        if !m.inside(p.x, p.y) {
            return true;
        }
        for l in 0..m.layers.len() {
            let Some(t) = m.tile(l, p.x, p.y) else {
                continue;
            };
            if mv
                .through
                .as_deref()
                .is_some_and(|s| super::eval::tile_matches(t, s))
            {
                continue;
            }
            if self.tile_blocks(t, "move") {
                return true;
            }
            if let Some(mode) = &mv.mode {
                if self.tile_blocks(t, mode) {
                    return true;
                }
                let only = self.tile_property(t, "only");
                if !only.is_empty() && !only.contains(mode) {
                    return true;
                }
            }
        }
        false
    }

    /// `reach(from, for)`: a breadth-first search from the area's passable
    /// cells in eight directions; a diagonal step needs the corners rule
    /// or both side cells passable (M 6.5.3).
    pub(crate) fn reach(&self, from: &Area, mv: &Mover) -> Area {
        let mut seen: HashSet<Cell> = HashSet::new();
        let mut todo: std::collections::VecDeque<Cell> = std::collections::VecDeque::new();
        for &c in from.cells() {
            if !self.mover_blocked(c, mv) && seen.insert(c) {
                todo.push_back(c);
            }
        }
        while let Some(c) = todo.pop_front() {
            for d in super::value::Dir::ALL {
                let (dx, dy) = d.delta();
                let n = Cell {
                    x: c.x + dx,
                    y: c.y + dy,
                    ..c
                };
                if seen.contains(&n) || self.mover_blocked(n, mv) {
                    continue;
                }
                if dx != 0 && dy != 0 && !mv.corners {
                    let side = |x, y| self.mover_blocked(Cell { x, y, ..c }, mv);
                    if side(c.x + dx, c.y) || side(c.x, c.y + dy) {
                        continue;
                    }
                }
                seen.insert(n);
                todo.push_back(n);
            }
        }
        Area::new(seen.into_iter().collect())
    }
}

//! Fields and the field kernels (RS 8.4, M 6.5.2–6.5.3): integer
//! arithmetic only, so every target makes the same map bit for bit.

use std::collections::HashSet;

use super::eval::Env;
use super::rng::{Rng, mix, mix_name};
use super::value::{Area, Dir, Field, MapId, Pos as Cell, Value};
use super::world::{RtResult, World};
use crate::rs::ast::Pos;

type Args = [(Option<String>, Value)];

/// 100 % as a field value.
pub const FULL: i64 = 65535;

/// A percent as a field value: `T(p)` (M 6.5.2).
pub fn t_of(p: i64) -> i64 {
    (p.clamp(0, 100) * FULL + 50) / 100
}

/// A field value read as a percent (M 6.5.2).
pub fn percent_of(v: i64) -> i64 {
    (v * 100 + 32767) / FULL
}

/// The smooth step `S(t)` on 0–65535 (M 6.5.2).
pub fn smooth(t: i64) -> i64 {
    let t = t as i128;
    (t * t * (196605 - 2 * t) / 4294836225) as i64
}

/// `step(e0, e1, v)` (M 6.5.2).
pub fn step(e0: i64, e1: i64, v: i64) -> i64 {
    if v <= e0 {
        0
    } else if v >= e1 {
        FULL
    } else {
        smooth((v - e0) * FULL / (e1 - e0))
    }
}

/// `cell(K, x, y)`: a world cell's hash (M 6.5.1).
pub fn cell_hash(k: u64, x: i64, y: i64) -> u64 {
    mix(mix(k, x as u64), y as u64)
}

/// The top 16 bits of a hash.
pub fn top16(h: u64) -> i64 {
    (h >> 48) as i64
}

/// `value_noise` on a `w` × `h` map whose origin is `(ox, oy)` in the
/// world (M 6.5.3).
pub fn value_noise(
    k: u64,
    scale: i64,
    octaves: i64,
    (ox, oy): (i64, i64),
    w: i32,
    h: i32,
) -> Vec<u16> {
    let n = (w * h) as usize;
    let mut sum = vec![0i64; n];
    let mut weights = 0;
    for o in 0..octaves {
        let c = (scale >> o).max(1);
        let weight = 1i64 << (octaves - 1 - o);
        let ko = mix(k, o as u64);
        let lattice = |x: i64, y: i64| top16(cell_hash(ko, x, y));
        for y in 0..h {
            let wy = oy + y as i64;
            let y0 = wy.div_euclid(c);
            let sy = smooth((wy - y0 * c) * FULL / c);
            for x in 0..w {
                let wx = ox + x as i64;
                let x0 = wx.div_euclid(c);
                let sx = smooth((wx - x0 * c) * FULL / c);
                let (a, b) = (lattice(x0, y0), lattice(x0 + 1, y0));
                let (c2, d) = (lattice(x0, y0 + 1), lattice(x0 + 1, y0 + 1));
                let top = a + (b - a) * sx / FULL;
                let bottom = c2 + (d - c2) * sx / FULL;
                sum[(y * w + x) as usize] += weight * (top + (bottom - top) * sy / FULL);
            }
        }
        weights += weight;
    }
    sum.into_iter().map(|v| (v / weights) as u16).collect()
}

/// `lerp(a, b, t)`: rounded to the nearest, a half away from zero.
pub fn lerp(a: i64, b: i64, t: i64) -> i64 {
    let num = a * 100 + (b - a) * t;
    let q = (num.abs() + 50) / 100;
    if num < 0 { -q } else { q }
}

/// The 4-connected parts of an area, largest first; a tie goes to the part
/// whose first cell comes first in reading order (M 6.5.3).
pub fn components(a: &Area) -> Vec<Area> {
    let mut seen: HashSet<Cell> = HashSet::new();
    let mut parts = vec![];
    for &c in a.cells() {
        if seen.contains(&c) {
            continue;
        }
        let part = super::generate::region(c, a);
        seen.extend(part.cells().iter().copied());
        parts.push(part);
    }
    // a stable sort keeps the reading order of the first cells on ties
    parts.sort_by_key(|p| std::cmp::Reverse(p.len()));
    parts
}

/// The smallest rectangle that holds the area (M 6.5.3).
pub fn bounds(a: &Area) -> Area {
    let Some(first) = a.cells().first() else {
        return Area::default();
    };
    let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x, first.y);
    for c in a.cells() {
        (x0, y0, x1, y1) = (x0.min(c.x), y0.min(c.y), x1.max(c.x), y1.max(c.y));
    }
    let mut cells = vec![];
    for y in y0..=y1 {
        for x in x0..=x1 {
            cells.push(Cell { x, y, ..*first });
        }
    }
    Area::new(cells)
}

impl World<'_> {
    /// The field kernels and shape functions; `None` when `f` is none of
    /// them.
    pub(crate) fn field_kernel(
        &mut self,
        f: &str,
        args: &Args,
        env: &mut Env,
        pos: Pos,
    ) -> RtResult<Option<Value>> {
        Ok(Some(match f {
            "value_noise" => {
                let scale = self.num_arg(args, 0, "scale", 1, env, pos)?;
                let octaves = self.num_arg(args, 1, "octaves", 1, env, pos)?;
                if scale < 1 || !(1..=8).contains(&octaves) {
                    return Err(self.rt_err(
                        env,
                        pos,
                        "`value_noise` takes `scale` ≥ 1 and `octaves` 1–8 (M 9.3)",
                    ));
                }
                let k = self.kernel_key(f, args, env, pos)?;
                let (m, w, h) = self.field_map(env, pos)?;
                let origin = self.world_origin(m);
                field(w, h, value_noise(k, scale, octaves, origin, w, h))
            }
            "gradient" => match self.arg(args, 0, "dir").cloned() {
                Some(Value::Dir(d)) if self.arg(args, usize::MAX, "from").is_none() => {
                    let (_, w, h) = self.field_map(env, pos)?;
                    let along = |i: i32, n: i32| {
                        if n <= 1 {
                            FULL
                        } else {
                            i as i64 * FULL / (n - 1) as i64
                        }
                    };
                    let v = |x: i32, y: i32| match d {
                        Dir::North => along(h - 1 - y, h),
                        Dir::South => along(y, h),
                        Dir::West => along(w - 1 - x, w),
                        Dir::East => along(x, w),
                        _ => 0,
                    };
                    if !matches!(d, Dir::North | Dir::South | Dir::West | Dir::East) {
                        return Err(self.rt_err(env, pos, "`gradient` takes a main direction"));
                    }
                    field_from(w, h, v)
                }
                _ => {
                    let from = self.area_arg(args, 0, "from", env, pos)?;
                    let r = self.num_arg(args, 1, "radius", 1, env, pos)?;
                    if r < 1 {
                        return Err(self.rt_err(env, pos, "`gradient` takes `radius` ≥ 1"));
                    }
                    let euclid = matches!(self.arg(args, 2, "euclid"), Some(Value::Bool(true)));
                    let (_, w, h) = self.field_map(env, pos)?;
                    let mut best = vec![i64::MAX; (w * h) as usize];
                    let ri = r.min(i32::MAX as i64) as i32;
                    for c in from.cells() {
                        for y in (c.y - ri).max(0)..=(c.y + ri).min(h - 1) {
                            for x in (c.x - ri).max(0)..=(c.x + ri).min(w - 1) {
                                let (dx, dy) = ((x - c.x) as i64, (y - c.y) as i64);
                                let d = if euclid {
                                    (dx * dx + dy * dy).isqrt()
                                } else {
                                    dx.abs().max(dy.abs())
                                };
                                let i = (y * w + x) as usize;
                                best[i] = best[i].min(d);
                            }
                        }
                    }
                    field(
                        w,
                        h,
                        best.into_iter()
                            .map(|d| (FULL - d.saturating_mul(FULL) / r).max(0) as u16)
                            .collect(),
                    )
                }
            },
            "field_of" => {
                let a = self.area_arg(args, 0, "a", env, pos)?;
                let v = t_of(self.percent_arg(args, 1, "v", env, pos)?) as u16;
                let (_, w, h) = self.field_map(env, pos)?;
                let mut out = vec![0u16; (w * h) as usize];
                for c in a.cells() {
                    if (0..w).contains(&c.x) && (0..h).contains(&c.y) {
                        out[(c.y * w + c.x) as usize] = v;
                    }
                }
                field(w, h, out)
            }
            "blend" => {
                let a = self.field_arg(args, 0, "a", env, pos)?;
                let b = self.field_arg(args, 1, "b", env, pos)?;
                same_size(&a, &b).map_err(|m| self.rt_err(env, pos, m))?;
                let wt = t_of(self.percent_arg(args, 2, "w", env, pos)?);
                zip(&a, &b, |x, y| (x * (FULL - wt) + y * wt + 32767) / FULL)
            }
            "invert" => {
                let a = self.field_arg(args, 0, "f", env, pos)?;
                map_field(&a, |v| FULL - v)
            }
            "curve" => {
                let a = self.field_arg(args, 0, "f", env, pos)?;
                let lo = t_of(self.percent_arg(args, 1, "lo", env, pos)?);
                let hi = t_of(self.percent_arg(args, 2, "hi", env, pos)?);
                if lo >= hi {
                    return Err(self.rt_err(env, pos, "`curve` takes `lo` < `hi`"));
                }
                map_field(&a, |v| step(lo, hi, v))
            }
            "hump" => {
                let a = self.field_arg(args, 0, "f", env, pos)?;
                let lo = t_of(self.percent_arg(args, 1, "lo", env, pos)?);
                let hi = t_of(self.percent_arg(args, 2, "hi", env, pos)?);
                let width = match self.arg(args, 3, "width") {
                    Some(_) => t_of(self.percent_arg(args, 3, "width", env, pos)?),
                    None => t_of(12),
                };
                if lo > hi || width <= 0 {
                    return Err(self.rt_err(env, pos, "`hump` takes `lo` ≤ `hi` and `width` > 0"));
                }
                map_field(&a, |v| {
                    let rise = step(lo - width, lo, v);
                    let fall = FULL - step(hi, hi + width, v);
                    rise * fall / FULL
                })
            }
            "normalize" => {
                let a = self.field_arg(args, 0, "f", env, pos)?;
                let within = self.area_arg(args, 1, "in", env, pos)?;
                let vals: Vec<i64> = within
                    .cells()
                    .iter()
                    .map(|c| a.at(c.x, c.y) as i64)
                    .collect();
                let (lo, hi) = (
                    vals.iter().copied().min().unwrap_or(0),
                    vals.iter().copied().max().unwrap_or(0),
                );
                if hi == lo {
                    map_field(&a, |_| 0)
                } else {
                    map_field(&a, |v| ((v - lo) * FULL).div_euclid(hi - lo).clamp(0, FULL))
                }
            }
            "above" | "below" | "between" => {
                let a = self.field_arg(args, 0, "f", env, pos)?;
                let (m, _, _) = self.field_map(env, pos)?;
                let (lo, hi) = match f {
                    "above" => (t_of(self.percent_arg(args, 1, "p", env, pos)?), FULL + 1),
                    "below" => (0, t_of(self.percent_arg(args, 1, "p", env, pos)?)),
                    _ => (
                        t_of(self.percent_arg(args, 1, "lo", env, pos)?),
                        t_of(self.percent_arg(args, 2, "hi", env, pos)?),
                    ),
                };
                let mut cells = vec![];
                for y in 0..a.height {
                    for x in 0..a.width {
                        let v = a.at(x, y) as i64;
                        if lo <= v && v < hi {
                            cells.push(Cell { map: m, x, y });
                        }
                    }
                }
                Value::Area(Area::new(cells))
            }
            "lerp" => {
                let a = self.arg(args, 0, "a").cloned().unwrap_or(Value::None);
                let b = self.arg(args, 1, "b").cloned().unwrap_or(Value::None);
                let t = self.percent_arg(args, 2, "t", env, pos)?;
                match (a, b) {
                    (Value::Percent(a), Value::Percent(b)) => Value::Percent(lerp(a, b, t)),
                    (a, b) => {
                        let a = self.number(a, env, pos)?;
                        let b = self.number(b, env, pos)?;
                        Value::Number(lerp(a, b, t))
                    }
                }
            }
            "sprinkle" => self.sprinkle(args, env, pos)?,
            "river" => self.river(args, env, pos)?,
            "components" => {
                let a = self.area_arg(args, 0, "a", env, pos)?;
                Value::List(components(&a).into_iter().map(Value::Area).collect())
            }
            "quantile" => {
                let a = self.field_arg(args, 0, "f", env, pos)?;
                let within = self.area_arg(args, 1, "a", env, pos)?;
                let p = self.percent_arg(args, 2, "p", env, pos)?.clamp(0, 100);
                let mut vals: Vec<i64> = within
                    .cells()
                    .iter()
                    .map(|c| a.at(c.x, c.y) as i64)
                    .collect();
                if vals.is_empty() {
                    return Ok(Some(Value::None));
                }
                vals.sort();
                let i = (vals.len() as i64 - 1) * p / 100;
                Value::Percent(percent_of(vals[i as usize]))
            }
            "downhill" => {
                let Some(Value::Pos(from)) = self.arg(args, 0, "from").cloned() else {
                    return Err(self.rt_err(env, pos, "`downhill` takes `from:` a `pos`"));
                };
                let a = self.field_arg(args, 1, "f", env, pos)?;
                let until = match self.arg(args, 2, "until") {
                    Some(v) if *v != Value::None => self.area(v, env, pos)?,
                    _ => Area::default(),
                };
                let mut route = vec![from];
                let mut cur = from;
                loop {
                    let here = a.at(cur.x, cur.y) as i64;
                    let mut next: Option<(i64, Cell)> = None;
                    for d in Dir::ALL {
                        let (dx, dy) = d.delta();
                        let n = Cell {
                            x: cur.x + dx,
                            y: cur.y + dy,
                            ..cur
                        };
                        if !(0..a.width).contains(&n.x) || !(0..a.height).contains(&n.y) {
                            continue;
                        }
                        let v = a.at(n.x, n.y) as i64;
                        if v < here && next.is_none_or(|(b, _)| v < b) {
                            next = Some((v, n));
                        }
                    }
                    let Some((_, n)) = next else { break };
                    route.push(n);
                    cur = n;
                    if until.contains(n) {
                        break;
                    }
                }
                Value::List(route.into_iter().map(Value::Pos).collect())
            }
            "bounds" => {
                let a = self.area_arg(args, 0, "a", env, pos)?;
                Value::Area(bounds(&a))
            }
            "cells" => {
                let size = self.num_arg(args, 0, "size", 1, env, pos)?;
                if size < 1 {
                    return Err(self.rt_err(env, pos, "`cells` takes `size` ≥ 1"));
                }
                let k = self.kernel_key(f, args, env, pos)?;
                let (m, w, h) = self.field_map(env, pos)?;
                let (ox, oy) = self.world_origin(m);
                let mut out = vec![];
                for gy in oy.div_euclid(size)..=(oy + h as i64 - 1).div_euclid(size) {
                    for gx in ox.div_euclid(size)..=(ox + w as i64 - 1).div_euclid(size) {
                        let hsh = cell_hash(k, gx, gy);
                        let px = gx * size + ((hsh >> 48) & 0xffff) as i64 % size - ox;
                        let py = gy * size + ((hsh >> 32) & 0xffff) as i64 % size - oy;
                        if (0..w as i64).contains(&px) && (0..h as i64).contains(&py) {
                            out.push(Value::Pos(Cell {
                                map: m,
                                x: px as i32,
                                y: py as i32,
                            }));
                        }
                    }
                }
                Value::List(out)
            }
            "passable" => {
                let mover = self.mover(self.arg(args, 0, "for").cloned());
                let (m, w, h) = self.field_map(env, pos)?;
                let cells: Vec<Cell> = (0..h)
                    .flat_map(|y| (0..w).map(move |x| Cell { map: m, x, y }))
                    .filter(|&c| !self.mover_blocked(c, &mover))
                    .collect();
                Value::Area(Area::new(cells))
            }
            "reach" => {
                let from = self.area_arg(args, 0, "from", env, pos)?;
                let mover = self.mover(self.arg(args, 1, "for").cloned());
                Value::Area(self.reach(&from, &mover))
            }
            _ => return self.height_fn(f, args, env, pos),
        }))
    }

    fn num_arg(
        &mut self,
        args: &Args,
        i: usize,
        name: &str,
        default: i64,
        env: &mut Env,
        pos: Pos,
    ) -> RtResult<i64> {
        match self.arg(args, i, name).cloned() {
            Some(v) => self.number(v, env, pos),
            None => Ok(default),
        }
    }

    fn field_arg(&self, args: &Args, i: usize, name: &str, env: &Env, pos: Pos) -> RtResult<Field> {
        match self.arg(args, i, name) {
            Some(Value::Field(f)) => Ok(f.clone()),
            Some(v) => Err(self.rt_err(
                env,
                pos,
                format!("`{name}` is a field, not a {}", v.type_name()),
            )),
            None => Err(self.rt_err(env, pos, format!("`{name}:` is missing"))),
        }
    }

    /// The map a field belongs to and its size.
    fn field_map(&self, env: &Env, pos: Pos) -> RtResult<(MapId, i32, i32)> {
        let m = env
            .map
            .ok_or_else(|| self.rt_err(env, pos, "fields need a map"))?;
        Ok((m, self.s.maps[m].width, self.s.maps[m].height))
    }

    /// A map's origin in the world: (0, 0) until atlas sheets place maps
    /// (M 6.5.2, RLML-generointi.md open question 4).
    fn world_origin(&self, _m: MapId) -> (i64, i64) {
        (0, 0)
    }

    /// A random kernel's seed K: the attempt's seed with the key mixed in;
    /// the key is `key:` or the local name the call is assigned to (M
    /// 6.5.1).
    fn kernel_key(&mut self, f: &str, args: &Args, env: &Env, pos: Pos) -> RtResult<u64> {
        let Some(g) = self.generating else {
            return Err(self.rt_err(
                env,
                pos,
                format!("`{f}` is allowed only in a generator (M 9.3)"),
            ));
        };
        let key = match self.arg(args, usize::MAX, "key") {
            Some(Value::Text(t)) | Some(Value::Name(t)) => t.clone(),
            _ => match &self.gen_key {
                Some((p, k)) if *p == pos => k.clone(),
                _ => {
                    return Err(self.rt_err(
                        env,
                        pos,
                        format!("`{f}` needs a key: assign it to a local name or give `key: \"…\"` (M 6.5.1)"),
                    ));
                }
            },
        };
        Ok(mix_name(g.seed, &key))
    }

    /// `sprinkle(a, share, density, spaced, key)` (M 6.5.3).
    fn sprinkle(&mut self, args: &Args, env: &mut Env, pos: Pos) -> RtResult<Value> {
        let a = self.area_arg(args, 0, "a", env, pos)?;
        let share = t_of(self.percent_arg(args, 1, "share", env, pos)?);
        let density = match self.arg(args, 2, "density") {
            Some(Value::Field(f)) => Some(f.clone()),
            _ => None,
        };
        let spaced = matches!(self.arg(args, 3, "spaced"), Some(Value::Bool(true)));
        let k = self.kernel_key("sprinkle", args, env, pos)?;
        let mut picked: Vec<(u64, Cell)> = vec![];
        for &c in a.cells() {
            let (ox, oy) = self.world_origin(c.map);
            let d = density.as_ref().map_or(FULL, |f| f.at(c.x, c.y) as i64);
            let limit = share * d / FULL;
            let h = cell_hash(k, ox + c.x as i64, oy + c.y as i64);
            if top16(h) < limit {
                picked.push((h, c));
            }
        }
        if !spaced {
            return Ok(Value::Area(Area::new(
                picked.into_iter().map(|(_, c)| c).collect(),
            )));
        }
        picked.sort_by_key(|&(h, c)| (h, c.y, c.x));
        let mut taken: HashSet<(i32, i32)> = HashSet::new();
        let mut out = vec![];
        for (_, c) in picked {
            let crowded =
                (-1..=1).any(|dy| (-1..=1).any(|dx| taken.contains(&(c.x + dx, c.y + dy))));
            if !crowded {
                taken.insert((c.x, c.y));
                out.push(c);
            }
        }
        Ok(Value::Area(Area::new(out)))
    }

    /// `river(count, width, wander, from, key)` (M 6.5.3).
    fn river(&mut self, args: &Args, env: &mut Env, pos: Pos) -> RtResult<Value> {
        let count = self
            .arg(args, 0, "count")
            .cloned()
            .unwrap_or(Value::Number(1));
        let width = self
            .arg(args, 1, "width")
            .cloned()
            .unwrap_or(Value::Range(1, Some(1)));
        let wander = match self.arg(args, 2, "wander") {
            Some(_) => self.percent_arg(args, 2, "wander", env, pos)?,
            None => 50,
        };
        let from = match self.arg(args, 3, "from") {
            Some(Value::Dir(d)) => *d,
            _ => Dir::North,
        };
        let k = self.kernel_key("river", args, env, pos)?;
        let (m, w, h) = self.field_map(env, pos)?;
        let mut rng = Rng::from_seed(k);
        let draw = |rng: &mut Rng, v: &Value| -> i64 {
            match v {
                Value::Range(a, Some(b)) => rng.range(*a, *b).unwrap_or(0),
                Value::Number(n) => *n,
                _ => 1,
            }
        };
        // across: the coordinate that wanders; along: the rows walked
        let (across, along) = match from {
            Dir::North | Dir::South => (w, h),
            _ => (h, w),
        };
        let n = draw(&mut rng, &count);
        let mut cells = vec![];
        for _ in 0..n.max(0) {
            let mut x = if across >= 3 {
                1 + rng.below((across - 2) as u64) as i32
            } else {
                0
            };
            for i in 0..along {
                if rng.chance(wander) {
                    let moved = x - 1 + rng.below(3) as i32;
                    x = if across >= 3 {
                        moved.clamp(1, across - 2)
                    } else {
                        0
                    };
                }
                let wd = draw(&mut rng, &width);
                let row = match from {
                    Dir::South | Dir::East => along - 1 - i,
                    _ => i,
                };
                for j in 0..wd.max(0) as i32 {
                    let a = x + j;
                    if (0..across).contains(&a) {
                        let (cx, cy) = match from {
                            Dir::North | Dir::South => (a, row),
                            _ => (row, a),
                        };
                        cells.push(Cell {
                            map: m,
                            x: cx,
                            y: cy,
                        });
                    }
                }
            }
        }
        Ok(Value::Area(Area::new(cells)))
    }
}

/// A field from its values.
fn field(w: i32, h: i32, values: Vec<u16>) -> Value {
    Value::Field(Field::new(w, h, values))
}

fn field_from(w: i32, h: i32, v: impl Fn(i32, i32) -> i64) -> Value {
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            out.push(v(x, y).clamp(0, FULL) as u16);
        }
    }
    field(w, h, out)
}

fn map_field(a: &Field, f: impl Fn(i64) -> i64) -> Value {
    field(
        a.width,
        a.height,
        a.values
            .iter()
            .map(|&v| f(v as i64).clamp(0, FULL) as u16)
            .collect(),
    )
}

fn zip(a: &Field, b: &Field, f: impl Fn(i64, i64) -> i64) -> Value {
    field(
        a.width,
        a.height,
        a.values
            .iter()
            .zip(b.values.iter())
            .map(|(&x, &y)| f(x as i64, y as i64).clamp(0, FULL) as u16)
            .collect(),
    )
}

/// Two fields of one map (RS 8.4).
pub(crate) fn same_size(a: &Field, b: &Field) -> Result<(), String> {
    if (a.width, a.height) == (b.width, b.height) {
        Ok(())
    } else {
        Err(format!(
            "fields of different maps ({}x{} and {}x{}) cannot be combined (RS 8.4)",
            a.width, a.height, b.width, b.height
        ))
    }
}

/// `min` and `max` of two fields, cell by cell.
pub(crate) fn min_max(a: &Field, b: &Field, max: bool) -> Value {
    zip(a, b, |x, y| if max { x.max(y) } else { x.min(y) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversions_and_steps() {
        assert_eq!(t_of(0), 0);
        assert_eq!(t_of(100), FULL);
        assert_eq!(t_of(50), 32768);
        assert_eq!(percent_of(FULL), 100);
        assert_eq!(percent_of(32768), 50);
        assert_eq!(smooth(0), 0);
        assert_eq!(smooth(FULL), FULL);
        assert_eq!(smooth(32768), 32768);
        assert_eq!(step(10, 20, 5), 0);
        assert_eq!(step(10, 20, 25), FULL);
        assert_eq!(lerp(80, 50, 55), 64);
        assert_eq!(lerp(0, 1, 50), 1);
        assert_eq!(lerp(0, -1, 50), -1);
        assert_eq!(lerp(10, 20, 0), 10);
    }

    #[test]
    fn noise_is_seamless_across_neighbouring_origins() {
        let a = value_noise(42, 7, 3, (0, 0), 20, 10);
        let b = value_noise(42, 7, 3, (20, 0), 20, 10);
        let whole = value_noise(42, 7, 3, (0, 0), 40, 10);
        for y in 0..10 {
            for x in 0..20 {
                assert_eq!(whole[y * 40 + x], a[y * 20 + x]);
                assert_eq!(whole[y * 40 + 20 + x], b[y * 20 + x]);
            }
        }
        let lo = *whole.iter().min().unwrap();
        let hi = *whole.iter().max().unwrap();
        assert!(lo < 20000 && hi > 45000, "{lo}..{hi}");
    }
}

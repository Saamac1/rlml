//! Heights (D 7.5, M 9.3): a tile's level from its `height` property, a
//! cell's own level, and the queries that read them.

use super::eval::Env;
use super::field::FULL;
use super::value::{Field, MapId, Pos as Cell, Value};
use super::world::{RtResult, World};
use crate::rs::ast::Pos;

type Args = [(Option<String>, Value)];

impl World<'_> {
    /// A tile's height: `height N`, its index for `height index`, or 0.
    pub fn tile_height(&self, tile: &str) -> i64 {
        if let Some(&h) = self.tile_heights.borrow().get(tile) {
            return h;
        }
        let h = match self
            .tile_property(tile, "height")
            .first()
            .map(String::as_str)
        {
            Some("index") => tile
                .rsplit_once('.')
                .and_then(|(_, i)| i.parse::<i64>().ok())
                .unwrap_or(0),
            Some(n) => n.parse().unwrap_or(0),
            None => 0,
        };
        self.tile_heights.borrow_mut().insert(tile.to_string(), h);
        h
    }

    /// The terrain layers that let the terrain below show through (D 7.2).
    fn pass_layers(&self) -> Vec<bool> {
        let rows: Vec<bool> = self
            .m
            .section_rows("terrain")
            .map(|(_, i)| i.tokens.iter().any(|t| t.is("pass")))
            .collect();
        if rows.is_empty() { vec![false] } else { rows }
    }

    /// A cell's height: its own, or the sum of its layers' tile heights
    /// without the `pass` layers; 0 off the map (D 7.5).
    pub fn cell_height(&self, p: Cell) -> i64 {
        let m = &self.s.maps[p.map];
        if !m.inside(p.x, p.y) {
            return 0;
        }
        if let Some(h) = m.own_height(p.x, p.y) {
            return h;
        }
        let pass = self.pass_layers();
        (0..m.layers.len())
            .filter(|&l| !pass.get(l).copied().unwrap_or(false))
            .filter_map(|l| m.tile(l, p.x, p.y))
            .map(|t| self.tile_height(t))
            .sum()
    }

    /// `height`, `heights` and `set_height` (M 9.3); `None` when `f` is
    /// none of them.
    pub(crate) fn height_fn(
        &mut self,
        f: &str,
        args: &Args,
        env: &mut Env,
        pos: Pos,
    ) -> RtResult<Option<Value>> {
        Ok(Some(match f {
            "height" => match self.arg(args, 0, "p") {
                Some(Value::Pos(p)) => Value::Number(self.cell_height(*p)),
                Some(v) => {
                    let a = self.area(v, env, pos)?;
                    match a.cells().first() {
                        Some(p) => Value::Number(self.cell_height(*p)),
                        None => Value::Number(0),
                    }
                }
                None => return Err(self.rt_err(env, pos, "`height` takes a `pos`")),
            },
            "heights" => {
                let m = self.height_map(env, pos)?;
                let (w, h) = (self.s.maps[m].width, self.s.maps[m].height);
                let levels: Vec<i64> = (0..h)
                    .flat_map(|y| (0..w).map(move |x| Cell { map: m, x, y }))
                    .map(|c| self.cell_height(c))
                    .collect();
                let (a, b) = match self.arg(args, 0, "levels") {
                    Some(Value::Range(a, Some(b))) => (*a, *b),
                    Some(v) if *v != Value::None => {
                        return Err(self.rt_err(
                            env,
                            pos,
                            "`heights` takes `levels:` a range a..b",
                        ));
                    }
                    _ => (
                        levels.iter().copied().min().unwrap_or(0),
                        levels.iter().copied().max().unwrap_or(0),
                    ),
                };
                let values = levels
                    .into_iter()
                    .map(|l| {
                        if b == a {
                            0
                        } else {
                            ((l - a) * FULL).div_euclid(b - a).clamp(0, FULL) as u16
                        }
                    })
                    .collect();
                Value::Field(Field::new(w, h, values))
            }
            "set_height" => {
                let a = match self.arg(args, 0, "a") {
                    Some(v) => self.area(v, env, pos)?,
                    None => return Err(self.rt_err(env, pos, "`set_height` takes an area")),
                };
                if let Some(c) = a.cells().first() {
                    self.gen_may_write_map(c.map)
                        .map_err(|e| self.rt_err(env, pos, e))?;
                }
                match self.arg(args, usize::MAX, "by").cloned() {
                    Some(Value::Field(by)) => {
                        let Some(Value::Range(lo, Some(hi))) = self.arg(args, usize::MAX, "levels")
                        else {
                            return Err(self.rt_err(
                                env,
                                pos,
                                "`set_height(…, by:)` takes `levels:` a range a..b",
                            ));
                        };
                        let (lo, n) = (*lo, (hi - lo + 1).max(1));
                        for c in a.cells() {
                            let level = lo + n * by.at(c.x, c.y) as i64 / 65536;
                            self.s.maps[c.map].set_height(c.x, c.y, Some(level));
                        }
                    }
                    _ => {
                        let n = match self.arg(args, 1, "n").cloned() {
                            Some(Value::None) | None => None,
                            Some(v) => Some(self.number(v, env, pos)?),
                        };
                        for c in a.cells() {
                            self.s.maps[c.map].set_height(c.x, c.y, n);
                        }
                    }
                }
                Value::None
            }
            _ => return Ok(None),
        }))
    }

    fn height_map(&self, env: &Env, pos: Pos) -> RtResult<MapId> {
        env.map
            .ok_or_else(|| self.rt_err(env, pos, "`heights` needs a map"))
    }
}

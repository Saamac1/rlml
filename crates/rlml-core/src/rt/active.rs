//! The active maps (M 6.1.8, M 6.1.10, RLML-aktiiviset-kartat.md step 1):
//! every member's map and its neighbourhood, which the game's `neighbors`
//! query widens (D 3.3). The scheduler runs the wakes of these maps in
//! one queue by the game's time, and at each microstep's end the set is
//! computed again: maps that left it freeze, maps that came thaw.

use super::eval::{BodyKind, Env};
use super::run::Runner;
use super::value::{MapId, Value};
use super::world::RtResult;
use crate::model::Kind;

/// The full name of the game's `neighbors` query, if it has one (D 3.3).
pub(crate) fn neighbors_query(m: &crate::model::Model) -> Option<String> {
    let game = m.named_game()?;
    let ns = game.namespace.as_deref();
    let name = game
        .items
        .iter()
        .find(|i| i.key() == "neighbors")?
        .word(1)?;
    m.resolve_kind(ns, name, &[Kind::Query])
        .ok()
        .map(|d| d.full.clone())
}

impl Runner<'_> {
    /// The maps the scheduler runs now: the members' maps and the
    /// neighbourhoods computed at the last microstep's end, in load order.
    /// A member that moved during the moment brings its new map at once;
    /// the neighbourhoods follow at the moment's end (M 6.1.8).
    pub(crate) fn scheduled_maps(&self) -> Vec<MapId> {
        let mut maps = self.w.s.member_maps();
        for m in maps.clone() {
            if let Some(near) = self.near.get(&m) {
                maps.extend(near.iter().copied());
            }
        }
        maps.sort();
        maps.dedup();
        maps
    }

    /// A map's neighbourhood beyond itself (`World::neighbourhood`).
    fn neighbourhood(&mut self, map: MapId) -> RtResult<Vec<MapId>> {
        match self.neighbors.clone() {
            Some(q) => self.w.neighbourhood(&q, map),
            None => Ok(vec![]),
        }
    }

    /// The microstep's end (M 6.1.8): the neighbourhoods are computed
    /// again, and the maps that left the active set freeze while those
    /// that came thaw. `true` when a map came or went.
    pub(crate) fn refresh_active(&mut self) -> RtResult<bool> {
        self.w.switch = None;
        self.near.clear();
        let base = self.w.s.member_maps();
        if self.neighbors.is_some() {
            for m in base {
                let near = self.neighbourhood(m)?;
                self.near.insert(m, near);
            }
        }
        let active = self.scheduled_maps();
        let now = self.w.s.game.time;
        let mut changed = false;
        for id in 0..self.w.s.maps.len() {
            let map = &mut self.w.s.maps[id];
            if map.discarded {
                continue;
            }
            match (active.contains(&id), map.frozen_at.is_some()) {
                (true, true) => {
                    map.thaw(now);
                    changed = true;
                }
                // a `transient` map that leaves is discarded (M 6.7)
                (false, false) if map.transient => {
                    self.w.discard_map(id, None);
                    changed = true;
                }
                (false, false) => {
                    map.freeze(now);
                    changed = true;
                }
                _ => {}
            }
        }
        if changed {
            // the discarded maps' commands wait no more
            let s = &self.w.s;
            self.waiting.retain(|&e, _| s.get(e).alive);
        }
        Ok(changed)
    }
}

impl super::world::World<'_> {
    /// A map's neighbourhood beyond itself: the maps the game's `neighbors`
    /// query `q` gives for it, loaded when they are not yet (M 6.1.10). One
    /// step only: a neighbour's neighbours do not come along.
    pub(crate) fn neighbourhood(&mut self, q: &str, map: MapId) -> RtResult<Vec<MapId>> {
        let mut env = Env::new(BodyKind::Handler, "neighbors", None, "<engine>");
        env.map = Some(map);
        let name = self.s.maps[map].name.clone();
        let v = self.call_function(q, vec![(None, Value::Name(name))], &mut env)?;
        let names: Vec<String> = match v {
            Value::List(l) => l
                .into_iter()
                .filter_map(|v| match v {
                    Value::Name(n) => Some(n),
                    _ => None,
                })
                .collect(),
            Value::None => vec![],
            other => return Err(format!("`neighbors` gave {other:?}, not a list of names")),
        };
        let mut out = Vec::new();
        for n in names {
            // a map not loaded yet loads as `travel` loads it (M 6.7)
            let id = self
                .load_map(&n)
                .map_err(|e| format!("`neighbors`: `{n}` is no map: {e}"))?;
            self.flush_created(&env)?;
            if id != map {
                out.push(id);
            }
        }
        Ok(out)
    }

    /// Discards the `transient` map `id` (M 6.7): its entities go without
    /// events, those in collections too, and their handles die. `keep`, a
    /// traveller to the same map, stays with its collections. The next
    /// arrival loads the map again in the same place.
    pub(crate) fn discard_map(&mut self, id: MapId, keep: Option<super::value::EntityId>) {
        let s = &self.s;
        let kept = |e: usize| {
            let mut x = e;
            for _ in 0..=s.entities.len() {
                if Some(x) == keep {
                    return true;
                }
                match &s.get(x).place {
                    super::state::Place::In { holder, .. } => x = *holder,
                    _ => return false,
                }
            }
            false
        };
        let gone: Vec<usize> = (0..s.entities.len())
            .filter(|&e| s.get(e).alive && s.outer_at(e).is_some_and(|p| p.map == id) && !kept(e))
            .collect();
        for e in gone {
            self.s.get_mut(e).alive = false;
            self.s.unschedule(e);
        }
        self.s.maps[id].discarded = true;
    }
}

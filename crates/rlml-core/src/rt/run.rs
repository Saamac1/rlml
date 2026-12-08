//! The scheduler (M 6.1): microsteps and rounds, the wake queue and the
//! course of a turn.
//!
//! Time moves only on the active maps (M 6.1.8, M 6.1.10: the members'
//! maps and their neighbourhoods, `active.rs`), and sparsely: the
//! scheduler jumps to the next moment that has something, a wake or a
//! round boundary (M 6.1.1). The active maps' wakes are one queue by the
//! game's time. At a moment the phases run in a fixed order: the round
//! (only on a boundary, not at 0), then the wakes by moment and sequence
//! number (M 6.1.4). Members of seats wait for their seat's input or act
//! as the group's other members (M 6.1.10). Timers are not supported yet.

use std::collections::BTreeMap;

use super::checkpoint::Snapshot;
use super::eval::{BodyKind, Env, Outcome, Scope, Suspended};
use super::input::InputLog;
use super::save::Save;
use super::state::{Place, SeatId, Wake};
use super::store::AutosaveRules;
use super::travel::{Order, Travel, TravelFields};
use super::value::{CommandValue, EntityId, MapId, Value};
use super::world::{DEFAULT_COST, RtResult, World, delay};

/// What the scheduler waits for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// The player's turn: a command is needed (M 6.1.5 step 2).
    Input,
    /// There is no player, or the player has no wake; `rounds` rounds went
    /// by (M 6.1.2).
    NoPlayer { rounds: i64 },
    /// A foreground scene waits for the player (`Runner::scene_pause`);
    /// the game's time stands (RS 9).
    Scene,
}

#[derive(Clone)]
pub struct Runner<'m> {
    pub w: World<'m>,
    /// Commands waiting at `wait`, by actor (M 6.1.6).
    pub waiting: BTreeMap<EntityId, Suspended>,
    /// The wake entry whose `wake` event has been sent, by member. A
    /// failure or a free action keeps the turn with a new entry recorded
    /// here, so it gets no second `wake`; any other new entry (after an
    /// unschedule, a move into a collection, a new seat) differs and gets
    /// its `wake` (M 6.1.5). This rests on wake sequence numbers never
    /// repeating in a session: loading a save must keep `next_seq`, or
    /// clear this map.
    pub(crate) woke: BTreeMap<EntityId, Wake>,
    /// The seat whose input the scheduler waits for (M 8.2).
    pub(crate) awaiting: Option<SeatId>,
    /// Travels by seat: click travel and following (M 8.1). Not state.
    pub travels: BTreeMap<SeatId, Travel>,
    /// Orders given on other seats' turns, by seat (M 8.1). Not state.
    pub orders: BTreeMap<SeatId, Order>,
    /// The `game` fields of travel (D 3.3).
    pub fields: TravelFields,
    /// The input run so far (M 4.4).
    pub inputs: InputLog,
    /// The last checkpoint (M 5.3); checkpoint 0 is the state the runner
    /// starts from, after `begin`. `delete_save(checkpoint)` removes it.
    pub checkpoint: Option<Box<Snapshot>>,
    /// The `autosave` section's points (M 5.4).
    pub rules: AutosaveRules,
    /// Automatic saves taken at actions' ends, for the front end to write.
    pub due: Vec<Save>,
    /// `delete_save(auto)` was called: the front end removes the session's
    /// automatic saves.
    pub delete_auto: bool,
    /// No more automatic saves this session.
    pub auto_off: bool,
    /// Input waits counted for `on input every N`, and the wake counted last.
    inputs_seen: u32,
    counted: Option<Wake>,
    /// Seats joined (`true`) and left in the action now, for its end
    /// (M 6.1.7).
    seat_calls: Vec<(SeatId, bool)>,
    /// The foreground scene running now (RS 9).
    pub(crate) scene: Option<Box<super::scene::ActiveScene>>,
    /// A loaded save's state is the one its `on scene` save took: the
    /// scene it starts takes no second save (M 5.4).
    pub(crate) scene_saved: bool,
    /// The front end runs the timelines' clock with `scene_tick`; without
    /// it a timeline runs to its next pause at once (M 4.4).
    pub scene_clock: bool,
    /// `rewind` gives the scene its answers again: no log rows.
    pub(crate) scene_silent: bool,
    /// Background scenes' rows, laid out from their calls; not state.
    pub(crate) bg_plans: super::background::BgPlans,
    /// `background realtime` scenes' clocks; not state (RS 9.9).
    pub(crate) realtime: super::background::Realtime,
    /// The background scene whose `say` waits for confirmation, and the
    /// round's background scenes left to run after it.
    pub(crate) bg_pause: Option<u64>,
    pub(crate) bg_pending: Vec<u64>,
    /// The inspector has written a value this session or in the save it
    /// came from (M 5.7).
    pub edited: bool,
    /// The game's `neighbors` query (D 3.3).
    pub(crate) neighbors: Option<String>,
    /// The neighbourhoods of the members' maps, computed at the last
    /// microstep's end (M 6.1.10); not state.
    pub(crate) near: BTreeMap<MapId, Vec<MapId>>,
}

fn engine_env(name: &str) -> Env {
    Env::new(BodyKind::Handler, name, None, "<engine>")
}

impl<'m> Runner<'m> {
    pub fn new(w: World<'m>) -> Runner<'m> {
        let fields = TravelFields::read(w.m);
        let inputs = InputLog {
            seed: w.s.game.seed,
            seats: w.s.seats.len() as SeatId,
            choice: w.s.game.choice.clone(),
            profile: w.profile_start.clone(),
            mods: w.m.mods.iter().map(|(n, _)| n.clone()).collect(),
            ..InputLog::default()
        };
        let rules = AutosaveRules::read(w.m);
        let neighbors = super::active::neighbors_query(w.m);
        let mut r = Runner {
            w,
            waiting: BTreeMap::new(),
            woke: BTreeMap::new(),
            awaiting: None,
            travels: BTreeMap::new(),
            orders: BTreeMap::new(),
            fields,
            inputs,
            checkpoint: None,
            rules,
            due: vec![],
            delete_auto: false,
            auto_off: false,
            inputs_seen: 0,
            counted: None,
            seat_calls: vec![],
            scene: None,
            scene_saved: false,
            scene_clock: false,
            scene_silent: false,
            bg_plans: Default::default(),
            realtime: Default::default(),
            bg_pause: None,
            bg_pending: vec![],
            edited: false,
            neighbors,
            near: BTreeMap::new(),
        };
        // calls in `begin` are its own: checkpoint 0 is taken here anyway
        r.w.saves = Default::default();
        r.w.see();
        r.checkpoint = Some(Box::new(r.snapshot()));
        r
    }

    /// The seat whose input is awaited, after `run` returned `Input`.
    pub fn awaiting(&self) -> Option<SeatId> {
        self.awaiting
    }

    /// Does member `e` of seat `n` wait for its seat's input now (M 6.1.10)?
    /// The controlled member does, and with `party each` every member. With
    /// `party switch` control moves to `e` when the controlled member has
    /// no wake.
    fn takes_input(&mut self, e: EntityId, n: SeatId) -> bool {
        let s = &self.w.s;
        let active = s.active(n);
        if active == Some(e) {
            return true;
        }
        if s.party_each || active.is_none_or(|a| s.wake_of(a).is_none() || s.at(a).is_none()) {
            self.w.s.set_active(n, e);
            return true;
        }
        false
    }

    /// A kept turn at `now`: the wake the input took goes back with its
    /// sequence number, so no other actor of the moment comes in between.
    fn keep_place(&mut self, e: EntityId, now: i64, taken: Option<Wake>) {
        match taken.filter(|w| w.entity == e) {
            Some(w) => self.w.s.restore(Wake { at: now, ..w }),
            None => self.w.s.schedule(e, now),
        }
    }

    /// A kept turn: the new wake entry needs no `wake` event.
    fn keep_turn(&mut self, e: EntityId) {
        if let Some(w) = self.w.s.wake_of(e) {
            self.woke.insert(e, w);
        }
    }

    /// The moment on a map's clock now.
    pub(crate) fn clock(&self, map: MapId) -> i64 {
        self.w.s.maps[map].clock(self.w.s.game.time)
    }

    /// Runs until the player's turn. Without a player, at most `rounds`
    /// rounds go by (M 6.1.2: the world goes on at the `round` pace).
    pub fn run(&mut self, rounds: i64) -> RtResult<Status> {
        self.run_with(rounds, &mut |_| {})
    }

    /// `run`, calling `seen` after every actor's turn and every round, for
    /// the presentation's in-between frames (M 7.2).
    pub fn run_with(&mut self, rounds: i64, seen: &mut dyn FnMut(&mut World)) -> RtResult<Status> {
        let status = self.run_on(rounds, seen)?;
        // memory follows the game's stops, not a scene's: a front end runs
        // a timeline's clock at its own pace (M 4.4)
        if status != Status::Scene {
            self.w.see();
        }
        if status == Status::Input {
            self.input_point();
        }
        Ok(status)
    }

    fn run_on(&mut self, rounds: i64, seen: &mut dyn FnMut(&mut World)) -> RtResult<Status> {
        let start_turn = self.w.s.game.turn();
        // a new or loaded game's neighbourhoods, before its first moment
        // ends (M 6.1.10)
        if self.neighbors.is_some() && self.near.is_empty() {
            self.refresh_active()?;
        }
        // scenes queued before the runner, as `begin`'s, start first
        self.start_scenes()?;
        loop {
            // a background scene's line stops the game until it is
            // confirmed (RS 9.9)
            if self.background_waits() {
                return Ok(Status::Scene);
            }
            // a scene stops the game's time until it ends (RS 9)
            if !self.scene_clock {
                self.scene_play_out()?;
            }
            if self.scene.is_some() {
                return Ok(Status::Scene);
            }
            let maps = self.scheduled_maps();
            if maps.is_empty() {
                return Ok(Status::NoPlayer { rounds: 0 });
            }
            // phase 3: background tweens' steps are wakes too; they go first
            // at their moment (M 6.1.4)
            if let Some((at, h)) = self.next_background_step()
                && at <= self.w.s.game.time
            {
                self.run_background(h, at)?;
                seen(&mut self.w);
                continue;
            }
            // phase 3: the wakes of this moment, by sequence number
            if let Some((wake, at)) = self.w.s.next_wake_in(&maps)
                && at <= self.w.s.game.time
            {
                let e = wake.entity;
                self.drop_changed_wait(e);
                if let Some(n) = self
                    .w
                    .s
                    .seat_of(e)
                    .filter(|_| self.w.s.get(e).alive && !self.waiting.contains_key(&e))
                {
                    // a member: `wake` first, then the choice (M 6.1.10)
                    if self.woke.get(&e) != Some(&wake) {
                        // entries of turns that ended elsewhere (death, a
                        // collection, another seat) go, now and then: a new
                        // entry never matches an old one anyway
                        if self.woke.len() > 16 {
                            let s = &self.w.s;
                            self.woke.retain(|&m, w| s.wake_of(m) == Some(*w));
                        }
                        self.woke.insert(e, wake);
                        self.wake_event(e)?;
                        // `wake` may end the turn: the member died or stopped acting
                        if self.w.s.wake_of(e) != Some(wake) {
                            // the turn ended in `wake`, and so did the action
                            self.woke.remove(&e);
                            self.end_action()?;
                            continue;
                        }
                    }
                    if self.w.s.seat_of(e) == Some(n) && self.takes_input(e, n) {
                        self.w.s.player = Some(e);
                        if let Some(p) = self.w.s.at(e) {
                            self.w.s.last_player_map = Some(p.map);
                        }
                        self.awaiting = Some(n);
                        return Ok(Status::Input);
                    }
                    // another member: its ai, or a rest
                    self.woke.remove(&e);
                    self.after_wake(e)?;
                    seen(&mut self.w);
                    continue;
                }
                self.turn(wake.entity)?;
                seen(&mut self.w);
                continue;
            }
            // nothing more at this moment: the active maps change (M 6.1.8)
            if self.refresh_active()? {
                continue;
            }
            let played = self.w.s.game.turn() - start_turn;
            // rounds without a turn: no member has a wake (M 6.1.10)
            let has_player = self
                .w
                .s
                .players()
                .into_iter()
                .any(|p| self.w.s.wake_of(p).is_some());
            if !has_player && played >= rounds {
                return Ok(Status::NoPlayer { rounds: played });
            }
            // the next moment: the nearest wake or round boundary (M 6.1.1)
            let boundary = (self.w.s.game.time.div_euclid(120) + 1) * 120;
            let next_wake = self
                .w
                .s
                .next_wake_in(&self.scheduled_maps())
                .map(|(_, at)| at);
            let next = next_wake.map_or(boundary, |t| t.min(boundary));
            let next = self
                .next_background_step()
                .map_or(next, |(t, _)| t.min(next));
            self.w.s.game.time = next;
            if next == boundary {
                self.round()?;
                seen(&mut self.w);
            }
        }
    }

    /// The profile's fields written since the last call, with their values
    /// now: the front end merges them into the profile file (M 5.6).
    pub fn take_profile_writes(&mut self) -> Vec<(String, String, Value)> {
        let touched = std::mem::take(&mut self.w.profile_touched);
        touched
            .into_iter()
            .filter_map(|(c, f)| {
                let v = self
                    .w
                    .s
                    .profile
                    .iter()
                    .find(|x| x.name == c)?
                    .get(&f)?
                    .clone();
                Some((c, f, v))
            })
            .collect()
    }

    /// `on input every N` (M 5.4): a save at every Nth wait for input,
    /// waits of all seats counted together. A wait is counted once, and
    /// travels' steps are none (M 8.1).
    fn input_point(&mut self) {
        let Some(every) = self.rules.on_input else {
            return;
        };
        let Some(n) = self.awaiting else { return };
        let wake = self.w.s.player.and_then(|p| self.w.s.wake_of(p));
        if self.travels.contains_key(&n) || self.orders.contains_key(&n) || wake == self.counted {
            return;
        }
        self.counted = wake;
        self.inputs_seen += 1;
        if self.inputs_seen.is_multiple_of(every) && !self.auto_off {
            self.due.push(self.save());
        }
    }

    /// A waiting command whose command is gone or whose body changed, as
    /// after loading a save from before a change, is dropped (M 6.1.6):
    /// its changes stay, no cost is paid, and its wake is the actor's
    /// ordinary turn.
    fn drop_changed_wait(&mut self, e: EntityId) {
        if let Some(state) = self.waiting.get(&e)
            && !self.w.waiting_fits(state)
        {
            let name = state.command.clone();
            self.waiting.remove(&e);
            self.w.warnings.push(format!(
                "the waiting command `{name}` has changed or is gone: it is dropped (M 6.1.6)"
            ));
        }
    }

    /// Phase 1, the round: `turn` to the active map's instances in creation
    /// order, then once to the general handlers with `game` as subject
    /// (M 6.1.4).
    fn round(&mut self) -> RtResult<()> {
        let Some(area) = self.w.s.area_map() else {
            return Ok(());
        };
        // every active map's instances, in the maps' load order (M 6.1.10)
        let maps = self.scheduled_maps();
        let mut env = engine_env("turn");
        for &map in &maps {
            env.map = Some(map);
            for e in self.w.s.entities_on(map) {
                self.w
                    .emit_to("turn", vec![Value::Entity(e)], &env, Scope::Components)?;
            }
        }
        // `game`'s own `turn` last, on the map area's map
        env.map = Some(area);
        self.w.emit_to("turn", vec![], &env, Scope::General)?;
        self.end_action()?;
        // phase 2: the background scenes' rows of this round (M 6.1.4)
        self.background_round()
    }

    /// The start of a wake: `hear` for new sounds, then `wake` (M 6.8,
    /// M 6.1.5).
    fn wake_event(&mut self, e: EntityId) -> RtResult<()> {
        self.w.hear_events(e)?;
        if !self.w.s.get(e).alive {
            return Ok(());
        }
        let mut env = engine_env("wake");
        env.map = self.w.s.at(e).map(|p| p.map);
        self.w.emit("wake", vec![Value::Entity(e)], &env)
    }

    pub(crate) fn end_action(&mut self) -> RtResult<()> {
        self.w.end_action()?;
        let env = engine_env("<action end>");
        self.w.flush_created(&env)?;
        self.seat_events()?;
        self.save_calls();
        // a background scene ends with its bound entity or its map's last
        // member (RS 9.9)
        self.prune_backgrounds();
        // step 6: the queued foreground scenes (M 6.1.7)
        self.start_scenes()
    }

    /// The action end's seats (M 6.1.7 step 1): `join` and `part` by seat
    /// number after the travels. After `part`'s handlers the seat's
    /// members lose `seat`, and the seat is free.
    fn seat_events(&mut self) -> RtResult<()> {
        let mut calls = std::mem::take(&mut self.seat_calls);
        calls.sort_by_key(|&(n, _)| n);
        for (n, joined) in calls {
            let env = engine_env(if joined { "join" } else { "part" });
            self.w.emit_to(
                if joined { "join" } else { "part" },
                vec![Value::Number(n as i64)],
                &env,
                Scope::General,
            )?;
            self.w.flush_created(&env)?;
            if !joined {
                self.w.s.part_seat(n);
            }
        }
        Ok(())
    }

    /// `join` (M 8.2): a new seat with the lowest free number, as an action
    /// of its own, while there are fewer than the game's `seats` most.
    /// `join(seat)` gives it a character (STD `JOIN_PLAYER`).
    pub fn join(&mut self) -> RtResult<Option<SeatId>> {
        let hi = self.w.s.seat_range.1;
        if self.w.s.seats.len() >= hi as usize {
            return Ok(None);
        }
        let n = self.w.s.free_seat();
        self.record(Some(n), super::input::Act::Join);
        self.w.s.join_seat(n);
        self.seat_calls.push((n, true));
        self.end_action()?;
        Ok(Some(n))
    }

    /// `leave_seat` (M 8.2): seat `n` leaves, as an action of its own, while
    /// there are more seats than the game's `seats` least. `part(seat)`
    /// keeps its members in the group (STD `PART_PLAYER`); the other seats
    /// keep their numbers.
    pub fn leave_seat(&mut self, n: SeatId) -> RtResult<bool> {
        let lo = self.w.s.seat_range.0;
        if self.w.s.seat(n).is_none() || self.w.s.seats.len() <= lo as usize {
            return Ok(false);
        }
        self.record(Some(n), super::input::Act::Leave);
        self.travels.remove(&n);
        self.orders.remove(&n);
        if self.awaiting == Some(n) {
            self.awaiting = None;
        }
        self.seat_calls.push((n, false));
        self.end_action()?;
        Ok(true)
    }

    /// An actor's turn that is not the player's choice (M 6.1.5): `wake`,
    /// the ai's choice or the waiting command, the run and the next wake.
    fn turn(&mut self, e: EntityId) -> RtResult<()> {
        self.w.s.unschedule(e);
        if !self.w.s.get(e).alive {
            self.waiting.remove(&e);
            return Ok(());
        }
        // an instance that stopped acting (a body swap, a lost `seat` or
        // `ai`) gets no `wake` (M 6.1.10)
        if !self.w.s.is_actor(e) {
            self.waiting.remove(&e);
            return Ok(());
        }
        self.wake_event(e)?;
        self.choose(e)
    }

    /// A member's turn after its `wake` when it does not take input.
    fn after_wake(&mut self, e: EntityId) -> RtResult<()> {
        self.w.s.unschedule(e);
        self.choose(e)
    }

    /// The choice after `wake` (M 6.1.5 step 2), the run and the next wake.
    fn choose(&mut self, e: EntityId) -> RtResult<()> {
        // the actor may have died or stopped acting in `wake`
        if !self.w.s.get(e).alive || !self.w.s.is_actor(e) || self.w.s.at(e).is_none() {
            self.waiting.remove(&e);
            return self.end_action();
        }
        self.w.s.acting = Some(e);
        let outcome = self.act(e);
        self.w.s.acting = None;
        let outcome = outcome?;
        self.finish(e, outcome, None)?;
        self.end_action()
    }

    /// The ai's choice or the waiting command, run.
    fn act(&mut self, e: EntityId) -> RtResult<Outcome> {
        Ok(match self.waiting.remove(&e) {
            Some(state) => self.w.continue_command(e, state, true)?,
            None => {
                let ai = self
                    .w
                    .s
                    .get(e)
                    .get("ai")
                    .and_then(|c| c.get("behavior"))
                    .cloned();
                let choice = match ai {
                    Some(Value::Name(behavior)) => self.w.run_ai(&behavior, e)?,
                    _ => Value::None,
                };
                match choice {
                    Value::Command(cmd) => self.w.start_command(e, &cmd)?,
                    // `none` rests for the default cost (M 6.1.5)
                    _ => Outcome::Done { cost: DEFAULT_COST },
                }
            }
        })
    }

    /// Schedules after a command (M 6.1.5): success waits for the cost's
    /// delay, an ai's failure loses the turn, a wait comes back later.
    /// `taken` is the wake a seat's input took: the player's command, whose
    /// kept turn goes back to that wake's place.
    fn finish(&mut self, e: EntityId, outcome: Outcome, taken: Option<Wake>) -> RtResult<bool> {
        let player = taken.is_some();
        // an actor that went into a collection has no next wake (M 6.1.2)
        let Place::Map(at) = self.w.s.get(e).place else {
            return Ok(true);
        };
        if !self.w.s.get(e).alive {
            return Ok(true);
        }
        // the command ended its actor's acting (`remove(actor, seat)`): no
        // next wake, and its turn is over even if it failed (M 6.1.10)
        if !self.w.s.is_actor(e) {
            return Ok(true);
        }
        let now = self.clock(at.map);
        let speed = self.w.speed(e);
        Ok(match outcome {
            Outcome::Done { cost } => {
                if player && cost == 0 {
                    // a free action: the player acts again now, without a new wake
                    self.keep_place(e, now, taken);
                    self.keep_turn(e);
                    return Ok(true);
                }
                if let Some(d) = delay(cost, speed) {
                    self.w.s.schedule(e, now + d);
                }
                true
            }
            Outcome::Failed { .. } if player => {
                // the player's failure costs nothing; time already waited
                // stays spent, and the seat is asked again first (M 6.1.5)
                self.keep_place(e, now, taken);
                self.keep_turn(e);
                false
            }
            Outcome::Failed { .. } => {
                if let Some(d) = delay(DEFAULT_COST, speed) {
                    self.w.s.schedule(e, now + d);
                }
                false
            }
            Outcome::Waiting { delay, state } => {
                self.waiting.insert(e, *state);
                self.w.s.schedule(e, now + delay);
                true
            }
            // no wake: the action's end opens what it waits for, and its
            // end wakes the command (M 6.1.6)
            Outcome::Held { state } => {
                self.waiting.insert(e, *state);
                true
            }
        })
    }

    /// The player's command on its turn: the awaited seat's input.
    pub fn player(&mut self, cmd: &CommandValue) -> RtResult<bool> {
        let n = self
            .awaiting
            .or_else(|| self.w.s.player.and_then(|p| self.w.s.seat_of(p)))
            .unwrap_or(1);
        self.input(n, cmd)
    }

    /// Seat `n`'s command for the member whose turn it is. Returns whether
    /// it succeeded; a failure takes no time, and the seat is asked again
    /// (M 6.1.5). Input from a seat that is not awaited is an error; the
    /// front end drops such presses (M 8.2).
    pub fn input(&mut self, n: SeatId, cmd: &CommandValue) -> RtResult<bool> {
        self.check_input(n)?;
        self.record_command(n, cmd);
        self.run_input(n, cmd)
    }

    fn check_input(&self, n: SeatId) -> RtResult<()> {
        // only the seat `run` returned `Input` for: the member it waits for
        // was the controlled one when the turn was chosen (M 6.1.10)
        if self.awaiting != Some(n) {
            return Err(format!("seat {n} has no turn now"));
        }
        let p = self.w.s.player.ok_or("no player")?;
        if self.w.s.seat_of(p) != Some(n) {
            return Err(format!("seat {n} has no turn now"));
        }
        let Some(wake) = self.w.s.wake_of(p) else {
            return Err("the player has no turn now".into());
        };
        let map = self.w.s.at(p).ok_or("the player is not on a map")?.map;
        if wake.at > self.clock(map) {
            return Err("it is not the player's turn".into());
        }
        Ok(())
    }

    /// An `anytime` command (RS 7.1): the seat's player runs it at once,
    /// with or without its turn. It takes no time, and a turn the player
    /// has stays. On the player's turn it is the turn's input as usual.
    pub fn anytime(&mut self, n: SeatId, cmd: &CommandValue) -> RtResult<bool> {
        if !self.w.is_anytime(&cmd.name) {
            return Err(format!("`{}` is not an `anytime` command", cmd.name));
        }
        if self.awaiting == Some(n) {
            return self.input(n, cmd);
        }
        let p = self
            .w
            .s
            .player
            .filter(|&p| self.w.s.get(p).alive && self.w.s.seat_of(p) == Some(n))
            .ok_or_else(|| format!("seat {n} has no player"))?;
        self.record_command(n, cmd);
        self.w.s.acting = Some(p);
        let outcome = self.w.start_command(p, cmd);
        self.w.s.acting = None;
        let ok = match outcome? {
            Outcome::Done { .. } => true,
            Outcome::Failed { .. } => false,
            Outcome::Waiting { .. } | Outcome::Held { .. } => {
                return Err(format!("`{}` is `anytime` and does not wait", cmd.name));
            }
        };
        self.end_action()?;
        Ok(ok)
    }

    /// `input` without a row in the log: a travel's step, whose row is
    /// `step` (M 4.4).
    pub(crate) fn run_input(&mut self, n: SeatId, cmd: &CommandValue) -> RtResult<bool> {
        self.check_input(n)?;
        let p = self.w.s.player.ok_or("no player")?;
        let Some(wake) = self.w.s.wake_of(p) else {
            return Err("the player has no turn now".into());
        };
        self.w.s.unschedule(p);
        self.woke.remove(&p);
        self.awaiting = None;
        self.w.s.acting = Some(p);
        let outcome = self.w.start_command(p, cmd);
        self.w.s.acting = None;
        let ok = self.finish(p, outcome?, Some(wake))?;
        self.end_action()?;
        Ok(ok)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delays_follow_m_6_1_3() {
        assert_eq!(delay(120, 10), Some(120));
        assert_eq!(delay(120, 15), Some(80));
        assert_eq!(delay(120, 7), Some(172), "rounded up");
        assert_eq!(delay(0, 10), Some(1), "at least 1");
        assert_eq!(delay(120, 0), None, "speed 0: no wake");
    }
}

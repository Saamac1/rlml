// The game in a worker: the terminal loop of rlml-tui's term.rs with
// timers in place of waiting (game.rs).
//
//   1. in-between frames, one each frame_ms, then the frame of now;
//   2. wait: wait_ms, or until an event comes (a key, the mouse, a new
//      size, a pad);
//   3. the events that came, then a tick; back to 1.
//
// Time is performance.now(). Each frame goes to the page as its changed
// cells (cells.rs).
//
// The game's sound: once the page may sound, it gives a MessagePort to
// its audio worklet (audio.js). The circuit renders here a piece at a
// time, a little ahead of what the worklet has played (pump).
//
// Saves and the profile live in the origin private file system (OPFS), in
// rlml/GAME/ as the data folder (D 3.2): saves/auto-1, profile. The game
// keeps them in memory (store.rs); the folder is read before it starts,
// and after each step its changes are written in the background, one at a
// time and in order. Without OPFS the saves last as long as the page.

import init, { WebGame } from './pkg/rlml_web.js';

let game = null;
let timer = null;
// the game's data folder in OPFS, or null without OPFS
let folder = null;
// the writes so far, in order
let writing = Promise.resolve();
// in-between frames are showing: events wait for them to end
let showing = false;
// a new size that came while the game was loading
let size = null;

// the sound: the worklet's port, frames rendered and played (44.1 kHz)
let audio = null;
let rendered = 0;
let played = 0;
let pumping = null;
// a piece is 1024 frames (32 control blocks), and the worker keeps about
// a tenth of a second ahead
const PIECE = 1024;
const AHEAD = 4 * PIECE;

function pump() {
  if (!game || !audio) return;
  try {
    while (rendered - played < AHEAD) {
      const piece = game.render(PIECE);
      audio.postMessage(piece.buffer, [piece.buffer]);
      rendered += PIECE;
    }
  } catch (e) {
    fail(e);
  }
}

function startAudio(port) {
  if (!game || !game.has_sound() || audio) return;
  audio = port;
  audio.onmessage = (e) => {
    played = e.data.played;
    pump();
  };
  pump();
  // the worklet's messages drive the pump; the timer is for when they lag
  pumping = setInterval(pump, 25);
}

// the singing: another worker renders it (singer.js); where there is none,
// this one does, a phrase a step, and the sound may break up meanwhile
let bundle = null;
let singer = null;
let singsHere = false;

function sing() {
  if (!game || singer) return;
  const song = game.wants_singing();
  if (song === undefined) return;
  if (singsHere) {
    game.sing_here();
    return;
  }
  const end = (why) => {
    if (singer) singer.terminate();
    singer = null;
    if (why) {
      console.warn('rlml-web: the singing is rendered in the game\'s worker:', why);
      singsHere = true;
    }
  };
  try {
    singer = new Worker('singer.js', { type: 'module' });
  } catch (e) {
    end(e);
    return;
  }
  singer.onerror = (e) => end(e.message || 'singer.js');
  singer.onmessage = (e) => {
    const m = e.data;
    if (m.error) return end(m.error);
    if (!game) return end();
    game.feed_singing(m.song, m.values, m.done);
    if (m.done) end();
  };
  singer.postMessage({ bundle, song });
}

// the lines: a worker renders them as long as the game lasts. It starts
// with a game where someone speaks, otherwise with the first line. Where
// there is none, this worker renders them, and the sound may break up
let speaker = null;
let speaksHere = false;
// a line came while the in-between frames showed
let spoken = false;

function startSpeaker() {
  if (speaker || speaksHere) return;
  const end = (why) => {
    if (speaker) speaker.terminate();
    speaker = null;
    speaksHere = true;
    console.warn('rlml-web: the lines are rendered in the game\'s worker:', why);
    if (game) speak();
  };
  try {
    speaker = new Worker('singer.js', { type: 'module' });
  } catch (e) {
    end(e);
    return;
  }
  speaker.onerror = (e) => end(e.message || 'singer.js');
  speaker.onmessage = (e) => {
    const m = e.data;
    if (m.error) return end(m.error);
    if (!game) return;
    game.feed_line(m.id, m.values);
    tickSoon();
  };
  speaker.postMessage({ bundle });
}

// a line that has its samples speaks at the next tick
function tickSoon() {
  if (showing) spoken = true;
  else later(0);
}

function speak() {
  if (speaksHere) {
    if (game.speak_here()) tickSoon();
    return;
  }
  for (;;) {
    const line = game.next_line();
    if (line === undefined) return;
    startSpeaker();
    if (!speaker) {
      // it did not start: end() has rendered the line here
      return;
    }
    speaker.postMessage({ id: line[0], voice: line[1], text: line[2] });
  }
}

const SAMPLES = 300;
const times = { draw: [], input: [], tick: [] };
let lastStats = 0;

function record(name, t) {
  const v = times[name];
  v.push(t);
  if (v.length > SAMPLES) v.shift();
}

function summary(v) {
  if (v.length === 0) return { n: 0 };
  const s = [...v].sort((a, b) => a - b);
  return {
    n: s.length,
    mean: s.reduce((a, b) => a + b, 0) / s.length,
    p95: s[Math.floor((s.length - 1) * 0.95)],
    max: s[s.length - 1],
  };
}

function sendStats() {
  const now = performance.now();
  if (now - lastStats < 1000) return;
  lastStats = now;
  postMessage({ t: 'stats', draw: summary(times.draw), input: summary(times.input), tick: summary(times.tick) });
}

function fail(e) {
  clearTimeout(timer);
  clearInterval(pumping);
  if (singer) singer.terminate();
  singer = null;
  if (speaker) speaker.terminate();
  speaker = null;
  timer = null;
  game = null;
  postMessage({ t: 'error', text: `Ajonaikainen virhe: ${e && e.message ? e.message : e}` });
}

function send(cells) {
  postMessage({ t: 'cells', cells: cells.buffer }, [cells.buffer]);
}

function later(ms) {
  clearTimeout(timer);
  timer = setTimeout(step, ms);
}

// 3: the events, then a tick
function step() {
  timer = null;
  if (!game) return;
  try {
    const t0 = performance.now();
    game.input(t0);
    const t1 = performance.now();
    game.tick(t1);
    const t2 = performance.now();
    record('input', t1 - t0);
    record('tick', t2 - t1);
    persist();
    tellField();
    sing();
    speak();
  } catch (e) {
    return fail(e);
  }
  show();
}

// a scene's field opens or closes: the page brings up the phone's
// keyboard for it
let field = '';
function tellField() {
  const f = game.field();
  if (f !== field) {
    field = f;
    postMessage({ t: 'field', kind: f });
  }
}

// the game's folder: rlml/GAME in OPFS, or null where there is none
async function openFolder(name) {
  try {
    const root = await navigator.storage.getDirectory();
    const rlml = await root.getDirectoryHandle('rlml', { create: true });
    return await rlml.getDirectoryHandle(name || 'game', { create: true });
  } catch (e) {
    return null;
  }
}

// every file under dir as [path, text]; a .tmp file is a write that broke off
async function readFolder(dir, prefix, out) {
  for await (const [name, h] of dir.entries()) {
    if (h.kind === 'directory') {
      await readFolder(h, `${prefix}${name}/`, out);
    } else if (!name.endsWith('.tmp') && !name.endsWith('.crswap')) {
      out.push([`${prefix}${name}`, await (await h.getFile()).text()]);
    }
  }
  return out;
}

async function writeChange(path, text) {
  const parts = path.split('/');
  let dir = folder;
  for (const p of parts.slice(0, -1)) dir = await dir.getDirectoryHandle(p, { create: true });
  const name = parts[parts.length - 1];
  if (text === null) {
    try { await dir.removeEntry(name); } catch (e) { /* already gone */ }
    return;
  }
  const file = await dir.getFileHandle(name, { create: true });
  // the file takes its new text when the stream closes
  const w = await file.createWritable();
  await w.write(text);
  await w.close();
}

// the game's changes to its folder, written after the ones before
function persist() {
  if (!game) return;
  const changes = game.store_changes();
  if (!folder || changes.length === 0) return;
  writing = writing
    .then(async () => {
      for (const [path, text] of changes) await writeChange(path, text);
    })
    // the game goes on; the saves it made stay in memory
    .catch((e) => console.warn('rlml: a save was not written to OPFS:', e));
}

// 1 and 2
function show() {
  if (!game) return;
  try {
    const f = game.next_frame();
    if (f !== undefined) {
      showing = true;
      send(f);
      clearTimeout(timer);
      timer = setTimeout(show, game.frame_ms());
      return;
    }
    showing = false;
    const t0 = performance.now();
    const cells = game.draw();
    record('draw', performance.now() - t0);
    send(cells);
    sendStats();
    if (game.quit()) {
      // a tab cannot be closed: a new game starts
      game.restart();
      persist();
      return show();
    }
    later(game.has_events() || spoken ? 0 : game.wait_ms());
    spoken = false;
  } catch (e) {
    fail(e);
  }
}

// the first font size, largest first, whose window in cells holds the
// game's layout, or the smallest; the page measures its cells by it
function resize(m) {
  const list = m.fonts && m.fonts.length ? m.fonts : [{ css: 0, cols: m.cols, rows: m.rows }];
  const f = list.find((f) => game.fits(f.cols, f.rows, m.pw, m.ph)) || list[list.length - 1];
  if (f.css) postMessage({ t: 'font', css: f.css, cols: f.cols, rows: f.rows });
  game.resize(f.cols, f.rows, m.pw, m.ph);
}

onmessage = async (e) => {
  const m = e.data;
  if (m.t === 'load') {
    try {
      await init();
      bundle = m.bundle;
      game = new WebGame(JSON.parse(bundle), m.seed, m.cols, m.rows);
      folder = await openFolder(game.game_name());
      game.storage(folder ? await readFolder(folder, '', []) : []);
      resize(size || m);
    } catch (err) {
      postMessage({ t: 'error', text: `Pelin lataus ei onnistunut:\n\n${err && err.message ? err.message : err}` });
      return;
    }
    const why = game.sound_error();
    if (why) console.warn('rlml-web: the game plays silently:', why);
    postMessage({ t: 'ready', keys: game.bound_keys(), sound: game.has_sound() });
    tellField();
    if (game.speaks()) startSpeaker();
    show();
  } else if (m.t === 'audio') {
    startAudio(m.port);
  } else if (m.t === 'resize' && !game) {
    size = m;
  } else if (game) {
    switch (m.t) {
      case 'key': game.key(m.name, !!m.repeat); break;
      case 'keyup': game.key_up(m.name); break;
      case 'press': game.press(m.name, m.x, m.y); break;
      case 'move': game.pointer(m.x, m.y); break;
      case 'resize': resize(m); break;
      case 'release': game.release(); break;
      case 'hidden': game.hidden(m.hidden); break;
      case 'pad': for (const words of m.events) game.pad(words); break;
      default: return;
    }
    if (!showing) later(0);
  }
};

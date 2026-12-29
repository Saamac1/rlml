// Sivu: peli on säikeessä (RLML:n worker.js), ja sivu piirtää sen merkkiruudun
// ja 3D-näkymän. Näkymä piirretään joka ruudunpäivityksellä pelistä
// riippumatta, joten askeleet liukuvat ja soihdut lepattavat aina.
//
// Osoitteen valinnat: `seed=N` satunnaisluvun siemen, `mute` ilman ääntä,
// `webgpu` kokeilee ensin WebGPU:ta (muuten se on vain varalla, jos WebGL2 ei
// aukea), `laatu=0..3` pitää tarkkuuden samana (0 paras; muuten sivu laskee
// sitä itse), ja `napit` näyttää kosketusnapit myös hiirellä.

import init, { Sivu, Pads, key_binding, mouse_binding, wheel_binding } from './pkg/aaltola_web.js';

const COLS = 80, ROWS = 50, CELL = 8;
const atHome = ['localhost', '127.0.0.1'].includes(location.hostname);
const params = new URLSearchParams(location.search);
const seed = params.has('seed') ? Number(params.get('seed')) >>> 0 : crypto.getRandomValues(new Uint32Array(1))[0];
const $ = (id) => document.getElementById(id);
const ruudut = $('ruudut'), ruutu = $('ruutu'), viesti = $('viesti');
const ctx = ruutu.getContext('2d');
let sivu = null;
let worker = null;
const send = (m) => {
  // asennusta tarjotaan vain ennen peliä
  if (m.t === 'key' || m.t === 'press') {
    played = true;
    offer(null);
  }
  if (worker) worker.postMessage(m);
};

function say(text, error) {
  viesti.textContent = text;
  viesti.className = error ? 'virhe' : '';
  viesti.hidden = !text;
}
const reason = (e) => String(e && e.message ? e.message : e);

// ---- koko: tasakerroin laitteen pikseleissä, kun se on vähintään 2

const touchy = params.has('napit') || matchMedia('(pointer: coarse)').matches;
$('napit').hidden = !touchy;
$('peli').classList.toggle('napeilla', touchy);
// katsotaanko ylhäältä, ja merkkiruudun koko
let above = false;
let grid = { cols: COLS, rows: ROWS };

function layout() {
  const room = $('peli').getBoundingClientRect();
  const dpr = window.devicePixelRatio || 1;
  let k = Math.min(room.width / (COLS * CELL), room.height / (ROWS * CELL)) * dpr;
  if (k >= 2) k = Math.floor(k);
  ruudut.classList.toggle('ylhaalta', above);
  const size = above ? layoutAbove(room, dpr, k) : { cols: COLS, rows: ROWS };
  if (!above) {
    ruudut.style.width = `${(COLS * CELL * k) / dpr}px`;
    ruudut.style.height = `${(ROWS * CELL * k) / dpr}px`;
    $('nakyma').style.cssText = ruutu.style.cssText = '';
    setSize($('nakyma'), 896, 640);
  }
  if (size.cols !== grid.cols || size.rows !== grid.rows) {
    grid = size;
    send({ t: 'resize', ...size, pw: size.cols * CELL, ph: size.rows * CELL });
  }
}

// kanvaasin koon asettaminen tyhjentää sen, joten vain muutos asetetaan
function setSize(c, w, h) {
  if (c.width !== w) c.width = w;
  if (c.height !== h) c.height = h;
}

// Näkymä koko ikkunaan ja teksti kaksinkertaisena sen päälle: vaakasuunnassa
// nappien väliin, pystyssä niiden yläpuolelle. `k` on silmin katsotun ruudun kerroin.
function layoutAbove(room, dpr, k) {
  const groups = touchy ? [...document.querySelectorAll('.napit')].map((g) => g.getBoundingClientRect()) : [];
  const upright = innerHeight > innerWidth;
  let [left, right, bottom] = [room.left, room.right, room.bottom];
  if (groups.length && upright) bottom = Math.min(...groups.map((g) => g.top)) - 8;
  if (groups.length && !upright) [left, right] = [groups[0].right + 6, groups[1].left - 6];
  // merkki on laitteen pikseleissä 8:n monikerta, ja rivillä on vähintään 40 merkkiä
  const most = Math.min(2 * CELL * k, 20 * dpr, ((right - left) * dpr) / 40);
  const char = (CELL * Math.max(1, Math.floor(most / CELL))) / dpr;
  // 80 merkkiä valitsisi silmin katsotun asettelun (roguelike/crawler.rlml)
  const cols = Math.min(COLS - 1, Math.floor((right - left) / char));
  const rows = Math.floor((bottom - room.top) / char);
  ruutu.style.width = `${cols * char}px`;
  ruutu.style.height = `${rows * char}px`;
  ruutu.style.left = `${Math.round(((left + right - cols * char) / 2) * dpr) / dpr}px`;
  ruutu.style.top = `${Math.round((bottom - rows * char) * dpr) / dpr}px`;
  const height = upright && groups.length ? bottom : innerHeight;
  // Tehtävä ja neljä riviä lokia peittävät alareunan, joten kamera menee siellä
  // kartan yli. Sivuilla napit kuultavat läpi, ja kuva täyttää koko leveyden.
  const under = height - bottom + 5 * char;
  const view = sivu?.above(Math.round(innerWidth * dpr), Math.round(height * dpr), 0, 0, room.top * dpr, under * dpr);
  if (view) {
    const c = $('nakyma'), [w, h, zoom] = view;
    setSize(c, w, h);
    c.style.width = `${(w * zoom) / dpr}px`;
    c.style.height = `${(h * zoom) / dpr}px`;
  }
  return { cols, rows };
}
new ResizeObserver(layout).observe($('peli'));
addEventListener('resize', layout);

// ---- 3D-näkymä

let files = null;
let drawing = false;
// osoitteessa annettu tarkkuus pysyy; muuten aloitetaan parhaasta
const fixed = params.has('laatu') ? Number(params.get('laatu')) : null;
let level = fixed ?? 0;
let slow = { frames: 0, time: 0, last: 0 };

function newCanvas() {
  // kanvaasi, jolla on jo ollut WebGPU, ei kelpaa WebGL:lle, eikä toisin päin
  const c = $('nakyma').cloneNode();
  $('nakyma').replaceWith(c);
  return c;
}

async function openView() {
  drawing = false;
  const ways = params.has('webgpu') ? [true, false] : [false, true];
  let why;
  for (const webgpu of ways) {
    if (webgpu && !(navigator.gpu && (await navigator.gpu.requestAdapter().catch(() => null)))) continue;
    try {
      const name = await sivu.open(newCanvas(), files, webgpu);
      sivu.quality(level);
      ruudut.dataset.nakyma = webgpu ? 'webgpu' : 'webgl2';
      console.info('3D-näkymä:', webgpu ? 'WebGPU' : 'WebGL2', name);
      slow = { frames: 0, time: 0, last: 0 };
      layout();
      drawing = true;
      return;
    } catch (e) {
      why = e;
      console.warn(webgpu ? 'WebGPU ei aukea:' : 'WebGL2 ei aukea:', reason(e));
    }
  }
  // peliä voi silti pelata kartan avulla
  ruudut.dataset.nakyma = 'ei';
  say(`3D-näkymä ei aukea tässä selaimessa.\n${reason(why)}`, true);
}

// Jos laite ei pysy tahdissa (alle noin 28 kuvaa sekunnissa), tarkkuus laskee.
function measure(now) {
  const s = slow, step = now - s.last;
  s.last = now;
  // välilehden vaihto tai muu katko ei kerro nopeudesta
  if (step > 1500) return;
  s.frames++;
  s.time += step;
  if (s.time < 1500) return;
  if (s.time / s.frames > 36 && level < 3 && fixed === null) {
    level++;
    sivu.quality(level);
    layout();
    ruudut.dataset.laatu = level;
  }
  s.frames = s.time = 0;
}

function frame() {
  requestAnimationFrame(frame);
  if (!drawing) return;
  const now = performance.now();
  try {
    sivu.draw(now);
    measure(now);
  } catch (e) {
    console.warn('3D-näkymä avataan uudelleen:', reason(e));
    drawing = false;
    setTimeout(openView, 1000);
  }
}

// ---- näppäimet

let bound = new Set();
const named = (e) => key_binding(e.key, e.code, e.ctrlKey, e.altKey, e.shiftKey);
addEventListener('keydown', (e) => {
  if (!worker || e.metaKey || e.isComposing) return;
  const name = named(e);
  if (name === undefined) return;
  if (bound.has(name)) e.preventDefault();
  send({ t: 'key', name, repeat: e.repeat });
});
addEventListener('keyup', (e) => {
  if (!worker || e.metaKey || e.isComposing) return;
  const name = named(e);
  if (name !== undefined) send({ t: 'keyup', name });
});

// ---- kosketusnapit: pohjassa pidetty nappi toistaa. Väli on lyhyempi kuin
// askeleen liuku (`askel_ms`), joten kamera ei pysähdy ruutujen välissä.

const REPEAT = 220;

for (const b of document.querySelectorAll('[data-key]')) {
  const name = b.dataset.key;
  let timer = 0;
  const up = () => {
    if (!timer) return;
    clearInterval(timer);
    timer = 0;
    b.classList.remove('alhaalla');
    send({ t: 'keyup', name });
  };
  b.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    up();
    b.setPointerCapture(e.pointerId);
    b.classList.add('alhaalla');
    send({ t: 'key', name });
    timer = setInterval(() => send({ t: 'key', name, repeat: true }), REPEAT);
  });
  for (const t of ['pointerup', 'pointercancel', 'lostpointercapture']) b.addEventListener(t, up);
}

// ---- hiiri ja kosketus merkkiruudulla (valikot ja loki)

function cellAt(e) {
  const r = ruutu.getBoundingClientRect();
  const x = Math.floor(((e.clientX - r.left) / r.width) * grid.cols);
  const y = Math.floor(((e.clientY - r.top) / r.height) * grid.rows);
  if (x >= 0 && y >= 0 && x < grid.cols && y < grid.rows) return { x, y };
  // ylhäältä myös tekstin vierestä napauttaminen sulkee ohjeen
  return above ? { x: 0, y: 0 } : null;
}
let pointed = '';
function moveTo(c) {
  if (!c || pointed === `${c.x},${c.y}`) return;
  pointed = `${c.x},${c.y}`;
  send({ t: 'move', ...c });
}
ruudut.addEventListener('pointerdown', (e) => {
  const c = cellAt(e);
  const name = mouse_binding(e.button, e.ctrlKey, e.altKey, e.shiftKey);
  if (!c || name === undefined) return;
  e.preventDefault();
  ruudut.setPointerCapture(e.pointerId);
  moveTo(c);
  send({ t: 'press', name, ...c });
});
ruudut.addEventListener('pointermove', (e) => moveTo(cellAt(e)));
for (const t of ['pointerup', 'pointercancel']) ruudut.addEventListener(t, () => send({ t: 'release' }));
ruudut.addEventListener('wheel', (e) => {
  e.preventDefault();
  const c = cellAt(e);
  if (c && e.deltaY) send({ t: 'press', name: wheel_binding(e.deltaY < 0, e.ctrlKey, e.altKey, e.shiftKey), ...c });
}, { passive: false });
for (const t of ['contextmenu', 'selectstart']) addEventListener(t, (e) => e.preventDefault());

// ---- peliohjain

function pollPads(pads) {
  try {
    const events = pads.poll();
    if (events.length) send({ t: 'pad', events });
  } catch (e) {
    console.warn('peliohjain ei toimi:', e);
    return;
  }
  requestAnimationFrame(() => pollPads(pads));
}

// ---- ääni: selain päästää sen vasta näppäimen tai kosketuksen jälkeen

let hasSound = false, sound = null, connected = null;
// sivulta on käyty pois: äänilaite ei välttämättä enää soi
let left = false;
// näistä selain laskee, että pelaaja teki jotain; pelkkä kosketuksen alku ei riitä
const ACTS = ['keydown', 'pointerup', 'touchend', 'click'];

function openSound() {
  const old = sound;
  let ctx;
  try {
    ctx = new AudioContext({ sampleRate: 44100, latencyHint: 'interactive' });
  } catch (e) {
    ctx = new AudioContext({ latencyHint: 'interactive' });
  }
  sound = ctx;
  ctx.addEventListener('statechange', connectSound);
  if (old) old.close().catch(() => {});
}
function startSound(e) {
  if (!hasSound || params.has('mute') || document.hidden) return;
  // Puhelimessa palautettu laite voi väittää soivansa ja olla silti hiljaa,
  // joten paluun jälkeen avataan aina uusi. Muualla vain, jos vanha ei soi.
  const again = left && e && ACTS.includes(e.type);
  if (!sound || (again && (touchy || sound.state !== 'running'))) openSound();
  if (again) left = false;
  if (sound.state !== 'running') sound.resume().then(connectSound, () => {});
  connectSound();
}
async function connectSound() {
  const ctx = sound;
  if (connected === ctx || ctx.state !== 'running') return;
  connected = ctx;
  try {
    await ctx.audioWorklet.addModule('audio.js');
    // laite vaihtui odottaessa
    if (ctx !== sound) return;
    const node = new AudioWorkletNode(ctx, 'rlml-sound', { numberOfInputs: 0, outputChannelCount: [2] });
    node.connect(ctx.destination);
    const ch = new MessageChannel();
    node.port.postMessage({ port: ch.port1 }, [ch.port1]);
    worker.postMessage({ t: 'audio', port: ch.port2 }, [ch.port2]);
    ruudut.dataset.aani = 'soi';
  } catch (e) {
    console.warn('ei ääntä:', e);
  }
}
for (const t of [...ACTS, 'pointerdown']) addEventListener(t, startSound, { capture: true, passive: true });
document.addEventListener('visibilitychange', () => {
  send({ t: 'hidden', hidden: document.hidden });
  slow = { frames: 0, time: 0, last: 0 };
  if (!sound) return;
  if (document.hidden) {
    left = true;
    sound.suspend().catch(() => {});
  } else {
    // onnistuu usein heti; muuten ääni palaa seuraavasta kosketuksesta
    sound.resume().catch(() => {});
  }
});

// ---- asennettava sovellus: peli toimii ilman verkkoa (sw.js)

const nappi = $('sovellus');
function offer(text, act) {
  nappi.hidden = !text;
  nappi.textContent = text ?? '';
  nappi.onclick = () => {
    offer(null);
    act();
  };
}

// Chrome ja Edge antavat sivun kysyä asennusta; muualla se on selaimen valikossa
let played = false;
addEventListener('beforeinstallprompt', (e) => {
  e.preventDefault();
  if (!played) offer('Asenna sovellus', () => e.prompt());
});

// Edellisellä kerralla taustalla ladattu versio otetaan käyttöön ennen pelin
// alkua. Kertoo, ladataanko sivu uudelleen.
async function newVersion() {
  // omalla koneella palvele.py näyttää aina uusimmat tiedostot; `pwa` kokeilee silti
  if (!('serviceWorker' in navigator) || (atHome && !params.has('pwa'))) return false;
  const all = navigator.serviceWorker;
  const reg = await all.getRegistration();
  if (!reg?.waiting) return false;
  const changed = new Promise((ok) => all.addEventListener('controllerchange', () => ok(true), { once: true }));
  reg.waiting.postMessage('vaihda');
  // toinen avoin välilehti voi viivyttää vaihtoa: silloin pelataan vanhalla
  const late = new Promise((ok) => setTimeout(() => ok(false), 3000));
  return Promise.race([changed, late]);
}
async function installApp() {
  if (!('serviceWorker' in navigator) || (atHome && !params.has('pwa'))) return;
  const reg = await navigator.serviceWorker.register('sw.js', { updateViaCache: 'none' });
  // rekisteröinti ei itse katso, onko uutta; ilman verkkoa tämä epäonnistuu
  reg.update().catch(() => {});
  // tallennukset ovat selaimessa: pyydetään, ettei se siivoa niitä itse
  await navigator.storage?.persist?.();
}

// ---- omalla koneella: muuttuneet piirrokset kesken pelin (palvele.py)

async function watchFiles() {
  let before = null;
  for (;;) {
    let now;
    try {
      const r = await fetch('muutos');
      if (!r.ok) return;
      now = await r.text();
      if (before !== null && now !== before) {
        files = await (await fetch('nakyma.json')).text();
        sivu.files(files);
        say('');
      }
    } catch (e) {
      say(reason(e), true);
    }
    before = now ?? before;
    await new Promise((ok) => setTimeout(ok, 1000));
  }
}

// ---- alku

async function text(name) {
  const r = await fetch(name);
  if (!r.ok) throw new Error(`${name}: ${r.status} ${r.statusText}`);
  return r.text();
}

// `null` = alkuvalikko
function showScene(s) {
  const top = s?.top === true;
  $('ohje').hidden = !s;
  $('napit').classList.toggle('ylhaalta', top);
  if (top === above) return;
  above = top;
  layout();
}

function onMessage(m) {
  switch (m.t) {
    case 'ready':
      bound = new Set(m.keys);
      hasSound = m.sound;
      if (!viesti.classList.contains('virhe')) say('');
      if (navigator.userActivation && navigator.userActivation.hasBeenActive) startSound();
      try {
        pollPads(new Pads());
      } catch (e) {
        console.warn('ei peliohjaimia:', e);
      }
      ruudut.dataset.peli = 'valmis';
      break;
    case 'scene':
      sivu.scene(m.scene);
      showScene(JSON.parse(m.scene));
      break;
    case 'cells': {
      // ensimmäiset luvut ovat ruudun koko merkkeinä
      const cells = new Uint32Array(m.cells);
      setSize(ruutu, cells[0] * CELL, cells[1] * CELL);
      ctx.putImageData(new ImageData(sivu.cells(cells), ruutu.width), 0, 0);
      break;
    }
    case 'error':
      say(m.text, true);
      break;
  }
}

async function start() {
  if (await newVersion().catch(() => false)) {
    location.reload();
    return;
  }
  const [, bundle, view] = await Promise.all([init(), text('game.json'), text('nakyma.json')]);
  files = view;
  sivu = new Sivu();
  worker = new Worker('worker.js', { type: 'module' });
  worker.onerror = (e) => say(`Peli ei käynnisty: ${e.message || e}`, true);
  worker.onmessage = (e) => onMessage(e.data);
  layout();
  worker.postMessage({ t: 'load', bundle, seed, cols: COLS, rows: ROWS, pw: COLS * CELL, ph: ROWS * CELL });
  requestAnimationFrame(frame);
  await openView();
  if (atHome) watchFiles();
  installApp().catch((e) => console.warn('ei toimi ilman verkkoa:', reason(e)));
}
start().catch((e) => say(reason(e), true));

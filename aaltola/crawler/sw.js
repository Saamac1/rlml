// Asennettu peli toimii ilman verkkoa: koko peli on välimuistissa yhtenä
// versiona. paketoi.py kirjoittaa tähän tiedostot ja niistä lasketun version,
// joten selain huomaa jokaisen julkaisun. Uusi versio latautuu taustalla ja
// vaihtuu käyttöön vasta, kun sivu pyytää (main.js), eikä kesken pelin.

const VERSION = '7ba36d2a41a9383f';
const FILES = ["./", "audio.js", "game.json", "index.html", "kuvake-288.png", "kuvake-512.png", "main.js", "nakyma.json", "singer.js", "sovellus.webmanifest", "worker.js", "pkg/aaltola_web.js", "pkg/aaltola_web_bg.wasm", "pkg/rlml_web.js"];
const PREFIX = 'aaltola-crawler-';
const CACHE = PREFIX + VERSION;

addEventListener('install', (e) => {
  // ohi selaimen oman välimuistin, ettei versioon jää vanhoja tiedostoja
  const fresh = FILES.map((f) => new Request(f, { cache: 'no-cache' }));
  e.waitUntil(caches.open(CACHE).then((c) => c.addAll(fresh)));
});

addEventListener('activate', (e) => {
  // samassa osoitteessa on muitakin pelejä: vain omat vanhat pois
  const old = (n) => n.startsWith(PREFIX) && n !== CACHE;
  e.waitUntil(caches.keys().then((all) => Promise.all(all.filter(old).map((n) => caches.delete(n)))));
});

addEventListener('message', (e) => {
  if (e.data === 'vaihda') skipWaiting();
});

addEventListener('fetch', (e) => {
  if (e.request.method !== 'GET' || !e.request.url.startsWith(registration.scope)) return;
  // valinnat (?laatu=3) eivät vaihda tiedostoa
  const own = caches.open(CACHE).then((c) => c.match(e.request, { ignoreSearch: true }));
  e.respondWith(own.then((r) => r || fetch(e.request)));
});

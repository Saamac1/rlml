// The voices of the game in workers of their own: a sung phrase (D 12.9)
// and a spoken line take longer to render than the sound may wait. The
// game's worker (worker.js) starts one for a song that sings and ends it
// when the singing is ready, and keeps another for the lines.
//
// The first message brings the game's bundle. Then `song` asks for all of
// a song's singing, a piece at a time, and `id` for one line.

import init, { Singer } from './pkg/rlml_web.js';

let ready = null;

async function load(bundle) {
  await init();
  return new Singer(JSON.parse(bundle));
}

onmessage = async (e) => {
  const m = e.data;
  try {
    if (m.bundle) ready = load(m.bundle);
    const singer = await ready;
    if (m.song !== undefined) {
      for (let done = false; !done; ) {
        const values = singer.next(m.song);
        done = singer.done();
        if (values.length || done) postMessage({ song: m.song, values, done }, [values.buffer]);
      }
    }
    if (m.id !== undefined) {
      const values = singer.line(m.voice, m.text);
      postMessage({ id: m.id, values }, [values.buffer]);
    }
  } catch (err) {
    postMessage({ error: `${err && err.message ? err.message : err}` });
  }
};

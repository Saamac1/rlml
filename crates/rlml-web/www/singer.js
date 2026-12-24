// The singing of the game's songs (D 12.9) in a worker of its own. A sung
// phrase takes longer to render than the sound may wait, so the game's
// worker (worker.js) starts this one when a song that sings begins, passes
// what it renders on to the circuit, and ends it when the singing is ready.

import init, { Singer } from './pkg/rlml_web.js';

onmessage = async (e) => {
  try {
    await init();
    const singer = new Singer(JSON.parse(e.data.bundle));
    const song = e.data.song;
    for (;;) {
      const values = singer.next(song);
      const done = singer.done();
      if (values.length || done) postMessage({ song, values, done }, [values.buffer]);
      if (done) break;
    }
  } catch (err) {
    postMessage({ error: `${err && err.message ? err.message : err}` });
  }
};

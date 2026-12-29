// RLML:n worker.js ja singer.js lataavat pelin tämän nimisestä moduulista.
// WebGame on tässä crawler, joka lähettää sivulle myös 3D-näkymän tilan aina
// ennen sen kanssa samaan aikaan näkyvää merkkiruutua.

import init, { Crawler, Singer } from './aaltola_web.js';

// Puhelin voi sammuttaa sivun äänilaitteen lopullisesti, kun sovelluksesta
// poistutaan. worker.js ottaa vastaan vain yhden äänikanavan, joten se saa
// tämän välikappaleen, ja sivu voi vaihtaa sen taakse uuden laitteen kanavan.
// Kanavan viestit ovat RLML:n audio.js:n: palat sinne, soitetut kehykset takaisin.
const relay = {
  onmessage: null,
  port: null,
  sent: 0,
  postMessage(buffer, transfer) {
    // stereona kaksi neljän tavun lukua kehystä kohden
    this.sent += buffer.byteLength / 8;
    this.port.postMessage(buffer, transfer);
  },
  connect(port) {
    const first = this.port === null;
    if (!first) this.port.onmessage = null;
    this.port = port;
    // vanhalle laitteelle jääneet palat lasketaan soitetuiksi
    const before = this.sent;
    port.onmessage = (e) => this.onmessage?.({ data: { played: before + e.data.played } });
    if (first) self.onmessage({ data: { t: 'audio', port: this } });
    else this.onmessage?.({ data: { played: before } });
  },
};
self.addEventListener('message', (e) => {
  if (e.data.t !== 'audio') return;
  e.stopImmediatePropagation();
  relay.connect(e.data.port);
});

export default init;
export { Singer };

export class WebGame extends Crawler {
  constructor(bundle, seed, cols, rows) {
    super(JSON.stringify(bundle), seed, cols, rows);
  }

  tellScene() {
    const scene = this.scene();
    if (scene !== undefined) postMessage({ t: 'scene', scene });
  }

  next_frame() {
    const cells = super.next_frame();
    if (cells !== undefined) this.tellScene();
    return cells;
  }

  draw() {
    const cells = super.draw();
    this.tellScene();
    return cells;
  }
}

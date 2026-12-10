# Tahti – toteutusohje

Tämä on ohje Claude Codelle. Siinä kerrotaan, miten moottori saa tahtitilan: pelin aika kulkee seinäkellon mukaan kiinteällä tahdilla, ja pelaajan komento otetaan istuimen syötepuskurista, kun hahmo herää. Pohjana on nykyinen koodi (commit `a56901b`).

Tahti on kiireen (`hurry`, [RLML-ajastimet](RLML-ajastimet.md)) jatke. Kiire kuljettaa maailmaa, kun pelaaja ei toimi, mutta nopea painaja kiihdyttää maailmaa yhä. Tahti on alaraja: maailma ei koskaan kulje sitä nopeammin, joten kukaan ei voi kiirehtiä sitä. Kiire ja pelaajan `idle` jäävät ylärajoiksi, ja yhdessä ne muodostavat yhden kellomallin.

## Tavoite

1. **Reaaliaikaiset pelit.** Atari 2600:n Adventuren, Lode Runnerin ja Gauntletin kaltaiset pelit toimivat samalla moottorilla. Ensimmäinen toteutustesti on Adventure ([RLML-adventure](RLML-adventure.md)).
2. **Yhtäaikainen moninpeli.** Kukaan ei odota vuoroaan, ja kaikki pelaavat samalla vauhdilla. Kilpailu yhteisellä ruudulla käy mielekkääksi ([RLML-moninpeli](RLML-moninpeli.md)).
3. **Toistettavuus säilyy.** Ajoitin, hinnat, nopeudet, tapahtumat ja toiminnot ovat ennallaan (M 6.1). Tahti muuttaa vain sen, mistä pelaajan komento tulee ja milloin se ajetaan. Toisto ei katso kelloa.

## Päätökset

Käyttäjän päätös 7.12.2026: tahti tehdään, ja Adventure on sen ensimmäinen testi. Avoimet kysymykset ratkaistiin Clauden ehdotusten mukaan, ja ratkaisut on kirjattu alle päätöksiksi.

**Tahti on pelin tilaa, kuten kiire.**
- `game`-lohkon kenttä `pace AIKA` antaa alkutahdin, esimerkiksi `- pace 100ms`. Aika on yhden kierroksen (120 mikroaskeleen) kesto seinäkellona.
- Logiikka vaihtaa tahtia kutsulla `pace(150ms)` ja lopettaa sen kutsulla `pace(none)`, jolloin peli on taas vuoropohjainen. Vaihto tehdään toiminnon lopussa kuten `checkpoint()`.
- Kentästä `game.pace` voi lukea tahdin millisekunteina, tai 0 ilman tahtia. Kenttä on vain luettava, ja se tallentuu.

**Tyhjä vuoro ajaa `rest`-komennon.** Kun hahmo herää eikä istuimen puskurissa ole komentoa, moottori ajaa `game`-lohkon `rest`-komennon, jota seuraaminen ja kiire jo käyttävät (D 3.3). Ilman `rest`-kenttää tahti on latausvirhe. Adventuressa `rest` on `STD.WAIT`, Lode Runnerissa painovoiman huomioiva lepo.

**Yksi kellomalli: tahti on alaraja, kiire ja `idle` ylärajoja.** Ne eivät kilpaile keskenään, vaan rajaavat saman asian kahdelta puolelta: kuinka kauan yksi pelaajan vuoro kestää seinäkellona.

| Voimassa | Pelaajan vuoro | Tila |
| --- | --- | --- |
| ei kumpaakaan | odottaa painallusta loputtomiin | vuoropohjainen (nykyinen) |
| vain kiire tai `idle` | painallus heti, lepo ylärajan jälkeen | kiire (nykyinen) |
| vain tahti | puskuri tai lepo täsmälleen tahdissa | tiukka tahti |
| tahti ja kiire tai `idle` | ei ennen tahtia, lepo viimeistään ylärajan jälkeen | joustava tahti |

- **Yläraja** on pienin voimassa olevista: kiireen aika ja pelaajan `idle`, kumpikin pelaajan kertoimella skaalattuna. Yläraja ei voi alittaa tahtia, joten tahtia lyhyempi kiire ei tee mitään, ja tiukka tahti säilyy, ellei peli tarkoituksella pidennä odotusta.
- **Joustava tahti** syntyy yhdistelmästä ilman omaa koodia. Maailma ei kulje tahtia nopeammin, mutta miettiminen ei heti maksa vuoroa. Moninpelissä hidas pelaaja pysäyttää muut enintään ylärajan ajaksi, kuten kiire jo nyt.
- **Lepo** on kaikissa tiloissa sama `rest`-komento (kiireessä edelleen `idle`-rivin oma komento, kun `idle` ratkaisee), joten syötelokiin ei tule uutta rivityyppiä.
- **Nykyinen kiire on erikoistapaus,** jossa alaraja on nolla. Sen käytös ja golden-testit eivät muutu.
- Tahtipelissä paine tulee yleensä pelin ajasta: sytytyslanka laskee kierroksia. Jos peli haluaa maailman kiihtyvän, se kutsuu `pace(80ms)`.

**Epäonnistunut komento ei jumita aikaa.** Vuoropohjaisessa pelissä pelaajan epäonnistunut komento ei kuluta aikaa, ja moottori odottaa uutta syötettä samalla hetkellä (M 6.1.5). Tahdissa moottori ajaa silloin samalla hetkellä `rest`-komennon. Seinään juokseva hahmo seisoo tai putoaa, mutta aika ei jää paikalleen.

**Syötepuskuri istuinta kohti.** Jokaisella istuimella on yhden komennon puskuri, ja uusi painallus korvaa vanhan, joten viimeisin aikomus voittaa. Syvyys on yksi, ja lyhyt jono tehdään vain, jos Adventure-testi osoittaa tarpeen. `party each` -tilassa puskuri kuuluu istuimelle, ja komento menee istuimen seuraavaksi heräävälle jäsenelle.

**Jatkuva liike: pito, kun laite kertoo vapautuksen, muuten lukitus.** Sidonnan merkintä `latch` (`- MOVE.WEST left latch`) tekee komennosta jatkuvan. Se, mihin asti komento jatkuu, riippuu siitä, kertooko laite vapautuksen:
- **Pito.** Laite, joka kertoo vapautuksen, pitää komennon puskurissa vapautukseen asti. Tällaisia ovat peliohjaimet (gilrs antaa vapautukset jo nyt, `rlml-app/src/pad.rs`), webin näppäimistö (`keyup`), kitty-näppäimistöprotokollaa tukevat päätteet ja mahdollinen myöhempi oma ikkuna. Pito toimii myös jaetulla näppäimistöllä, koska jokaisen näppäimen vapautus tulee erikseen.
- **Lukitus.** Tavallinen pääte ei kerro vapautuksesta, ja vain viimeksi painettu näppäin toistuu. Siellä `latch` jättää komennon puskuriin, kunnes istuin painaa muuta tai moottorin toimintoa `stop`.
- **Sama data kaikkialle.** Näppäintiedosto on sama kaikille käyttöliittymille: `latch` tarkoittaa pitoa siellä, missä vapautus tiedetään, ja lukitusta muualla. Pelaaja voi silti pakottaa lukituksen asetuksella `- latch on` (D 3.2), jos pito on hänelle hankalaa.
- Lukitsematon komento ajetaan kerran, ja se poistaa lukituksen.
- Epäonnistuminen ei poista pitoa eikä lukitusta, joten jatkuva `MOVE.NORTH` toteutuu, kun tie aukeaa.
- Peliohjaimen tatti antaa suuntansa nyt kerran (M 8). Tahdin aikana tatti on pito: suunta pysyy puskurissa, kunnes tatti palaa kuolleelle alueelle tai kääntyy toiseen suuntaan.
- Kosketusnäytön ja hiiren pidetty nappi (M 7.7) on pito vapautukseen asti.

**Saman hetken istuimet vuorottelevat.** Tahtipelissä hahmot ovat usein yhtä nopeita, ja järjestysnumero suosisi koko pelin ajan istuinta, joka sai herätyksensä ensin. Tahdin aikana saman hetken istuinjäsenet ajetaan keskenään kiertävästi: kierroksella k aloittaa liitettyjen istuinten listan paikka k mod N. Muiden toimijoiden paikka jonossa ei muutu. Järjestys lasketaan kierrosnumerosta, joten uutta tallennettavaa tilaa ei tule. Ilman tahtia järjestys on ennallaan, joten golden-transkriptit eivät muutu.

**Saavutettavuus.** Pelaajan asetus `pace 1.5x` (D 3.2) hidastaa tahtia. Asetus ei lopeta tahtia, koska tahti kuuluu pelin luonteeseen, ja moninpelissä se koskee kaikkia, koska ruutu on yhteinen. Toisto pysyy samana, koska vain kello muuttuu.

## Malli

**Aikataulu.** Sovellus pitää ankkuria (seinäkello, pelin aika). Mikroaskel t kuuluu seinäkellon hetkeen ankkuri + (t − t₀) × tahti / 120.
- Kun ydin odottaa istuimen syötettä hetkellä t (`Runner::awaiting`), sovellus laskee kaksi aikaa: **eräpäivän** (hetken t aikataulusta) ja **määräajan** = suurempi eräpäivästä ja odotuksen alku + yläraja. Ilman tahtia eräpäivä on odotuksen alku, ja ilman ylärajaa määräaika on eräpäivä.
  - Ennen eräpäivää painallus menee puskuriin.
  - Eräpäivänä puskurin komento ajetaan (`Runner::input`).
  - Eräpäivän ja määräajan välillä painallus ajetaan heti.
  - Määräaikana ajetaan `rest`.
- Kun vuoro ajetaan eräpäivänsä jälkeen joustossa, ankkuri siirtyy myöhästymisen verran. Muuten moottori ottaisi joustossa odotetun ajan kiinni, ja maailma kulkisi hetken tahtia nopeammin.
- Jos laskenta jää jälkeen, sovellus ajaa erääntyneet vuorot peräkkäin odottamatta. Mitään ei ohiteta, joten tulos on sama kuin ilman viivettä. Laskennan viive otetaan kiinni, joustossa odotettu aika ei.
- Pysähdykset (tauko, valikko, dialogi, etualan kohtaus, lukunäkymä, inspector, breakpoint, liittymisruutu ja piilotettu välilehti) siirtävät ankkuria pysähdyksen verran. Pysähdyksen aikaa ei oteta kiinni, kuten `resume_clock` jo tekee kiireelle.
- Puskuri tyhjennetään, kun aika pysähtyy, joten valikkoa edeltänyt painallus ei toteudu valikon jälkeen.

**Parametrikyselyt.** `from`, `aim`, `ask` sekä luku- ja tekstikenttä pysäyttävät pelin ajan kaikilta kuten valikko. Tahtipeli sitoo parametrit näppäimiin (`DIG.WEST = DIG(west)`), ja lataus varoittaa kyselyn avaavasta sidonnasta tahtipelissä.

**Muut syötteet.**
- `repeat` (toistolaskuri) ei ole käytössä tahdin aikana.
- Klikkausmatka ja seuraaminen (M 8.1) ovat puskurin lähteitä: askel otetaan matkaajan herätyksellä aikataulun mukaan, ja istuimen mikä tahansa painallus pysäyttää matkan.
- Pysyvä kursori ja ennakkokäsky (moninpeli 6.7) jäävät käyttöön sellaisinaan.

**Esitys.** Jokainen mikroaskel, jossa näkyvä tila muuttui, näytetään omalla aikataulun hetkellään, joten `presentation`-osion `frame` ei ole käytössä tahdin aikana. `smooth` liu'uttaa liikkeen kuten ennen. Moninpelissä vuoron merkkiä (moninpeli 6.4) ei piirretä, koska kaikki istuimet ohjaavat koko ajan.

**Syöteloki.** Puskurin komento ja `rest` ovat lokin komentorivejä kuten kiireen lepo. Painallushetkeä ei kirjata, koska vain kulutus vaikuttaa pelin kulkuun. `rlml run` ei tarvitse kelloa: näppäimet ovat vuoroja kuten nyt.

## Vaikutukset

| Alue | Vaikutus |
| --- | --- |
| Toistettavuus | Säilyy. Puskurin komennot ja lepovuorot ovat lokin rivejä, ja kiertävä tasajärjestys lasketaan kierrosnumerosta. |
| Tallennus | Uusi tila: `game.pace`. Puskuri ja ankkuri eivät tallennu, koska tallennus tehdään pysähdyksessä. Ladattu peli aloittaa aikataulun alusta. |
| Ajoitin | Vain tasatilanteen järjestys istuinten kesken muuttuu, ja vain tahdin aikana. |
| Moninpeli | Muiden istuinten painallukset menevät niiden omiin puskureihin eivätkä hylkäydy (moninpeli 6.5). Talutushihnan oletus on tahdissa `off`, koska estetty askel näyttää jumittumiselta. |
| Käyttöliittymä | Pääte ja web saavat kellon jo `tick`-kutsusta. Sovellus saa aikataulun, puskurit, `latch`- ja `stop`-käsittelyn. |
| Kehitystyökalut | Inspector ja breakpoint siirtävät ankkuria. Uudelleenlataus säilyttää tahdin. |
| Testit | Sovellustestit käyttävät simuloitua aikaa (`tick`). Golden-transkriptit eivät muutu, koska yksikään nykyinen peli ei käytä tahtia. |
| Lataus | Uudet tarkistukset (vaihe 0). |
| Suorituskyky | Tahti 100 ms tarkoittaa enintään kymmentä pelaajan vuoroa sekunnissa istuinta kohti. Kiinniotto viiveen jälkeen ajaa vuorot peräkkäin ilman piirtoa. |

## Vaiheet

Jokaisen vaiheen jälkeen:
- `cargo test --workspace` on vihreä, ja `cargo fmt --all` on ajettu.
- Kapteeni Aaltolan testit ja golden-transkriptit eivät muutu.
- Vanhalla versiolla tehdyt tallennukset latautuvat.

### 0. Speksi

Tehty 7.12.2026 haarassa `claude/tahti-adventure`:
- **Kellomalli** M 6.1.2: tila (`pace`, `pace()`, `game.pace`), lepo, taulukko tiloista, yläraja, aikataulu (eräpäivä ja määräaika), myöhästyminen, kiinniotto, pysähdykset ja saavutettavuus. Vanha kierroksen keston kohta (`round`) nimettiin "Kierroksen kestoksi", jotta sanat eivät sekoitu.
- **Vuorot:** M 6.1.5 (komento puskurista, epäonnistumisen jälkeen `rest`), M 6.1.10 (kiertävä tasajärjestys, puskurit istuimittain, `party each`, `idle` istuimittain).
- **Syöte:** M 8 (puskuri, `latch` pitona tai lukituksena, `stop`, kyselyt pysäyttävät ajan, `repeat` pois, pysähdys tyhjentää puskurit), M 8.1 (matka puskurin lähteenä), M 8.2 (muiden istuinten painallukset puskureihin).
- **Esitys** M 7.2: välikehykset aikataulussa, `frame` ei käytössä.
- **Funktio ja kentät:** M 9.3 (`pace(t: number|none)`, `game.pace`), D 3.3 (`pace AIKA`, hihnan oletus tahdissa `off`), D 3.2 (`pace KERROIN`, `latch on|off`), D 11.3 (`latch` ja `stop`).
- **Loki ja tallennus:** M 4.4 ja M 5.2. **Tarkistukset:** M 2.5.
- **Moninpeli:** RLML-moninpeli 5.2, 5.5, 6.4, 6.5 ja 7.3 viittaavat tahtiin.
- **Muutoslokit:** moottori, datamuodot, RogueScript ja vakiokirjasto. RogueScriptin syntaksi ei muutu, joten RS sai vain muutoslokin merkinnän.

Koodia ei muutettu. Funktio `pace` on M 9.3:n taulussa, mutta M 9.1:n sanastoon se lisätään vaiheessa 1 allekirjoituksen kanssa, koska speksitesti vaatii sanaston funktioille allekirjoituksen (kuten kiireen vaiheessa 2).

Alla on alkuperäinen tehtävälista.

- **Tahti:** M 6.1.2 (kellomalli: tahti alarajana, kiire ja `idle` ylärajoina, joustava tahti), M 6.1.5 (vaihe 2 ja epäonnistuminen tahdissa), M 6.1.10 (kiertävä tasajärjestys ja puskurit istuimittain), M 7.2 (välikehykset aikataulussa), M 8 (puskuri, `latch`, `stop`, kyselyt ja `repeat`), M 8.1 (matka puskurin lähteenä).
- **Kutsu ja kenttä:** M 9.3 ja RS 6 (`pace`), D 3.3 (`pace AIKA` ja `game.pace`), D 3.2 (pelaajan asetus `pace KERROIN`).
- **Näppäimet:** D 11.3 (`latch` sidonnan lopussa ja moottorin toiminto `stop`).
- **Loki ja tallennus:** M 4.4 ja M 5.2.
- **Moninpeli:** RLML-moninpeli 5.2, 5.5, 6.4, 6.5 ja 7.3 saavat viittauksen tahtiin.
- **Lataustarkistukset (M 2.5):**
  - `pace` ilman positiivista aikaa on latausvirhe.
  - `pace` ilman `rest`-kenttää on latausvirhe, ja `pace()`-kutsu pelissä ilman sitä varoitus.
  - `latch` moottorin toiminnolla on latausvirhe.
  - `latch` tai `stop` pelissä, jossa ei ole `pace`-kenttää eikä `pace()`-kutsua, saa varoituksen.
  - `repeat`-sidonta tai kyselyn avaava sidonta tahtipelissä saa varoituksen.
- **Muutoslokit:** moottori, datamuodot, RogueScript ja vakiokirjasto.
- Ratkaistut kysymykset kirjataan speksiin päätöksinä.

### 1. Tahti ytimessä

Tehty 8.12.2026 haarassa `claude/tahti-adventure`:
- `game.pace` on pelin tilaa: alkuarvo `game`-lohkon rivistä `- pace 100ms`, tallennuksessa kiireen jälkeen (vanhat tallennukset latautuvat ilman tahtia), ja `pace(aika | none)` vaihtaa sen toiminnon lopussa (`World::pace_at_end`, `end_action`). Allekirjoitus `changes pace(t: time|none) -> none` ja `pace` M 9.1:n sanastoon.
- Kiertävä tasajärjestys: `next_wake_in` antaa istuinjäsenen paikalle sen saman hetken istuinjäsenen, jonka istuin on kierroksella k ensimmäisenä (`State::rotated`). Ilman tahtia ja yhdellä istuimella järjestys on ennallaan.
- Ytimen rajapintaa ei tarvinnut laajentaa: odotuksen pelin aika on `game.time`, kun `Runner::awaiting` antaa istuimen. Välikehykset syntyvät sovelluksen `advance`-kutsussa `run_with`-takaisinkutsusta, joka näkee maailman ja siten `game.time`; aika lisätään kehykseen vaiheessa 2.
- Tarkistukset: `pace` ilman positiivista aikaa ja ilman `rest`-kenttää ovat latausvirheitä, `pace()`-kutsu ilman `rest`-kenttää varoitus, ja pelaajan asetukset `pace KERROIN` ja `latch on|off` tarkistetaan. `latch`-sidonnan tarkistukset tulevat vaiheessa 3 jäsennyksen kanssa.
- Testit `crates/rlml-core/tests/pace.rs`.

Alla on alkuperäinen tehtävälista.

- `game.pace` pelin tilaan ja tallennukseen kiireen tapaan, kutsu `pace(aika | none)` toiminnon lopun töihin. Allekirjoitus (`rs/sigs.rs`) ja `pace` M 9.1:n sanastoon.
- Kiertävä tasajärjestys istuinten kesken ajoittimeen, vain kun `game.pace` on yli 0.
- Ytimen rajapinta: `Runner` kertoo odottavan istuimen lisäksi odotuksen pelin ajan, jotta sovellus voi laskea eräpäivän. Ydin ei lue kelloa.
- Välikehykset kantavat mikroaskeleensa, jotta sovellus voi näyttää ne aikataulussa. Selvitä ensin, mistä nykyiset kehykset (`frames`) syntyvät, ja lisää aika vain, jos sitä ei jo ole.
- Lataustarkistukset (vaihe 0).
- **Testit** (`crates/rlml-core/tests/pace.rs`):
  - `pace()` toiminnon lopussa ja `game.pace` tallennuksen yli
  - kahden istuimen tasajärjestys vuorottelee kierroksittain, ja ilman tahtia järjestys on ennallaan
  - tarkistukset.

### 2. Aikataulu ja puskurit sovelluksessa

Tehty 8.12.2026 haarassa `claude/tahti-adventure`:
- `App::paced_tick` korvaa tahdin aikana kiireen ja `idle`-asetuksen haaran: eräpäivä ankkurista (`due`), määräaika ylärajasta (`upper`, pienempi kiireestä ja `idle`-asetuksesta), puskurin komento eräpäivänä, lepo määräaikana ja erääntyneet vuorot peräkkäin (enintään 64 yhdellä tikillä). Myöhästyminen ja pysähdykset siirtävät ankkuria (`shift_pace`, `pause_pace`, `resume_pace`, myös `resume_clock`), ja pysähdys tyhjentää puskurit.
- **Uusi tahti ankkuroituu yhden kierroksen päähän odotuksen alusta,** kuin edellinen vuoro olisi ollut silloin. Muuten yläraja myöhästyttäisi ensimmäistä vuoroa, koska sen odotus alkaa eräpäivänä.
- Painallus menee istuimen puskuriin (`paced_command`); muiden istuinten laitteiden painallukset eivät enää hylkäydy tahdin aikana. Epäonnistunut komento ajaa levon samalla hetkellä (`last_failed`).
- Välikehykset tallentuvat mikroaskeleensa kanssa (`paced_frames`), ja `draw` näyttää viimeisen erääntyneen niin kauan kuin myöhempiä odottaa. `frame` ei ole käytössä tahdin aikana. `wait` on tahdin aikana 5 ms.
- Ilman pelaajan vuoroa kierrokset kulkevat tahdissa.
- Klikkausmatkan askeleet otetaan vuoroina aikataulussa.
- Testit `crates/rlml-app/tests/app.rs` (`paced`-pelillä): lepo joka eräpäivä, viimeinen painallus voittaa, epäonnistuminen ja lepo, joustava tahti, lyhyt kiire, valikko, kiinniotto, pelaajan `pace 2x` ja välikehykset aikataulussa. Kiireen ja `idle`-asetuksen testit menivät läpi muuttamatta.

Alla on alkuperäinen tehtävälista.

- Ankkuri, eräpäivä ja määräaika `App::tick`-kutsussa. Nykyinen `idle`- ja kiirehaara yhdistyvät määräaikalaskentaan, jossa nykyinen kiire on alaraja nolla.
- Puskuri istuimittain: ennen eräpäivää painallus kirjoittaa puskuriin eikä aja komentoa heti. Eräpäivänä ajetaan puskuri, joustossa myöhempi painallus heti ja määräaikana `rest`. Epäonnistumisen jälkeen ajetaan `rest` samalla hetkellä.
- Pysähdykset siirtävät ankkuria ja tyhjentävät puskurit.
- Kiinniotto: erääntyneet vuorot peräkkäin, ja vain viimeinen tila piirretään.
- Välikehykset aikataulussa.
- Klikkausmatkan ja seuraamisen askeleet aikataulussa (`STEP_PACE` ei ole käytössä tahdin aikana).
- **Testit** (`crates/rlml-app`, simuloitu aika):
  - ilman painalluksia `rest` ajetaan joka eräpäivä
  - joustava tahti: painallus eräpäivän ja määräajan välillä ajetaan heti, ankkuri siirtyy, eikä seuraavaa vuoroa ajeta tahtia aiemmin
  - joustava tahti ilman painallusta: `rest` määräaikana
  - tahtia lyhyempi kiire ei muuta tiukkaa tahtia
  - nykyiset kiireen ja `idle`-asetuksen sovellustestit menevät läpi muuttamatta
  - viisi painallusta yhden välin aikana: vain viimeinen toteutuu
  - epäonnistunut komento ajaa `rest`-komennon samalla hetkellä
  - valikko pysäyttää ajan, eikä aikaa oteta kiinni sen jälkeen
  - 500 ms:n viive: kiinniotto tuottaa saman tilan kuin ajo ilman viivettä
  - syötelokista toistettu peli on sama ilman kelloa.

### 3. Pito, lukitus ja `stop`

Tehty 8.12.2026 haarassa `claude/tahti-adventure`:
- Sidonnan viimeinen sana `latch` merkitsee komennon jatkuvaksi (`Keys.latched`), ja se ohitetaan näppäinten jäsennyksessä. Lataus: `latch` muulla kuin komennolla on virhe, `latch` tai `stop` pelissä ilman tahtia ja `repeat` tai kysyvä komento tahdissa ovat varoituksia. Tahdin tunnistaa `pace`-kenttä tai `pace()`-kutsu.
- Puskurin merkintä on `Once`, `Locked` tai `Held(laite, painallus)`. Jatkuva merkintä jää puskuriin ajon jälkeen. Pito on käytössä, kun laite kertoo vapautukset (peliohjain, `key_releases`), muuten lukitus. Pelaajan asetus `latch on` pakottaa lukituksen.
- `key_release` ja `pad_release` poistavat pidon. Tatin paluu kuolleelle alueelle on vapautus (`PadState::released`). `stop` tyhjentää istuimen puskurin, ja se on moottorin toiminto (M 9.1).
- Testit: lukitus jatkuu ja toinen suunta vaihtaa sen, `stop`, jatkuva askel seinään, pito ja vapautus sekä tatti (`crates/rlml-app/tests/app.rs`); lataustarkistukset (`crates/rlml-core/tests/pace.rs`).

Alla on alkuperäinen tehtävälista.

- `latch` sidontojen jäsennykseen (`keys`, `pad` ja `keyboard N` -osat) ja pelaajan `overrides/keys.rlml`.
- Sovelluksen syöte saa vapautuksen: `rlml-app` ottaa vastaan näppäimen ja peliohjaimen painikkeen vapautuksen ja tatin paluun kuolleelle alueelle. Laite ilmoittaa, kertooko se vapautuksia, ja sen mukaan `latch` on pito tai lukitus.
- Jatkuva komento pysyy puskurissa, lukitsematon poistaa sen, ja `stop` tyhjentää puskurin.
- Pelaajan asetus `latch on` pakottaa lukituksen.
- **Testit:**
  - pito: komento jatkuu, kunnes vapautus tulee, ja kaksi pidettyä näppäintä kahdella istuimella eivät häiritse toisiaan
  - lukitus: liike jatkuu ilman painalluksia, toinen suunta vaihtaa sen, ja `stop` pysäyttää
  - jatkuva askel seinään jatkuu, kun tie aukeaa
  - tatti pitää suuntansa ja vapauttaa sen kuolleella alueella.

### 4. Käyttöliittymät

Tehty 8.12.2026 haarassa `claude/tahti-adventure`:
- **Pääte:** käynnistys pyytää kitty-protokollan tapahtumatyypit, jos pääte tukee sitä, ja palauttaa ne lopussa. Silloin `key_releases` on päällä ja vapautus on `Event::KeyRelease`. Toistot ohitetaan tahdin aikana. Silmukan väli on tahdin aikana 5 ms. Protokollaa tukevat ainakin kitty, WezTerm, Ghostty, foot, Alacritty (0.13–) ja iTerm2 (3.5–). GNOME Terminal ja muut VTE-päätteet sekä tmux eivät välitä vapautuksia, joten niissä ajetaan lukituksella. Tukea ei testattu käsin tässä ympäristössä.
- **Web:** `keyup` viedään sovellukselle (`key_up`), ja selaimen omat toistot ohitetaan tahdin aikana. Piilotettu välilehti pysäyttää ajan ja tyhjentää puskurit. Kosketusnäytöllä ei ole suuntanappeja, vaan napautus on matka.
- **Asetus:** kiireellä ei ole valikkoa, joten myös `pace KERROIN` luetaan pelaajan asetustiedostosta.

Alla on alkuperäinen tehtävälista.

- **Pääte** (`rlml-tui`): tahti toimii nykyisellä `tick`-silmukalla. Tarkista, että silmukan väli on selvästi lyhyempi kuin tahti, esimerkiksi enintään 10 ms.
  - **Vapautukset kitty-protokollalla.** crossterm (0.28) pyytää tukevalta päätteeltä painallus-, toisto- ja vapautustapahtumat (`PushKeyboardEnhancementFlags` ja `REPORT_EVENT_TYPES`). Tuki tarkistetaan käynnistyksessä (`supports_keyboard_enhancement`), ja ilman sitä ajetaan lukituksella. Toistotapahtumat ohitetaan tahdin aikana, koska pito hoitaa toiston. Selvitä, mitkä käyttäjän päätteet tukevat protokollaa (esimerkiksi kitty, WezTerm ja Ghostty), ja kirjaa tulos.
  - **Peliohjaimet** luetaan jo gilrs-säikeessä. Vapautukset ja tatin paluu viedään sovellukselle.
- **Web** (`rlml-web`): `keyup` viedään sovellukselle, joten näppäimistö on pito. Piilotettu välilehti on pysähdys ja vapauttaa kaikki pidot. Kosketusnäytön pidetty suuntanappi on pito.
- **Oma ikkuna** (myöhemmin, ei tässä suunnitelmassa): paikallinen ikkunasovellus saisi näppäinten tilan suoraan ja olisi pito kaikilla alustoilla. Sovelluskerros on jo käyttöliittymästä riippumaton, joten ikkuna olisi uusi ohut käyttöliittymä päätteen ja webin rinnalle.
- **Pelaajan asetus** `pace KERROIN` asetusvalikkoon kiireen asetuksen viereen.
- **Valmis, kun** Adventure-testin ensimmäinen huone pyörii molemmissa käyttöliittymissä samalla vauhdilla.

### 5. Toteutustesti

Adventuren vaihe 6 tehty 8.12.2026: peli kulkee tahdissa jatkuvalla liikkeellä, ja sovellustesti ajaa sen simuloidulla kellolla. Löydökset ovat RLML-adventuren vaiheessa 6, ja raportti on vaiheessa 7.

**Tuntuma käsin** 8.–10.12.2026. Käyttäjä pelasi päätteessä, työpöydän selaimessa ja puhelimessa:
- **Näpytys ja lukitus.** Päätteessä ilman vapautuksia näpytys tuntui paremmalta kuin lukitus. Nyt `latch` on siellä näpytys, ja lukitus tulee vain asetuksesta `latch on`.
- **Pito.** Pito toimi webissä, kosketusnapeilla ja kitty-protokollaa tukevassa päätteessä. WezTerm tarvitsee siihen asetuksen `enable_kitty_keyboard`.
- **Nopeus.** Ensin 100 ms tuntui liian nopealta, ja vaikeudet olivat 300, 200 ja 100 ms. Kolmannen kokeilun jälkeen alkuperäisen 100 ms on normaali, 70 ms vaikea ja helppo vuoropohjainen (`pace(none)`).
- **Puskuri.** Yhden komennon puskuri riitti.
- **Korjaukset.** Kosketusnapin komento menee puskuriin, ja nopea napautus ajetaan kerran.

Adventure ([RLML-adventure](RLML-adventure.md)). Löydökset raportoidaan kuten aiemmissa testeissä, ja päätökset viedään speksiin.

## Ratkaistut kysymykset

Ratkaistu 7.12.2026 ehdotusten mukaan:

1. **Tahdin vaihto ajossa:** `pace(aika | none)` toiminnon lopussa.
2. **Pelaajan tahti:** asetus `pace KERROIN`, joka hidastaa mutta ei lopeta tahtia. Pistelistan merkintä on pelin päätös: profiili näkee asetuksen.
3. **Puskurin syvyys:** yksi komento. Adventure-testi 10.12.2026: jonoa ei tarvittu, eikä kulmissa ja ovissa tullut esiin puutetta.
4. **`party each`:** yksi puskuri istuinta kohti.
5. **Verkkopeli:** viive kuuluu verkkokerrokselle, ja ytimelle riittää, että `input` hyväksyy komennon hetkellä merkittynä.
6. **Talutushihna tahdissa:** oletus `off`.
7. **Pito ja lukitus:** pelaajan asetus `latch on` pakottaa lukituksen. Adventure-kokeilun jälkeen 8.12.2026: ilman vapautuksia `latch` on näpytys (kerran painallusta kohti), ja lukitus tulee vain asetuksesta.
8. **Kiire ja tahti yhtä aikaa:** yksi kellomalli, jossa tahti on alaraja ja kiire ja `idle` ylärajoja (luku [Päätökset](#päätökset)). Yhdistelmä on joustava tahti. Adventure käytti pelkkää tahtia, ja vaikeus vaihtaa sen, joten joustavaa tahtia ei kokeiltu käsin.

Avoimia kysymyksiä ei ole.

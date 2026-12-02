# Usea aktiivinen kartta – toteutusohje

Tämä on ohje Claude Codelle. Siinä kerrotaan, miten moottori saa usean aktiivisen kartan (M 6.1.10), pelin määräämät lähialueet ja `transient`-karttojen hylkäyksen (M 6.7), ja missä järjestyksessä. Speksi kuvaa säännöt jo. Tämä ohje sovittaa ne nykyiseen koodiin (commit `aab2c54`) ja kokoaa päätettävät kohdat lukuun [Avoimet kysymykset](#avoimet-kysymykset).

## Tavoite

Jäsenet voivat olla eri kartoilla, ja jokaisen jäsenen kartalla aika kulkee:
- Herätykset ajetaan yhdessä jonossa yhteisen ajan mukaan.
- Kierroksen `turn` tavoittaa kaikkien aktiivisten karttojen ilmentymät.
- Kartta jäädytetään vasta, kun se ei enää kuulu yhdenkään jäsenen lähialueeseen.

**Lähialue.** Aktiivisia ovat jäsenten karttojen lähialueet, eivät pelkät jäsenten kartat. Tavallisen kartan lähialue on kartta itse. Peli voi laajentaa sitä kyselyllä, jonka `game`-lohkon kenttä `neighbors` nimeää. Kapteeni Aaltolassa satama ja laivan kartat ovat silloin aktiivisia yhdessä, ja miehistö voi kantaa laatikot oikeasti laiturilta ruumaan. Atlaksen lehtien 3 × 3 -lähialue ([RLML-atlas](RLML-atlas.md)) on sama käsite, jonka moottori laskee itse.

Kartta-alue näyttää edelleen `player`-hahmon kartan.

Yksinpeli ja nykyiset pelit käyttäytyvät rivilleen kuten ennen. Kapteeni Aaltolan, minipelin ja Oz-esimerkin transkriptit eivät muutu.

## Speksi (lähtökohta)

- **M 6.1.8 (aktiiviset kartat ja jäädytys):**
  - Jokaisella kartalla on oma kello, joka kulkee vain, kun kartta on aktiivinen.
  - Herätykset ovat kartan kellossa.
  - `travel` muuntaa herätyksen kohdekartan kelloon niin, että jäljellä oleva odotus säilyy.
- **M 6.1.10 (aktiiviset kartat):**
  - Aktiivisia ovat kaikki kartat, joilla on jäseniä. Ilman jäseniä aktiivinen on M 6.1.8:n mukainen kartta.
  - Kellot etenevät yhdessä, ja herätykset ovat samassa jonossa.
  - Lähtökartta jäädytetään, kun sen viimeinen jäsen lähtee, ja `transient`-kartta hylätään samalla hetkellä.
  - `game`-subjektin `turn`, paneelit, listavalikot ja `naming` käyttävät kartta-alueen karttaa.
- **M 6.7 (siirtyminen kartalta toiselle):**
  - Kun jäsen siirtyy, sen uuden kartan herätykset ajetaan heti, ja lähtökartan saman hetken loput herätykset odottavat (korjattu vaiheessa 1 vastaamaan koodia).
  - `transient`-kartta hylätään, kun pelaaja lähtee, ja ladataan uudelleen seuraavalla saapumisella. Sen entiteetit poistuvat ilman tapahtumia, ja niiden kahvat kuolevat.
  - `travel` samaan `transient`-karttaan luo sen uudelleen, jos kartalla ei ole muita jäseniä.
- **RLML-moninpeli 6.1:** jäsenet, jotka eivät ole kartta-alueen kartalla, päivittävät oman karttansa muistia omalla näkökentällään.
- **RS 9.9:** `scope: map` -taustakohtaus päättyy, kun kartan viimeinen jäsen lähtee.

## Lähtötilanne (commit `aab2c54`)

- **Yksi aktiivinen kartta.**
  - `State::active_map()` palauttaa järjestyksessä ensimmäisen olemassa olevan näistä:
    1. pelaajan kartta
    2. jonkin jäsenen kartta
    3. `last_player_map`
    4. aloituskartta.
  - Kommentti sanoo suoraan, että useaa karttaa ei tueta: "the group shares the player's".
  - Käyttäjiä on 11:
    - ajoitin (`run.rs`: `run_on` ja `round`)
    - näkö ja muisti (`view.rs`: `see`; `senses.rs`: `current_view`)
    - `view_dims` (`world.rs`)
    - inspector
    - `play.rs`
    - piirto, paneeli ja sovellus (`rlml-app`)
    - testit.
- **Kellot ovat jo kartoittain.**
  - `MapState` tallentaa kentät `loaded_at`, `frozen_total` ja `frozen_at` sekä metodit `clock(now)`, `freeze(now)` ja `thaw(now)`.
  - Tallennus kirjoittaa ne, ja testi `map_clock_stops_while_frozen` kattaa ne.
- **Herätysjono.**
  - `State::next_wake(map)` hakee pienimmän (hetki, järjestysnumero) -parin yhden kartan ilmentymistä kartan kellossa.
  - `run_on` laskee seuraavan hetken yhden kartan kellosta.
- **Vaihto.**
  - `World::end_action` asettaa `switch = Some((lähtö, kohde))` vain, kun `player` siirtyy toiselle kartalle.
  - `apply_switch` jäädyttää ja sulattaa mikroaskeleen lopussa.
  - Muut tavat, joilla pelaajan kartta vaihtuu, eivät jäädytä mitään: `control` toisen kartan entiteettiin ja pelaajan kuolema.
- **`turn`** lähetetään vain aktiivisen kartan ilmentymille (`round`). Ajastimet eivät ole vielä tuettuja, ja niistä tulee virhe.
- **`transient`.** Kenttä luetaan ja tallennetaan, mutta karttaa ei hylätä koskaan. Paluu löytää sen sellaisena kuin se jäi. Tämä on speksin vastaista myös yksinpelissä.
- **Muut kartat odottavat jo oikein.** Toisella kartalla olevan jäsenen herätys odottaa, koska `next_wake` ei katso sitä. Ryhmän hajoaminen ei siis kaada peliä, mutta toisen kartan aika seisoo.
- **Taustakohtaukset** laskevat jo jäsenten karttojen joukon (`background.rs`, `scope_map`), joten ne ovat valmiita usealle kartalle.
- **Vakiokirjasto** pitää ryhmän koossa (`TAKE_EXIT` ja dialogi `EXIT.LEAVE_OTHERS`). Dialogin "jätä muut" -valinta on ainoa vakiokirjaston tie hajonneeseen ryhmään.

## Vaiheet

Jokaisen vaiheen jälkeen:
- `cargo test --workspace` on vihreä, ja `cargo fmt --all` on ajettu.
- Kapteeni Aaltolan testit ja golden-transkriptit eivät muutu.
- Vanhalla versiolla tehdyt tallennukset latautuvat.

Jokainen vaihe on oma haaransa ja commitinsa.

### 0. Speksin tarkennukset

Tehty 1.12.2026 haarassa `claude/aktiiviset-kartat-0` suositusten mukaan:
- **D 3.3:** `game`-lohkon kenttä `neighbors KYSELY` (`query Q(m: name) -> list name`), esimerkkinä laiva ja satama. Ilman kyselyä tai väärällä muodolla se on latausvirhe.
- **M 6.1.8:** joukko lasketaan uudelleen jokaisen mikroaskeleen lopussa, oli syy mikä tahansa, ja muutokset jäädytetään tai sulatetaan.
- **M 6.1.10:**
  - Aktiivisia ovat jäsenten karttojen lähialueet. Laajennus on yksi askel, ja kysely ajetaan mikroaskeleen lopussa ilman tallennusta.
  - Lataamaton lähialueen kartta ladataan, ja nimi, joka ei ole kartta, on käyttöhetken virhe.
  - `turn` lähetetään latausjärjestyksessä ja `game`-subjektille viimeisenä.
  - Kartta jäädytetään, kun se ei kuulu yhdenkään jäsenen lähialueeseen.
  - `scope: map` ei pysy elossa lähialueen ansiosta.
- **M 6.7:** `transient`-kartta hylätään sen mikroaskeleen lopussa, jossa se poistuu joukosta, myös kokoelmien entiteetit, ja se ladataan uudelleen samalla nimellä. `MapId` on toteutuksen asia, eikä speksi mainitse sitä.
- **M 11** ja muutoslokit (`moottori/muutokset.md` ja `dataformaatit/muutokset.md`).

Alla on alkuperäinen tehtävälista.

Avoimet kysymykset ratkaistaan ja kirjataan speksiin (M 6.1.8, M 6.1.10, M 6.7) ja muutoslokiin ennen koodia:
- **`turn`-järjestys karttojen kesken.** Suositus: karttojen latausjärjestys (`MapId`), kartan sisällä luontijärjestys, ja `game`-subjektin `turn` viimeisenä kuten nyt.
- **Kartan vaihtuminen muulla tavalla kuin `travel`-kutsulla:** `control` toisen kartan entiteettiin, kuolema ja `spawn` toiselle kartalle. Suositus: aktiivisten karttojen joukko lasketaan uudelleen jokaisen mikroaskeleen lopussa, oli muutoksen syy mikä tahansa.
- **`transient`-kartan hylkäyksen hetki ja `MapId`.** Suositus: hylkäys tehdään samassa mikroaskeleen lopussa kuin jäädytys. Kartta ladataan uudelleen samaan `MapId`-paikkaan, joten tallennukset ja kahvat karttaan pysyvät yksinkertaisina.
- **Lähialue ja `neighbors`** (uusi, D 3.3 ja M 6.1.10):
  - `game`-lohkon kenttä `- neighbors KYSELY` nimeää kyselyn `query Q(m: name) -> list name`, joka antaa kartan `m` kanssa aktiiviset kartat.
  - Aktiivisten karttojen joukko on jäsenten karttojen ja niiden `neighbors`-tulosten yhdiste. Ilman jäseniä joukko lasketaan M 6.1.8:n kartasta samoin.
  - Laajennus on yksi askel: naapurin naapuri ei tule mukaan. Näin ketju ei aktivoi koko maailmaa.
  - Kysely ajetaan mikroaskeleen lopussa ilman tilan muutosta: kyselyn säännöt (RS 5.1) pätevät, eikä tulosta tallenneta.
  - Nimi, joka ei ole ladattava kartta, on käyttöhetken virhe.
  - Lähialueen kartta, jota ei ole vielä ladattu, ladataan, ja sen `created`-tapahtumat lähetetään kuten `travel`-kutsussa.
  - `scope: map` -taustakohtaus päättyy edelleen vasta, kun kartan viimeinen jäsen lähtee. Lähialue ei pidä sitä elossa. Suositus: näin, koska `scope: map` tarkoittaa jäsenten läsnäoloa.

### 1. Aktiivisten karttojen joukko ja yhteinen jono

Tehty 1.12.2026 haarassa `claude/aktiiviset-kartat-1`.

**Lataus.** `neighbors` on `game`-lohkon kenttä. Kysely tarkistetaan muodosta `query Q(m: name) -> list name`, ja väärä muoto on latausvirhe.

**Tila.**
- `State::active_map()` on nyt `area_map()`.
- `member_maps()` antaa elävien jäsenten kartat, ja ilman jäseniä kartta-alueen kartan.
- `next_wake_in(&[MapId])` antaa ensimmäisen herätyksen yhteisessä ajassa: `game.time + (wake.at − kartan kello)`. Tasatilanne ratkeaa järjestysnumerolla.

**Ajoitin** (`rt/active.rs`).
- **Joukko:** `scheduled_maps()` on jäsenten kartat ja niiden edellisessä mikroaskeleen lopussa lasketut lähialueet.
- **Mikroaskeleen loppu:** `refresh_active()` ajaa `neighbors`-kyselyn jokaiselle jäsenen kartalle ja lataa lataamattomat kartat `created`-tapahtumineen. Sitten se jäädyttää joukosta poistuneet kartat ja sulattaa tulleet.
- **Kenttä `switch`** jää tallennusmuotoon, mutta sitä ei enää käytetä.
- **Kierros:** `turn` lähetetään kaikkien aktiivisten karttojen ilmentymille latausjärjestyksessä, ja `game`-subjektille viimeisenä kartta-alueen kartalla.

**Jäsenen siirto mikroaskeleen aikana.** Kun jäsen siirtyy kesken mikroaskeleen, sen uusi kartta tulee joukkoon heti, kuten ennenkin. Lähialueet ja jäädytys seuraavat mikroaskeleen lopussa. Lähtökartta ei siis aja saman hetken loppuja herätyksiä. Näin toimi myös vanha koodi, ja M 6.7 korjattiin sanomaan samoin.

**Löytynyt aukko.** `spawn(x, map: KARTTA, at: NIMIÖ)` (M 6.7) ei toiminut ajossa, koska `map`-argumentti jäi huomiotta. Nyt kohdekartta ladataan tarvittaessa, ja syntynyt toimija herää kohdekartan kellossa.

**Käytös ei muuttunut.** Transkriptit olivat bitilleen samat kuin mainissa: Aaltolan neljä läpipeluuta, minipeli, ryhmä ja kohtaus. `rlml bench` antoi Aaltolan läpipeluulle 0,30 ms painallukselta molemmissa.

**Testit** (`crates/rlml-core/tests/maps.rs`):
- kaksi istuinta kahdella kartalla: vuorot vuorottelevat, molempien karttojen rotat toimivat ja saavat kierrokset, ja jäsenetön kartta on jäädytetty
- viimeisen jäsenen lähtö jäädyttää kartan, sen kello ja rotta seisovat, ja paluu sulattaa ilman kiinniajoa
- `neighbors` pitää naapurin aktiivisena, mutta naapurin naapuri pysyy jäädytettynä
- kyselyn väärä muoto on latausvirhe
- tallennus, lataus ja toisto kahdella aktiivisella kartalla ja lähialueella.

**Ei tehty:** testi, jossa `control` toisen kartan entiteettiin vaihtaa kartan yksinpelissä. Joukon uudelleenlaskenta kattaa sen, mutta erillistä testiä ei ole.

Alla on alkuperäinen tehtävälista.

**Tila.**
- `Runner::active_maps() -> Vec<MapId>`: jäsenten kartat ja niiden lähialueet (`neighbors`) latausjärjestyksessä. Ilman jäseniä lähtökohta on nykyisen `active_map()`-säännön kartta. Joukko kuuluu ajoittimelle eikä tilalle, koska kysely ajetaan maailmassa.
- `active_map()` nimetään uudelleen: `area_map()` (kartta-alueen kartta), jotta kaksi merkitystä eivät sekoitu. Käyttäjät käydään läpi: ajoitin siirtyy joukkoon, ja esitys pysyy kartta-alueen kartassa.

**Ajoitin** (`run_on`).
- Seuraava herätys on pienin (yhteinen hetki, järjestysnumero) kaikilla aktiivisilla kartoilla.
  - Yhteinen hetki on `game.time + (wake.at − kartan kello)`.
  - Järjestysnumero on koko pelin yhteinen, joten saman hetken herätykset ratkeavat deterministisesti karttojen yli.
- `State::next_wake_in(&[MapId])` korvaa yhden kartan haun. Jono käydään läpi kerran.
- Seuraava hetki on lähin näistä: herätys, kierroksen raja tai taustakohtauksen askel.

**Vaihto.**
- `switch` poistuu.
- Mikroaskeleen lopussa (siellä, missä `apply_switch` nyt ajetaan) moottori laskee joukon uudelleen ja vertaa sitä edelliseen:
  - poistuneet kartat jäädytetään
  - tulleet kartat sulatetaan.
- Edellinen joukko pidetään ajoittimessa (ei tilassa), ja se lasketaan latauksessa tilasta. Tila kertoo jo, mitkä kartat ovat jäädytettyjä (`frozen_at`).

**Kierros** (`round`). `turn` lähetetään kaikkien aktiivisten karttojen ilmentymille vaiheen 0 järjestyksessä. Ympäristön `env.map` on kunkin ilmentymän kartta. `game`-subjektin `turn` saa kartta-alueen kartan.

**Testit** (`crates/rlml-core/tests/maps.rs`):
- kaksi jäsentä kahdella kartalla:
  - herätykset vuorottelevat yhteisen ajan mukaan
  - hirviöt heräävät molemmilla kartoilla
  - `turn` tavoittaa molempien karttojen ilmentymät.
- viimeisen jäsenen lähtö jäädyttää kartan, ja paluu sulattaa sen kellon jatkumaan.
- `control` toisen kartan entiteettiin vaihtaa aktiivisen kartan yksinpelissä.
- `neighbors`-kysely pitää toisen kartan aktiivisena ilman jäseniä, ja sen hirviöt heräävät. Kun kysely lakkaa nimeämästä karttaa, kartta jäädytetään. Naapurin naapuri ei aktivoidu.
- tallennus ja lataus kahdella aktiivisella kartalla sekä toisto.

**Valmis, kun** kahden kartan jäsenet pelaavat samaa peliä yhteisessä ajassa, ja nykyiset transkriptit ovat rivilleen ennallaan.

### 1b. Toteutustesti: Kapteeni Aaltolan miehistö

Tehty 1.12.2026 Kapteeni Aaltolan haarassa `claude/kantajat`. Moottoriin ei tarvittu muutoksia.

**Mitä tehtiin** (`roguelike/logic/kantajat.rlml`):
- **`neighbors WORKSITE`.** Kysely nimettiin näin, koska `SHIP_SIDE` on jo pelin tile. Laivan kartat ja satama ovat yksi työmaa, ja purjehtiessa vain laivan kartat.
- **Kantajat.** Kokki, siivooja ja korjaaja saavat `HANDS`-komponentin ja tekoälyn `CARRIER`.
- **Tekoäly** lukee tarinan tilaa (`STORY.hauling`, `dock`, `carrying`):
  1. satamaan
  2. laatikon viereen ja nosto
  3. laskusiltaa kannelle
  4. luukusta ruumaan
  5. vapaa `STORE`-paikka ja lasku
  6. työn päätyttyä takaisin omalle paikalle.
- **Reitti karttojen välillä** on kysely `EXIT_TOWARD`, ja kulku uloskäynnistä komento `CREW_PASS`.
- **`HAUL`** vain käynnistää työn. Viimeinen laskettu laatikko päättää sen ja kirjoittaa viestin: ensimmäisellä kerralla perämiehen "Lasti on ruumassa", sen jälkeen "Maito on ruumassa".
- **Ruori ei lähde** kesken lastauksen.
- **Pikasiirrot pysyivät ennallaan.** `PURGE_DOCK`, `PLACE_MILK` ja `SYNC`-osat jäivät pikasiirtoja ja juomista varten, joten taikatemppu on enää pikasiirroissa.

**Löydökset:**
- **Reitti estävän esineen luo.** `path` sulkee ruudun, jossa on liikkeen estävä muu kuin toimija. Siksi `STD.APPROACH(laatikko)` ei löydä reittiä, vaikka hirviö löytää reitin pelaajan luo, koska pelaaja on toimija. Kantaja lähestyy laatikon viereisiä vapaita ruutuja (`STD.OPEN(near(crate.at, 1), me)`). Tämä voisi olla vakiokirjaston `APPROACH`-komennon oma sääntö, ja se on avoin kysymys.
- **Uusi debuggeri auttoi.** `rlml run --break kantajat.rlml:RIVI` ja `--break ai.rlml:20` näyttivät tyhjän reitin ja tekoälyn paikalliset nimet suoraan.

**Kesto ja kulu:**
- Kuusi laatikkoa kulkee ruumaan 100–200 kierroksessa.
- Läpipeluissa kapteeni odottaa lastauksen jälkeen 20 × `WAIT_LONG` eli 200 kierrosta.
- `rlml bench` antaa läpipeluulle 366 ms (585 painallusta). Ennen se oli 168 ms 565 painalluksella. Lisä on ne 200 kierrosta, joiden aikana kolme kantajaa hakee reittiä viidellä aktiivisella kartalla, noin 1 ms kierrokselta.

**Testit:** `testit/aja.sh` tarkistaa nyt myös rivit "Lasti on ruumassa." ja "Maito on ruumassa. Laatikoita laivassa: 8.". Kaikki neljä läpipeluuta menevät läpi.

Alla on alkuperäinen tehtävälista.

Kapteeni Aaltola tekee nyt miehistön työt toisilla kartoilla kerralla (`HAUL`, `PURGE_DOCK`, `PLACE_MILK`, `SYNC`), koska moottori ajaa vain kapteenin karttaa. Vaiheen 1 jälkeen työ voidaan tehdä oikeasti. Muutokset tehdään Aaltolan repossa, ja moottorin löydökset kirjataan tähän.

**Lähialue.** `game`-lohko saa rivin `- neighbors SHIP_SIDE`:

```roguescript
query SHIP_SIDE(m: name) -> list name:
    if ON_SHIP(m) or (m == game.STORY.port and not game.STORY.sailing):
        return [DECK, HOLD, CROWS_NEST, game.STORY.port]
    return [m]
```

**Kantaminen.**
- Perämiehen käsky antaa kantajille tehtävän.
- Kantajan tekoäly etenee vaiheittain:
  1. laatikolle, ja nosto (`CARRY`)
  2. laskusillalle ja `travel`-kutsulla kannelle
  3. luukulle ja ruumaan
  4. laatikko `STORE`-paikalle ja paluu.
- Reitti karttojen välillä on datana, nimiöinä laskusilta ja luukku. Moottori ei reititä karttojen välillä.
- Taikatemput (`HAUL` ja sen kirjanpito, `PURGE_DOCK`, `PLACE_MILK` ja `SYNC`-osat) poistuvat. `COUNT_DOCK` ja muut laskurit laskevat oikeita laatikoita.

**Kokeiltavaa:**
- **Kesto.** Kantaminen vie kymmeniä kierroksia, kun se nyt on välitöntä. Ratkaistaan pelisuunnittelussa: odottaako kapteeni, auttaako hän vai tekeekö hän muuta.
- **Näkyvyys.** Laiturilla miehet nousevat laskusiltaa, ja kannella he ilmestyvät reunalta.
- **Kulu.** Viisi aktiivista karttaa pienellä miehistöllä on halpaa. `rlml bench` mittaa sen.

**Valmis, kun** Aaltolan läpipeluutestit päivitetään uuteen kantamiseen, ja laatikot kulkevat laiturilta ruumaan miehistön kantamina riippumatta siitä, missä kapteeni on.

### 2. `transient`-kartan hylkäys ja uudelleenluonti

Tehty 2.12.2026 haarassa `claude/aktiiviset-kartat-2`.

- **Hylkäys.** Kun `transient`-kartta poistuu aktiivisten karttojen joukosta mikroaskeleen lopussa, `refresh_active` hylkää sen jäädyttämisen sijaan (`World::discard_map`):
  - Sen entiteetit, myös kokoelmissa olevat, kuolevat ilman tapahtumia.
  - Niiden herätykset ja odottavat komennot poistuvat.
- **Merkintä.** `MapState::discarded` merkitsee kartan hylätyksi. Tallennus kirjoittaa kentän vain hylätylle kartalle, joten vanhat tallennukset latautuvat sellaisinaan.
- **Uudelleenlataus.** `World::load_map` lataa hylätyn kartan uudelleen samaan `MapId`-paikkaan: uusi kello, `created`-tapahtumat ja tyhjä muutettujen ruutujen lista. Kaikki kartan lataavat kohdat käyttävät sitä: `travel`, `spawn(map:)` ja `neighbors`.
- **Siirto omaan karttaan.** `travel` jäsenen omaan `transient`-karttaan luo kartan uudelleen toiminnon lopussa ennen saapumista, kun kartalla ei ole muita jäseniä. Siirtyjä kokoelmineen säilyy, ja saman toiminnon siirrot luovat kartan kerran.
- **Odotusaika.** Jäljellä oleva odotus lasketaan ennen uudelleenluontia lähtökartan kellosta, ja se siirtyy uuden kartan kelloon.

**Testit** (`crates/rlml-core/tests/maps.rs`):
- hylkäys, kuolleet kahvat, tallennus hylättynä ja paluu uuteen karttaan samassa paikassa
- siirto omaan karttaan yksin luo kartan uudelleen
- toisen jäsenen kanssa siirto on siirto kartan sisällä.

Aaltolan läpipeluut ja kaikki testit menevät läpi. Mikään nykyinen peli ei käytä `transient`-karttaa.

Alla on alkuperäinen tehtävälista.

- **Hylkäys.** Kun `transient`-kartta poistuu aktiivisten karttojen joukosta, se hylätään. Sen entiteetit, myös kokoelmissa olevat, poistuvat ilman tapahtumia: `alive = false`, herätys pois, `waiting`-merkintä pois. Myös `scope: map` -taustakohtaukset päättyvät.
- **Uudelleenlataus.** Seuraava saapuminen lataa kartan piirroksesta uudelleen samaan `MapId`-paikkaan. Kello alkaa arvosta `game.time`, ja `created`-tapahtumat lähetetään. Muuttuneiden ruutujen lista tyhjenee.
- **Siirto samaan karttaan.** `travel` nykyiseen `transient`-karttaan luo sen uudelleen ennen saapumista, jos kartalla ei ole muita jäseniä. Siirtyjä ja sen kokoelmat säilyvät. Saman toiminnon monta tällaista siirtoa luovat kartan kerran.
- **Generoidut kartat** eivät ole vielä tuettuja ajossa. Generoitu `transient`-kartta antaa saman virheen kuin nyt.

**Testit:**
- paluu `transient`-kartalle löytää sen alkutilassa
- `travel` samaan karttaan luo kartan uudelleen yksin mutta ei, kun kartalla on toinen jäsen
- kahdesta saman toiminnon siirrosta kartta luodaan kerran
- hylätyn kartan kahvat ovat kuolleita
- tallennus ja lataus.

**Valmis, kun** M 6.7:n `transient`-säännöt toimivat yksin- ja moninpelissä, ja Aaltolan sekä minipelin transkriptit ovat ennallaan. Kumpikaan ei käytä `transient`-karttaa (tarkistettu 1.12.2026), joten hylkäys ei saa muuttaa niitä.

### 3. Näkö ja muisti muilla kartoilla

Tehty 2.12.2026 haarassa `claude/aktiiviset-kartat-3-5`:
- **Muisti.** `see()` päivittää jokaisen jäsenen kartan muistin sen jäsenten yhteisellä näkökentällä. `last_view` on edelleen kartta-alueen kartan näkymä.
- **Testi** `every_members_map_remembers_what_its_members_see`: toisen kartan muisti kasvaa jo sen jäsenen siirron jälkeen, kun kartta-alue näyttää toista karttaa. Testi kaatuu ilman muutosta.
- **Lähialueiden laskenta ajon alussa.** Löytyi samalla: uuden tai ladatun pelin lähialueet lasketaan nyt jo ajon alussa, eivät vasta ensimmäisen mikroaskeleen lopussa. Muuten naapurikartta ei olisi aktiivinen hetkellä 0.

Alla on alkuperäinen tehtävälista.

- `see()` käy läpi kaikki aktiiviset kartat, joilla on jäseniä. Kunkin kartan muisti päivittyy sen jäsenten yhteisellä näkökentällä (`shared_view(map)`).
- `last_view` ja `current_view` pysyvät kartta-alueen kartassa, joten `in_view`, `fog`, hover ja klikkausmatka eivät muutu.
- **Testi:** toisen kartan jäsenen näkemät ruudut ovat sen kartan muistissa, kun kartta-alue näyttää toista karttaa.

### 4. Esitys ja käyttöliittymä

Tehty 2.12.2026 haarassa `claude/aktiiviset-kartat-3-5`:
- **Inspector.**
  - Yhteenvedossa on rivi `active maps: …`.
  - `maps`-listassa tila on `active`, `frozen` tai `discarded`.
  - `map.NIMI` näyttää myös `discarded`-tiedon.
- **Ryhmäesimerkki.** Luolan itäpään portaat (`DOWN`) vievät uuteen karttaan `VAULT` (`maps/holvi.rlml`), ja portaat (`UP`) tuovat takaisin. Portaiden ruutu on luolan lukujärjestyksessä viimeinen, joten muiden entiteettien kahvat eivät muuttuneet.
- **Sovellustesti** `the_map_area_shows_the_map_of_the_seat_whose_turn_it_is`: kartta-alue näyttää holvin istuimen 2 vuorolla ja luolan istuimen 1 vuorolla. Testi ei vertaa toistoa, koska sankari siirretään holviin suoraan tilaan eikä syötelokin kautta.

Alla on alkuperäinen tehtävälista.

- **Kartta-alue** näyttää vuorossa olevan jäsenen kartan (`player`), kuten speksi sanoo. Kun vuoro vaihtuu toisen kartan jäsenelle, kartta vaihtuu.
- **Kamera** seuraa kartta-alueen kartan jäsenten suorakulmiota kuten nyt.
- **Inspector:**
  - Yhteenveto saa rivin `active maps: A, B`.
  - `maps`-listassa tila on `active`, `frozen` tai `discarded`.
- **Ryhmäesimerkki** (`esimerkit/ryhma`) saa toisen kartan ja uloskäynnin, jonka voi ylittää jättämällä muut. Kahden istuimen hajonnut peli on näin kokeiltavissa.
- **Sovellustesti:** kartta-alue vaihtuu toisen kartan jäsenen vuorolla ja palaa takaisin.

### 5. Vakiokirjasto ja seuraajat

Tehty 2.12.2026 haarassa `claude/aktiiviset-kartat-3-5`.

**Korjattu oletus.** Suunnitelma oletti, että dialogissa `EXIT.LEAVE_OTHERS` voi valita "jätä muut". Vakiokirjaston dialogissa oli kuitenkin vain `YES`, joka siirtää koko ryhmän, ja `NO`, joka perui lähdön, joten ryhmä ei koskaan hajonnut uloskäynnillä.

**Käyttäjän päätös: vaihtoehto `ALONE` lisättiin** (STD 5 ja 9):
- `TRAVEL_ALONE` siirtää vain lähtijän ja sen vieressä olevat seuraajat.
- Kysymys on nyt "Muut jäävät jälkeen. Lähdetäänkö koko ryhmänä vai yksin?", ja vaihtoehdot ovat "Koko ryhmänä", "Yksin" ja "Ei lähdetä".
- Muutos on kirjattu muutoslokiin.

**Testit:**
- `alone_one_member_takes_the_stairs_and_both_maps_go_on` (`std_seats.rs`): yksi jäsen menee kellariin, muut jäävät, molemmat kartat pysyvät aktiivisina ja kaikki kolme istuinta saavat vuoronsa. Testi tarkistaa myös, ettei toisen kartan jäsen kiristä hihnaa.
- `a_follower_whose_leaders_are_on_another_map_wanders` (`run_mini.rs`): kun molemmat sankarit ovat holvissa, Robin jää luolaan ja vaeltaa.

Alla on alkuperäinen tehtävälista.

- `EXIT.LEAVE_OTHERS`-dialogin "jätä muut" -valinta tarkistetaan: lähtijä siirtyy yksin, ja jääneiden kartta pysyy aktiivisena.
- **Seuraaja** jää vaeltamaan, kun johtaja on toisella kartalla (STD 6), ja `follow` ei tee mitään (M 8.1). Molemmat testataan kahdella kartalla.
- **Hihna** (`leashed`) koskee jo vain saman kartan jäseniä. Testi varmistaa tämän.

## Avoimet kysymykset

- **`turn`-järjestys karttojen kesken** (vaihe 0). Suositus: latausjärjestys.
- **Aktiivisen kartan vaihtuminen ilman `travel`-kutsua** (vaihe 0). Suositus: joukko lasketaan uudelleen jokaisen mikroaskeleen lopussa.
- **`transient`-kartan `MapId`** (vaihe 0). Suositus: sama paikka uudelleen.
- **`neighbors`-kysely** (vaihe 0). Suositus: `game`-lohkon kenttä, yhden askeleen laajennus, ajetaan mikroaskeleen lopussa. Vaihtoehdot olivat kiinteä kytkös kartan otsakkeessa, joka ei seuraa vaihtuvaa satamaa, ja logiikan kutsut `activate` ja `deactivate`, joiden tila pitäisi tallentaa ja jotka voi unohtaa.
- **`STD.APPROACH` estävän esineen luo** (vaihe 1b). Suositus: `APPROACH` lähestyy kohteen viereisiä ruutuja, kun kohde on estävä muu kuin toimija. Nyt peli tekee sen itse.
- **`scope: map` lähialueella** (vaihe 0). Suositus: lähialue ei pidä taustakohtausta elossa.
- **Kartta-alueen hyppiminen.** Kun kahden istuimen jäsenet ovat eri kartoilla, kartta-alue vaihtuu vuoro vuorolta. Speksi sanoo näin, ja jaettu ruutu on RLML-moninpelin jatkoa (luku 10). Suositus: speksin mukaan nyt, ja jaettu ruutu omana suunnitelmanaan.
- **Lähtökartan saman hetken herätykset** (löytyi vaiheessa 1). Ratkaistu 1.12.2026: speksi (M 6.7) korjattiin vastaamaan koodia. Uuden kartan herätykset ajetaan heti, ja lähtökartan saman hetken loput herätykset odottavat, kunnes kartta on taas aktiivinen.
- **Jäädytetyn ajan kiinniajo** (M 11, avoin). Ei tässä suunnitelmassa: jäädytetty kartta jatkaa siitä, mihin se jäi.

## Ei tässä suunnitelmassa

- Ajastimet (M 6.1.4 vaihe 2). Niistä tulee virhe kuten nyt, mutta vaiheen 1 kierros on valmis kutsumaan niitä kaikille aktiivisille kartoille.
- Generoidut kartat ajossa.
- Atlas (M 6.10). Sen lähialue käyttää tämän suunnitelman joukkoa, ja muu atlas on omassa suunnitelmassaan [RLML-atlas](RLML-atlas.md).
- Jaettu ruutu ja istuinkohtainen kamera.

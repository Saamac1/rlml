# Generointi ajossa – toteutusohje

Tämä on ohje Claude Codelle. Siinä kerrotaan, miten generoidut kartat saadaan ajoon: generaattorin ajo kartan latauksessa, puuttuvat primitiivit, STD 10:n algoritmit moottorin ytimiksi, kenttätyyppi `field` ja sen ytimet, hylkäysehdot sekä kehitystyökalu. Pohjana ovat nykyinen koodi (commit `a8249fe`), speksin luvut RS 8, STD 10 ja M 6.5, luonnos [RLML – proseduraalinen generointi](https://claude.ai/artifact/3MyeK98xsV9JEbxea6QBTH) (päätökset 27.11.2026) ja demo [RLML-karttasyntetisaattori 2](https://claude.ai/artifact/CAj4X1HNp8PtZr5GPWaofA).

## Tavoite

1. **Generoitu kartta toimii.** `map LEVEL generate CAVE(depth: 3)` ja `map DUNGEON transient generate ROGUE_LEVEL()` latautuvat, ja `transient`-kartta generoidaan uudelleen jokaisella saapumisella (M 6.7 tekee jo hylkäyksen ja uudelleenlatauksen).
2. **Raskas laskenta moottoriin.** Luonnoksen kerrosmallin mukaan STD 10:n algoritmit ja demon kenttämoduulit ovat moottorin ytimiä, STD:llä on ehdot ja mittarit, ja peli yhdistää ne generaattorissa.
3. **Syntetisaattorin malli RogueScriptinä.** Demon patch on generaattori, jossa on pelkkiä sijoituksia. Siksi erillistä `patch`-datamuotoa ei tehdä: moduulit ovat ytimiä, nupit ovat generaattorin parametreja ja mittarit ovat ehtoja.
4. **Kartta, joka ei kelpaa, generoidaan uudelleen.** Generaattorissa on `require`, `prefer` ja `attempts`.

## Päätökset (käyttäjän päätös 3.12.2026)

Nämä ovat demon ja speksin vertailun suosituksia. Käyttäjä hyväksyi P1, P2, P3 ja P5. P4 (nimet) ja P6 (rajat) seuraavat niistä ja speksistä. Vaihe 0 kirjaa päätökset speksiin.

**P1. Patch on generaattori.** Demon moduulirivi `- water threshold in damp above WET(.8..5)` on RogueScriptissä sijoitus:

```roguescript
generator MARSH(wet: number = .55, trees: number = .4, reeds: number = .5) size 64x30:
    damp = mix(value_noise(scale: 11, octaves: 3), value_noise(scale: 4), .25)
    moss = damp.where(lerp(.62, .3, wet)..)
    water = damp.where(lerp(.8, .5, wet)..)
    deep = damp.where(lerp(.92, .64, wet)..)
    reedbed = sprinkle(near(water, 1) - water, share: lerp(0, 70%, reeds))
    birches = sprinkle(tiles() - moss - water, share: lerp(0, 85%, trees),
                       density: curve(damp, hump: 0.12..0.42), spaced: true)
    start = edge(west).choose()
    exit = edge(east).choose()
    trail = path(start, exit, cost: [deep: none, water: 5, moss: 1, reedbed: 2, birches: 6])
    carve(tiles(), GRASS, variant: value_noise(scale: 4))
    carve(moss, MOSS, variant: damp)
    carve(reedbed, REED)
    carve(water, WATER, variant: damp)
    carve(deep, DEEP)
    carve(birches, BIRCH)
    carve(trail and at(WATER or MOSS or REED), BOARD)
    carve(trail - at(BOARD), TRAIL)
    tile(start, STAIR.up, label: START)
    tile(exit, STAIR.down, label: EXIT)
    require STD.REACHABLE(label(START), label(EXIT), for: WALKER)
    require STD.TILE_SHARE(WATER or DEEP, within: 8%..45%)
```

- Demon `switch` on `if`. Kaksoispari `frozen`/`thawed` on `if`/`else`.
- Nupit ovat parametreja. Demon nupin alue `kn('WET', .62, .3)` on `lerp(.62, .3, wet)`, ja peli voi kytkeä parametrin pelin tilaan (`depth`).
- Kehitystyökalu (vaihe 6) näyttää generaattorin paikallisen muuttujan kenttänä tai maskina. Se vastaa demon skooppia.

**P2. Satunnaisuus kutsukohtaisesti.**
- Generaattorin siemen otetaan pelin virrasta yhdellä nostolla (`seed stream`, oletus) tai johdetaan avaimesta (`seed key(…)`, luonnoksen päätös).
- Jokainen satunnainen ydin saa oman siemenensä: hash(kartan siemen, yrityksen numero, kutsun avain). Avain on oletuksena sen paikallisen muuttujan nimi, johon tulos sijoitetaan, tai `key:`-argumentti.
- Näin yhden parametrin säätö ei sekoita muiden kerrosten arvontaa, kuten demossa. RogueScriptin oma `chance` ja `choose` käyttävät edelleen generaattorin virtaa järjestyksessä.

**P3. Kentän luvut ovat kiintopistettä.**
- `field` on kartan kokoinen ruudukko lukuja 0–1, tallennettuna kokonaislukuina 0–65535.
- Ytimet laskevat kokonaisluvuilla, joten TUI ja wasm tuottavat bitilleen saman kartan, eikä liukulukujen järjestystä tarvitse kuvata speksissä.
- RogueScriptissä kentän arvo luetaan lukuna 0–1 (`damp[p]`), ja vertailut käyttävät samaa asteikkoa.

**P4. Nimet eivät törmää.**
- Kohina on `value_noise`, koska `noise` on moottorin äänifunktio.
- Maskin satunnaisharvennus on `sprinkle`, koska `scatter` synnyttää entiteettejä.
- STD 10:n algoritmit saavat pienet nimet `scatter_tiles`, `smooth`, `rooms`, `connect` ja `place` (luonnoksen päätös).

**P5. Saumat ovat mahdollisia.**
- `value_noise` laskee arvon maailman koordinaatista: kartan sijainti atlaksessa plus paikallinen koordinaatti. Ilman atlasta sijainti on (0, 0).
- Kohinan arvoväli on kiinteä, eli kenttää ei venytetä kartan omalle välille.
- Venytys tehdään vain pyydettäessä (`normalize(f)`), ja `carve(…, variant:)` käyttää kentän arvoa sellaisenaan.
- Näin atlaksen liitetyt kartat (RLML-atlas.md, vaihe 3b) voivat jatkaa samaa maastoa.

**P6. Rajat ovat kiinteät.**
- `smooth` laskee kartan ulkopuolen seinäksi kuten STD 10.
- `path` liikkuu 8-suuntaisesti, ja kulmat leikkaa sama sääntö kuin liike (`movement corners`, oletuksena ei kulmia).
- `STD.REACHABLE` ja `path` käyttävät samaa naapurustoa. Demon 4- ja 8-naapuruston ristiriita jää siis pois.

## Speksi (lähtökohta)

- **RS 8.1** määrittelee `generator NIMI(parametrit) size WxH:` ja primitiivit `tile`, `carve`, `PLACE`, `spawn` ja `scatter` generoitavalle kartalle.
- **RS 8.2** määrittelee rivin `map NIMI [transient] generate G(args)`. Argumentit ovat vakiolausekkeita. Generaattori näkee `game`-tilan luontihetkellä.
- **RS 8.3** ja **STD 10** sisältävät algoritmit RogueScriptinä (`lib/std/gen.rlml`). Niiden koodi on normatiivinen, satunnaisvirran järjestys mukaan lukien.
- **M 6.5** antaa generaattorille kirjoitusoikeuden vain omaan karttaansa. Kirjoitus `game`-tilaan, profiiliin tai muihin karttoihin, `spawn(map:)` ja `travel` ovat käyttöhetken virheitä.
- **M 6.7** hylkää `transient`-kartan ja lataa sen uudelleen samaan paikkaan. Tämä toimii jo piirretyille kartoille.
- **Luonnos** sisältää kerrosmallin, `field`-tyypin, `require`/`prefer`/`attempts`/`else`, ehtorivit datassa, `seed key`, `passable`/`reach`, legendin vaihtelun (`vary`, `?`, `pick`) ja korvaussäännöt (`rules`, `rewrite`).

## Lähtötilanne (commit `a8249fe`)

| Osa | Tila |
| --- | --- |
| Jäsennys | `generator`- ja `map … generate` -lohkot jäsentyvät (`rs/parse.rs`, `ItemKind::Generator`, `ItemKind::Map`). |
| Tarkistus | `generate` vaatii generaattorikutsun (`rs/check.rs`), ja generaattorin konteksti on olemassa (`Ctx::Generator`, `BodyKind::Generator`). |
| Signatuurit | `rect`, `region`, `footprint`, `stamp`, `scatter` ja `external` ovat tiedostossa `rs/sigs.rs`. |
| Ajo | `world.rs` `load_map` antaa virheen "generators are not supported yet". `eval.rs` ei tunne funktioita `rect`, `region`, `footprint`, `stamp`, `scatter` ja `external`. |
| STD | `lib/std/gen.rlml` sisältää funktiot `SCATTER_TILES`, `SMOOTH`, `ROOMS`, `CONNECT`, `FITS` ja `PLACE`. Mikään testi ei aja niitä. |
| Tallennus | `MapState` tallentaa kaikki tilet, nimiöt ja muuttujat, joten generoitu kartta säilyy tallennuksessa sellaisenaan. `changed`/`tracking` yhdistävät piirroksen muutoksia (M 5.7), ja generoidulla kartalla piirrosta ei ole. |

## Vaiheet

Järjestys on 0 → 1 → 2 → 3 → 4 → 5 → 6 → 7. Kukin vaihe on oma committinsa ja jättää testit vihreiksi. Vaiheiden 1–3 jälkeen luolasto on pelattavissa nykyisillä STD-algoritmeilla. Vaiheet 4–5 tuovat demon mallin.

### 0. Speksi

- Kirjataan päätökset P1–P6 ja luonnoksen päätökset 27.11.2026, joita tämä suunnitelma toteuttaa:
  - **RS 8.1:** `require`, `prefer`, `attempts N`, `else best | KARTTA`, `seed stream | key(…)` generaattorin otsikossa ja rungossa.
  - **RS 8.3:** ytimet pienillä nimillä ja `field`-ytimet. RogueScript-versiot poistuvat STD 10:stä.
  - **RS 2.6:** tyyppi `field`, indeksointi `f[p]` ja `f.where(väli) -> area`.
  - **M 6.5:** generaattorin ajo, yritykset, siemenen johtaminen ja kutsukohtaiset avaimet. Lisäksi `created`-tapahtumat odottavat yrityksen hyväksyntää.
  - **M 9.3:** uudet funktiot ja niiden parametrit.
  - **STD 10:** ehdot ja mittarit (`REACHABLE`, `TILE_SHARE`, `PATH_LENGTH`, `DEAD_ENDS`) RogueScriptinä.
  - **D 7.1:** `carve(…, variant: f)` valitsee tilen lukuindeksin `1 + floor(f × n)`. Tässä n on tilelle määriteltyjen indeksien määrä (`tiles`-osion välirivi `GRASS.1..3`).
- Ytimien algoritmit kuvataan speksissä niin tarkasti, että toinen toteutus tuottaa saman kartan, satunnaisuuden käyttö mukaan lukien. Lisäksi tehdään testivektorit: siemen, parametrit ja odotettu kartta tiedostoina `crates/rlml-core/tests/gen/`.
- Muutokset kirjataan päivättyinä tiedostoihin `muutokset.md`. Speksitestit (sanasto M 9.1) päivitetään.

### 1. Generoidun kartan lataus

- `World::load_map`: jos määrittely on `generate`-kartta, luodaan `MapState` generaattorin `size`-koosta ja täytetään kerrosten `fill`. Sen jälkeen ajetaan generaattorin runko kontekstissa `BodyKind::Generator`, ja `map` on uusi kartta.
- `generate`-argumentit lasketaan latauksessa vakiolausekkeina (RS 8.2). Generaattori lukee `game`-tilaa vapaasti.
- **Oikeudet (M 6.5).** Eval tarkistaa kirjoitukset generaattorin kontekstissa:
  - `game`, profiili ja muiden karttojen entiteetit ovat vain luettavia.
  - `spawn(map:)` ja `travel` ovat virheitä.
  - Generoitavan kartan ruudut, nimiöt, muuttujat ja sille syntyvät entiteetit ovat kirjoitettavia.
- **Satunnaisuus.** `seed stream` nostaa pelin virrasta yhden luvun, ja generaattorin virta on siitä johdettu. Tämä riittää vaiheeseen 1. Kutsukohtaiset avaimet tulevat vaiheessa 4.
- **Saapumiskohdat.** `travel` vaatii kohdenimiön kuten nyt. Puuttuva `START` on käyttöhetken virhe, joka nimeää generaattorin.
- **Tallennus.** Generoidun kartan `tracking` on `false`, koska yhdistettävää piirrosta ei ole. Ladattu peli ei aja generaattoria uudelleen.
- **Transient.** Hylätty generoitu kartta generoidaan samaan paikkaan uudella siemenellä. Sama koskee `end_action`-polkua, joka luo kartan uudelleen.
- **Testit** (`tests/gen_load.rs`):
  - Generaattori, joka kaivaa huoneen ja asettaa `START`, latautuu.
  - Kirjoitus `game`-tilaan ja `travel` antavat virheen.
  - Sama siemen tuottaa saman kartan.
  - Tallennus ja lataus säilyttävät kartan.
  - `transient`-kartta vaihtuu seuraavalla saapumisella.

### 2. Puuttuvat primitiivit

- `rect(k, size)` ja `rect(k, width, height)`.
- `region(p, of:)`: tulvatäyttö 8-naapurustolla, kuten speksi sanoo.
- `footprint(p, at:)` ja `stamp(p, at:)`: prefabin piirretyt ruudut, legendi, nimiöt ja entiteetit (D 8). Prefabin lataus käyttää samaa koodia kuin `map_parts`.
- `scatter(x, count:, in:)`: synnyttää entiteettejä tai kortteja kartalle ja palauttaa kokoelman. Generaattorissa se synnyttää vain generoitavalle kartalle.
- `external` jätetään virheeksi "not supported yet" (ks. Ei tässä suunnitelmassa).
- Kun primitiivit toimivat, `lib/std/gen.rlml` ajetaan ensimmäistä kertaa. Testi `tests/gen_std.rs` generoi RS 8.1:n `CAVE`-esimerkin, tarkistaa yhtenäisyyden ja tallentaa tuloksen golden-tiedostoksi. Golden-tiedostoa tarvitaan vaiheessa 3.

### 3. STD 10:n algoritmit ytimiksi

- Rustiin tulevat `scatter_tiles`, `smooth`, `rooms`, `connect` ja `place` (moduuli `rt/gen/`).
- **Sama tulos.** Ytimen on käytettävä satunnaisvirtaa samassa järjestyksessä kuin nykyinen RogueScript-koodi. Testi ajaa molemmat samalla siemenellä ja vertaa karttoja ruutu ruudulta. Vasta kun ne täsmäävät, RogueScript-versiot poistetaan ja STD 10:n koodilistaus korvataan algoritmin kuvauksella.
- Vanhat isot nimet (`STD.SMOOTH` ym.) antavat latausvirheen, joka neuvoo pienen nimen. Mikään peli ei vielä käytä niitä.
- **Nopeus.** 80×40-kartan `CAVE` mitataan ennen ja jälkeen, ja tulos kirjataan tähän. M 11:n avoin kysymys generoinnin nopeudesta suljetaan.

### 4. Kenttätyyppi ja kenttäytimet

- **Arvo** `Value::Field`: kartan koko ja `Vec<u16>`. Kenttä on arvo eikä tilaa, joten se ei tallennu. Kartan muuttujaan sijoitettu kenttä on virhe.
- **Ytimet** (P3: kokonaislukulaskenta, P5: maailman koordinaatit):

| Ydin | Tulos | Kuvaus |
| --- | --- | --- |
| `value_noise(scale:, octaves: 1, key:)` | field | arvokohina hilasta, smoothstep-interpolointi kokonaisluvuin, oktaavit puolittuvalla painolla; arvoväli kiinteä |
| `gradient(dir: north\|south\|east\|west)` | field | lineaarinen 0–1 kartan yli |
| `gradient(from: area, radius:)` | field | 1 − etäisyys/säde, Chebyshev tai euklidinen (`metric:`) |
| `distance(a: area, for:)` | field | etäisyyskartta alueesta (Dijkstra), skaalattuna `max:`-arvoon |
| `count_around(a: area, r: 1)` | field | naapurilaskenta (luonnoksen esimerkki) |
| `mix(a, b, w)`, `lerp(a, b, t)` | field / number | sekoitus; `lerp` toimii myös luvuilla nuppien alueisiin |
| `curve(f, step: lo..hi)`, `curve(f, hump: lo..hi)` | field | demon porras ja kumpu |
| `normalize(f, in: area = tiles())` | field | venytys alueen omalle välille, vain pyydettäessä (P5) |
| `f.where(väli)` | area | demon `threshold` |
| `sprinkle(a, share:, density: field, spaced: false, key:)` | area | demon maskin `scatter`; järjestys kirjataan speksiin |
| `river(count:, width:, wander:, key:)` | area | demon joki, suunta parametrina |
| `edge(dir)` | area | kartan reunarivi, `path`-päätepisteille |

- **`path(a, b, cost: [alue: hinta, …])`**: painotettu reitinhaku, jossa `none` on este. Ilman `cost`-argumenttia `path` toimii kuten nyt. Päätepisteet ovat argumentteja, eikä `path` aseta nimiöitä (demon puute).
- **`carve(alue, TILE, variant: f)`** valitsee indeksin kentästä (D 7.1). Ilman `variant`-argumenttia tile on sellaisenaan.
- **Kutsukohtainen siemen (P2).** Satunnaisen ytimen siemen on hash(kartan siemen, yritys, avain). Avain on sijoituksen kohteen nimi tai `key:`. Tarkistus varoittaa, jos kahdella satunnaisella kutsulla on sama avain.
- **Testit:**
  - Ytimien testivektorit (vaihe 0).
  - Kahden naapurikartan `value_noise` täsmää reunalla, kun niiden sijainnit ovat vierekkäin.
  - Parametrin muutos ei muuta muiden avainten kenttiä.
  - TUI- ja wasm-kohteen tulos on sama: `rlml-web`-testi ajaa saman vektorin.

### 5. Hylkäysehdot

- **Otsikko:** `generator MINE(depth) size 70x30 attempts 40 else best:`. Myös karttarivi voi antaa ne (`map LEVEL generate MINE(depth: 3) attempts 40`). Karttarivi voittaa.
- **Rungossa:**
  - `require LAUSEKE` keskeyttää epätodella yrityksen heti.
  - `prefer LAUSEKE` kerää pisteet.
  - Hyväksytyistä yrityksistä valitaan ensimmäinen, tai `best of N` jatkaa N hyväksyttyyn ja valitsee parhaan pisteillä.
- **Yritys on eristetty.** Generaattori kirjoittaa vain omaan karttaansa ja sen entiteetteihin (M 6.5), joten hylätty yritys peruutetaan poistamalla kartta ja sen entiteetit ilman tapahtumia. `created`-tapahtumat jonotetaan ja lähetetään vasta hyväksytylle yritykselle.
- **Yrityksen siemen** johdetaan kartan siemenestä ja yrityksen numerosta (luonnos), joten tulos ei riipu siitä, montako yritystä tarvittiin. Tässä vaiheessa toteutetaan myös `seed key(…)`.
- **Yritysten loputtua:**
  - Oletuksena tulee käyttöhetken virhe, jossa kaatumiset luetellaan ehdoittain (`require` rivinumeroineen, esim. `rivi 12: 31/40`).
  - `else KARTTA` lataa piirretyn varakartan.
  - `else best` valitsee yrityksen, joka täytti eniten ehtoja.
- **STD:n ehdot** (`lib/std/gen.rlml`): `REACHABLE(a, b, for:)`, `TILE_SHARE(t, within:)`, `PATH_LENGTH(a, b, for:)` ja `DEAD_ENDS(floor)`.
- **Moottorin kyselyt** `passable(for: LAJI)` ja `reach(from:, for:)`: liikkuminen ja `through`-joukko luetaan entiteetin määrittelystä. `oneway` jätetään myöhemmäksi.
- **Testit:**
  - Ehto, joka vaatii parillisen siemenen, hylkää ja yrittää uudelleen deterministisesti.
  - `else best` toimii.
  - Hylätyn yrityksen entiteetit eivät näy tapahtumissa.
  - Virheilmoitus luettelee kaatumiset.

### 6. Kehitystyökalu

- **`rlml gen PELI KARTTA`** tulostaa generoidun kartan ASCII-muodossa.
  - Valitsimet `--seed S`, `--set wet=0.7` (parametrit) ja `--show water` (paikallinen muuttuja kenttänä tai maskina kuten demon skooppi).
  - `--samples 500` tulostaa hylkäysten osuuden ehdoittain sekä `prefer`-pisteiden ja STD-mittareiden jakaumat (luonnos).
- **Debugger.** Breakpoint generaattorissa toimii jo `--break`-valitsimella. Inspector näyttää `field`- ja `area`-muuttujat karttana.
- **`KEHITYSTYOKALUT.md`** saa luvun generaattoreista. Syntetisaattorinäkymä webissä jätetään myöhemmäksi (ks. Avoimet kysymykset).

### 7. Toteutustesti

- `esimerkit/luolasto`: Rogue-tyyppinen `transient`-luolasto. Generaattori lukee syvyyden `game`-tilasta ja käyttää funktioita `rooms`, `connect`, `place` (prefab-holvi syvyydestä 3) ja `scatter` (hirviöt). Ehtoina ovat `require STD.REACHABLE` ja `prefer STD.PATH_LENGTH`.
- `esimerkit/biomit`: demon kolme patchia (suo, taiga ja tuhkaerämaa) generaattoreina. Pelaaja kulkee niiden läpi portaista.
- Playthrough-transkriptit molemmille. `rlml gen --samples 200` ajetaan kummallekin, ja hylkäysosuudet kirjataan tähän.
- Web-build tehdään yhdestä esimerkistä, ja varmistetaan, että selaimessa syntyy sama kartta kuin TUI:ssa samalla siemenellä.

## Avoimet kysymykset

1. **Syntetisaattorinäkymä.** Päätetty 3.12.2026: nupit ja skooppi tulevat Kartografiin, joka ajaa generaattorit RLML:n wasmilla (RLML-kartografi.md, vaihe 4).
2. **Biomit STD:ssä.** Päätetty 3.12.2026: biomit ja niiden tilet ovat valinnaisessa includessa `lib/std/biomes.rlml` (RLML-kartografi.md, K2).
3. **Kentän resoluutio.** 16 bittiä riittää kynnyksille ja varianteille. Etäisyyskartta tarvitsee kuitenkin skaalauksen (`max:`). Vaihtoehto on erillinen kokonaislukukenttä.
4. **Atlaksen sijainti generaattorissa.** P5 olettaa, että kartan sijainti tunnetaan generoinnissa. Atlas-suunnitelman vaihe 1 määrittelee sen. Siihen asti sijainti on (0, 0).

## Ei tässä suunnitelmassa

- Legendin vaihtelu (`vary`, `?`, `pick`) ja korvaussäännöt (`rules`, `rewrite`) luonnoksen tasoilta 2–3. Niistä tehdään oma suunnitelma, joka käyttää tämän suunnitelman yritys- ja ehtokoneistoa.
- `gates` ja `STD.SOLVABLE`, ehtorivit datassa (`require:`-osio piirretyllä kartalla) ja `oneway`.
- `external`: ohjelman ajo, lupa ja wasm-rajoitus.
- WFC, BSP ja poisson-sijoittelu, jotka luonnos mainitsee matematiikkakirjastossa.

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
generator MARSH(wet: percent = 55%, trees: percent = 40%, reeds: percent = 50%) size 64x30:
    wetness = value_noise(scale: 11, octaves: 3)
    relief = value_noise(scale: 4)
    damp = blend(wetness, relief, 25%)
    moss = damp.above(lerp(62%, 30%, wet))
    water = damp.above(lerp(80%, 50%, wet))
    deep = damp.above(lerp(92%, 64%, wet))
    reedbed = sprinkle(near(water, 1) - water, share: lerp(0%, 70%, reeds))
    birches = sprinkle(tiles() - moss - water, share: lerp(0%, 85%, trees), density: hump(damp, 12%, 42%), spaced: true)
    start = edge(west).choose()
    exit = edge(east).choose()
    trail = path(start, exit, cost: max(field_of(water, 40%), field_of(birches, 50%)), avoid: deep)
    carve(tiles(), GRASS.1..3, by: relief)
    carve(moss, MOSS.1..3, by: damp)
    carve(reedbed, REED)
    carve(water, WATER.1..3, by: damp)
    carve(deep, DEEP)
    carve(birches, BIRCH)
    carve(trail and (water or moss or reedbed), BOARD)
    carve(trail - water - moss - reedbed, TRAIL)
    tile(start, STAIR.up, label: START)
    tile(exit, STAIR.down, label: GOAL)
    require STD.REACHABLE(label(START), label(GOAL), mover: WALKER)
    require STD.TILE_SHARE(at(WATER) or at(DEEP), min: 8%, max: 45%)
```

- Demon `switch` on `if`. Kaksoispari `frozen`/`thawed` on `if`/`else`.
- Nupit ovat parametreja. RLML:n luvut ovat kokonaislukuja, joten nupit ovat `percent`-parametreja. Demon nupin alue `kn('WET', .62, .3)` on `lerp(62%, 30%, wet)`, ja peli voi kytkeä parametrin pelin tilaan (`depth`).
- Kehitystyökalu (vaihe 6) näyttää generaattorin paikallisen muuttujan kenttänä tai maskina. Se vastaa demon skooppia.

**P2. Satunnaisuus kutsukohtaisesti.**
- Generaattorin siemen otetaan pelin virrasta yhdellä nostolla (`seed stream`, oletus) tai johdetaan avaimesta (`seed key(…)`, luonnoksen päätös).
- Jokainen satunnainen ydin saa oman siemenensä: hash(kartan siemen, yrityksen numero, kutsun avain). Avain on oletuksena sen paikallisen muuttujan nimi, johon tulos sijoitetaan, tai `key:`-argumentti.
- Näin yhden parametrin säätö ei sekoita muiden kerrosten arvontaa, kuten demossa. RogueScriptin oma `chance` ja `choose` käyttävät edelleen generaattorin virtaa järjestyksessä.

**P3. Kentän luvut ovat kiintopistettä.**
- `field` on kartan kokoinen ruudukko arvoja 0–100 %, tallennettuna kokonaislukuina 0–65535.
- Ytimet laskevat kokonaisluvuilla, joten TUI ja wasm tuottavat bitilleen saman kartan, eikä liukulukujen järjestystä tarvitse kuvata speksissä.
- RogueScriptissä kentän arvo luetaan prosenttina (`damp[p]`), ja kynnykset ovat prosentteja. RLML:ssä ei ole desimaalilukuja.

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

Järjestys on 0 → 1 → 2 → 3 → 4 → 5 → 5b → 6 → 7. Kukin vaihe on oma committinsa ja jättää testit vihreiksi. Vaiheiden 1–3 jälkeen luolasto on pelattavissa nykyisillä STD-algoritmeilla. Vaiheet 4–5 tuovat demon mallin.

### 0. Speksi

**Tehty 3.12.2026.**
- **Speksi:**
  - RS 2.4–2.6: `require` ja `prefer` varattuina sanoina, parametrin väli `in a..b` ja tyyppi `field`.
  - RS 8.1–8.5: ytimet, kentät, yritykset ja ehdot.
  - M 6.5.1–6.5.3: siemen ja yritykset, kenttien kiintopiste ja ytimien algoritmit.
  - M 9.1 ja 9.3: sanasto, funktiot ja `path` painoineen.
  - STD 10: ehdot ja mittarit, ja entinen koodi ytimien kuvauksena.
  - D 7.1: tilen indeksi kentästä.
  - Muutoslokit.
- **Koodi:**
  - Jäsennin ja tarkistus tuntevat otsikon `attempts`/`best`/`else`/`seed`, rivit `require`/`prefer`, parametrin välin, tyypin `field` (indeksi antaa prosentin) ja satunnaisten ytimien avainsäännön.
  - Uusien funktioiden signatuurit ovat tiedostossa `rs/sigs.rs`. Ajo antaa niistä virheen "not supported yet".
  - STD:n ehdot ovat tiedostossa `lib/std/gen.rlml`.
  - Testit: `tests/gen_syntax.rs`.
- **Poikkeamat suunnitelmasta:**
  - Kentän arvo on prosentti, koska RLML:n luvut ovat kokonaislukuja.
  - `f.where(väli)` on `above`/`below`/`between`.
  - `mix` on `blend`, koska M 4.1 käyttää nimeä `mix` sekoitusfunktiolle.
  - Kumpu on oma ytimensä `hump`.
  - `distance`-kenttä ja `count_around` jäivät pois: `gradient(from:)` kattaa etäisyyden, ja `smooth` naapurilaskennan.
  - `path`-funktion hinnat ovat kenttä (`cost: field`, yhdistelmät `field_of` ja `max`) ja esteet alue (`avoid`).
  - Tilen indeksi valitaan indeksivälistä: `carve(a, GRASS.1..3, by: f)`.
  - Siemenen avaimet ovat lausekkeita, jotta `game.DEPTH.now` kelpaa.
  - Lisäksi `passable` ja `reach` ovat nyt moottorin kyselyjä, ja STD:n ehtojen liikkujaparametri on `mover`, koska `for` on varattu sana.
  - Testivektorit tehdään vaiheissa 3 ja 4, kun ytimet lasketaan.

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

**Tehty 4.12.2026.**
- `load_map` ajaa generaattorin, kun kartan rivi on `generate` (`rt/generate.rs`). Kartta syntyy tyhjänä kerrosten `fill`-arvoilla, argumentit lasketaan latauksessa, ja kartta saa paikkansa uudelleen, kun `transient`-kartta luodaan uudestaan.
- Generoinnin virta korvaa pelin virran rungon ajaksi. Näin myös kortit, pakat, `spawn` ja kyselyjen kopiot nostavat siitä. `seed stream` nostaa pelin virrasta yhden luvun, ja `seed key(…)` tehtiin jo tässä vaiheessa.
- Oikeudet: kirjoitus `game`-tilaan, profiiliin tai muiden karttojen entiteetteihin, `travel`, `control`, `follow` ja `spawn(map:)` ovat käyttöhetken virheitä. Tile- ja nimiökirjoitukset pysyvät omalla kartalla.
- `tile(…, label:)` ja `tag` toimivat nyt. Puuttuva saapumisnimiö nimeää generaattorin.
- Generoidun kartan `tracking` on `false`, ja tallennus säilyttää sen sellaisenaan.
- Testit: `tests/gen_load.rs` (8 testiä).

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

**Tehty 4.12.2026.**
- `rect`, `edge`, `region` (4-naapurusto, kuten M 9.3), `footprint`, `stamp` (paikalliset nimiöt `L.k` ja johtimet, D 8.6) ja `scatter` (varoitus, kun ruudut loppuvat).
- `rect` ei rajaa suorakaidetta kartalle. Siksi STD:n `ROOMS` hylkää reunan yli menevän huoneen.
- `tests/gen_std.rs` ajoi RS 8.1:n `CAVE`-esimerkin STD:n RogueScript-koodilla. Kartta on yhtenäinen, ja tulos on golden-tiedostossa `tests/golden/gen_cave.txt`.

- `rect(k, size)` ja `rect(k, width, height)`.
- `region(p, of:)`: tulvatäyttö 8-naapurustolla, kuten speksi sanoo.
- `footprint(p, at:)` ja `stamp(p, at:)`: prefabin piirretyt ruudut, legendi, nimiöt ja entiteetit (D 8). Prefabin lataus käyttää samaa koodia kuin `map_parts`.
- `scatter(x, count:, in:)`: synnyttää entiteettejä tai kortteja kartalle ja palauttaa kokoelman. Generaattorissa se synnyttää vain generoitavalle kartalle.
- `external` jätetään virheeksi "not supported yet" (ks. Ei tässä suunnitelmassa).
- Kun primitiivit toimivat, `lib/std/gen.rlml` ajetaan ensimmäistä kertaa. Testi `tests/gen_std.rs` generoi RS 8.1:n `CAVE`-esimerkin, tarkistaa yhtenäisyyden ja tallentaa tuloksen golden-tiedostoksi. Golden-tiedostoa tarvitaan vaiheessa 3.

### 3. STD 10:n algoritmit ytimiksi

**Tehty 4.12.2026.**
- Ytimet ovat tiedostossa `rt/kernels.rs`. Ne nostavat generoinnin virrasta samassa järjestyksessä kuin STD 10.2:n koodi.
- Vertailukoodi on testissä nimillä `REF_*`. `the_kernels_draw_as_the_std_code` vertaa karttoja ruutu ruudulta. Seitsemän siemenen ajossa kartat täsmäsivät, ja testissä on kaksi siementä, koska RogueScript-versio on debug-käännöksessä hidas. Golden-kartta ei muuttunut.
- `lib/std/gen.rlml` sisältää enää ehdot ja mittarit. `STD.SMOOTH` ja muut vanhat nimet antavat latausvirheen, joka neuvoo ytimen nimen.
- **Nopeus** (release, 80×40 `CAVE` syvyydellä 3): ytimillä noin 25 ms ja STD-koodilla noin 6,9 s kartta. M 11:n avoin kysymys on suljettu.

- Rustiin tulevat `scatter_tiles`, `smooth`, `rooms`, `connect` ja `place` (moduuli `rt/gen/`).
- **Sama tulos.** Ytimen on käytettävä satunnaisvirtaa samassa järjestyksessä kuin nykyinen RogueScript-koodi. Testi ajaa molemmat samalla siemenellä ja vertaa karttoja ruutu ruudulta. Vasta kun ne täsmäävät, RogueScript-versiot poistetaan ja STD 10:n koodilistaus korvataan algoritmin kuvauksella.
- Vanhat isot nimet (`STD.SMOOTH` ym.) antavat latausvirheen, joka neuvoo pienen nimen. Mikään peli ei vielä käytä niitä.
- **Nopeus.** 80×40-kartan `CAVE` mitataan ennen ja jälkeen, ja tulos kirjataan tähän. M 11:n avoin kysymys generoinnin nopeudesta suljetaan.

### 4. Kenttätyyppi ja kenttäytimet

**Tehty 4.12.2026.**
- `Value::Field` on kartan koko ja `Arc<Vec<u16>>`. Se tallentuu arvona `none`, ja sen sijoitus kartan muuttujaan on käyttöhetken virhe.
- Kenttäytimet, muodot ja kulku ovat tiedostossa `rt/field.rs`: `value_noise`, `gradient` (molemmat muodot), `field_of`, `blend`, `invert`, `min`/`max`, `curve`, `hump`, `normalize`, `above`/`below`/`between`, `lerp`, `sprinkle`, `river`, `components`, `quantile`, `downhill`, `bounds` ja `cells`. Laskenta on kokonaislukuja.
- `passable` ja `reach` lukevat liikkujan entiteetistä tai määrittelyn `movement`-rivistä (`mode`, `through`, `corners`).
- `path(…, cost:, avoid:)` laskee hinnat kymmenesosina, joten ilman kenttää reitti ei muutu.
- `carve(…, TILE.i..j, by: f)` valitsee indeksin kentästä. `GRASS.1..3` on lausekkeena nimikokoelma.
- `f[p]` antaa prosentin.
- Avain on `key:` tai sijoituksen paikallinen nimi. Eval tunnistaa sen kutsun sijainnista.
- Reitti (lista) käy joukko-operaatioissa alueena (`trail - water`).
- **Poikkeamat:**
  - `name_area` jää virheeksi "not implemented yet", koska ajossa ei vielä ole nimettyjä alueita (D 8.11).
  - Maailman origo on (0, 0), kunnes atlas sijoittaa kartat (avoin kysymys 4).
  - Wasm-vertailu jää vaiheeseen 7. Ytimissä ei ole liukulukuja.
- **Havainto:** painottamaton `path` on 8-suuntainen, ja tasatilanne valitsee pienimmän y:n. Siksi suon polku kaartaa ylös (`tests/gen/marsh_dry_7.txt`). Toinen tie-break tai pieni vinoaskeleen lisähinta tekisi suoremman polun. Se on speksin päätös (M 9.3).
- **Testit:** `tests/gen_fields.rs` (RS 8.4:n suo, nupin muutos, muodot ja käyrät, reitit, kenttä kartan muuttujassa) ja testivektorit `tests/gen/` (kaksi suota ja muodot). Lisäksi yksikkötestit muunnoksille ja kohinan saumalle (`rt/field.rs`).

- **Arvo** `Value::Field`: kartan koko ja `Vec<u16>`. Kenttä on arvo eikä tilaa, joten se ei tallennu. Kartan muuttujaan sijoitettu kenttä on virhe.
- **Ytimet** (P3: kokonaislukulaskenta, P5: maailman koordinaatit):

| Ydin | Tulos | Kuvaus |
| --- | --- | --- |
| `value_noise(scale, octaves: 1, key:)` | field | arvokohina hilasta, pehmeä porras kokonaisluvuin, oktaavit puolittuvalla painolla; arvoväli kiinteä |
| `gradient(dir)` | field | lineaarinen 0–100 % kartan yli |
| `gradient(from: area, radius, euclid: false)` | field | 100 % − etäisyys/säde, Chebyshev tai euklidinen |
| `field_of`, `blend`, `invert`, `min`, `max`, `lerp` | field / percent / number | yhdistelmät; `lerp` nuppien alueisiin |
| `curve(f, lo, hi)`, `hump(f, lo, hi, width:)` | field | demon porras ja kumpu |
| `normalize(f, in: area = tiles())` | field | venytys alueen omalle välille, vain pyydettäessä (P5) |
| `f.above(p)`, `f.below(p)`, `f.between(lo, hi)` | area | demon `threshold` |
| `sprinkle(a, share:, density:, spaced: false, key:)` | area | demon maskin `scatter` |
| `river(count, width:, wander:, from:, key:)` | area | demon joki |
| `passable(for:)`, `reach(from:, for:)` | area | STD:n ehtoja varten |

Algoritmit ovat M 6.5.3:ssa.

- **`path(a, b, cost: f, avoid: alue)`**: painotettu reitinhaku (M 9.3). Ilman `cost`-argumenttia `path` toimii kuten nyt. Päätepisteet ovat argumentteja, eikä `path` aseta nimiöitä (demon puute).
- **`carve(alue, TILE.1..3, by: f)`** valitsee indeksin kentästä (D 7.1, M 6.5.3).
- **Kutsukohtainen siemen (P2).** Satunnaisen ytimen siemen on M 6.5.1:n K. Lataus vaatii avaimen jo nyt (vaihe 0).
- **Testit:**
  - Ytimien testivektorit (vaihe 0).
  - Kahden naapurikartan `value_noise` täsmää reunalla, kun niiden sijainnit ovat vierekkäin.
  - Parametrin muutos ei muuta muiden avainten kenttiä.
  - TUI- ja wasm-kohteen tulos on sama: `rlml-web`-testi ajaa saman vektorin.

### 5. Hylkäysehdot

**Tehty 4.12.2026.**
- Yrityssilmukka on tiedostossa `rt/generate.rs`.
  - Ennen ensimmäistä yritystä otetaan tilannekuva pelin tilasta, ja hylätty yritys palauttaa sen. Myös luodut entiteetit, pakkojen nostot, varoitukset, loki ja esitykset peruuntuvat ilman tapahtumia.
  - Yritys k saa siemenen `mix(G, k)`.
  - Jos valittu yritys ei ole viimeksi ajettu, se ajetaan uudelleen samalla siemenellä.
- **`require` ja `prefer`:**
  - Epätosi `require` päättää yrityksen heti ja kirjaa rivin.
  - Läpäistyt `require`-rivit lasketaan.
  - `prefer` lisää pisteisiin luvun tai prosentin.
- **Valinta:**
  - `best M` valitsee suurimmat pisteet, tasatilanteessa aiemman.
  - `else best` valitsee yrityksen, joka läpäisi eniten `require`-rivejä, sitten suurimmat pisteet ja sitten aiemman, ja ajaa sen niin, että `require` ei hylkää.
  - `else KARTTA` lataa piirretyn kartan generoidun kartan paikalle ja nimellä (`World::load_drawn`). Karttarivin `transient` säilyy.
  - Ilman varakeinoa virhe luettelee rivit: `line 107: 20/20`.
- `created`-tapahtumat odottavat koko generoinnin ajan, ja kutsuja (`travel`, `spawn(map:)`, aloitus) lähettää ne hyväksytylle yritykselle.
- **Korjaus:** `STD.TILE_SHARE` vertasi osuutta sadalla kerrottuun määrään. Speksi ja `lib/std/gen.rlml` on korjattu.
- **Poikkeama:** karttarivin `attempts` (`map LEVEL generate MINE(…) attempts 40`) jäi pois, koska RS 8.5 ei määrittele sitä. Yritykset ovat vain generaattorin otsikossa.
- **Testit:** `tests/gen_tries.rs` (7 testiä):
  - Parillinen arvo deterministisesti uudelleenyrityksillä.
  - `else best`.
  - Virheen luettelo.
  - `else KARTTA`.
  - `best`.
  - Hylätyn yrityksen rotta ei synny eikä lähetä `created`-tapahtumaa.
  - Luola STD:n ehdoilla `REACHABLE`, `TILE_SHARE` ja `PATH_LENGTH`.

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

### 5b. Korkeus

**Tehty 5.12.2026.**
- **Tilen `height`:** `height N` ja `height index` tarkistetaan latauksessa.
  - `tile_property` hakee nyt myös indeksivälirivit (`HILL.1..5`), kapein ensin ja tasatilanteessa myöhempi rivi, kuten D 7.1 sanoo. Aiemmin välirivit eivät toimineet ajossa lainkaan, joten korjaus koskee myös `blocks`-, `only`- ja lippuominaisuuksia.
  - Tilen korkeus muistetaan (`World::tile_heights`).
- **Ruudun korkeus** on oma arvo tai kerrosten summa ilman `pass`-kerroksia (`rt/height.rs`, `World::cell_height`).
- **Oma korkeus:**
  - `MapState::heights` on harva ja lukujärjestyksessä.
  - `heights_changed` kirjaa pelin muutokset kuten `changed`, joten uudelleenlataus ja tallennuksen lataus yhdistävät korkeudet piirrokseen (M 5.7, speksiin lisätty).
  - Tallennus kirjoittaa kentät vain, kun niitä on, joten vanhat tallennukset latautuvat.
- **Legendi ja `at:`:** `height N` jäsennetään ja tarkistetaan, ja prefabin `stamp` painaa sen.
- **Kyselyt:** `height`, `heights(levels:)` ja `set_height` kummassakin muodossa. Generaattorissa `set_height` kirjoittaa vain omalle kartalleen, ja yrityksen tilannekuva peruu sen.
- **STD:** `lib/std/move.rlml` saa vakion `CLIMB 0`, kyselyn `CLIMB_WAIT` ja odotuksen `STEP`-komentoon.
  - Speksistä poiketen odotus on ehdollinen (`if climb > 0: wait climb`), koska `wait 0` maksaa silti mikroaskeleen. STD 5 on korjattu samaan muotoon.
  - `rlml-app`:n breakpoint-testin rivinumero siirtyi (59 → 74).
- **Testit:** `tests/height.rs` (6 testiä):
  - Tilet, indeksit, summa, `pass`-kerros ja omat korkeudet.
  - Vierivä kivi ja `heights`.
  - `set_height` ja `none`, tallennus ja lataus.
  - Generaattori maalaa kentästä.
  - Nousun hinta `override STD.CLIMB 30` -rivillä ja ilmainen lasku.
  - Latausvirheet.
- **Jäi:**
  - Biomien maalarit tehdään biomien yhteydessä.
  - Kartografin legendin jäsennin (`src/rlml.js`) ei vielä tunne `height`-määrettä, vaan lukisi sen tileksi. Tämä korjataan Kartografin seuraavassa vaiheessa.
  - Paperityylin piirto on avoin kysymys (D 13).

Käyttäjän päätös 4.12.2026: korkeutta tarvitaan visualisointiin, liikkeen hintaan ja vieriviin kiviin. Korkeus tulee sekä tileistä että ruudun omasta arvosta, se on kokonaislukutasoja, ja kerrosten tilekorkeudet lasketaan yhteen. Speksi on kirjoitettu samana päivänä: D 7.5, D 8.2, D 8.9, M 3.1, M 9.1, M 9.3, RS 8.4 ja STD 5 sekä avoin kysymys D 13. Signatuurit ovat tiedostossa `rs/sigs.rs`, ja ajo antaa niistä toistaiseksi virheen "not implemented yet".

- **Tilen ominaisuus.**
  - `tiles`-rivin `height N` ja `height index` jäsennetään ja tarkistetaan (kokonaisluku, myös negatiivinen).
  - Haku käyttää samaa portaata kuin `blocks`, ja tulos muistetaan kuten `flags`.
  - Ruudun tilekorkeus on kerrosten summa, eikä `pass`-kerros osallistu siihen.
- **Ruudun oma korkeus.**
  - `MapState` saa harvan taulun `heights: Vec<((i32, i32), i64)>`, joka tallentuu karttana (`save.rs`).
  - Legendin ja `at:`-rivin `height N` jäsennetään `place_row`-funktiossa. Prefabin `stamp` painaa omat korkeudet, ja rivi ilman määrettä jättää alla olevan.
  - Kehitystilan uudelleenlataus (M 5.7) säilyttää pelin asettamat korkeudet kuten muutetut ruudut.
- **Kyselyt ja muutos.**
  - `height(p)`.
  - `heights(levels:)` muuntaa tasot kentäksi kuten M 9.3 kuvaa.
  - `set_height(a, n)` ja `set_height(a, by: f, levels: a..b)`. Generaattorissa ne kirjoittavat vain omalle kartalleen (`gen_may_write_map`).
- **STD.**
  - `lib/std/move.rlml` saa vakion `CLIMB 0`, kyselyn `CLIMB_WAIT` ja odotuksen `STEP`-komentoon (STD 5).
  - Odotus tulee vasta tässä vaiheessa, koska `height` ei vielä toimi ajossa.
- **Biomit.** STD 10.3:n maalarit voivat antaa `HEIGHT`-kentästä ruuduille omat korkeudet, jolloin Kartografin ja pelin rinteet näkyvät samasta tiedosta. Tämä tehdään biomien yhteydessä.
- **Visualisointi.**
  - ASCII valitsee merkin indeksistä jo nyt.
  - Paperityylin rinnevarjostus ja korkeuskäyrät ovat avoin kysymys (D 13). Kartografi lukee korkeudet wasm-rajapinnan kautta (RLML-kartografi.md, vaihe 3).
  - Kartografissa korkeuskäyrät kytketään päälle ja pois, ja oletus on pois päältä (käyttäjän päätös 4.12.2026, RLML-kartografi.md vaihe 4).
- **Testit** (`tests/height.rs`):
  - Tilekorkeus portaalta, indeksistä ja kerrosten summana.
  - Legendin ja `at:`-rivin oma korkeus voittaa tilekorkeuden, ja `set_height(…, none)` palauttaa sen.
  - `heights()` venyttää ja `levels` rajaa.
  - Tallennus ja lataus säilyttävät omat korkeudet.
  - `STEP` maksaa `CLIMB`-asetuksella nousun mutta ei laskua.
  - Vierivä kivi kulkee `downhill(…, heights())` kuoppaan.
  - Generaattori maalaa korkeuden kentästä (`set_height(…, by:)`).

### 6. Kehitystyökalu

**Tehty 5.12.2026.**
- **`rlml gen PELI KARTTA`** (`crates/rlml/src/main.rs`) ja ytimen `rt::generate::preview`.
  - Kartta tehdään yksinään pelin tilaan ilman aloituskarttaa (`World::new_record`, M 5.1:n vaiheet 1–4) ja piirretään pelin ASCII-tyylillä entiteetteineen.
  - Ensimmäinen rivi kertoo generaattorin, siemenen, valitun yrityksen ja pisteet, ja toinen hylkäykset riveittäin.
- **`--set NIMI=ARVO`** (`World::gen_set`) korvaa karttarivin argumentin nimellä. Positionaaliset argumentit nimetään ensin parametrien mukaan.
- **`--show NIMI`** ottaa valitun yrityksen paikallisen nimen (`World::gen_show`) tai kartan muuttujan. Kenttä näkyy numeroina 0–9 ja alue merkkeinä `#`.
- **`--samples N`** generoi N karttaa peräkkäisistä siemenistä `--seed`-arvosta alkaen ja tulostaa yritykset, valintatavat, hylkäysten osuuden riveittäin ja `prefer`-pisteiden jakauman (min, mediaani, max).
  - Poikkeama: STD:n mittareita ei lasketa erikseen. Ne näkyvät, kun generaattori käyttää niitä `prefer`-rivillä.
- **Debugger:** `Stop::pictures` sisältää paikalliset kentät ja alueet kuvina, ja `:locals.NIMI` näyttää kuvan.
- **Dokumentaatio:** `KEHITYSTYOKALUT.md` sai luvun Generaattorit ja pikaoppaan rivit. Myös README on päivitetty.
- **Testit:** `crates/rlml/tests/gen.rs` (tuloste, `--show`, `--samples`, tuntematon parametri) ja `tests/gen_fields.rs` (breakpoint näyttää kentän ja alueen).

- **`rlml gen PELI KARTTA`** tulostaa generoidun kartan ASCII-muodossa.
  - Valitsimet `--seed S`, `--set wet=0.7` (parametrit) ja `--show water` (paikallinen muuttuja kenttänä tai maskina kuten demon skooppi).
  - `--samples 500` tulostaa hylkäysten osuuden ehdoittain sekä `prefer`-pisteiden ja STD-mittareiden jakaumat (luonnos).
- **Debugger.** Breakpoint generaattorissa toimii jo `--break`-valitsimella. Inspector näyttää `field`- ja `area`-muuttujat karttana.
- **`KEHITYSTYOKALUT.md`** saa luvun generaattoreista. Syntetisaattorinäkymä webissä jätetään myöhemmäksi (ks. Avoimet kysymykset).

### 7. Toteutustesti

**Tehty 5.12.2026.**
- **`esimerkit/luolasto`:**
  - `transient`-kartta `DUNGEON`, jonka generaattori `ROGUE_LEVEL` lukee syvyyden `game.DEPTH.now`-kentästä (`seed key`, `attempts 30 best 3`).
  - Tason osat: `rooms`, `connect`, `place(VAULT)` syvyydestä 3 ja `scatter(RAT, count: depth..depth + 2)`.
  - Ehdot `require halls.count >= 4` ja `require STD.REACHABLE` sekä `prefer STD.PATH_LENGTH`.
  - Portaiden alas `on enter` -käsittelijä kasvattaa syvyyttä ennen STD:n `after enter` -uloskäyntiä, joten `travel` generoi jo uuden syvyyden tason.
  - Pohja (käyttöliittymä, tyyli ja tekstit) on minipelistä.
- **`esimerkit/biomit`:**
  - Generaattorit `MARSH` (RS 8.4), `TAIGA` ja `ASHLANDS` nuppeineen.
  - Polku itään lasketaan ennen maalausta (`path(…, cost:, avoid:)`). Suon yli polku kulkee laudoilla (`TRAIL.boards`) ja laavan yli kuorena (`LAVA.crust`).
  - Itäreunan portaat vievät kehänä takaisin suolle.
  - Sankarilla on `movement corners true`, koska kahdeksansuuntaisen polun vinoaskel veden tai laavan yli ei muuten kanna.
- **Testit:**
  - Golden-transkriptit `tests/golden/luolasto.txt` ja `biomit.txt` (`run_mini.rs`), joissa tallennus ja lataus jokaisella vuorolla ja syötelokin toisto.
  - Läpipeluu reitinhaulla `tests/examples_gen.rs`: portaat alas tekevät uuden, syvemmän tason, ja sama syvyys on toisessa pelissä sama taso. Holvi ja kulta ilmestyvät syvyydestä 3, ja rottia on syvyys–syvyys+2. Maastot kiertävät suolta taigan ja tuhkan kautta takaisin, ja suo säilyy.
- **`rlml gen --samples 200`** (release, siemenet 1–200):

| Kartta | Yrityksiä karttaa kohden (enintään) | Hylkäykset | Valinta | Aika |
| --- | --- | --- | --- | --- |
| `DUNGEON` | 3,0 (3), `best 3` | ei yhtään | 200 hyväksytty, pisteet 11–67, mediaani 41 | 1,0 s |
| `MARSH_MAP` | 1,4 (5) | `REACHABLE` 1,1 %, `TILE_SHARE` 25,4 % | 200 hyväksytty | 1,7 s |
| `TAIGA_MAP` | 1,0 (3) | `REACHABLE` 3,4 % | 200 hyväksytty | 1,0 s |
| `ASH_MAP` | 1,0 (1) | ei yhtään | 200 hyväksytty | 4,6 s |

  Ennen kulmasääntöä tuhkaerämaa hylkäsi 98 % ja suo 21 % yrityksistä `REACHABLE`-ehdolla (vinoaskel laavan tai veden yli).
- **Selain:**
  - Wasm-moduuli käännettiin Nodelle (`wasm-bindgen --target nodejs`).
  - `WebGame` ja natiivi `Game` piirsivät molemmista esimerkeistä siemenellä 7 bitilleen samat solut: aloituskartan generoinnin, kaksi askelta ja yhden askeleen.
  - Natiivi puoli on testi `the_generation_examples_draw` (`crates/rlml-web/tests/web.rs`), joka kirjoittaa solut, kun `RLML_WEB_DRAW_OUT` on annettu.
  - Pages julkaisee luolaston osoitteeseen `/luolasto/`.
- **Löydetyt viat:**
  - Nimiö, joka on myös yleinen nimi (`label: EXIT`, STD:n komponentti), jäi asettamatta mitään ilmoittamatta. Se on nyt latausvirhe ja käyttöhetken virhe. RS 8.4:n esimerkissä nimiö on nyt `GOAL`.
  - Aloitushaku (`at START`) ei hyväksynyt generoidun kartan nimiötä.
  - `passable` ja `reach` eivät lukeneet perittyä `movement`-riviä (`extends`).
- **Ei tehty:** web-vertailu ei ole CI:ssä, koska Check- ja Pages-työnkuluissa ei ole Nodea. Se on yllä kuvattu kertaluonteinen tarkistus.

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

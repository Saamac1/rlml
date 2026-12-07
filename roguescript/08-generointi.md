[RLML](../README.md) › [RogueScript](README.md)

# 8. Generointi

## 8.1 Generaattorit

Generaattori on funktio, joka rakentaa kartan moottorin primitiiveillä ja ytimillä (luvut [8.3](#83-ytimet) ja [8.4](#84-kentät)). Sen satunnaisuus tulee generoinnin siemenestä, joten sama siemen tuottaa saman kartan (luku [8.5](#85-yritykset-ja-ehdot)).

```roguescript
generator CAVE(depth: number) size 80x40 attempts 20:
    map.DEPTH = depth
    carve(tiles(), WALL)
    scatter_tiles(FLOOR, 45%)
    repeat 4:
        smooth(floor: FLOOR, wall: WALL)
    for room in rooms(count: 6..10, width: 4..9, height: 4..7):
        carve(room, FLOOR)
    if depth >= 3 and chance(30%):
        place(VAULT, area: at(WALL))
    connect(floor: FLOOR)
    entry = at(FLOOR).choose()
    tile(entry, STAIR.up, label: START)
    far = at(FLOOR) - near(entry, 10)
    require far.count > 0
    stairs = far.choose()
    tile(stairs, STAIR.down, label: STAIRS_DOWN)
    scatter(SPAWN.CAVE, count: 5..8, in: at(FLOOR) - near(label(START), 10))
```

- **Koko.** `size 80x40` antaa kartan koon. Leveys ja korkeus voivat olla myös generaattorin `number`-parametreja, jolloin karttarivi tai työkalu valitsee koon:
  ```roguescript
  generator MEADOW(width: number in 16..256 = 64, height: number in 10..120 = 30) size width x height:
      carve(tiles(), GRASS)
  ```
  Parametrit lasketaan ennen kuin kartta luodaan. Sivun pituus on 1–4096. Muu kuin luku tai liian pitkä sivu on käyttöhetken virhe. Työkalut (`rlml gen`, Kartografi) näyttävät koon parametrien oletuksista.
- `tile(paikka, TILE, layer: KERROS, label: NIMIÖ)` asettaa ruudun tilen. Ilman `layer`-argumenttia `tile` menee oletuskerrokseen, ja `none` tyhjentää kerroksen.
- **Saapumiskohdat.** Generoidulla kartalla ei ole legendiä, joten generaattori nimeää saapumiskohdat itse: `START` ja muut nimiöt, joihin `travel` vie (`tile(…, label:)` tai `tag`, luku [6.4](06-ruudut-ja-paikkahaku.md#64-siirtyminen-kartalta-toiselle)).
- `place(PREFAB, area: …)` painaa prefabin karttaan kohtaan, jossa sen kaikki piirretyt ruudut mahtuvat joukkoon. Sijoitusehto on generaattorin logiikkaa: prefab kuvaa datassa vain muotonsa, ja generaattori päättää, sijoitetaanko se (`if depth >= 3 and chance(30%):` yllä). `place` tulee ennen `connect`-kutsua, jotta prefab liittyy käytäviin.
- `require` hylkää yrityksen, jos portaille ei jää paikkaa kauempana kuin 10 ruutua, ja `attempts 20` yrittää uudelleen (luku [8.5](#85-yritykset-ja-ehdot)).
- Kartan muuttujat (`map.DEPTH`) asetetaan generaattorissa. Huoneluettelon voi tallentaa kartan muuttujaan listana (`map.ROOMS = rooms(…)`), jolloin logiikka löytää huoneet myöhemmin.
- **Entiteetit.** Generaattori voi synnyttää entiteettejä generoitavalle kartalle (`spawn`, `scatter`) ja kirjoittaa niiden kenttiä, koska ne kuuluvat karttaan. Muiden karttojen entiteetit ja `game`-tila ovat sille vain luettavia (moottoridokumentti, luku [6.5](../moottori/06-ajo.md#65-generointi)).

## 8.2 Generoitu kartta

Generoitu kartta määritellään RogueScriptissä yhdellä rivillä. Se on samaa lajia kuin datan piirretty kartta, joten siihen viitataan samoin (`game`-lohkon `start`, `travel`).

```roguescript
map LEVEL.CAVE generate CAVE(depth: 3)
```

**Pysyvyys.** Kartta säilyy vierailujen välillä: paluu löytää sen sellaisena kuin se jäi. Sana `transient` ennen `generate`-sanaa tekee kartasta kertakäyttöisen, joka hylätään pelaajan lähtiessä ja generoidaan uudelleen seuraavalla saapumisella, esimerkiksi satunnaiselle kohtaamiskartalle:

```roguescript
map ENCOUNTER transient generate FIELD(depth: 1)
```

Argumentit ovat vakiolausekkeita, jotka lataus laskee. Prefabin parametrit käyttävät samaa lausekekieltä (avoin kysymys, luku [13](13-avoimet-kysymykset.md)).

**Pelin tila generaattorissa.** Generaattori näkee `game`-tilan sillä hetkellä, kun kartta luodaan. Tilasta riippuva taso luetaan siksi generaattorin rungossa, ja argumentit pysyvät vakioina. Rogue-tyyppinen luolasto on yksi `transient`-kartta, jonka generaattori lukee syvyyden `game`-tilasta ja jonka `travel` luo uudelleen jokaisella siirtymällä (luku [6.4](06-ruudut-ja-paikkahaku.md#64-siirtyminen-kartalta-toiselle)):

```roguescript
map DUNGEON transient generate ROGUE_LEVEL()

generator ROGUE_LEVEL() size 80x21 seed key(game.DEPTH.now):
    depth = game.DEPTH.now
    carve(tiles(), ROCK)
    // …
```

## 8.3 Ytimet

Raskaat generointialgoritmit ovat moottorin ytimiä, joiden nimet ovat pieniä. Ytimen algoritmi ja satunnaisuuden käyttö on kuvattu moottoridokumentissa (luku [6.5](../moottori/06-ajo.md#65-generointi)) niin tarkasti, että sama siemen tuottaa saman kartan kaikissa toteutuksissa. Vakiokirjastossa ovat generoinnin ehdot ja mittarit (vakiokirjasto, luku [10](../vakiokirjasto/10-generointi.md)). Peli voi kirjoittaa omat algoritminsa ytimien ja primitiivien päälle.

| Ydin | Merkitys |
| --- | --- |
| `scatter_tiles(t, share, area: area = tiles())` | jokainen ruutu muuttuu `t`:ksi todennäköisyydellä `share`, lukujärjestyksessä generoinnin virrasta |
| `smooth(floor, wall, area: area = tiles())` | yksi solukkoautomaatin kierros: ruutu on `wall`, jos 8 naapurista enintään 3 on `floor`, ja `floor`, jos vähintään 5; muuten se pysyy. Kartan ulkopuoli ja muut tilet lasketaan seinäksi. |
| `rooms(count, width, height, area: area = tiles())` | suorakaiteet, jotka eivät mene päällekkäin ja joiden välissä on vähintään yhden ruudun rako; palauttaa listan `list area` mutta ei kaiva |
| `connect(floor, with: name = floor)` | yhdistää `floor`-alueet L-muotoisilla käytävillä, jotka kaivetaan `with`-tilellä; alueet käsitellään lukujärjestyksessä |
| `place(p, area: area = tiles()) -> area` | arpoo kohdan, jossa prefabin piirretyt ruudut mahtuvat joukkoon, ja painaa sen; palauttaa peitetyn alueen tai `none` |

Joukon parametri on nimeltään `area`, koska `in` on varattu sana eikä kelpaa paikalliseksi nimeksi (luku [2.4](02-yleinen-syntaksi.md#24-varatut-sanat-ja-paikalliset-nimet)). Vakiokirjaston entiset isot nimet (`STD.SMOOTH` ja muut) ovat latausvirheitä, jotka neuvovat pienen nimen.

**Ulkoinen generaattori.** `external("tools/wfc", depth: depth)` ajaa pelin kansiossa olevan ohjelman ja painaa sen tuottaman kartan karttaan kuten `stamp`. Ohjelma tulostaa samanlaisen karttatiedoston kuin piirretty kartta (otsikko `map NIMI`, piirros, `legend:` ja `vars:`, dataformaatit luku [8.1](../dataformaatit/08-kartat-ja-prefabit.md#81-karttatiedosto)), joten tulosteen voi tallentaa ja tarkistaa kuten minkä tahansa kartan. `external` palauttaa `false`, jos ohjelmaa ei voi ajaa, joten generaattori voi siirtyä RogueScript-varaversioon:

```roguescript
generator CAVE(depth: number) size 80x40:
    if not external("tools/wfc", depth: depth):
        carve(tiles(), WALL)
        scatter_tiles(FLOOR, 45%)
        repeat 4:
            smooth(floor: FLOOR, wall: WALL)
        connect(floor: FLOOR)
```

Ohjelman kutsu, lupa ja virheet kuvataan moottoridokumentin luvussa [9.3](../moottori/09-moottorin-funktiot-ja-tapahtumat.md#93-funktiot).


## 8.4 Kentät

Kenttä (`field`, luku [2.6](02-yleinen-syntaksi.md#26-tyypit)) on kartan kokoinen ruudukko arvoja 0–100 %. Kentistä tehdään maasto: kohina antaa kosteuden tai korkeuden, kynnys tekee siitä alueen, ja alueet maalataan tileiksi. Esimerkki on suo, jonka nupit ovat generaattorin parametreja:

```roguescript
generator MARSH(wet: percent = 55%, trees: percent = 40%) size 64x30:
    wetness = value_noise(scale: 11, octaves: 3)
    relief = value_noise(scale: 4)
    damp = blend(wetness, relief, 25%)
    water = damp.above(lerp(80%, 50%, wet))
    deep = damp.above(lerp(92%, 64%, wet))
    birches = sprinkle(tiles() - water, share: lerp(0%, 85%, trees), density: hump(damp, 12%, 42%), spaced: true)
    start = edge(west).choose()
    exit = edge(east).choose()
    trail = path(start, exit, cost: max(field_of(water, 40%), field_of(birches, 50%)), avoid: deep)
    carve(tiles(), GRASS.1..3, by: relief)
    carve(water, WATER.1..3, by: damp)
    carve(deep, DEEP)
    carve(birches, BIRCH)
    carve(trail and water, BOARD)
    carve(trail - water, TRAIL)
    tile(start, STAIR.up, label: START)
    tile(exit, STAIR.down, label: GOAL)
    require STD.REACHABLE(label(START), label(GOAL), mover: WALKER)
    require STD.TILE_SHARE(at(WATER) or at(DEEP), min: 8%, max: 45%)
```

| Ydin | Tulos | Merkitys |
| --- | --- | --- |
| `value_noise(scale, octaves: 1, key:)` | `field` | arvokohina: `scale` on hilan väli ruutuina, ja jokainen oktaavi puolittaa välin ja painon |
| `gradient(dir)` | `field` | 0 % yhdellä reunalla ja 100 % suunnan `dir` reunalla |
| `gradient(from: area, radius, euclid: false)` | `field` | 100 % alueessa, laskee nollaan etäisyydellä `radius`; etäisyys on Chebyshev, tai euklidinen, kun `euclid` on tosi |
| `field_of(a, v)` | `field` | `v` alueessa `a`, muualla 0 % |
| `blend(a, b, w)` | `field` | `a` ja `b` sekoitettuna: `w` = 0 % on `a`, 100 % on `b` |
| `invert(f)` | `field` | 100 % − arvo |
| `min(a, b)`, `max(a, b)` | `field` | pienempi tai suurempi arvo ruuduittain |
| `curve(f, lo, hi)` | `field` | nousee pehmeästi nollasta täyteen, kun arvo kulkee välin `lo`–`hi` |
| `hump(f, lo, hi, width: 12%)` | `field` | täysi välillä `lo`–`hi`, ja laskee pehmeästi nollaan kummallakin puolella leveydellä `width` |
| `normalize(f, in: area = tiles())` | `field` | venyttää alueen pienimmän ja suurimman arvon välille 0–100 % |
| `f.above(p)`, `f.below(p)`, `f.between(lo, hi)` | `area` | ruudut, joiden arvo on vähintään `p`, alle `p` tai välillä `lo` ≤ arvo < `hi` |
| `lerp(a, b, t)` | `percent` tai `number` | `a + (b − a) · t`; nupin muunto ytimen parametriksi |
| `sprinkle(a, share, density:, spaced: false, key:)` | `area` | jokainen alueen ruutu todennäköisyydellä `share`, kerrottuna kentän `density` arvolla; `spaced` jättää valittujen väliin vähintään yhden ruudun |
| `river(count, width: 1..1, wander: 50%, from: north, key:)` | `area` | joet reunalta `from` vastakkaiselle reunalle; `wander` on sivuaskeleen todennäköisyys rivillä |

Muotoja ja nimiä varten on lisäksi:

| Funktio | Tulos | Merkitys |
| --- | --- | --- |
| `components(a)` | `list area` | alueen yhtenäiset osat suurimmasta alkaen, esimerkiksi saaret |
| `quantile(f, a, p)` | `percent` | kentän arvo, jota osuus `p` alueen ruuduista ei ylitä; saaren ylimmät 10 % ovat `f.above(quantile(f, saari, 90%)) and saari` |
| `downhill(from, f, until:)` | `area` | jyrkimmän laskun reitti, esimerkiksi joki vuorelta mereen |
| `bounds(a)` | `area` | rajaava suorakaide |
| `cells(size, key:)` | `list pos` | yksi arvottu piste jokaista maailman `size` × `size` -solua kohden; saarten keskipisteet, jotka jatkuvat lehtirajan yli |
| `name_area(a, NIMI, exact: false, text: "…")` | — | nimetty alue (dataformaatit, luku [8.11](../dataformaatit/08-kartat-ja-prefabit.md#811-nimetyt-alueet-areas)); `text` on näkyvä nimi, jos kielitiedostossa ei ole sitä |

- **Saman kentän ruudut.** Kentät ja alueet kuuluvat generoitavalle kartalle. Kahden eri kokoisen kartan kenttää ei voi yhdistää.
- **Avain.** Satunnainen ydin (`value_noise`, `sprinkle` ja `river`) saa satunnaisuutensa avaimesta, ei generoinnin virrasta. Avain on sen paikallisen nimen nimi, johon tulos sijoitetaan (`wetness` yllä), tai argumentti `key: "…"`. Ilman kumpaakaan kutsu on latausvirhe. Avaimen ansiosta yhden kerroksen muutos ei sekoita muiden kerrosten arvontaa, ja sama avain antaa saman kohinan kaikkialla (moottoridokumentti, luku [6.5.1](../moottori/06-ajo.md#651-siemen-ja-yritykset)).
- **Maailman koordinaatit.** `value_noise` ja `sprinkle` laskevat arvon ruudun maailman koordinaatista, joten atlaksen naapurilehdet jatkavat samaa maastoa, kun ne generoidaan samalla siemenellä (moottoridokumentti, luku [6.5.2](../moottori/06-ajo.md#652-kentät)). Kohinan arvoväli on kiinteä, joten kenttää ei venytetä kartan omalle välille. Venytys tehdään vain pyydettäessä (`normalize`).
- **Tilen indeksi kentästä.** `carve(alue, GRASS.1..3, by: f)` valitsee ruudun tilen indeksin kentän arvosta: arvo 0–33 % antaa `GRASS.1`, 33–67 % `GRASS.2` ja loput `GRASS.3` (dataformaatit, luku [7.1](../dataformaatit/07-tilet-maastokerrokset-tilejoukot-ja-ominaisuudet.md#71-tilen-nimi-muunnelma-ja-indeksi)).
- **Korkeus.** Kentät ovat olemassa vain generoinnin ajan. Korkeus, jota peli lukee myöhemmin, maalataan karttaan joko tilen indeksinä (`carve(maa, HILL.1..5, by: korkeus)`, kun tilellä on `height index`) tai ruudun omana korkeutena: `set_height(maa, by: korkeus, levels: 0..9)`. Pelin aikana `height(p)` ja `heights()` lukevat sen, esimerkiksi vierivälle kivelle `downhill(kivi.at, heights())` (dataformaatit, luku [7.5](../dataformaatit/07-tilet-maastokerrokset-tilejoukot-ja-ominaisuudet.md#75-tilen-ominaisuudet-tiles), moottoridokumentti, luku [9.3](../moottori/09-moottorin-funktiot-ja-tapahtumat.md#93-funktiot)).
- **Painotettu reitti.** `path(a, b, cost: f, avoid: alue)` laskee askeleen hinnaksi 1 + f / 10 %, eli 100 % on kymmenen lisäaskelta. `avoid`-alueen ruudut ovat esteitä (moottoridokumentti, luku [9.3](../moottori/09-moottorin-funktiot-ja-tapahtumat.md#93-funktiot)).

## 8.5 Yritykset ja ehdot

Generaattori voi hylätä tuloksensa ja yrittää uudelleen. Otsikon sanat tulevat koon jälkeen tässä järjestyksessä, ja kaikki ovat valinnaisia:

```
generator NIMI(parametrit) size LxK attempts N best M else best|KARTTA seed stream|key(ARVOT):
```

| Osa | Merkitys |
| --- | --- |
| `attempts N` | yritysten enimmäismäärä; oletus 1 |
| `best M` | jatkaa, kunnes M yritystä on hyväksytty, ja valitsee niistä suurimman `prefer`-pisteen; tasatilanteessa aiemman. Ilman sitä ensimmäinen hyväksytty kelpaa. |
| `else best` | jos kaikki yritykset hylätään, valitaan yritys, joka pääsi pisimmälle (eniten läpäistyjä `require`-rivejä, sitten pisteet, sitten aiempi) ja ajetaan uudelleen ehdoista välittämättä |
| `else KARTTA` | jos kaikki yritykset hylätään, ladataan piirretty varakartta |
| `seed stream` | oletus: siemen otetaan pelin virrasta yhdellä nostolla |
| `seed key(…)` | siemen johdetaan pelin siemenestä, kartan nimestä ja luetelluista arvoista kuluttamatta pelin virtaa |

- **`require EHTO`** hylkää yrityksen heti, kun ehto on epätosi, eikä yrityksen loppua ajeta.
- **`prefer LUKU`** lisää luvun tai prosentin yrityksen pisteisiin. Pisteet ratkaisevat vain `best`- ja `else best` -valinnan.
- **Ilman varakeinoa** yritysten loppuminen on käyttöhetken virhe. Se luettelee kaatumiset riveittäin (`rivi 12: 31/40`), jotta vika löytyy generaattorista.
- **Yritys on eristetty.** Generaattori kirjoittaa vain omaan karttaansa (moottoridokumentti, luku [6.5](../moottori/06-ajo.md#65-generointi)), joten hylätty yritys ei jätä jälkiä: sen kartta ja entiteetit poistetaan ilman tapahtumia. Hyväksytyn yrityksen entiteettien `created`-tapahtumat lähetetään vasta valinnan jälkeen.
- **Avaimellinen siemen.** `seed key(game.DEPTH.now)` antaa saman tason samalla syvyydellä riippumatta siitä, missä järjestyksessä tasoilla käydään, ja siemenen voi jakaa toiselle pelaajalle. Avaimet ovat lausekkeita, jotka lasketaan generoinnin alussa kuten rungon lausekkeet: parametreja, `game`-tilaa, lukuja, prosentteja, nimiä tai tekstejä. Ilman avainta (`seed stream`) taso riippuu pelin kulusta kuten muukin satunnaisuus.

`require` ja `prefer` ovat sallittuja vain generaattorin rungossa. Generaattorin kutsuma `fn` ei voi hylätä yritystä, mutta se voi palauttaa totuusarvon, jonka generaattori tarkistaa.
---

← [7. Komennot ja tekoäly](07-komennot-ja-tekoaly.md) · [Sisällys](README.md) · [9. Kohtaukset ja aikajanat](09-kohtaukset-ja-aikajanat.md) →

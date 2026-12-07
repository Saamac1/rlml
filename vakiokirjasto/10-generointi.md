[RLML](../README.md) › [RLML-vakiokirjasto (STD)](README.md)

# 10. Generointi

Generoinnin algoritmit ovat moottorin ytimiä (RogueScript, luku [8.3](../roguescript/08-generointi.md#83-ytimet), ja moottoridokumentti, luku [6.5.3](../moottori/06-ajo.md#653-ytimet)). STD:ssä ovat generoinnin ehdot ja mittarit, joita generaattori käyttää `require`- ja `prefer`-riveillä (RogueScript, luku [8.5](../roguescript/08-generointi.md#85-yritykset-ja-ehdot)). Luvussa ovat myös ytimien entinen RogueScript-koodi, joka kuvaa niiden satunnaisuuden käytön, sekä biomit ja merikartta.

## 10.1 Ehdot ja mittarit

| Kysely | Palauttaa |
| --- | --- |
| `REACHABLE(a, b, mover: name = none) -> bool` | pääseekö alueesta `a` alueeseen `b` liikkujan `mover` tavalla (`reach`) |
| `TILE_SHARE(h: area, min: percent = 0%, max: percent = 100%) -> bool` | onko alueen osuus kartasta välillä `min`–`max` |
| `PATH_LENGTH(a, b) -> number` | lyhimmän reitin askeleet alueesta `a` alueeseen `b`, tai 0 ilman reittiä |
| `DEAD_ENDS(floor: name) -> number` | `floor`-ruudut, joilla on kahdeksasta naapurista vain yksi `floor`-ruutu |

Ehdot ovat tavallisia kyselyjä, joten moottori ei tiedä niiden merkitystä. Peli voi korvata ehdon (`override`, luku [11](11-korvaaminen.md)) tai kirjoittaa omansa. Generaattorissa ei vielä ole pelaajaa, joten `mover` ottaa liikkujan määrittelyn nimen, esimerkiksi `WALKER`.

```roguescript
namespace STD

query REACHABLE(a: area, b: area, mover: name = none) -> bool:
    return (b and reach(a, for: mover)).count > 0

query TILE_SHARE(h: area, min: percent = 0%, max: percent = 100%) -> bool:
    cells = tiles().count
    return h.count >= cells * min and h.count <= cells * max

query PATH_LENGTH(a: area, b: area) -> number:
    return path(a, b).count

query DEAD_ENDS(floor: name) -> number:
    cells = at(floor)
    return (cells where ((near(it, 1) - it) and cells).count == 1).count
```

## 10.2 Ytimien entinen koodi

Ytimet `scatter_tiles`, `smooth`, `rooms`, `connect` ja `place` olivat ennen STD:n funktioita `SCATTER_TILES`, `SMOOTH`, `ROOMS`, `CONNECT` ja `PLACE`. Alla oleva koodi on niiden normatiivinen kuvaus: toteutus saa laskea toisin, mutta sen on käytettävä generoinnin virtaa samassa järjestyksessä. Isot nimet ovat latausvirheitä, jotka neuvovat pienen nimen. Entinen `NOISE` on `scatter_tiles`, jotta se ei sekoitu moottorin äänifunktioon `noise`.

```text
namespace STD

fn SCATTER_TILES(t: name, share: percent, area: area = tiles()):
    for p in area:
        if chance(share):
            carve(p, t)

query FLOOR_AROUND(p: pos, floor: name) -> number:
    return ((near(p, 1) - p) and at(floor)).count

fn SMOOTH(floor: name, wall: name, area: area = tiles()):
    cells = area and (at(floor) or at(wall))
    grow = cells where FLOOR_AROUND(it, floor) <= 3
    shrink = cells where FLOOR_AROUND(it, floor) >= 5
    carve(grow, wall)
    carve(shrink, floor)

fn ROOMS(count: range, width: range, height: range, area: area = tiles()) -> list area:
    rooms = []
    taken = area - area
    want = choose(count)
    tries = 0
    while rooms.count < want:
        tries += 1
        if tries > want * 20:
            break
        room = rect(area.choose(), choose(width), choose(height))
        if (room - area).count == 0 and (near(room, 1) and taken).count == 0:
            rooms += room
            taken = taken or room
    return rooms

fn CONNECT(floor: name, with: name = floor):
    cells = at(floor)
    if cells.count == 0:
        return
    joined = region(cells.first, of: at(floor) or at(with))
    for p in cells:
        if not p in joined:
            goal = nearest(joined, p)
            bend = pos(goal.x, p.y)
            carve(line(p, bend) or line(bend, goal), with)
            joined = region(goal, of: at(floor) or at(with))

query FITS(p: name, spot: pos, area: area) -> bool:
    shape = footprint(p, at: spot)
    if shape == none:
        return false
    return (shape - area).count == 0

fn PLACE(p: name, area: area = tiles()) -> area:
    spots = area where FITS(p, it, area)
    if spots.count == 0:
        return none
    spot = spots.choose()
    stamp(p, at: spot)
    return footprint(p, at: spot)
```

`SMOOTH` laskee kaikki muutokset ennen kuin kirjoittaa ne, joten ruudut päivittyvät samanaikaisesti. `ROOMS` yrittää enintään 20 kertaa huonetta kohden, joten täysi kartta tuottaa vähemmän huoneita eikä jumita. Se palauttaa listan alueita (RogueScript, luku [2.6](../roguescript/02-yleinen-syntaksi.md#26-tyypit)), jonka voi tallentaa kartan muuttujaan. `CONNECT` laskee yhdistetyn alueen uudelleen jokaisen käytävän jälkeen, koska käytävä voi liittää samalla muitakin alueita.


## 10.3 Biomit ja maailma

Biomit ovat maaston tyyppejä: saaristo ja meri, tundra ja jäätikkö, vuoristo, tuhkaerämaa, taiga, aavikko, sademetsä, suo, savanni sekä lehtimetsä ja niitty. Jokainen biomi maalaa annetun alueen yhteisten ilmastokenttien mukaan. Koska kaikki biomit lukevat samoja kenttiä, vesi, rannat ja joet jatkuvat biomirajan yli. Kentät lasketaan maailman koordinaateista (moottoridokumentti, luku [6.5.2](../moottori/06-ajo.md#652-kentät)). Moduuli otetaan mukaan erikseen:

```
include lib/std/biomes.rlml
```

**Ilmasto.** Kentät ovat `fn`-funktioita, koska ne käyttävät satunnaisia ytimiä. Niitä kutsutaan generoinnissa: generaattorissa tai sen kutsumassa funktiossa (moottoridokumentti, luku [9.3](../moottori/09-moottorin-funktiot-ja-tapahtumat.md#93-funktiot)).

| Funktio | Palauttaa |
| --- | --- |
| `HEIGHT(land: percent = 40%, islands: number = 12, relief: percent = 50%) -> field` | korkeus: kohina ja saaristosolut (`cells`); merenpinta on 50 %, ja `land` on maan osuuden tavoite (merenpinta valitaan kentän kvantiilista); `islands` on saarisolun koko ruutuina; `relief` jyrkentää rinteitä, jolloin kukkuloita, vuoria ja syvännettä on enemmän |
| `RELIEF(relief: percent = 50%, scale: number in 4..40 = 16) -> field` | yhden maaston kartan korkeus ilman merta: venytetty kohina. `relief` alle 50 % tasoittaa maaston kohti 50 %:a (0 % on täysin tasainen), yli 50 % jyrkentää sitä; `scale` on kumpareiden leveys ruutuina |
| `SHIFT(f: field, to: percent = 50%) -> field` | siirtää kenttää kohti 0 %:a (`to` alle 50 %) tai 100 %:a (yli 50 %) enintään puoleen väliin; 50 % pitää kentän ennallaan |
| `COLD(height: field, pole: percent = 50%) -> field` | kylmyys: kohina ja pohjoiseen nouseva `gradient`, jonka paino on `pole`, sekä korkeus |
| `WET(height: field, sea: area) -> field` | kosteus: kohina ja meren läheisyys (`gradient(from: sea, …)`) |
| `SEA(height: field) -> area` | meren ruudut: `height.below(50%)`; kysely |
| `BIOME_OF(height: field, cold: field, wet: field) -> dict name area` | biomien alueet; avaimet ovat maalarien nimet (`BIOME.MARSH` …) |

`BIOME_OF` on Whittaker-tyyppinen taulukko. Pieni kohina rikkoo rajat rosoisiksi. Ruutu kuuluu ensimmäiseen sopivaan biomiin:

1. **Meri** kuuluu saaristoon (`BIOME.ISLANDS`).
2. **Tuhkaerämaa:** korkeus vähintään 89 %.
3. **Vuoristo:** korkeus vähintään 80 %.
4. **Tundra ja jäätikkö:** kylmyys vähintään 70 %.
5. **Taiga:** kylmyys vähintään 62 %.
6. **Saaristo:** lämmin rannikko, eli kolmen ruudun vyöhyke meren ympärillä, jossa kylmyys on alle 42 %.
7. **Aavikko:** kosteus alle 40 %.
8. **Sademetsä:** kuuma (kylmyys alle 50 %) ja kosteus vähintään 54 %.
9. **Savanni:** muu kuuma maa.
10. **Suo:** kosteus vähintään 58 %.
11. **Lehtimetsä ja niitty:** muu maa.

Rajat ovat kiinteitä prosentteja, joten sama kenttä antaa saman biomin kaikkialla. Peli voi korvata taulukon (`override STD.BIOME_OF`).

**Maalarit.** Jokainen maalari on `fn`, joka maalaa alueensa ruudut ja lukee yhteisiä kenttiä:

| Maalari | Nupit |
| --- | --- |
| `BIOME.ISLANDS(a, height, wet, names: list text = [], palms: percent = 25%, woods: percent = 45%, hills: percent = 50%)` | meri ja syvänne, rannat, rantakalliot, hiekka, palmut, lehtimetsä, kukkulat ja vuoret; kraken syvänteeseen ja aarre sisämaahan |
| `BIOME.TUNDRA(a, height, cold, glacier: percent = 40%, stones: percent = 30%, ponds: percent = 50%, snow: percent = 50%)` | jäkälikkö, lumilaikut (`snow`), varvikko, kivikko, tunturit, lammet (`ponds`) ja jää; jäätikkö kylmimmässä päässä (`glacier` laajentaa sitä) |
| `BIOME.MOUNTAINS(a, height, cold, peaks: percent = 50%, passes: number in 0..3 = 1, meadows: percent = 50%, snow: percent = 50%)` | harjanteet (`hump`), rakka, vuoret, lumihuiput, kalliot, alarinteiden niityt (`meadows`), lumi kylmässä (`snow`) ja solapolut (`river`) |
| `BIOME.TAIGA(a, height, cold, forest: percent = 55%, stones: percent = 45%, lakes: percent = 50%, snow: percent = 50%)` | sammal, tunturit, lumi (`snow`), jäätyneet ja sulat järvet (`lakes`), kuusikko ja kivikko |
| `BIOME.ASHLANDS(a, height, heat: field, ash: percent = 50%, cracks: number in 0..3 = 1, lava: percent = 50%)` | basaltti, tuhka, laava (`lava`), jäähtynyt kuori, laavavirrat (`river`) ja obsidiaani |
| `BIOME.DESERT(a, height, wet, dunes: percent = 50%, oases: percent = 30%, rocks: percent = 50%)` | hiekka, dyynit, kivikot (`rocks`), kalliot ja keitaat (lampi ja palmut) |
| `BIOME.JUNGLE(a, height, wet, trees: percent = 70%, ruins: percent = 40%, undergrowth: percent = 40%, palms: percent = 20%, hills: percent = 50%)` | tiheä sademetsä, aluskasvillisuus (`undergrowth`), palmut aukeilla (`palms`), kukkulat (`hills`), mutkittelevat joet (`river`) ja rauniot aukiolla |
| `BIOME.SAVANNA(a, height, wet, trees: percent = 25%, waterholes: percent = 30%, grass: percent = 50%, shrubs: percent = 6%, hills: percent = 50%)` | kuiva ruoho, vihreä ruoho kosteassa (`grass`), harvat akaasiat, pensaat (`shrubs`), kukkulat (`hills`), kuivat hiekkauomat ja vesikuopat |
| `BIOME.MARSH(a, height, wet, trees: percent = 40%, reeds: percent = 50%, water: percent = 50%)` | ruoho, rahka, suo, avovesi ja silmäkkeet (`water`), kaisla ja koivut kuivilla kumpareilla |
| `BIOME.WOODLAND(a, height, wet, trees: percent = 50%, flowers: percent = 40%, shrubs: percent = 40%, hills: percent = 50%)` | niitty, kukat, pensaat metsänreunassa (`shrubs`), lehtimetsä, kukkulat (`hills`) ja purot (`river`) |

- **Oletukset.** Jokaisen nupin oletus antaa saman kartan kuin ilman nuppia. Määräosuudet (`palms`, `shrubs` …) ovat `sprinkle`-osuuksia, ja muut nupit siirtävät kynnystä: 0 % poistaa piirteen lähes kokonaan ja 100 % levittää sitä.
- **Avaimet.** Maalarien satunnaiset ytimet käyttävät kiinteitä avaimia (`key: "STD.MARSH.reeds"`). Sama avain antaa saman kohinan kaikkialla, mikä on saumattomuuden ehto.
- **Nimet.** `names` on nimettyjä alueita varten (`name_area`), joita ajo ei vielä tue. Parametri on rajapinnassa valmiina.

**Maailma ja yksittäiset kartat.**

| Nimi | Tekee |
| --- | --- |
| `PAINT_WORLD(land: percent = 40%, pole: percent = 50%, names: list text = [], islands: number in 2..40 = 16, relief: percent = 50%, warmth: percent = 50%, wetness: percent = 50%) -> dict name area` | laskee ilmaston (`warmth` ja `wetness` siirtävät kylmyyttä ja kosteutta `SHIFT`-funktiolla, `relief` ja `islands` menevät `HEIGHT`-funktiolle), valitsee biomit taulukosta, maalaa jokaisen alueen sen maalarilla ja palauttaa biomien alueet |
| `LAND_START()` | nimeää aloitusruudun `START` suurimmalta yhtenäiseltä maalta, jolla voi kävellä (`components(passable())`) |
| `generator WORLD(land, pole, names, islands, relief, warmth, wetness, width = 256, height = 120) size width x height` | koko maailma: `PAINT_WORLD` ja `LAND_START` |
| `MARSH_MAP`, `TAIGA_MAP`, `ASHLANDS_MAP`, `ISLANDS_MAP`, `DESERT_MAP`, `WOODLAND_MAP`, `TUNDRA_MAP`, `MOUNTAINS_MAP`, `JUNGLE_MAP`, `SAVANNA_MAP` | yhden maaston kartta, oletuksena 64×30; parametrit ovat maalarin nupit, maaston `relief` ja `scale` (`RELIEF`) sekä kartan koko `width` (16–256) ja `height` (10–120). `ISLANDS_MAP` saa `scale`-nupin sijaan `islands`-nupin ja käyttää `HEIGHT`-funktiota |

Peli, joka haluaa maailmaan omia kohteitaan, kirjoittaa oman generaattorin, joka kutsuu `PAINT_WORLD`-funktiota ja lisää kohteet, esimerkiksi luolan suun.

**Tilet ja tyylit.** Moduuli määrittelee tilet nimiavaruudessa `STD` sekä niiden ASCII- ja paperityylin. Vesi, laava ja kalliot estävät liikkeen, ja korkeus (dataformaatit, luku [7.5](../dataformaatit/07-tilet-maastokerrokset-tilejoukot-ja-ominaisuudet.md#75-tilen-ominaisuudet-tiles)) tekee kukkuloista ja vuorista nousuja:

| Tile | Paperin laji | Esto ja korkeus |
| --- | --- | --- |
| `WATER`, `WATER.deep` | `water` | estää; −1, syvä −2 |
| `RIVER` | `river` | −1 |
| `MARSH`, `MARSH.moss` | `marsh` | |
| `REEDS` | `reeds` | |
| `SAND`, `SAND.dune` | `beach` | dyyni 1 |
| `GRASS`, `GRASS.meadow`, `GRASS.flowers`, `GRASS.dry` | `grass` | |
| `LICHEN` | `grass` | |
| `SHRUBS` | `shrubs` | |
| `FOREST.conifer`, `FOREST.deciduous`, `FOREST.palm` | `conifer`, `deciduous`, `palm` | |
| `FOREST.jungle`, `FOREST.acacia` | `deciduous` | |
| `HILL`, `MOUNTAIN`, `MOUNTAIN.peak` | `hill`, `mountain` | 2, 5, huippu 7 |
| `SCREE` | `stones` | 2 |
| `SNOW`, `ICE` | `snow`, `ice` | |
| `GLACIER` | `ice` | 2 |
| `FELL`, `STONES` | `fell`, `stones` | 3, 1 |
| `LAVA`, `LAVA.crust` | `lava` | laava estää, kuori ei |
| `ASH`, `BASALT`, `OBSIDIAN` | `ash` | |
| `CLIFF` | `cliff` | estää; 3 |
| `TRAIL`, `TRAIL.boards` | `grass` (pattern `planks` pitkospuilla) | |

Piirteet ovat entiteettejä, jotka piirretään symboleina: `STD.TREASURE` (`treasure`), `STD.KRAKEN` (`kraken`, `decor`) ja sademetsän `STD.RUINS` (`ruins`). Kartografin merikartan muut piirteet (talo, kalloluola ja tulivuori) siirtyvät moduuliin, kun merikartta siirtyy (RLML-kartografi.md, vaihe 4). Paperityylin lajit ovat dataformaattien luvussa [9.6](../dataformaatit/09-ulkoasu.md#96-paperikartta-paper).

**Saumat.** Maailma generoidaan kerralla yhtenä karttana. `HEIGHT` valitsee merenpinnan kartan kvantiilista, joten lehti kerrallaan generoidut kartat eivät vielä jatku toisiinsa (luku [14](14-avoimet-kysymykset.md)).

---

← [9. Äänet, viestit ja tekstit](09-aanet-viestit-ja-tekstit.md) · [Sisällys](README.md) · [11. Korvaaminen](11-korvaaminen.md) →

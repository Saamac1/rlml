[RLML](../README.md) › [RLML-vakiokirjasto (STD)](README.md)

# 10. Generointi

Generoinnin algoritmit ovat moottorin ytimiä (RogueScript, luku [8.3](../roguescript/08-generointi.md#83-ytimet), ja moottoridokumentti, luku [6.5.3](../moottori/06-ajo.md#653-ytimet)). STD:ssä ovat generoinnin ehdot ja mittarit, joita generaattori käyttää `require`- ja `prefer`-riveillä (RogueScript, luku [8.5](../roguescript/08-generointi.md#85-yritykset-ja-ehdot)). Luvun lopussa on ytimien entinen RogueScript-koodi, joka kuvaa niiden satunnaisuuden käytön.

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
    return h.count * 100 >= cells * min and h.count * 100 <= cells * max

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

---

← [9. Äänet, viestit ja tekstit](09-aanet-viestit-ja-tekstit.md) · [Sisällys](README.md) · [11. Korvaaminen](11-korvaaminen.md) →

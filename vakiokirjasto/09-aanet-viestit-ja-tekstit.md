[RLML](../README.md) › [RLML-vakiokirjasto (STD)](README.md)

# 9. Äänet, viestit ja tekstit

**Äänilajit** (dataformaatit, luku [12.1](../dataformaatit/12-aanten-ilmoitukset.md#121-ilmoitukset)):

```
sounds
- SOUND.STEP level 3
- SOUND.SNEAK level 1
- SOUND.FIGHT level 6
- SOUND.SHOT level 4
```

STD:n äänillä ei ole efektiä. Peli antaa sen korvaamalla rivin: `- override STD.SOUND.STEP level 3 effect SFX.STEP`.

**MIDI-oletussoittimet** (dataformaatit, luku [12.9](../dataformaatit/12-aanten-ilmoitukset.md#129-midi-soittimet-ja-rummut)). STD toimittaa General MIDI -ryhmien soittimet `STD.INSTR.GM.PIANO`, `CHROMATIC`, `ORGAN`, `GUITAR`, `BASS`, `STRINGS`, `ENSEMBLE`, `BRASS`, `REED`, `PIPE`, `LEAD`, `PAD`, `FX`, `ETHNIC`, `PERCUSSIVE` ja `SOUND_FX` sekä rummut `STD.DRUMS.GM` (tiedosto `lib/std/instruments.rlml`). Ryhmä valitaan kanavan ensimmäisestä soitinvaihdosta (ohjelmat 0–7 piano, 8–15 kromaattinen ja niin edelleen kahdeksan ohjelman ryhmissä). Soundit seuraavat chiptune-tapaa: basso on kolmio, urut ja liidit kanttia, jouset ja vaskit sahaa ja huilut siniä. Peli korvaa ryhmän tai yksittäisen soittimen `override`-rivillä:

```
override instrument STD.INSTR.GM.BASS
- triangle env 2ms 300ms 70% 60ms
- pulse 12% -12st env 2ms 120ms 0% 40ms gain 15%
```

**Viestit** (dataformaatit, luku [11.4](../dataformaatit/11-kayttoliittyman-data.md#114-viestit-ja-loki)). Nimiavaruudessa `STD` avaimet ovat muotoa `STD.MESSAGE.…`, ja ryhmät toimivat luokkina:

```
messages
- MESSAGE.COMBAT.HIT TARGET AMOUNT
- MESSAGE.COMBAT.HURT AMOUNT
- MESSAGE.COMBAT.DIED VICTIM
- MESSAGE.COMBAT.YOU_DIED
- MESSAGE.COMBAT.MISS TARGET
- MESSAGE.LOOT.PICKUP ITEM
- MESSAGE.LOOT.DROP ITEM
- MESSAGE.LOOT.ALLY_PICKUP WHO ITEM
- MESSAGE.LOOT.ALLY_DROP WHO ITEM
- MESSAGE.SENSE.HEARD SOUND
```

Peli valitsee ne lokiin ryhmittäin, esimerkiksi taistelu ja aistit päälokiin ja tavarat omaansa:

```
log LOG history 100 merge
- STD.MESSAGE.COMBAT
- STD.MESSAGE.SENSE

log LOOTLOG
- STD.MESSAGE.LOOT
```

**Tekstit.** STD toimittaa kielitiedostot suomeksi ja englanniksi (`lib/std/text/fi.rlml`, `en.rlml`). Suomenkielinen:

```
language fi
STD.DEFAULT.PLAYER.NAME sinä
STD.MESSAGE.COMBAT.HIT {TARGET} ottaa {AMOUNT} vahinkoa.
STD.MESSAGE.COMBAT.HURT Otat {AMOUNT} vahinkoa.
STD.MESSAGE.COMBAT.DIED {VICTIM} kuolee.
STD.MESSAGE.COMBAT.YOU_DIED Kuolet.
STD.MESSAGE.COMBAT.MISS {TARGET} väistää.
STD.MESSAGE.LOOT.PICKUP Poimit: {ITEM}.
STD.MESSAGE.LOOT.DROP Pudotit: {ITEM}.
STD.MESSAGE.LOOT.ALLY_PICKUP {WHO} poimii: {ITEM}.
STD.MESSAGE.LOOT.ALLY_DROP {WHO} pudottaa: {ITEM}.
STD.EXIT.LEAVE_OTHERS.ASK Muut jäävät jälkeen. Lähdetäänkö koko ryhmänä vai yksin?
STD.EXIT.LEAVE_OTHERS.YES Koko ryhmänä
STD.EXIT.LEAVE_OTHERS.ALONE Yksin
STD.EXIT.LEAVE_OTHERS.NO Ei lähdetä
STD.MESSAGE.SENSE.HEARD {SOUND:DESC}
STD.SOUND.STEP.DESC Kuulet askelia.
STD.SOUND.SNEAK.DESC Kuulet hiipiviä askelia.
STD.SOUND.FIGHT.DESC Kuulet taistelun ääniä.
STD.SOUND.SHOT.DESC Kuulet jänteen napsahduksen.
```

- Pelaajalla on omat viestinsä (`HURT`, `YOU_DIED`), koska suomen verbi taipuu persoonassa: “sinä ottaa” ei kelpaa.
- **Ryhmä.** Kun istuimia tai jäseniä on useampi, viestit nimeävät jäsenen: taistelussa `HIT` ja `DIED` ja esineissä `ALLY_PICKUP` ja `ALLY_DROP` (luku [8](08-kasittelijat.md)). Oletuspelaajan nimi on silloinkin “sinä”, joten moninpeli antaa hahmoluokilleen omat nimet (avoin kysymys, luku [14](14-avoimet-kysymykset.md)).
- `{SOUND:DESC}` näyttää parametrina annetun nimen `DESC`-tekstin `NAME`-tekstin sijaan. Pääte valitsee parametrina annetun nimen tekstiavaimen (dataformaatit, luku [10](../dataformaatit/10-tekstit.md)).
- Peli korvaa tekstin omassa kielitiedostossaan samalla avaimella.


**Selite.** `SEEN() -> list name` luettelee näkyvien merkkien nimet ensimmäisen näkymisen järjestyksessä: ensin näkyvien entiteettien `render`-tilet ja sitten pelaajan näkökentän (`sight radius`, oletus 8) maaston tilet oletuskerroksesta. Paneeli näyttää jokaisen nimen tekstin (moottoridokumentti, luku [7.7](../moottori/07-esitys.md#77-paneelit)), joten selitteen rivi kirjoitetaan kielitiedostoon tilen nimellä, ja `{#TILE}` piirtää merkin tyylin väreissä:

```
GLYPH.RAT {#GLYPH.RAT}  rotta
WALL {#WALL}  seinä
STAIR.DOWN {#STAIR.down}  portaat alas
```

Muunnelman avain kirjoitetaan isoin kirjaimin (`STAIR.DOWN`), koska tekstiavain on NAME. STD:n omat merkit ovat tiedostossa `lib/std/text/fi.rlml` ja biomien merkit biomimoduulin tekstissä (luku [10.3](10-generointi.md#103-biomit-ja-maailma)). Peli näyttää selitteen paneelissa, esimerkiksi leveässä ikkunassa kartan vieressä ja puhelimessa `?`-napin takana (`- q button open SEEN_HELP text PAD.HELP`).

---

← [8. Käsittelijät](08-kasittelijat.md) · [Sisällys](README.md) · [10. Generointi](10-generointi.md) →

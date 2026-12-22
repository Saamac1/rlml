[RLML](../README.md) › [RLML-vakiokirjasto (STD)](README.md)

# 9. Äänet, viestit ja tekstit

**Äänilajit** (dataformaatit, luku [12.1](../dataformaatit/12-aanten-ilmoitukset.md#121-ilmoitukset)):

```
sounds
- SOUND.STEP level 3 effect SFX.STEP by tile
- SOUND.SNEAK level 1 effect SFX.SNEAK
- SOUND.FIGHT level 6 effect SFX.HIT
- SOUND.SHOT level 4 effect SFX.SHOT
```

Jokainen laji soi efektikirjaston äänellä (alla). Askel on puuta, ja tilen ominaisuus antaa lattialle oman äänen: `- FLOOR effect STD.SOUND.STEP SFX.STEP.STONE`. Peli vaihtaa lajin äänen korvaamalla rivin: `- override STD.SOUND.STEP level 3 effect SFX.MY_STEP`.

**Efektikirjasto** (tiedosto `lib/std/sfx.rlml`, dataformaatit luku [12](../dataformaatit/12-aanten-ilmoitukset.md)). Äänet on tehty midisidiouksen soittimilla ja äänipiirin omilla kerroksilla. Osassa vaikutus tulee kesken äänen: `SFX.MAGIC` 1,7 s, `SFX.FIREBALL` 0,75 s ja `SFX.TELEPORT` 0,4 s alusta. Peli käyttää ääniä nimillä (`play(SFX.DOOR)`, kartan `room ROOM.CAVE ambience AMB.CAVE`) ja korvaa minkä tahansa `override`-lohkolla (`override sfx STD.SFX.DOOR`).

| Ryhmä | Nimet |
| --- | --- |
| väylät | 1 tehosteet (kaikuun), 2 musiikki, 3 puhe, 4 taustaäänet |
| tilat | `ROOM.OPEN` (ei kaikua), `ROOM.HALL` (vähän kaikua), `ROOM.CAVE` (paljon kaikua) |
| taustaäänet | `AMB.SEA` (meri, tuuli köysissä, lokit ja narina), `AMB.HOLD` (laivan ruuma ja narina), `AMB.CAVE` (hengittävä luola ja pisarat) |
| liike ja taistelu | `SFX.STEP`, `SFX.STEP.STONE`, `SFX.SNEAK`, `SFX.BUMP`, `SFX.HIT`, `SFX.SWORD`, `SFX.SWING` (huti), `SFX.SHOT`, `SFX.TRAVEL`, `SFX.TRAVEL.DOWN` |
| esineet | `SFX.PICKUP`, `SFX.COINS`, `SFX.TREASURE`, `SFX.KEY`, `SFX.MAGIC`, `SFX.CHEST`, `SFX.CHEST.EMPTY`, `SFX.BELL` (temppelikello), `SFX.BELL.CHURCH`, `SFX.BELL.SMALL` |
| ovet | `SFX.DOOR`, `SFX.DOOR_CLOSE`, `SFX.UNLOCK` |
| ruuti | `SFX.FUSE`, `SFX.BOOM`, `SFX.BLAST` |
| taikuus | `SFX.TELEPORT`, `SFX.HEAL`, `SFX.CURSE`, `SFX.GHOST`, `SFX.FIREBALL` |
| taustaäänten tapahtumat | `SFX.GULL`, `SFX.CREAK`, `SFX.DRIP` |
| soittimet | `INSTR.GLOCK`, `INSTR.MUSIC_BOX`, `INSTR.CELESTA`, `INSTR.VIBES`, `INSTR.BELL`, `INSTR.FM`, `INSTR.TABLE`, `INSTR.SYNC`, `INSTR.KNOCK`, `INSTR.STRING`, `INSTR.MODAL` |
| puheäänet (`lib/std/voices.rlml`) | `VOICE.MAN`, `VOICE.WOMAN`, `VOICE.CHILD`, `VOICE.WHISPER`, `VOICE.SKELETON`, `VOICE.ROBOT`, `VOICE.NARRATOR` (kertoja) |

Puheäänet ovat kuiskaajan esiasetuksia (dataformaatit, luku [12.10](../dataformaatit/12-aanten-ilmoitukset.md#1210-puhe-voice-ja-mood)). Puhuja saa äänen komponentilla `- voice VOICE.MAN`, ja asetuksella `speech all` kertoja lukee lokin viestit. Musiikki ja taustaäänet väistävät puhetta 50 %:iin (`duck 2 4 under 3`).

**MIDI-oletussoittimet** (dataformaatit, luku [12.9](../dataformaatit/12-aanten-ilmoitukset.md#129-midi-kappaleet-ja-soittimet)). General MIDI -soittimet ja -rummut tulevat midisidiouksesta, joten STD ei toimita omia soittimia. Kappaleen kanava saa soittimensa kappaleen soitinvaihdoista, ja tehoste soittaa saman soittimen kerroksella `note GM P` tai rummut kerroksella `note DRUMS NUOTTI`. Peli muuttaa kappaleen soittimia kappaleen vieressä olevalla `.himmeli.cfg`-tiedostolla tai `midi`-ilmoituksen kohdilla, ja omat tehostesoittimensa se kirjoittaa `instrument`-lohkoina:

```
instrument INSTR.BASS program 34
- wave triangle release 0.06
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

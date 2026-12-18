[RLML](../README.md) › [RLML-dataformaatit](README.md)

# 12. Äänet

Äänet kirjoitetaan RLML:n lohkoina: tehosteet (`sfx`), soittimet ja rummut (`instrument`, `drums`), piirretyt käyrät ja aallot (`curve`, `wave`), tilat (`room`) ja puheäänet (`voice`, `mood`). Valmiit äänitiedostot (WAV, OGG, MP3) ja MIDI-kappaleet ilmoitetaan nimillä. Soittaminen kuuluu pelilogiikkaan ja moottorin esitykseen (moottoridokumentti, luku [7.6](../moottori/07-esitys.md#76-ääni)). Ääni on esitystä: se ei muuta pelin tilaa eikä tallennu. Jos yhtään ääntä ei ole ilmoitettu, pelissä ei ole ääntä.

Suunnitelma ja perustelut: [RLML-äänipiiri](../RLML-aanipiiri.md).

## 12.1 Ilmoitukset

```
workdir "/audio"
audio "explosion.wav" as SFX.EXPLOSION
audio "town.ogg" as MUSIC.TOWN stream loop from 4200ms
preload audio "hit.mp3" as SFX.HIT
midi "teema.mid" as SONG.THEME loop bus BUS_MUSIC
preload midi "voitto.mid" as SONG.VICTORY bus BUS_MUSIC
```

- **`audio`** ilmoittaa valmiin äänen. Muodot ovat WAV (PCM 8, 16, 24 ja 32 bittiä sekä liukuluku), OGG Vorbis ja MP3, ja muoto tunnistetaan tiedoston sisällöstä. Laji tulee sanasta eikä tiedostopäätteestä. Tuntematon tai rikkinäinen tiedosto on latausvirhe, joka kertoo tiedoston ja syyn.
- **`midi`** ilmoittaa MIDI-kappaleen (SMF, tyyppi 0 tai 1). Kanavien soittimet annetaan alilohkossa `channels:` (luku [12.9](#129-midi-soittimet-ja-rummut)).
- `as NIMI` antaa äänelle nimen, jolla siihen viitataan. Nimi kuuluu yhteiseen nimiavaruuteen (luku [4.3](04-nimiavaruudet.md#43-nimiavaruuteen-kuuluvat-nimet)), ja ryhmä (`SFX.*`) kattaa koko ryhmän.
- **Määreet** rivin lopussa:
  - `stream` soittaa äänen virtana, joka puretaan soiton aikana. Ilman sitä ääni puretaan kokonaan muistiin. Musiikki ja pitkät taustaäänet kannattaa soittaa virtana. Lyhyt tehoste virtana antaa latausvaroituksen, koska virran alku voi viivästyä.
  - `loop` soittaa äänen silmukkana. `loop from AIKA` palaa silmukan lopussa kohtaan AIKA, joten johdanto soi kerran, ja `loop from AIKA to AIKA` rajaa silmukan molemmista päistä. MIDI-kappaleessa silmukan alun voi merkitä myös merkkitapahtumalla (meta-tapahtuma marker) `loop`.
  - `bus N` valitsee väylän (luku [12.2](#122-väylät)), ja `gain P%` säätää voimakkuutta.
- `preload` ilmoituksen edessä lataa äänen etukäteen. Muuten ääni ladataan ensimmäisellä soitolla.
- `workdir "/audio"` asettaa työkansion, johon sen jälkeen kirjoitetut tiedostopolut liitetään. Loppukauttaviiva on valinnainen, ja alkukauttaviiva kiinnittää polun pelin juureen. Muuten polku on suhteessa tiedostoon, jossa ilmoitus on. `workdir` on tiedostokohtainen ja nollautuu jokaisen tiedoston alussa.
- **`audioscript` ja `render audioscript`** on varattu erilliselle äänen DSL:lle (TerminalTracker), joka ei noudata tämän dokumentin sääntöjä. `audioscript "fireball.sfx" as SFX.FIREBALL` ilmoittaa skriptatun äänen, ja `render audioscript "door.sfx" [to "muu.wav"] [as NIMI]` renderöi sen WAV-tiedostoksi. Kehityksessä WAV kirjoitetaan skriptin viereen, ja jakelussa valmis WAV on mukana tai moottori renderöi sen käyttäjädatan välimuistiin. Ilmoitukset ovat latausvirhe, kunnes DSL on määritelty.

## 12.2 Väylät

Mikserin väylät ilmoitetaan erikseen, ja ne asetetaan peliä ladattaessa:

```
constants
- BUS_SFX 1
- BUS_MUSIC 2
- BUS_SPEECH 3
- BUS_AMB 4

bus BUS_SFX volume 100% reverb 100% role sfx
bus BUS_MUSIC volume 60% reverb 15% role music
bus BUS_SPEECH volume 90% reverb 25% role speech
bus BUS_AMB volume 50% reverb 100% role ambience
```

- Väylä on numero 0–15. Väylä 0 on oletusväylä. Nimetty väylä on vakio (`- BUS_SFX 1`, luku [2.4](02-yleinen-syntaksi.md#24-arvot)).
- **Kentät:** `volume` on väylän voimakkuus (oletus 100 %), `reverb` lähetys kaikuun (oletus 0 %), joka kerrotaan tilan kaiulla (luku [12.8](#128-taustaäänet-ja-tilat)), `echo` lähetys kaiuttimeen (oletus 0 %, luku [12.11](#1211-piirin-ja-pelaajan-asetukset)) ja `role` väylän laji pelaajan voimakkuusasetuksille: `sfx`, `music`, `speech` tai `ambience` (oletus `sfx`).

**Väistö.** `duck` vaimentaa väyliä, kun toinen väylä tai ääni soi:

```
duck BUS_AMB BUS_MUSIC under BUS_SPEECH to 60% attack 80ms release 400ms
duck BUS_SFX BUS_SPEECH BUS_AMB under SONG.VICTORY to 35%
```

- Rivi on `duck VÄYLÄT under LÄHDE to P% [attack AIKA] [release AIKA]`. Lähde on väylä, jolloin vaimennus seuraa väylän voimakkuutta, tai ääni, jolloin vaimennus kestää niin kauan kuin ääni soi. `attack` on oletuksena 50 ms ja `release` 300 ms.
- Useampi sääntö samalle väylälle kertoutuu, joten kaksi 50 %:n väistöä vaimentaa 25 %:iin.

## 12.3 Pelimaailman äänet

Pelimaailman ääni on pelin tilaa, jonka olennot voivat kuulla, ja ääniefekti on sen esitys. Äänilajit ilmoitetaan nimettömässä osiossa `sounds`:

```
sounds
- SOUND.STEP level 3 effect SFX.STEP by tile
- SOUND.SHOUT level 8 effect SFX.SHOUT
- SOUND.WATERFALL level 6 continuous effect SFX.WATER
- SOUND.MUSIC_BOX level 5 continuous effect SONG.BOX
```

- **Rivi** on `- NIMI level N [continuous] [effect ÄÄNI [by tile]]`. Nimi on yleinen nimi, ja ryhmä `SOUND` on suositus.
- **`level`** on voimakkuus lähteessä. Ääni heikkenee yhdellä tasolla ruutua kohden.
- **`continuous`** tekee lajista jatkuvan äänen, joka soi kestonsa tai lähteensä elinajan. Ilman sitä laji on kertaääni.
- **`effect`** viittaa ilmoitettuun ääneen, jonka moottori soittaa, kun pelaaja kuulee äänen. Voimakkuus ja panorointi tulevat kuullusta tasosta ja lähteen paikasta (moottoridokumentti, luku [7.6](../moottori/07-esitys.md#76-ääni)). Moninpelissä ääni soi kerran, kun yksikin jäsen kuulee sen. `by tile` hakee äänen lähteen ruudun mukaan (luku [12.7](#127-muunnelmat-tilen-mukaan)).
- **Kuvaus** on tekstiavain `<LAJI>.DESC` (`SOUND.STEP.DESC Kuulet askelia.`).
- **Lähde.** Moottorin komponentti `sound LAJI` tekee entiteetistä jatkuvan äänen lähteen (`- sound SOUND.MUSIC_BOX`). Kertaäänet ja kestolliset äänet syntyvät logiikasta funktiolla `noise` (moottoridokumentti, luku [6.8](../moottori/06-ajo.md#68-äänet-ja-kuuleminen)).
- **Kuulija.** Moottorin komponentti `hearing [acuity N]` antaa entiteetille kuulon, ja `acuity` lisätään kuultuun tasoon (oletus 0).
- **Esto.** Arvo `sound` tilen tai entiteetin `blocks`-riveillä pysäyttää äänen (luku [7.5](07-tilet-maastokerrokset-tilejoukot-ja-ominaisuudet.md#75-tilen-ominaisuudet-tiles)): `- WALL blocks move sight sound`.
- **Peitto.** `game`-lohkon kenttä `masking N` (oletus 3) on raja, jota hiljempana kuuluva ääni peittyy herätysvälin kovimman äänen alle. Se lukittuu pelikerralle kuten `call_depth`.

## 12.4 Arvot äänissä

Äänten lohkoissa on luvun [2.4](02-yleinen-syntaksi.md#24-arvot) arvojen lisäksi neljä mittaa:

- **Taajuus:** `440hz`, `2.5khz`.
- **Sävel:** `A4`, `C#5`, `Eb3`. A4 on 440 Hz, ja oktaavi vaihtuu C:n kohdalla. Soittimessa (luku [12.9](#129-midi-soittimet-ja-rummut)) sävelen antaa nuotti, ja kerroksen arvo on siirtymä.
- **Sävelaskel ja sentti:** `+7st`, `-12st`, `20c`.
- **Kerroin:** desimaaliluku ilman yksikköä (`1.4`, `0.5`), suotimen `q`-arvossa ja FM-suhteessa.

**Desimaaliluvut.** Taajuus ja kerroin saavat desimaaliosan (`0.07hz`, `q 0.7`, `fm 3.5`). Erotin on piste, ja ennen pistettä on aina numero (`0.5`, ei `.5`), jotta luku ei sekoitu pistenotaatioon. Desimaaliluku on sallittu vain äänten lohkoissa ja niiden käyttämissä vakioissa, koska ääni on esitystä eikä vaikuta pelin tilaan. Muualla se on latausvirhe. Prosentit, ajat, sävelaskeleet ja sentit ovat kokonaislukuja.

**Väli on satunnaisvaihtelu.** Kaikkialla, missä äänen lohkossa on arvo, voi olla väli (`95..110hz`, `40..50%`, `-80..80%`). Moottori arpoo arvon joka soitolla äänen omasta satunnaisvirrasta, joka ei ole pelin virta (moottoridokumentti, luku [7.6](../moottori/07-esitys.md#76-ääni)).

## 12.5 Tehosteet: sfx

```
sfx SFX.STEP.STONE bus BUS_SFX max 2 gap 40ms
- noise band 1500..2100hz q 1.4 env 2ms 60ms gain 45%
- pulse 95hz glide 60hz 40ms env 1ms 40ms gain 5%

sfx SFX.TREASURE bus BUS_SFX
- pulse C5 steps 60ms 0 4 7 12 env 4ms 120ms gain 8%

sfx SFX.DOOR bus BUS_SFX priority 3
- saw 200hz glide 135hz 550ms vibrato 19..27hz 200c band 900hz q 2 env 40ms 550ms gain 12%
```

**Otsikko** on `sfx NIMI [kentät]`:

| Kenttä | Arvo | Oletus | Merkitys |
| --- | --- | --- | --- |
| `bus` | väylä | `0` | väylä (luku [12.2](#122-väylät)) |
| `gain` | prosentti | `100%` | koko tehosteen voimakkuus |
| `max` | luku | rajaton | samaa tehostetta soi enintään näin monta, ja uusi korvaa vanhimman |
| `gap` | aika | `0ms` | lyhin väli kahden soiton välillä; liian aikainen soitto jää pois |
| `priority` | luku 0–9 | `5` | kun ääniä on liikaa, moottori vaientaa matalimman prioriteetin vanhimman äänen |
| `length` | aika | pisin kerros | koko tehosteen kesto, silmukassa jakson pituus |
| `loop` | – | – | tehoste soi, kunnes se pysäytetään (luku [12.8](#128-taustaäänet-ja-tilat)) |

**Kerros.** Tehoste koostuu kerroksista, jotka soivat yhtä aikaa. Kerros on luettelokohta `- LÄHDE [arvo] [kenttä arvo …]`: ensimmäinen sana on lähde, sitä seuraa valinnainen taajuus tai sävel, ja loput ovat arvopareja.

| Lähde | Esimerkki | Huomio |
| --- | --- | --- |
| `sine`, `triangle`, `saw` | `- saw 200hz` | kaistarajoitettu, ei laskostumista |
| `pulse` | `- pulse 25% A4` | pulssinleveys 1–99 %, oletus 50 % |
| `noise` | `- noise`, `- noise metal 2khz` | laji `white` (oletus), `pink`, `brown` tai `metal` (lyhytjaksoinen metallinen kohina); taajuus tahdittaa kohinan |
| `wave` | `- wave WAVE.KANTELE C4` | piirretty aalto (luku [12.6](#126-piirretyt-käyrät-ja-aallot)) |
| `sample` | `- sample SFX.HIT +3st` | `audio`-ääni kerroksena; sävelsiirto, suodin ja verhokäyrä toimivat sen päällä |

**Sävel ja modulaatio:**

| Kenttä | Muoto | Merkitys |
| --- | --- | --- |
| `glide` | `glide 60hz 40ms`, `glide -12st 200ms` | sävel liukuu kohteeseen |
| `vibrato` | `vibrato 6hz 20c [after 80ms]` | sävelkorkeuden vaihtelu; `after` aloittaa sen myöhemmin |
| `steps` | `steps 60ms 0 4 7 12 [loop]` | arpeggio sävelaskelina, yksi askel ajassa |
| `pwm` | `pwm 0.3hz 15%` | pulssinleveyden vaihtelu |
| `fm` | `fm 2.0 150%` | taajuusmodulaatio edellisellä kerroksella: suhde ja syvyys. Pelkkä modulaattori merkitään `gain 0%` |
| `ring` | `ring` | rengasmodulaatio edellisellä kerroksella |
| `sync` | `sync` | edellinen kerros nollaa tämän vaiheen |
| `drive` | `drive 30%` | pehmeä särö ennen suodinta |

**Suodin:** `low`, `high`, `band` tai `notch` ja rajataajuus (`- saw C3 low 2.4khz q 0.9`). `q` on resonanssi (oletus 0.7), `sweep TAAJUUS AIKA` liu'uttaa rajataajuutta, `track P%` seuraa säveltä (100 % = oktaavi oktaavia kohti) ja `cutoff KÄYRÄ` käyttää piirrettyä käyrää. Kerroksella on yksi suodin.

**Verhokäyrä, paikka ja aika:**

| Kenttä | Muoto | Merkitys |
| --- | --- | --- |
| `env` | `env 2ms 60ms` | iskevä: nousu ja lasku |
| `env` | `env 5ms 120ms 60% 200ms` | ADSR; tehosteessa pito kestää `length`-ajan, soittimessa nuotin loppuun |
| `env` | `env CURVE.BELL` | piirretty käyrä |
| `gain` | `gain 45%` | kerroksen voimakkuus |
| `pan` | `pan -30%` | panorointi −100 % (vasen) … 100 % (oikea) |
| `delay` | `delay 80ms` | kerros alkaa myöhemmin |
| `lfo` | `lfo gain 0.07hz 30%`, `lfo cutoff 0.05hz 120hz` | hidas vaihtelu voimakkuudelle tai rajataajuudelle |

- Kerroksen kesto on sen viive ja verhokäyrä. Kerros ilman `env`-kenttää soi `length`-ajan tai silmukassa koko ajan.
- Tuntematon kenttä, väärä arvon laji tai `fm`, `ring` tai `sync` ensimmäisellä kerroksella on latausvirhe.

## 12.6 Piirretyt käyrät ja aallot

Käyrä ja aalto piirretään kuten kartta (luku [2.2](02-yleinen-syntaksi.md#22-rivit-lohkot-ja-luettelot)). Jokainen sarake on yksi arvo: sarakkeen ylimmän `#`-merkin korkeus. Tyhjä sarake on nolla.

```
curve CURVE.BELL length 1500ms
#
##
###
####
#######
###########
#################
##########################
```

```
wave WAVE.KANTELE
   ##
  #  #          ##
 #    #        #  #
#      #      #    #
        #    #      #
         ####        #
```

- **`curve NIMI length AIKA`** on verhokäyrä tai suotimen käyrä. Sarakkeet jakavat ajan tasan, ja niiden välillä arvo muuttuu lineaarisesti. Ylin rivi on 100 % ja alin 0 %.
- **`wave NIMI`** on aaltomuodon yksi jakso. Piirroksen keskikohta on nolla, joten puolet riveistä on sen yläpuolella ja puolet alapuolella. Moottori tasoittaa aallon, joten korkeatkaan sävelet eivät laskostu.
- Piirroksessa saa olla vain merkkejä `#` ja välilyönti. Sarakkeen keskellä oleva aukko on latausvirhe.

## 12.7 Muunnelmat tilen mukaan

Sama ääni voi kuulostaa eri lattialla eri tavalla. `effect ÄÄNI by tile` (luku [12.3](#123-pelimaailman-äänet)) ja `play(…, by: tile)` hakevat äänen lähteen ruudun näkyvän tilen mukaan:

```
tiles
- PLANKS effect SOUND.STEP SFX.STEP.WOOD
- DECK effect SOUND.STEP SFX.STEP.WOOD
- CAVE_FLOOR.wet effect SOUND.STEP SFX.STEP.SPLASH

sfx SFX.STEP bus BUS_SFX max 2 gap 40ms
- noise low 650..900hz env 3ms 80ms gain 50%

sfx SFX.STEP.CAVE_FLOOR bus BUS_SFX max 2 gap 40ms
- noise band 1500..2100hz q 1.4 env 2ms 60ms gain 45%
```

1. **Tilen ominaisuus.** Tilen rivi `effect LAJI ÄÄNI` (luku [7.5](07-tilet-maastokerrokset-tilejoukot-ja-ominaisuudet.md#75-tilen-ominaisuudet-tiles)) antaa äänilajille oman äänen. Ominaisuus haetaan tarkimmasta nimestä kohti perusnimeä (`CAVE_FLOOR.wet` ennen `CAVE_FLOOR`:ia). `play`-kutsussa laji on soitettavan äänen nimi (`- PLANKS effect SFX.STEP SFX.STEP.WOOD`).
2. **Nimihaku.** Muuten moottori hakee äänen `ÄÄNI.<tile>` samassa järjestyksessä (`SFX.STEP.CAVE_FLOOR.wet`, sitten `SFX.STEP.CAVE_FLOOR`).
3. **Perusääni** `ÄÄNI`.

- Ominaisuus sopii materiaaleihin, joita monta tileä jakaa, ja nimihaku yksittäisiin tileihin. Lataus varoittaa, jos tilellä on ominaisuus ja nimihaun ääni samalle lajille, koska nimihaun ääni ei soisi koskaan.
- Haku käyttää näkyvää tileä (luku [9.4](09-ulkoasu.md#94-maastokerrosten-piirtäminen)), joten matala vesi lattian päällä kuulostaa vedeltä.

## 12.8 Taustaäänet ja tilat

**Taustaääni** on silmukkatehoste, johon voi liittää satunnaisia tapahtumia:

```
sfx AMB.CAVE bus BUS_AMB loop
- noise low 300hz gain 30% lfo gain 0.07hz 30% lfo cutoff 0.05hz 120hz
- noise band 2.5khz q 3 gain 5%
events:
- SFX.DRIP every 2s..9s pan -80..80%
- SFX.CREAK every 6s..20s

sfx AMB.DECK bus BUS_AMB loop
- sample AMB.SEA_LOOP gain 60%
events:
- SFX.GULL every 4s..15s pan -100..100%
```

- **`events:`** -alilohkon rivi on `- ÄÄNI every VÄLI [gain P%] [pan P%]`, ja väli arvotaan joka kerta uudelleen.

**Tila** antaa kaiun pelaajan ympärille:

```
room ROOM.CAVE reverb 80% size 70% damp 30% predelay 20ms
room ROOM.HOLD reverb 18% size 30% damp 60%
room ROOM.DECK reverb 0%
```

- Kentät ovat `reverb` (kaiun määrä), `size` (tilan koko), `damp` (korkeiden vaimeneminen) ja `predelay` (viive ennen kaikua). Oletukset ovat 0 %, 50 %, 50 % ja 0 ms.

**Kartan äänet.** Kartan otsikko saa määreet `room NIMI`, `ambience NIMI` ja `music NIMI` (luku [8.1](08-kartat-ja-prefabit.md#81-karttatiedosto)):

```
map CAVE.1 size 60x30 room ROOM.CAVE ambience AMB.CAVE music SONG.CAVE
```

- Nimetyn alueen rivi (luku [8.11](08-kartat-ja-prefabit.md#811-nimetyt-alueet-areas)) saa samat määreet, ja ne annetaan alueen yhdellä rivillä. Kun pelaajan ruudun tarkin alue, jolla määre on, antaa tilan, taustaäänen tai musiikin, se voittaa kartan.
- `ambience` on taustaääni (`sfx … loop` tai `audio … loop`) ja `music` kappale (`midi` tai `audio`).
- **Musiikki tilasta.** `game`-lohkon kenttä `music KYSELY` voittaa kartan ja alueen, kun kysely palauttaa kappaleen nimen, ja arvolla `none` soi kartan tai alueen musiikki. Musiikki ei tallennu, joten pelin tilasta riippuva musiikki kirjoitetaan kyselynä, ja se soi oikein myös latauksen jälkeen:

```roguescript
query MUSIC_NOW() -> name:
    if game.BOSS.active:
        return SONG.BOSS
    return none
```

```
game ADVENTURE
- music MUSIC_NOW
```

## 12.9 MIDI: soittimet ja rummut

**Soitin** on tehoste, jonka säveltä soittaa MIDI-nuotti. Se kirjoitetaan kuten `sfx`, ja kerrosten sävel on siirtymä nuotista (oletus `+0st`):

```
instrument INSTR.LEAD
- pulse 25% pwm 0.3hz 15% env 5ms 120ms 60% 200ms vibrato 5.5hz 8c after 150ms
- pulse 50% +12st env 5ms 80ms 0% 80ms gain 20%

instrument INSTR.BASS
- triangle env 2ms 300ms 70% 60ms
- sine -12st env 2ms 300ms 70% 60ms gain 40%

instrument INSTR.BELL
- sine gain 0% env 1ms 2s
- sine fm 3.5 200% env CURVE.BELL
```

**Rummut** liittävät MIDI-nuotin (0–127) tehosteeseen, ja nuotin voimakkuus kertoo tehosteen voimakkuuden:

```
drums DRUMS.KIT
- 36 SFX.DRUM.KICK
- 38 SFX.DRUM.SNARE
- 42 SFX.DRUM.HAT_CLOSED
- 46 SFX.DRUM.HAT_OPEN
```

**Kanavat.** `midi`-ilmoituksen alilohko `channels:` liittää MIDI-kanavan 1–16 soittimeen tai rumpuihin:

```
midi "teema.mid" as SONG.THEME loop bus BUS_MUSIC
channels:
- 1 INSTR.LEAD
- 2 INSTR.BASS pan -20%
- 3 INSTR.BELL gain 70% reverb 30%
- 10 DRUMS.KIT
```

- Rivin `gain`, `pan` ja `reverb` ovat kanavan alkuarvot, ja kappaleen ohjausviestit muuttavat niitä soiton aikana.
- **Oletukset.** Kanava ilman riviä saa soittimen kappaleen ensimmäisestä soitinvaihdosta General MIDI -ryhmän mukaan vakiokirjastosta, ja kanava 10 saa vakiokirjaston GM-rummut (vakiokirjasto, luku [9](../vakiokirjasto/09-aanet-viestit-ja-tekstit.md)). Peli korvaa ne `override`-rivillä tai omalla `channels:`-rivillä.
- Moottorin tukemat MIDI-viestit kuvataan moottoridokumentissa (luku [7.6](../moottori/07-esitys.md#76-ääni)).

## 12.10 Puhe: voice ja mood

```
voice VOICE.VILLE pitch 105hz formant 97% rate 100% bus BUS_SPEECH
voice VOICE.KOKKI pitch 140hz formant 108% rate 115% breath 20%

voice VOICE.HERO pitch 110hz
voice VOICE.HERO.SEAT2 pitch 135hz formant 106%

mood MOOD.ANGRY pitch +3st rate 110% range 140%
mood MOOD.TIRED pitch -2st rate 85% range 60% breath 30%

entity CREW.VILLE extends CREW
- voice VOICE.VILLE
```

- **`voice NIMI`** on puhesyntetisaattorin ääni. Kentät ovat `pitch` (perussävel), `formant` (formanttien skaala, oletus 100 %), `rate` (nopeus, oletus 100 %), `range` (intonaation laajuus, oletus 100 %), `breath` (kuiskaus, oletus 0 %), `language` (oletus `fi`) ja `bus`.
- **`mood NIMI`** muuttaa ääntä tunteen mukaan: `pitch` on siirtymä sävelaskelina ja muut kertoimia äänen arvoihin.
- **Moottorin komponentti `voice`** antaa entiteetille puheäänen (luku [5.3](05-komponentit-ja-entiteetit.md#53-moottorin-komponentit)). `say(KEY, speaker: e)` puhuu repliikin puhujan äänellä (moottoridokumentti, luku [7.6](../moottori/07-esitys.md#76-ääni)).
- **Tunne repliikissä.** Kielitiedoston tekstin alussa oleva merkintä `{=MOOD.ANGRY}` valitsee tunteen repliikille. Merkintä ei näy tekstissä (luku [10](10-tekstit.md)).
- **Istuimen ääni.** Istuimen jäsenen ääni haetaan ensin muodossa `VOICE.X.SEATn`, ja haku jatkuu perusnimeen kuten istuimen tile (luku [9.2](09-ulkoasu.md#92-tilejen-ulkoasu-tilesglyphs)). Yllä toisen istuimen sankari puhuu korkeammalla.

## 12.11 Piirin ja pelaajan asetukset

`game`-lohkon moottorin kentät (luku [3.3](03-tiedostot-ja-include.md#33-aloitus)):

| Kenttä | Oletus | Merkitys |
| --- | --- | --- |
| `falloff P%` | `80%` | kuullun äänen voimakkuus tasoa kohti: lähteen tasolla 100 %, yhtä hiljempaa 80 % ja niin edelleen |
| `pan_width P%` | `60%` | kuinka leveälle paikka panoroi äänen |
| `voices N` | `64` | tehosteiden ja musiikin äänien määrä kummallekin |
| `echo AIKA [feedback P%] [damp P%]` | `3/16 feedback 35% damp 40%` | jaettu kaiutin; aika millisekunteina tai musiikin tahtina (`3/16` = kolme kuudestoistaosaa soivan kappaleen tempossa) |

Pelaajan asetukset (luku [3.2](03-tiedostot-ja-include.md#32-pelaajan-oma-data)):

```
settings
- volume 80%
- volume_music 100%
- volume_speech 100%
- speech on
```

- `volume` on koko äänen voimakkuus, ja `volume_sfx`, `volume_music`, `volume_speech` ja `volume_ambience` kertovat väylät, joiden `role` on sama (oletus 100 %). `volume 0%` vaientaa äänen. `speech off` vaientaa puhesynteesin, ja repliikit näkyvät silti.

---

← [11. Käyttöliittymän data](11-kayttoliittyman-data.md) · [Sisällys](README.md) · [13. Avoimet kysymykset](13-avoimet-kysymykset.md) →

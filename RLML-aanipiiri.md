# Äänipiiri – suunnitelma ja toteutusohje

**Tila 21.12.2026.** MIDI-musiikki ja `note`-kerrokset soivat midisidiouksella (luku 5, vaihe 4). Speksi on viety päädokumentteihin: [D 12](dataformaatit/12-aanten-ilmoitukset.md), [D 2.4](dataformaatit/02-yleinen-syntaksi.md#24-arvot), [D 7.5](dataformaatit/07-tilet-maastokerrokset-tilejoukot-ja-ominaisuudet.md#75-tilen-ominaisuudet-tiles), [D 8.1](dataformaatit/08-kartat-ja-prefabit.md#81-karttatiedosto), [M 7.6](moottori/07-esitys.md#76-ääni) ja [M 9.3](moottori/09-moottorin-funktiot-ja-tapahtumat.md#93-funktiot). Päädokumentit ovat normatiivisia, ja tämä dokumentti jää suunnitelmaksi, perusteluksi ja toteutusohjeeksi (luvut 9 ja 10). Toteutus (`crates/rlml-audio`) on aloitettu Intel-Macilla, ja vaiheet 1–3 ovat tehty tehosteiden osalta (luku 10).

Tämä on alun perin luonnos speksin laajennukseksi ja ohje Claude Codelle. Siinä määritellään RLML:n äänimoottori (”äänipiiri”), äänitehosteiden datakuvaus, MIDI-soitin, ääninäytteiden (WAV, OGG, MP3) soitto ja kuiskaaja-puhe. Pohjana ovat nykyinen speksi (D 12, M 6.8, M 7.2, M 9.3, RS 9) ja Kapteeni Aaltolan `synth.c` sekä midisidious, joiden äänet ovat ensimmäinen hyväksyntätesti. TerminalTracker on erillinen projekti: sana `audioscript` jää sille varatuksi, eikä tämä luonnos riipu siitä.

## Tavoite

1. **Kaksi synteesimallia, yksi piiri.** Tehosteet ja taustaäänet käyttävät luvun 3 kerroksia, ja MIDI-kappaleet midisidiousta (luku 5). Sama midisidiouksen soitin soi kappaleessa ja tehosteen `note`-kerroksessa, ja kaikki kulkevat samojen väylien ja saman masterin läpi.
2. **RLML-henkinen data.** Äänet kirjoitetaan tavallisina RLML-lohkoina: otsikkorivi, `-`-kohdat, arvoparit `kenttä arvo`, alilohkot ja piirretyt lohkot. Uusia arvomuotoja on vain muutama (luku 2.1). Satunnaisvaihtelu kirjoitetaan RLML:n välinä (`95..110hz`).
3. **Valmiit äänet.** `audio` soittaa WAV-, OGG- ja MP3-tiedostoja tehosteina, musiikkina, taustaäänenä tai soittimen näytteenä.
4. **Ääni on esitystä.** Ääni ei vaikuta pelin tilaan, tallennukseen eikä `rlml run` -ajoon, kuten `baud` ja `smooth`. Toisto ja testit eivät tarvitse äänilaitetta.
5. **Hyvä piiri.** Väljä mutta laadukas: PolyBLEP-oskillaattorit, tilamuuttujasuodin, FM, rengasmodulaatio ja synkronointi, jaettu kaiku ja kaiutin, väylät, ducking ja pehmeä limitteri. Kaikki toimii näytetarkasti ja deterministisesti.

## Päätökset (ehdotus)

- **Pico-kohde jää taka-alalle.** Ydin on tavallinen `std`-Rust, mutta renderöinti ei varaa muistia eikä lukitse. Siirto `no_std`:hen on myöhemmin mahdollinen, mutta sitä ei suunnitella nyt.
- **Uusi crate `crates/rlml-audio`.** Se sisältää piirin, datan latauksen moottorin mallista, MIDI-soittimen, näytteiden purun ja puhekanavan. `rlml-app` ja `rlml-tui` avaavat äänilaitteen cpalilla. `rlml-web` soittaa saman piirin selaimessa AudioWorkletin kautta (luku 9).
- **Ydin ei tunne ääniä.** `rlml-core` tuottaa esitystapahtumia (`play`, `say`, kuullut äänet, `music`), ja `rlml-app` välittää ne piirille välikehyksen aikaleimalla. Core pysyy ilman ääniriippuvuuksia.
- **MIDI midisidiouksella** (päätös 20.12.2026). Kappaleet ja tehosteiden `note`-kerrokset soittaa midisidiouksen Rust-versio, ja soittimet kirjoitetaan sen avaimilla. Lohko `drums` ja alilohko `channels:` jäävät pois (luku 5).
- **Lohkon nimi on `sfx`** (päätös 18.12.2026). Se ei sekoitu pelimaailman äänen komponenttiin `- sound LAJI` eikä osioon `sounds` (D 12.3). Uudet sanat `sfx`, `instrument`, `curve`, `wave`, `room`, `voice` ja `mood` ovat sanastoa ja kirjoitetaan pienillä, ja kerrosten kentät (`glide`, `steps`, …) ovat moottorin sanastoa.
- **Desimaaliluvut sallitaan taajuudessa ja kertoimissa** (päätös 18.12.2026). Ääni on pelkkää esitystä, joten liukuluvut eivät vaikuta pelin tilaan eikä toistettavuuteen (luku 8.3). Muualla RLML:ssä luvut ovat yhä kokonaislukuja.
- **Lattiakohtaiset äänet: molemmat tavat** (päätös 19.12.2026). Tilen ominaisuus `effect LAJI ÄÄNI` voittaa, ja sen jälkeen tulee nimihaku `NIMI.<tile>` (luku 2.7).
- **Päällekkäinen puhe** (päätös 19.12.2026): etualan puhe katkaisee taustapuheen, ja taustapuhe jonoutuu enintään 2 s (luku 7.1).
- **Istuimilla on omat äänet** (päätös 19.12.2026): ääni haetaan muodossa `VOICE.X.SEATn` (luku 7.1).
- **Musiikkia ei tallenneta** (päätös 19.12.2026). Se johdetaan latauksen jälkeen kartan ja alueen `music`-kentästä ja `game`-kentän kyselystä `music` (luku 8.1).
- **Toteutus Intel-Macilla** (päätös 19.12.2026), ei koneella enkeli1.
- **Ei bittitarkkuutta alustojen välillä** (päätös 19.12.2026). Sama syöteloki tuottaa saman äänen samalla alustalla. Kultaiset WAV-tiedostot pitävät ±1 LSB:n vain alustalla, joka ne teki, ja vertailu C-koodiin tehdään oktaavikaistojen energialla.
- **Kiinteä 44,1 kHz** (päätös 19.12.2026). Piiri laskee aina 44,1 kHz:llä, ja äänilaite avataan sillä. Koska 1 ms ei ole kokonainen määrä näytteitä, ohjauslohko on 32 näytettä (0,73 ms). Äänet alkavat silti näytteen tarkkuudella.
- **Puhe vain valmiina PCM:nä** (19.12.2026). kuiskaaja-rustin API on eräajo (`render(teksti, ääni, taajuus) -> Vec<f32>`), joten luvun 7 reaaliaikainen kanava vaatisi kirjastoon uuden kehysrajapinnan. Repliikit renderöidään taustasäikeessä suoraan 44,1 kHz:llä ja soitetaan PCM:nä.
- **`env A D` vaimenee 60 dB D:ssä** (19.12.2026). synth.c laskee käyrän absoluuttiseen tasoon 1e-4, jolloin hiljainen ääni vaimenee suhteessa vähemmän kuin kova. T60-tulkinta vastaa synth.c:n tyypillisiä noin 10 %:n tasoja ja on riippumaton `gain`-arvosta.
- **`steps` tekee nuotit** (19.12.2026): jokainen askel on oma nuottinsa koko verhokäyrällä, kuten synth.c soittaa arpeggionsa. `steps … loop` vaihtaa säveltä paikallaan.
- **`audioscript` pysyy varattuna** TerminalTrackerille. Tässä luonnoksessa äänet kirjoitetaan RLML:n omina lohkoina (`sfx`, `instrument`, `wave`, `curve`, `room`, `voice`).

---

## 1. Ilmoitukset (D 12.1, laajennus)

```
workdir "/audio"
audio "explosion.wav" as SFX.EXPLOSION
audio "town.ogg" as MUSIC.TOWN stream loop from 4200ms
preload audio "hit.mp3" as SFX.HIT
midi "teema.mid" as SONG.THEME loop
preload midi "voitto.mid" as SONG.VICTORY
```

- **`audio`** ilmoittaa valmiin äänen. Muoto tunnistetaan tiedoston sisällöstä: WAV (PCM 8/16/24/32-bittinen ja liukuluku), OGG Vorbis ja MP3. Laji tulee edelleen sanasta (`audio`), ei päätteestä. Tuntematon tai rikkinäinen tiedosto on latausvirhe, joka kertoo tiedoston ja syyn.
- **`stream`** soittaa äänen virtana: se puretaan taustasäikeessä pieninä paloina eikä koko tiedostoa ladata muistiin. Ilman sanaa ääni puretaan kokonaan muistiin ensimmäisellä soitolla tai `preload`-rivillä. Musiikki ja pitkät taustaäänet kannattaa merkitä `stream`-sanalla. Lyhyt tehoste virtana on latausvaroitus, koska virran alku voi viivästyä.
- **`loop`** soittaa äänen silmukkana, ja `loop from AIKA` palaa silmukan lopussa kohtaan AIKA (johdanto soi kerran). `loop from 4200ms to 61800ms` rajaa silmukan molemmista päistä. Saumassa on 5 ms:n ristihäivytys.
- **`midi`** ilmoittaa MIDI-kappaleen (SMF tyyppi 0 tai 1). Soittimet annetaan luvussa 5. `loop` ja `loop from` toimivat kuten `audio`-rivillä, ja lisäksi silmukan kohdan voi merkitä kappaleeseen MIDI-merkillä `loop` (meta-tapahtuma marker).
- `preload` ja `workdir` toimivat kuten nykyisin.
- **Jakelu.** Näytteet ja MIDI-tiedostot ovat pelin mukana sellaisenaan. Synteesiäänet lasketaan aina ajossa, joten niistä ei synny tiedostoja.

## 2. Synteesiääni: `sfx`

```
sfx SFX.STEP.STONE bus BUS_SFX max 2 gap 40ms
- noise band 1500..2100hz q 1.4 env 2ms 60ms gain 45%
- pulse 95hz glide 60hz 40ms env 1ms 40ms gain 5%

sfx SFX.TREASURE bus BUS_SFX
- pulse 25% C5 steps 60ms 0 4 7 12 env 4ms 120ms gain 8%

sfx SFX.DOOR bus BUS_SFX priority 3
- saw 200hz glide 135hz 550ms vibrato 19..27hz 200c band 900hz q 2 env 40ms 550ms gain 12%
```

**Otsikkorivi** on `sfx NIMI [kentät]`:

| Kenttä | Arvo | Oletus | Merkitys |
| --- | --- | --- | --- |
| `bus` | väylä | `0` | väylä (luku 6) |
| `max` | luku | rajaton | samaa ääntä soi enintään näin monta. Uusi korvaa vanhimman |
| `gap` | aika | `0ms` | lyhin väli kahden laukaisun välillä. Liian aikainen laukaisu ohitetaan |
| `priority` | luku | `5` | 0–9. Kun ääniä on liikaa, piiri varastaa matalimman prioriteetin vanhimman äänen |
| `gain` | prosentti | `100%` | koko äänen voimakkuus |
| `loop` | – | – | ääni soi, kunnes se pysäytetään. Jatkuvat äänet ja taustaäänet |
| `length` | aika | kerrosten pisin | koko äänen kesto. Silmukassa jakson pituus |

**Kerros** on luettelokohta. Ääni koostuu yhdestä tai useammasta kerroksesta, jotka soivat yhtä aikaa. Kohdan ensimmäinen sana on lähde, ja sitä seuraavat arvoparit:

```
- LÄHDE [SÄVEL] [kenttä arvo …]
```

### 2.1 Uudet arvomuodot

D 2.4:n arvoihin tulee kolme mittaa. Ne kelpaavat myös vakioiksi.

- **Taajuus** `440hz` tai `2.5khz` (desimaaliluvut alla).
- **Sävel** `A4`, `C#5`, `Eb3`. A4 on 440 Hz. Soittimessa (luku 5) sävel on nuotin mukaan, ja kerroksen sävel on siirtymä.
- **Sävelaskel** `+7st`, `-12st` ja **sentti** `20c`.

**Kerroin** on desimaaliluku ilman yksikköä (`1.4`, `0.5`). Sitä käytetään suotimen `q`-arvossa ja FM-suhteessa.

**Desimaaliluvut.** Taajuus ja kerroin saavat desimaaliosan (`2.5khz`, `0.07hz`, `q 0.7`, `fm 3.5`). Desimaalierotin on piste, ja ennen pistettä on aina numero (`0.5`, ei `.5`), jotta luku ei sekoitu pistenotaatioon. Muut arvot (prosentit, ajat, sävelaskeleet, sentit) ovat kokonaislukuja kuten muualla RLML:ssä. Desimaaliluku on sallittu vain äänimäärittelyissä ja niiden vakioissa, koska ääni on esitystä eikä vaikuta pelin tilaan. Pelilogiikassa se on latausvirhe.

**Väli on satunnaisvaihtelu.** Kaikkialla, missä on arvo, voi olla RLML:n väli (`95..110hz`, `40..50%`, `-10..10%`). Arvo arvotaan joka laukaisulla äänen omasta satunnaisvirrasta (luku 8.3). Arvonta ei käytä pelin satunnaisvirtoja.

### 2.2 Lähteet

| Lähde | Muoto | Huomio |
| --- | --- | --- |
| `sine`, `triangle`, `saw` | `- saw 200hz` | PolyBLEP, ei laskostumista |
| `pulse` | `- pulse 25% 440hz` | pulssinleveys 1–99 %, oletus 50 % |
| `noise` | `- noise`, `- noise metal` | `white` (oletus), `pink`, `brown`, `metal` (LFSR lyhyellä 93 askeleen jaksolla, NES:n ja POKEY:n metallisen kohinan tapaan). Sävel tahdittaa kohinan kellon |
| `wave` | `- wave WAVE.KANTELE C4` | piirretty aaltotaulu (luku 2.6) |
| `sample` | `- sample SFX.HIT +3st` | `audio`-ääni kerroksena: sävelsiirto, verhokäyrä ja suodin toimivat sen päällä |
| `speech` | – | varattu puhekanavalle (luku 7) |

### 2.3 Sävel ja modulaatio

| Kenttä | Muoto | Merkitys |
| --- | --- | --- |
| `glide` | `glide 60hz 40ms` | sävel liukuu kohteeseen eksponentiaalisesti. Kohde voi olla sävelaskel: `glide -12st 200ms` |
| `vibrato` | `vibrato 6hz 20c after 80ms` | LFO sävelkorkeudelle. `after` aloittaa sen myöhemmin |
| `steps` | `steps 60ms 0 4 7 12` | arpeggio sävelaskelina, yksi askel ajassa. `steps 60ms 0 4 7 loop` toistaa |
| `pwm` | `pwm 0.3hz 15%` | pulssinleveyden vaihtelu (SID-tyyli) |
| `fm` | `fm 2.0 150%` | taajuusmodulaatio edellisellä kerroksella: suhde ja syvyys. Modulaattorikerros merkitään `gain 0%`, jolloin se ei soi itse |
| `ring` | `ring` | kertoo kerroksen edellisellä (rengasmodulaatio) |
| `sync` | `sync` | edellinen kerros nollaa tämän vaiheen (hard sync) |
| `drive` | `drive 30%` | pehmeä särö ennen suodinta |

### 2.4 Suodin

```
- saw C3 low 2.4khz q 0.9 sweep 600hz 300ms track 50%
```

- Tyyppi on `low`, `high`, `band` tai `notch`, ja sitä seuraa rajataajuus. Toteutus on tilamuuttujasuodin (Simper/Cytomic SVF), joka kestää nopean modulaation ilman naksahduksia, toisin kuin biquad.
- `q` on resonanssi (oletus 0.7). `sweep TAAJUUS AIKA` liu'uttaa rajataajuutta. `track P%` seuraa säveltä (100 % = rajataajuus nousee oktaavin, kun sävel nousee oktaavin). `env CURVE.NIMI` käyttää piirrettyä käyrää rajataajuudelle.
- Kerroksella on yksi suodin. Kaksi suodinta saadaan kahdella kerroksella samasta lähteestä.

### 2.5 Verhokäyrä, paikka ja aika

| Kenttä | Muoto | Merkitys |
| --- | --- | --- |
| `env` | `env 2ms 60ms` | iskevä: nousu ja lasku |
| `env` | `env 5ms 120ms 60% 200ms` | ADSR. Tehosteessa pito kestää `length`-ajan, soittimessa nuotin loppuun |
| `env` | `env CURVE.BELL` | piirretty käyrä (luku 2.6) |
| `gain` | `gain 45%` | kerroksen voimakkuus |
| `pan` | `pan -30%` | panorointi −100 % (vasen) … 100 % (oikea) |
| `delay` | `delay 80ms` | kerros alkaa myöhemmin |
| `lfo` | `lfo gain 0.07hz 30%`, `lfo cutoff 0.05hz 120hz` | hidas vaihtelu voimakkuudelle tai suotimelle. Taustaäänet |

Kerroksen kesto on sen verhokäyrän kesto ja viive. Verhokäyrän hännät pyöristetään nollaan (−90 dB), joten ääni päättyy aina.

### 2.6 Piirretyt käyrät ja aallot

Piirretyt lohkot kirjoitetaan koodilohkoon kuten kartat (D 2.2). Jokainen sarake on yksi arvo, ja arvo on sarakkeen ylimmän `#`-merkin korkeus. Tyhjä sarake on nolla.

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

- `curve` on verhokäyrä tai suotimen käyrä. Sarakkeet jakavat `length`-ajan tasan, ja arvojen välillä interpoloidaan lineaarisesti. Rivien määrä on tarkkuus (ylin rivi = 100 %).
- `wave` on yksi aaltomuodon jakso. Rivien keskikohta on nolla: puolet riveistä on sen yläpuolella ja puolet alapuolella. Piiri tasoittaa taulun ja laskee siitä kaistarajoitetut versiot oktaaveittain, joten korkeat sävelet eivät laskostu.
- Piirros on markdownissa luettava, ja sen voi tehdä tekstieditorilla kuten kartan.

### 2.7 Muunnelmat tilen mukaan

Askel kuulostaa erilaiselta kivellä ja puulla. Äänen nimeen voi lisätä tilen nimen, ja moottori hakee äänen kuten tyyli hakee tilen (M 7.2, tilen haku): tarkimmasta nimestä kohti perusnimeä.

```
sounds
- override STD.SOUND.STEP level 3 effect SFX.STEP by tile

sfx SFX.STEP bus BUS_SFX max 2 gap 40ms
- noise low 650..900hz env 3ms 80ms gain 50%

sfx SFX.STEP.CAVE_FLOOR bus BUS_SFX max 2 gap 40ms
- noise band 1500..2100hz q 1.4 env 2ms 60ms gain 45%
- pulse 95hz glide 60hz 40ms env 1ms 40ms gain 5%
```

Monta tileä voi jakaa saman äänen tilen ominaisuudella (D 7.5):

```
tiles
- PLANKS effect SOUND.STEP SFX.STEP.WOOD
- DECK effect SOUND.STEP SFX.STEP.WOOD
- CAVE_FLOOR.wet effect SOUND.STEP SFX.STEP.SPLASH
```

**Haku** `effect NIMI by tile` etenee lähteen ruudun näkyvästä tilestä (M 7.2):

1. **Tilen ominaisuus.** Jos tilellä on rivi `effect LAJI ÄÄNI` tälle äänilajille, soi se ääni. Ominaisuus haetaan tarkimmasta nimestä kohti perusnimeä (`CAVE_FLOOR.wet` ennen `CAVE_FLOOR`:ia), ja se periytyy kuten muutkin tilen ominaisuudet.
2. **Nimihaku.** Muuten moottori hakee äänen `NIMI.<tile>` samassa järjestyksessä (`SFX.STEP.CAVE_FLOOR.wet`, sitten `SFX.STEP.CAVE_FLOOR`).
3. **Perusääni** `NIMI`.

Ominaisuus sopii materiaaleihin, joita monta tileä jakaa, ja nimihaku yksittäisiin tileihin ilman erillistä riviä. Lataus varoittaa, jos ominaisuuden ääni ja saman tilen nimihaun ääni ovat molemmat olemassa, koska jälkimmäinen ei koskaan soi.

- RogueScriptissä sama haku on `play(SFX.STEP, at: p, by: tile)`, ja ominaisuus luetaan silloin äänilajista `none` (rivi `- PLANKS effect SFX.STEP SFX.STEP.WOOD` kelpaa myös suoraan äänen nimellä).
- Kerroksellisessa ruudussa haku käyttää näkyvää tileä. Matala vesi lattian päällä kuulostaa siis vedeltä.

## 3. Ääni piirissä

Kaikki synteesiäänet, soittimet ja näytteet soivat samassa äänessä:

```
lähde → (fm/ring/sync) → drive → SVF-suodin → verhokäyrä × gain → pan → väylä
```

- **Poolit.** Tehosteilla on 64 ääntä ja musiikilla omat 64 ääntä, joten musiikki ja tehosteet eivät varasta toisiltaan. Näytteitä ja virtoja on 16 ja puhekanavia 2. Luvut ovat piirin asetuksia (`settings`, luku 6.3) eivätkä tyylirajoja.
- **Varastaminen.** Kun pooli on täynnä, piiri vaientaa 5 ms:ssa äänen, jonka prioriteetti on matalin ja ikä suurin. Jos kaikkien prioriteetti on uutta korkeampi, uusi ohitetaan.
- **Ohjaustaajuus.** Verhokäyrät ja liu'ut lasketaan näytteittäin. Vibrato, LFO:t ja rajataajuus päivitetään 32 näytteen lohkoissa (0,73 ms) ja interpoloidaan lohkon sisällä. Datan ms-ajat ovat siis tarkkoja.
- **Näytetaajuus.** Piiri laskee aina 44,1 kHz:llä, ja äänilaite avataan sillä. Näytteet ja puhe muunnetaan siihen. Muunnos on neljän pisteen Hermite-interpolointi, ja sävelsiirretty näyte käyttää samaa.

## 4. Taustaäänet ja tilat

Taustaääni on silmukkaääni, johon voi liittää satunnaisia tapahtumia:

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

- **`events:`** -alilohkon rivi on `- ÄÄNI every VÄLI [kenttä arvo …]`. Väli arvotaan joka kerta uudelleen.
- Taustaääni liitetään pelimaailman ääneen tavalliseen tapaan (`- SOUND.CAVE_WIND level 6 continuous effect AMB.CAVE`), tai sen soittaa kartta tai logiikka (alla).

**Tila** kertoo, kuinka paljon kaikua pelaajan ympärillä on:

```
room ROOM.CAVE reverb 80% size 70% damp 30% predelay 20ms
room ROOM.HOLD reverb 18% size 30% damp 60%
room ROOM.DECK reverb 0%
```

- **Kartan otsikko** saa kentät `room NIMI`, `ambience NIMI` ja `music NIMI` (`map CAVE.1 size 60x30 room ROOM.CAVE ambience AMB.CAVE music SONG.CAVE`). Nimetty alue (`areas:`, D 8.11) voi antaa omansa, ja alue voittaa kartan. Musiikki ristihäivytetään 2 sekunnissa, ja sama kappale jatkuu katkeamatta, kun pelaaja siirtyy alueelta toiselle.
- Kun pelaaja siirtyy tilasta toiseen, kaiku ja taustaääni liukuvat 1,2 sekunnissa, eikä kaikuhäntä katkea. Moninpelissä tila tulee kameran kohteen ruudusta.
- RogueScript: `room(ROOM.CAVE, fade: 500ms)` ja `ambience(AMB.CAVE, fade: 2s)` ohittavat kartan, ja `room(none)` palauttaa kartan oman.

## 5. MIDI-musiikki midisidiouksella

**Päätös 20.12.2026:** MIDI-kappaleet soittaa midisidious sellaisenaan, eikä niitä rakenneta luvun 3 kerroksista. Midisidiouksen C-versio oli kasvanut speksiä pidemmälle (FM, 34 aaltotaulua, elävät jouset, unison, PPG-pyyhkäisyt, äänipankit, orkesterirummut ja Freeverb), ja kappaleiden pitää kuulostaa samalta kuin C-versiossa. Rust-versio on oma crate `midisidious` C-repossa (`~/midisidious/rust`), joka ei riipu RLML:stä. Se on bittitarkka C-version kanssa samalla alustalla (vertailutesti `tests/vs_c.rs`), ja sen README kertoo, miten C-päivitykset tuodaan.

```
midi "teema.mid" as SONG.THEME loop from 4s bus BUS_MUSIC bank scifi
- song reverb 0.3
- 1 wave saw cutoff 1800
- 10 kit orchestra

instrument INSTR.CHIME program 10 bank scifi
- release 0.6 fm_index 2

sfx SFX.MENU.OK bus BUS_UI
- note INSTR.CHIME C5 vel 100 hold 80ms
- note INSTR.CHIME G5 vel 90 hold 80ms delay 60ms
- note GM 10 E6 hold 50ms delay 120ms
- note DRUMS 38 vel 110
```

- **Kappale.** `midi`-ilmoitus lukee kappaleen ja sen vieressä olevan `.mid.cfg`-tiedoston midisidiouksen omilla säännöillä: GM-oletukset, äänipankit ja etusijajärjestys. Ilmoituksen kohdat kirjoitetaan kuten cfg:n osiot (`- OSIO avain arvo …`), ja ne voittavat tiedoston. Muunninta `himmeli2rlml` ei tarvita.
- **Soitin** (`instrument`) on midisidiouksen soitin tehosteita varten: pohjana GM-soitin tai rumpusetti, äänipankki ja kanavaosion avaimet.
- **`note`-kerros** soittaa nuotin soittimella (`instrument`, `GM P` tai `DRUMS[.SETTI]`). Jokaisella tehosteäänellä on oma pieni midisidious-soitin (24 ääntä, enintään 8 näpättyä kieltä, ilman kaikua), ja jokainen kerros saa oman kanavansa, jonka voimakkuus (CC 7) ja panorointi (CC 10) tulevat kerroksen `gain`- ja `pan`-kentistä. Äänen `bus`, ohjaus, kaukaisuus ja häivytys toimivat kuten muissa tehosteissa. Luvun 3 kerrokset pysyvät rlml-audion omana synteesinä, joten Aaltolan äänet ja goldenit eivät muutu.
- **Soitto.** Piirissä on viisi kappalesoitinta: neljä musiikille, jotta vaihto voi ristihäivyttää, osan loppu soida seuraavan alla ja täyte soida osan päällä (D 12.12), ja yksi stingerille. Kappale soi väylälleen ja kulkee väylän, väistön, pelaajan voimakkuuden ja limitterin läpi. `duck … under SONG` väistää, kun kappale soi musiikkina tai stingerinä. Pankin vaihto (`f5`) ei katkaise kappaletta, koska soitin pitää kappaleen itse.
- **Musiikki** voi olla myös ääni (`audio … loop` tai silmukkatehoste), joka ristihäivytetään samalla tavalla.

## 6. Väylät, ducking ja miksaus (D 12.2, laajennus)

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

duck BUS_AMB BUS_MUSIC under BUS_SPEECH to 60% attack 80ms release 400ms
duck BUS_SFX BUS_SPEECH BUS_AMB under SONG.VICTORY to 35%
```

- **`bus N`** saa voimakkuuden ja kaikulähetyksen (`reverb`), joka kerrotaan tilan kaiulla. Uusi kenttä `echo P%` lähettää väylän kaiuttimeen (alla). Väylä 0 on oletus, ja väyliä voi olla 16.
- **`duck KOHTEET under LÄHDE to P%`** vaimentaa kohdeväylät, kun lähde soi. Lähde on väylä (sen verhokäyrän mukaan) tai ääni (niin kauan kuin se soi). `attack` (oletus 50 ms) ja `release` (oletus 300 ms) antavat liu'un.
- **Kaiku** on yksi jaettu 8-linjainen FDN-kaiku. Se on tasaisempi kuin Freeverb eikä soi metallisesti lyhyissä tiloissa. Tilan `size`, `damp` ja `predelay` ohjaavat sitä.
- **Kaiutin** on yksi jaettu stereokaiutin: `echo 3/16 feedback 35% damp 40%` asetuksissa (luku 6.3). Aika voi olla musiikin tahdissa (`3/16` = kolme kuudestoistaosaa soivan kappaleen tempossa) tai millisekunteina.
- **Master** on väylien summa, jonka perässä on pehmeä limitteri (1 ms:n ennakointi). Kova leikkuri jää viimeiseksi suojaksi.

### 6.1 Paikka ja kuultu taso

Pelimaailman äänet (D 12.3) ja `play(…, at:)` saavat paikan:

- **Voimakkuus.** Kuultu taso muuttuu voimakkuudeksi kertoimella `falloff` tasoa kohti (oletus 80 %): lähteen tasolla 100 %, yhtä tasoa hiljempaa 80 % ja niin edelleen. `play` ilman pelimaailman ääntä vaimenee etäisyyden mukaan samalla kertoimella ruutua kohti.
- **Panorointi.** Lähteen vaakaetäisyys kamerasta kartta-alueen puolikkaana leveytenä on panorointi −100 %…100 %, ja `pan_width` (oletus 60 %) kaventaa sitä. Kiertävällä kartalla etäisyys on lyhin väli.
- **Vaimeus.** Kun äänen kuultu taso on alle puolet lähteen tasosta, piiri lisää loivan alipäästön, jolloin kaukainen ääni kuulostaa kaukaiselta. Seinät pysäyttävät äänen jo pelin säännöissä (M 6.8).

### 6.2 Asetukset

```
settings
- volume 80%
- volume_music 100%
- speech on
```

Pelaajan asetukset ovat profiilissa ja `overrides/`-tiedostossa kuten muutkin asetukset. Pelaajan voimakkuudet kertovat väylät niiden `role`-lajin mukaan. Piirin asetukset ovat pelin `game`-lohkossa (`- voices 64`, `- echo 3/16 feedback 35%`, `- falloff 80%`).

## 7. Puhe: `voice` ja kuiskaaja

```
voice VOICE.VILLE pitch 105hz formant 97% rate 100% bus BUS_SPEECH
voice VOICE.KOKKI pitch 140hz formant 108% rate 115% breath 20%

entity CREW.VILLE extends CREW
- voice VOICE.VILLE
```

- **`voice`** on kuiskaajan ääniprofiili: perussävel, formanttiskaala, nopeus, kuiskaus (`breath`) ja intonaation laajuus (`range`). Kentät ovat kuiskaajan prosodiaohjaimia, ja kirjasto pysyy ennallaan.
- **Moottorin komponentti `voice`** antaa entiteetille puheäänen. `say(KEY, speaker: e)` puhuu repliikin, kun puhujalla on ääni ja asetus `speech` on päällä. Teksti on sama, joka näkyy dialogissa, joten käännös ja puhe pysyvät yhdessä.
- **Tunne.** Tekstin alussa oleva tunnetagi (`{=vihainen}` tai tekstiavaimen ryhmä) valitsee `mood`-rivin: `mood MOOD.ANGRY pitch +3st rate 110% range 140%`. Tunnetagien kartoitus on dataa eikä kuiskaajan koodia.
- **Reaaliaikainen kanava** (myöhemmin, vaatii kuiskaajaan kehysrajapinnan). Pelisäie ajaa kuiskaajan etupään (teksti → foneemit → parametrikehykset) ja lähettää valmiin kehyspuskurin piirille. Äänisäie ajaa vain formanttisynteesin. Kehyspuskurit ovat poolissa, joten äänisäie ei varaa muistia.
- **Valmis PCM.** `preload speech SPEECH.*` renderöi avaimien repliikit latauksessa taustasäikeessä, ja `render speech` kehityksessä tiedostoiksi. Välimuistin avain on teksti, ääni, tunne ja kuiskaajan versio. PCM soi samalla kanavalla.
- **Synkronointi.** Puhe lähettää esitystapahtumat sanojen alusta ja lopusta. Dialogi-ikkuna voi korostaa sanaa, ja `say` voi päättyä puheen loppuun, jos `presentation`-osiossa on `say_wait speech` (oletus `key`: kuittaus kuten nyt). Kuittaus katkaisee puheen 80 ms:n häivytyksellä.
- **Kieli.** Kuiskaaja puhuu suomea. Ääni, jonka `language` ei vastaa asetusta `language`, on hiljaa ja antaa latausvaroituksen.

### 7.1 Useampi puhuja

- **Etuala ja tausta.** Etualan `say` (korutiini, etualan aikajana) on modaalinen, joten etualan repliikit eivät osu päällekkäin. Etualan puhe katkaisee soivan taustapuheen 80 ms:n häivytyksellä. Taustapuhe (pelin ajan taustakohtaus, tahtipelin samanaikaiset repliikit) odottaa jonossa, kun puhe soi. Repliikki, joka on odottanut yli 2 s, jätetään puhumatta, ja sen teksti näkyy silti. Etualan puheen aikana syntynyt taustapuhe jonoutuu samoin.
- **Istuimen ääni.** Kun puhuja on istuimen jäsen, ääni haetaan ensin muodossa `VOICE.X.SEATn` (`VOICE.HERO.SEAT2`), ja haku jatkuu perusnimeen kuten istuimen tile (M 7.2). Kaksi saman hahmoluokan pelaajaa erottuu näin ilman omia entiteettejä:

```
voice VOICE.HERO pitch 110hz formant 100%
voice VOICE.HERO.SEAT2 pitch 135hz formant 106%
voice VOICE.HERO.SEAT3 pitch 95hz formant 94% breath 15%
```

- Ilman istuinriviä moottori siirtää perusäänen sävelkorkeutta istuimen mukaan: istuin 2 `+3st`, istuin 3 `-3st`, istuin 4 `+6st` ja siitä eteenpäin vuorotellen ylös ja alas kolmen sävelaskeleen välein. Saman luokan pelaajat erottuvat siis aina, ja istuinrivi korvaa oletuksen.

## 8. Laukaisu ja ajoitus

### 8.1 RogueScript (M 9.3, laajennus)

| Funktio | Paluu | Huomio |
| --- | --- | --- |
| `play(sound: name, at: alue = none, gain: percent = 100%, pitch: st = 0, by: tile)` | `handle` | nykyinen `play` palauttaa nyt kahvan |
| `stop(h: handle, fade: time = 0ms)` | `none` | pysäyttää äänen, musiikin tai puheen |
| `music(song: name, fade: time = 2s, from: time = 0ms)` | `none` | vaihtaa musiikin ristihäivyttäen. `music(none)` palauttaa kartan musiikin |
| `stinger(song: name, at: text)` | `none` | soittaa kappaleen musiikin päälle. Duck-säännöt hoitavat vaimennuksen |
| `room(r: name, fade:)`, `ambience(a: name, fade:)` | `none` | luku 4. `room(none)`, `ambience(none)` ja `music(none)` ilman häivytystä palauttavat kartan omat |
| `bus_volume(b: number, to: percent, fade:)` | `none` | esimerkiksi kohtauksen aikana |

- Kaikki ovat esitystä: ne eivät muuta pelin tilaa, eikä niiden kahva tallennu. Kahva toimii vain saman pelikerran aikana, ja tallennuksesta ladattu peli aloittaa hiljaisuudesta, jonka jälkeen kartan `ambience` ja soivat `continuous`-äänet palautuvat.
- **Musiikkia ei tallenneta.** Esitys johdetaan pelin tilasta. Latauksen jälkeen soivat pelaajan kartan tai alueen `music`, `ambience` ja `room` sekä kuuluvat `continuous`-äänet, joten tavallinen peli ei tarvitse mitään omaa. Kappale alkaa alusta, mikä on luonteva latauksen jälkeen.
- **Logiikan ohitus** (`music(SONG.BOSS)`) on esitystä eikä säily latauksessa. Musiikki, joka kuuluu pelin tilaan (pomotaistelu kesken), valitaan `game`-kentän kyselyllä `music KYSELY`, joka palauttaa kappaleen nimen tai `none`. Kysely luetaan tilasta, joten musiikki on oikein myös latauksen jälkeen. Kohtauksen kesken tallennetussa pelissä aikajana jatkuu (RS 9), joten sen `music`-rivi soi uudelleen, jos se on vielä edessä.

### 8.2 Ajoitus välikehyksissä

- Ääni soi välikehyksessä, jossa sen aiheuttanut mikroaskel näytetään (M 7.2). Saman välikehyksen äänet alkavat samalla hetkellä. `frame 0` -pelissä saman kierroksen äänet soivat yhdessä syötteen odotuksella.
- Kohtausten aikajanojen ajat (`0500ms play(SFX.LEVER)`) ovat näytetarkkoja: sovellus antaa piirille aikajanan alun, ja piiri ajoittaa äänen sen mukaan.
- **Tahdissa** (RLML-tahti) ääni soi välikehyksen aikataulun hetkellä. **Kiinniotossa** piiri soittaa vain viimeisen kehyksen äänet, ja saman äänen useat laukaisut yhdistyvät `max`- ja `gap`-sääntöjen mukaan.
- Teletype ja lokin sivutus eivät viivästä ääntä.

### 8.3 Toistettavuus

- Piirin satunnaisvirta on oma: siemen johdetaan pelin siemenestä ja laukaisulaskurista. Saman syötelokin toisto tuottaa saman äänen bitilleen samalla alustalla.
- `rlml run` ja testit käyttävät hiljaista taustajärjestelmää, joka ottaa komennot vastaan mutta ei laske ääntä.
- **`rlml audio`-komento** renderöi äänen, kappaleen, taustaäänen tai syötelokin koko äänen WAV-tiedostoksi ilman äänilaitetta: `rlml audio game.rlml SFX.TREASURE -o aarre.wav` ja `rlml audio game.rlml --keys lapipeluu.keys -o ajo.wav`.

## 9. Toteutus (`crates/rlml-audio`)

**Moduulit:**

| Moduuli | Sisältö |
| --- | --- |
| `dsp` | PolyBLEP-oskillaattorit, aaltotaulut, kohinat, SVF, verhokäyrät, Hermite-muunnin, FDN-kaiku, kaiutin, limitteri |
| `voice` | ääni ja kerrokset, poolit, varastaminen |
| `bank` | moottorin mallista käännetyt `sfx`-, `midi`-, `instrument`-, `curve`-, `wave`-, `room`- ja `voice`-määrittelyt indekseiksi |
| (crate `midisidious`) | SMF ja `.mid.cfg` tapahtumalistaksi ja soittimiksi, kappalesoitin ja nuotit ilman kappaletta |
| `sample` | WAV/OGG/MP3-purku symphonialla, muistiin purettu ja virta |
| `speech` | kuiskaaja-adapteri: kehyspooli, takapää, PCM-välimuisti |
| `engine` | komennot ja tapahtumat, väylät, ducking, tilat, master |
| `out` | cpal-ulostulo, hiljainen taustajärjestelmä, WAV-renderöijä |

**Riippuvuudet:** cpal (äänilaite), rtrb (komento- ja tapahtumajonot), midisidious (MIDI, git-riippuvuus julkisesta reposta Saamac1/midisidious, lukittu committiin; paikallista kehitystä varten `[patch]` polkuun `../midisidious/rust`), symphonia ominaisuuksin `wav`, `ogg`, `vorbis` ja `mp3` (näytteet; puhdas Rust, toimii myös wasmissa), kuiskaaja (puhe, polku- tai git-riippuvuus), hound (vain testeissä).

**Säikeet:**

- Pelisäie lähettää komentoja rtrb-jonoon. Komennot ovat pieniä kopioitavia arvoja indekseineen, eikä niissä kulje muistia, jonka äänisäie joutuisi vapauttamaan.
- Äänisäie (cpal-callback) lukee jonon lohkon alussa, renderöi ja lähettää tapahtumat (ääni päättyi, puheen sana, ylivuoto) toiseen jonoon.
- Virtojen purku ja puheen etupää ajetaan taustasäikeessä, joka täyttää esivaratut renkaat. Tyhjä rengas on hiljaisuutta ja varoitus, ei odotusta.
- Pankin vaihto (pelin uudelleenlataus, `reload`) rakentaa uuden pankin pelisäikeessä ja vaihtaa sen osoittimella. Vanha pankki palaa pelisäikeelle vapautettavaksi.

**Reaaliaikasäännöt:** renderöinnissä ei ole muistinvarausta, lukkoja, tiedosto-operaatioita eikä tulostusta. Testissä laskeva allokaattori kaatuu, jos `render` varaa muistia. Denormaalit vältetään asettamalla FTZ/DAZ callbackin alussa ja lisäksi nollaamalla takaisinkytkettyjen tilojen pienet arvot (|x| < 1e-20).

**Web (tehty 21.12.2026).** Piiri ajetaan wasmina pelin Web Workerissa, samassa säikeessä kuin peli, joten komennot menevät suoraan moottorille (`rlml_audio::circuit::Local`).
- Worker renderöi 1024 kehyksen palan kerrallaan noin 0,1 s edelle ja lähettää palat AudioWorkletille (`www/audio.js`) omalla MessagePortillaan.
- Worklet soittaa palat järjestyksessä ja kertoo workerille, montako kehystä se on soittanut.
- Konteksti avataan 44,1 kHz:llä. Jos selain ei suostu siihen, worklet uudelleennäytteistää lineaarisesti.
- Selain sallii äänen vasta ensimmäisen näppäimen tai kosketuksen jälkeen. Sitä ennen piiri pudottaa kertaäänet ja stingerit, koska ne soisivat myöhässä kaikki kerralla. Tila, taustaääni ja musiikki pysyvät voimassa ja alkavat äänen mukana.
- Piilotettu välilehti on hiljaa. Osoitteen `?mute` soittaa pelin ilman ääntä.
- `bundle.sh` vie pelin äänitiedostot (MIDI, `.mid.cfg`, WAV, OGG, MP3) `game.json`iin base64:nä (`blobs`). Pankki lukee ne muistista (`parse::read_game_from`), ja `stream` puretaan kokonaan, koska selaimessa ei ole purkusäiettä.
- Äänikäskyjen silta on yhteinen päätteen kanssa (`rlml_app::circuit`, ominaisuus `audio`).
- Puhe ei ole vielä selaimessa.

## 10. Siirtymä ja hyväksyntä

1. **Referenssit.** Kapteeni Aaltolan C-koodi renderöi jokaisen SfxId/arg-yhdistelmän, ambiencen ja teemakappaleen WAV-tiedostoksi (`tools/musicwav.c`:n pohjalta).
   *Tehty tehosteille:* `crates/rlml-audio/tools/aaltola_ref.c` (`make -C crates/rlml-audio/tools`) renderöi 12 tehostetta tiedostoihin `crates/rlml-audio/tests/reference/aaltola/`. Taustaäänet ja teema puuttuvat.
2. **Piiri ja `rlml audio`.** `dsp`, `voice`, `engine` ja WAV-renderöijä ensin. Kultaiset WAV-tiedostot `crates/rlml-audio/tests/golden/`, vertailu toleranssilla (huippu ±1 LSB i16 samalla alustalla), päivitys `RLML_BLESS=1`.
   *Tehty myös (vaihe 2b):* jaettu 8-linjainen FDN-kaiku (Householder-matriisi, vaimennus joka linjassa, predelay), tilat (`room`), joiden kaiku liukuu tilasta toiseen häntää katkaisematta, taustaääni (`Engine::set_ambience`) ristihäivytyksineen ja `events:`-alilohko. Väylän `reverb`-lähetys kerrotaan tilan `reverb`-arvolla. `rlml audio` soittaa silmukan taustaäänenä (`--seconds`) ja ottaa tilan (`--room`). *Vaihe 2c:* jaettu stereokaiutin (viivelinja kanavaa kohti, takaisinkytkentä alipäästön läpi, ajan liuku tempon vaihtuessa, `Engine::set_tempo`), väylän `echo`-lähetys ja `game`-lohkon `- echo`-rivi sekä `duck`-säännöt väylä- ja äänilähteillä. Väylän oletuskaikulähetys on nyt speksin mukaisesti 0 %, joten Aaltolan `BUS_SFX` saa rivin `reverb 100%`. Ratkaisut: ilman kappaletta tempo on 120 bpm; väylälähde väistää täysin −30 dBFS:stä ylöspäin ja ei lainkaan −50 dBFS:n alapuolella; väistö liukuu lineaarisesti ja koskee myös lähetyksiä (D 12.2, D 12.11). *Vaihe 2d:* pelaajan voimakkuudet (väylän `role`, `settings`-rivit `volume_sfx` … `volume_ambience` ja `speech`, `Engine::set_volume`, jonka muutos liukuu lohkon ajan) sekä piirretyt käyrät (`curve`) verhokäyränä (`env KÄYRÄ`) ja suotimen käyränä (`cutoff KÄYRÄ`, 20 Hz:stä suotimen taajuuteen oktaaveina). `SFX.HIMMELI` soi nyt käyrällä `CURVE.BELL` (RMS +0,6 dB, kaistat enintään +0,6 dB synth.c:stä), ja sen häntä on 0,5 s lyhyempi, koska lineaarinen käyrä ei piirrä alimman rivinsä alle. Ratkaisu: tyhjiä sarakkeita piirroksen lopussa ei ole, joten käyrän `length` on viimeisen piirretyn sarakkeen kohta. *Vaihe 2e:* piirretyt aallot (`wave`, kaistarajoitetut taulut puolen oktaavin välein), äänitiedostot (`audio`, `preload`, `workdir`, `stream`, `loop from … to …`, `bus`, `gain`; WAV 8/16/24/32-bittinen ja liukuluku, OGG Vorbis ja MP3 symphonialla, muoto sisällöstä) sekä `sample`-kerros Hermite-muuntimella ja stereona. Äänilaite on `rlml_audio::out` (ominaisuus `device`): cpal avaa oletuslaitteen 44,1 kHz:n liukulukuna, piiri soi callbackissa, ja komennot kulkevat rtrb-jonossa. `rlml audio … --play` soittaa äänen laitteesta. Ratkaisut: laite, joka ei soita 44,1 kHz:llä, on virhe eikä sitä muunneta; kaikki äänet ladataan pelin latauksessa, kunnes lataaja on pelisäikeessä (vaihe 6); `stream` puretaan omassa säikeessään lohkoiksi, joita callback lukee lukitsematta, ja purettu pysyy muistissa (rengaspuskuri myöhemmin); laitteen kahvat antaa pelin puoli, joten `stop` toimii ennen kuin ääni on alkanut. Kartan `room`/`ambience`-kentät, pelin äänitapahtumat ja `rlml play`:n äänet tulevat vaiheessa 6.
   *Tehty:* lähteet `sine`, `triangle`, `saw`, `pulse` ja `noise` (white, pink, brown, metal), `glide`, `vibrato`, `steps`, `pwm`, `fm`, `ring`, `sync`, `drive`, SVF-suodin (`q`, `sweep`, `track`), `env` (iskevä, ADSR, ei käyrää), `gain`, `pan`, `delay`, `lfo`, otsikon kentät, pooli ja varastaminen, väylien voimakkuus sekä master ja limitteri. Lisäksi testi, joka varmistaa, ettei `play` ja `render` varaa muistia, ja `rlml audio FILE SOUND -o OUT.wav`. Väliaikainen lukija `rlml_audio::parse` lukee äänilohkot, kunnes `rlml-core` lukee ne itse (vaihe 6). Puuttuvat vielä kaiku, kaiutin, ducking, tilat, `events:`, `curve`, `wave`, `sample` ja äänilaite.
3. **Kapteeni Aaltolan äänet datana.** synth.c:n reseptit kirjoitetaan `sfx`-lohkoiksi tiedostoon `lib/examples/aaltola/sfx.rlml`, ja niitä verrataan referensseihin korvalla ja oktaavikaistojen energialla.
   *Kaiku ja taustaäänet:* `AMB.DECK`, `AMB.HOLD` ja `AMB.CAVE` osuvat synth.c:hen 0,1 dB:n tarkkuudella (RMS) ja oktaavikaistoittain enintään 2,9 dB:n päähän. Kaiun häntä (tehoste luolassa ja ruumassa) osuu 0,3–2,6 dB:n päähän kolmessa ajanjaksossa 0,4–1,6 s, kaistat 8 kHz:iin asti ±6 dB. Yli 8 kHz:n kaista jää vertailun ulkopuolelle, koska synth.c:n Freeverb-kampasuotimet soivat diskantissa pidempään kuin FDN. Lokin sävel laskee huipulta, kun synth.c:ssä se nousee ensin 60 ms. synth.c:n luola ja ruuma ovat sama kaiku eri määrällä, joten Aaltolan tilat ovat `size 35% damp 30%`.
   *Tehty 11 tehosteelle* (`crates/rlml-audio/tests/aaltola.rs`): kesto ±40 ms, RMS ±1,5 dB ja oktaavikaistat ±3 dB (±5 dB, jos tehoste arpoo välistä). Sävyäänet osuvat 0,1–0,7 dB:n päähän. `SFX.TALK` korvautuu kuiskaajalla.
4. **MIDI.** Midisidious siirretään Rustiin, ja se soittaa kappaleet ja `note`-kerrokset (luku 5).
   *Tehty:* crate `midisidious` (`~/midisidious/rust`, C-versio e30f60a) on bittitarkka C:n kanssa tällä Macilla viidellä vertailulla (merimies, GM-pankki, scifi ja kaiku, asetukset, ruututila). Se lukee SMF:n ja `.mid.cfg`:n itse (`load_song`, `instrument`). rlml-audio: `midi`-ilmoitus kohtineen ja `bank`-määreineen, `preload midi`, pankin kappaleet, kolme kappalesoitinta (musiikin ristihäivytys, silmukka `loop from` tai merkki `loop`, `from`-kohta, stinger), `duck … under SONG`, kappale jatkuu pankin vaihdossa, `instrument`-lohko ja `note`-kerros. `rlml audio FILE SONG.X [--play]` renderöi tai soittaa kappaleen (merimies: RMS 1,002 × midisidiouksen oma). Ydin: `midi`- ja `instrument`-lohkot (lajit *song* ja *instrument*), kartan ja alueen `music` on kappale tai ääni, ja esitysfunktiot `music(song, fade, from)` ja `stinger(song)`. Sovellus valitsee musiikin kuten taustaäänen (logiikan ohitus voittaa alueen ja kartan, 2 s:n ristihäivytys), ja pääte soittaa sen. Testit: `tests/music.rs`, `tests/notes.rs`, reaaliaikatesti (ei muistinvarausta myös musiikin ja nuottien kanssa) ja sovellustesti. Ratkaisut: kappale skaalataan kuten midisidiouksen työkaluissa (`--level 0.1`); nuotti on `NOTE_LEVEL` 0,7, jolloin `note GM 1 A4` on suunnilleen yhtä kova kuin `sine`-kerros; `music` ja `stinger` palauttavat `none`, koska `music(none)` riittää musiikin lopettamiseen.
   *Tehty myös:* `game`-kenttä `music KYSELY`. Sovellus kutsuu kyselyä jokaisella esityksen kierroksella (välikehys ja syötteen odotus) pelaajahahmo `self`-arvona ja sen kartta karttana, kyselyn omalla virralla. Kappaleen nimi voittaa alueen ja kartan, `none` antaa ne takaisin, ja logiikan `music(…)` voittaa kyselyn. `check` vaatii kyselyn ilman parametreja, ja ajonaikainen virhe näkyy pelin ilmoituksena ja antaa paikan musiikin.
   *Vielä auki:* musiikin kahvat.
5. **Näytteet.** WAV, OGG ja MP3, muistiin purku ja virta, silmukkapisteet.
6. **Integraatio.** `syntax.rs` hyväksyy ilmoitukset, `check` tarkistaa nimet ja väylät, core lähettää esitystapahtumat, `rlml-app` ja `rlml-tui` avaavat äänilaitteen.

   *Tehty (vaihe 6):* ydin hyväksyy lohkot `sfx`, `room`, `curve`, `wave` (piirroksineen), `bus` ja `duck` sekä rivit `audio "…" as NIMI`, `preload` ja `workdir`, ja `sfx`/`audio`, `room`, `curve` ja `wave` ovat nimiä (lajit *sound effect*, *room*, *curve*, *wave*). `check` tarkistaa `sounds`-rivin `effect`-nimen sekä kartan otsikon ja `areas:`-rivin `room`-, `ambience`- ja `music`-nimet, RogueScriptin `play`-, `room`- ja `ambience`-nimet tarkistuvat kuten muutkin nimet, ja `rlml check` ja `rlml play` lukevat pelin tiedostot myös piirin lukijalla (`parse::read_game`: vakiot yhteiset, nimiavaruus ja `workdir` tiedostokohtaisia, `/`-polut pelin juuresta), joten piirin virheet tulevat tiedostoineen ja riveineen. Esitysfunktiot `room`, `ambience` ja `bus_volume` ovat uusia, ja `play` saa `gain`- ja `pitch`-parametrit. Kun etupäällä on piiri, `noise` lähettää pelaajien kuuleman äänen esitystapahtumana `heard` (kovin kuultu taso ja lähteen taso). `rlml-app` (`sound.rs`) tekee esitystapahtumista vihjeitä (`Cue`) piirille `SoundOut`: `falloff` tasoa tai ruutua kohti, panorointi kameran kohteesta suhteessa kartta-alueen puolikkaaseen leveyteen kertaa `pan_width`, sekä kameran ruudun tila ja taustaääni tarkimmalta alueelta tai kartalta (perivä kartta pohjalta) 1,2 s:n liu'ulla. Ilman piiriä peli on hiljainen eikä kuulemista lasketa (`run`, testit, selain). `rlml-tui` (`sound.rs`) soittaa vihjeet laitteella nimen mukaan, ja `rlml play` avaa laitteen ennen päätettä (`--mute` soittaa hiljaa). Moottoriin tuli väylän liukuva säädin (`Engine::set_bus_volume`), ja laitteen virheet lasketaan eikä niitä kirjoiteta pelin ruudulle.

   *Vaihe 6b:* `play` palauttaa istunnon kahvan (bitti `SOUND_HANDLE`, ei tilaa), ja `stop(h, fade)` häivyttää äänen; kohtauskahvalle `fade` on virhe. Kaukainen ääni (kuultu taso alle puolet lähteen tasosta) soi kaksinapaisen 1,2 kHz:n alipäästön läpi. Jatkuvat äänet: entiteetti, jolla on `sound`-komponentti, soi lajinsa `effect`-äänellä silmukkana niin kauan kuin pelaajat kuulevat sen, ja voimakkuus, panorointi ja kaukaisuus seuraavat sitä lohkon mittaisella liu'ulla (`Engine::steer`). Muunnelmat tilen mukaan: tilen ominaisuus `effect LAJI ÄÄNI`, nimihaku `ÄÄNI.<tile>` tarkimmasta nimestä perusnimeen, `effect … by tile` ja `play(…, by: tile)`, sekä latauksen varoitus nimihaun äänestä, joka ei soisi koskaan. Asetukset `volume`, `volume_*` ja `speech` hyväksytään ja tarkistetaan. Esitystapahtumien äänet otetaan talteen välikehyksen syntyessä ja soivat, kun pääte näyttää kehyksen (`App::frame_cues`). `f5` lukee pankin uudelleen: uusi pankki kulkee laitteelle laatikossa, soivat äänet soivat loppuun vanhalla pankilla, ja korvattu pankki palaa pelisäikeeseen vapautettavaksi. Ratkaisut: jatkuvan äänen lähde kuuluu esitykseen, joten logiikan `continuous`-äänet (kuuleminen ja `hear`-tapahtumat) ovat vielä ytimen työtä; `by: tile` on jäsentimessä sana eikä funktio `tile`.

   *Vielä auki:* puhe vaihetta 7, ja logiikan jatkuvat äänet (`noise … rounds`, `continuous`-lajin kuuleminen) ytimen hearing-koodia. Profiilin asetusvalikkoa voimakkuuksille ei vielä ole.
7. **Puhe.** Ensin PCM-polku ja sitten reaaliaikainen kanava.

   *Tehty (PCM-polku, 22.12.2026):* kuiskaaja-rust on git-riippuvuus (julkinen repo Saamac1/kuiskaaja-rust, lukittu committiin). Lohko `voice` (`base`-esiasetus, `pitch`, `formant`, `rate`, `breath`, `range`, `natural`, `whisper`, `language fi`, `bus`, `gain`) kuuluu pankkiin, ja ytimessä se on nimilaji *voice*. Entiteetin komponentti `- voice NIMI` ja asetus `- narrator NIMI` tarkistetaan. STD:n `lib/std/voices.rlml` antaa äänet `VOICE.MAN` … `VOICE.NARRATOR` ja väistön `duck 2 4 under 3 to 50%`. Asetus `speech` on `off`, `on` (kohtausten `say`) tai `all` (myös lokin viestit kertojan äänellä, kuten C-pelin puhetila). Sovellus lähettää vihjeet `Cue::Say` ja `Cue::Hush`: repliikki puhutaan, kun sen ikkuna aukeaa, ja kuittaus katkaisee sen 80 ms:ssa. Lokin viesti, jolla on puhuja (`log(…, speaker: e)`), puhutaan puhujan äänellä tekstin merkistä `{>}` alkaen, joten nimi näkyy mutta jää puhumatta (`World::spoken_text`); Aaltolan luurangot kuiskaavat repliikkinsä näin C-pelin äänillä. `CircuitSound` renderöi repliikin 44,1 kHz:llä omassa säikeessään (selaimessa omassa työsäikeessään, `singer.js`; repliikki vie noin 10–70 ms), ja piiri soittaa sen puheväylällä omassa paikassaan (`Engine::speak_as`, kaksi paikkaa, joista uusi häivyttää vanhan). Kertojan viestit jonoutuvat: ne odottavat repliikin ja edellisen kertojan puheen loppuun, ja odottaneet viestit luetaan yhtenä ilmauksena kuten C-pelissä. Yli 2 s odottanut viesti jää lukematta. Ratkaisut: pelin puoli pitää neljän viimeisen repliikin näytteet, joten äänisäie ei vapauta niitä; puheen loppu lasketaan piirin kellosta ja repliikin pituudesta eikä palautteesta; peli, joka ei ole vielä aloittanut ensimmäistä vuoroaan, luetaan alusta, ja ladatun pelin vanhaa lokia ei lueta.

   Puhetila vaihtuu pelissä moottorin toiminnolla `speech` (`on` → `all` → `off`), joka toimii näppäimenä ja nappina. Valinta tallentuu profiilin varastoon tiedostoon `speech`, ja tila näkyy alarivillä (`STD.SPEECH.*`). Aaltolassa se on `p` ja puhelimen nappi ”puhe”, kuten C-pelin P.

   *Vielä auki:* `mood` ja tunnetagit (`{=MOOD.X}`), istuimen äänet (`VOICE.X.SEATn` ja oletussiirrot), `preload speech` ja `render speech`, sanojen synkronointi ja `say_wait speech`, `rlml audio`-komento puheelle sekä reaaliaikainen kanava.
8. **Web.**

## 11. Avoimet kysymykset

- **sfxlab.** Malliäänestä tehosteita tekevä kehitystyökalu ja sen tarvitsema `frames:`-alilohko: [RLML-sfxlab](RLML-sfxlab.md).
- **TerminalTracker.** Kun kieli valmistuu, `audioscript` voi tuottaa saman pankin kuin `sfx`-lohkot. Pankin sisäinen muoto kannattaa pitää julkisena rajapintana sitä varten.

---

## Liite A: Kapteeni Aaltolan äänet

Ajantasainen ja referensseihin verrattu versio on tiedostossa `lib/examples/aaltola/sfx.rlml`. Tämä liite on alkuperäinen luonnos, ja sen arvot poikkeavat paikoin synth.c:stä (kohinan nousuaika on synth.c:ssä aina 3 ms, ja `SFX.HIMMELI` on synth.c:ssä kaksi huojuvaa siniä ja lyhyt osasävel, ei FM-kello).

```
namespace AALTOLA

sfx SFX.STEP bus BUS_SFX max 2 gap 40ms
- noise low 650..900hz env 3ms 80ms gain 50%
- triangle 130hz glide 80hz 70ms env 4ms 70ms gain 13%

sfx SFX.STEP.CAVE_FLOOR bus BUS_SFX max 2 gap 40ms
- noise band 1500..2100hz q 1.4 env 2ms 60ms gain 45%
- pulse 95hz glide 60hz 40ms env 4ms 40ms gain 5%

sfx SFX.BUMP bus BUS_SFX
- pulse 150hz glide 45hz 180ms env 4ms 180ms gain 16%
- noise low 280hz env 2ms 120ms gain 50%

sfx SFX.TREASURE bus BUS_SFX
- pulse C5 steps 60ms 0 4 7 12 env 4ms 120ms gain 8%

sfx SFX.KEY bus BUS_SFX
- pulse A5 env 4ms 150ms gain 8%
- pulse D6 delay 80ms env 4ms 150ms gain 8%
- noise high 5khz env 1ms 50ms gain 20%

sfx SFX.AMULET bus BUS_SFX priority 8
- triangle C5 steps 70ms 0 4 7 11 14 16 19 24 env 4ms 500ms gain 8%

sfx SFX.DOOR bus BUS_SFX
- saw 200hz glide 135hz 550ms vibrato 19..27hz 200c band 900hz q 2 env 40ms 550ms gain 12%

sfx SFX.DOOR_CLOSE bus BUS_SFX
- saw 150hz glide 125hz 220ms vibrato 19..27hz 200c band 900hz q 2 env 40ms 220ms gain 12%
- noise low 240hz delay 220ms env 2ms 140ms gain 60%

sfx SFX.HIMMELI bus BUS_SFX
- sine A4 gain 0% env 1ms 3s
- sine A4 fm 1.0 40% env CURVE.BELL length 3s gain 20%

sfx SFX.TRAVEL bus BUS_SFX
- noise band 500hz q 0.6 env 20ms 450ms gain 30%
- triangle 320hz glide 90hz 400ms env 4ms 400ms gain 7%

sfx AMB.CAVE bus BUS_AMB loop
- noise low 300hz gain 30% lfo gain 0.07hz 30% lfo cutoff 0.05hz 120hz
events:
- SFX.DRIP every 2s..9s pan -80..80%

room ROOM.CAVE reverb 80% size 70% damp 30%
room ROOM.HOLD reverb 18% size 30% damp 60%
room ROOM.DECK reverb 0%

midi "teema.mid" as SONG.THEME loop bus BUS_MUSIC
midi "teema.mid" as SONG.VICTORY bus BUS_MUSIC gain 160%

duck BUS_SFX BUS_SPEECH BUS_AMB under SONG.VICTORY to 35% attack 150ms
```

`C5 steps 60ms 0 4 7 12` vastaa synth.c:n neljää erillistä kanttinuottia (523, 659, 784 ja 1047 Hz). Taajuudet ja kestot on luettu `synth_trigger()`-funktiosta. Kohinan Q-arvot on luettu samoin; tasot tarkistetaan vertailurenderöinnillä, koska C-koodin sisäinen skaalaus ja tämän luonnoksen `gain` eivät ole vielä sama asteikko.

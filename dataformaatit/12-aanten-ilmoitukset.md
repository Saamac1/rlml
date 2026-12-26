[RLML](../README.md) › [RLML-dataformaatit](README.md)

# 12. Äänet

Äänet kirjoitetaan RLML:n lohkoina: tehosteet (`sfx`), soittimet (`instrument`), piirretyt käyrät ja aallot (`curve`, `wave`), tilat (`room`) ja puheäänet (`voice`, `mood`). Valmiit äänitiedostot (WAV, OGG, MP3) ja MIDI-kappaleet ilmoitetaan nimillä. Soittaminen kuuluu pelilogiikkaan ja moottorin esitykseen (moottoridokumentti, luku [7.6](../moottori/07-esitys.md#76-ääni)). Ääni on esitystä: se ei muuta pelin tilaa eikä tallennu. Jos yhtään ääntä ei ole ilmoitettu, pelissä ei ole ääntä.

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
- **`midi`** ilmoittaa MIDI-kappaleen (SMF, tyyppi 0 tai 1). Soittimet tulevat kappaleen vieressä olevasta `.mid.cfg`-tiedostosta (`teema.mid.cfg`) ja ilmoituksen kohdista (luku [12.9](#129-midi-kappaleet-ja-soittimet)). Otsikon `bank NIMI` valitsee äänipankin.
- `as NIMI` antaa äänelle nimen, jolla siihen viitataan. Nimi kuuluu yhteiseen nimiavaruuteen (luku [4.3](04-nimiavaruudet.md#43-nimiavaruuteen-kuuluvat-nimet)), ja ryhmä (`SFX.*`) kattaa koko ryhmän.
- **Määreet** rivin lopussa:
  - `stream` soittaa äänen virtana, joka puretaan soiton aikana. Ilman sitä ääni puretaan kokonaan muistiin. Musiikki ja pitkät taustaäänet kannattaa soittaa virtana. Lyhyt tehoste virtana antaa latausvaroituksen, koska virran alku voi viivästyä.
  - `loop` soittaa äänen silmukkana. `loop from AIKA` palaa silmukan lopussa kohtaan AIKA, joten johdanto soi kerran, ja `loop from AIKA to AIKA` rajaa silmukan molemmista päistä. MIDI-kappaleessa silmukan alun voi merkitä myös merkkitapahtumalla (meta-tapahtuma marker) `loop`.
  - `bus N` valitsee väylän (luku [12.2](#122-väylät)), ja `gain P%` säätää voimakkuutta.
- `preload` ilmoituksen edessä lataa äänen etukäteen. Muuten ääni ladataan ensimmäisellä soitolla. *Toistaiseksi* (kunnes moottorin lataaja lukee äänilohkot, RLML-aanipiiri vaihe 6) kaikki äänet ladataan pelin latauksessa, ja `stream` aloittaa purkunsa omassa säikeessään jo silloin. Puretut näytteet pysyvät muistissa.
- Ääni, joka soi virtana nopeammin kuin se ehtii purkautua, on hiljaa siihen asti, kunnes purku ehtii kohdalle. Piiri laskee nämä alitukset.
- `audio`-ilmoitus on myös samanniminen ääni, jonka voi soittaa `play`-kutsulla ja antaa taustaääneksi tai väistön lähteeksi. `loop from` ja `to` ovat äänen sisällä, ja `from` on ennen `to`-kohtaa. Muuten ilmoitus on latausvirhe.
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
- **Kentät:** `volume` on väylän voimakkuus (oletus 100 %), `reverb` lähetys kaikuun (oletus 0 %), joka kerrotaan tilan kaiulla (luku [12.8](#128-taustaäänet-ja-tilat)), `echo` lähetys kaiuttimeen (oletus 0 %, luku [12.11](#1211-piirin-ja-pelaajan-asetukset); ensimmäinen toisto soi lähetyksen voimakkuudella, ja jokainen seuraava `feedback`-kertoimella hiljempaa) ja `role` väylän laji pelaajan voimakkuusasetuksille: `sfx`, `music`, `speech` tai `ambience` (oletus `sfx`).

**Väistö.** `duck` vaimentaa väyliä, kun toinen väylä tai ääni soi:

```
duck BUS_AMB BUS_MUSIC under BUS_SPEECH to 60% attack 80ms release 400ms
duck BUS_SFX BUS_SPEECH BUS_AMB under SONG.VICTORY to 35%
```

- Rivi on `duck VÄYLÄT under LÄHDE to P% [attack AIKA] [release AIKA]`. Lähde on väylä, jolloin vaimennus seuraa väylän voimakkuutta, tai ääni tai `midi`-kappale, jolloin vaimennus kestää niin kauan kuin se soi. Stingerin vaimennus päättyy sen viimeiseen nuottiin, ei jälkikaikuun. `attack` on oletuksena 50 ms ja `release` 300 ms.
- **Väylä lähteenä.** Väylän huippu mitataan sen voimakkuuden jälkeen mutta ennen väistöä. Vaimennus on täysi −30 dBFS:stä ylöspäin, eikä sitä ole −50 dBFS:n alapuolella. Siltä väliltä se kasvaa tasaisesti. Väylä ei voi väistää itseään. Vaimennus liukuu lineaarisesti: `attack` on aika olemattomasta täyteen ja `release` takaisin.
- **Ääni lähteenä.** Ääni vaikuttaa siitä hetkestä, kun sen viive on kulunut, siihen asti, kun se loppuu tai sen häivytys alkaa.
- Väistö vaimentaa väylän myös sen kaiku- ja kaiutinlähetyksissä. Sääntöjä on enintään 16.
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
- **Sävel:** `A4`, `C#5`, `Eb3`. A4 on 440 Hz, ja oktaavi vaihtuu C:n kohdalla. Kerroksessa `note` sävel on nuotti (luku [12.9](#129-midi-kappaleet-ja-soittimet)).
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
| `pitch` | sävelaskel tai sentti | `0st` | siirtää kaikkia kerroksia yhdessä; väli (`-4..4st`) arvotaan kerran soittoa kohti, joten kerrosten väliset intervallit säilyvät. Kohina ilman omaa taajuutta ja suotimet eivät siirry |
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
| `sample` | `- sample SFX.HIT +3st` | `audio`-ääni kerroksena; sävelsiirto, suodin ja verhokäyrä toimivat sen päällä. Ilman säveltä ja sävelellä A4 (440 Hz) ääni soi omalla korkeudellaan, ja `+3st` tai `C5` soittaa sen kolme puolisävelaskelta ylempää. Kerros soi tiedoston loppuun tai silmukkana, joten se ei tarvitse `length`-kenttää. Stereotiedosto pysyy stereona |

**Sävel ja modulaatio:**

| Kenttä | Muoto | Merkitys |
| --- | --- | --- |
| `glide` | `glide 60hz 40ms`, `glide -12st 200ms` | sävel liukuu kohteeseen |
| `vibrato` | `vibrato 6hz 20c [after 80ms]` | sävelkorkeuden vaihtelu; `after` aloittaa sen myöhemmin |
| `steps` | `steps 60ms 0 4 7 12 [loop]` | arpeggio sävelaskelina: jokainen askel on oma nuottinsa koko verhokäyrällä, askelajan välein. `loop` vaihtaa säveltä paikallaan ilman uutta verhokäyrää |
| `pwm` | `pwm 0.3hz 15%` | pulssinleveyden vaihtelu |
| `fm` | `fm 2.0 150%` | taajuusmodulaatio edellisellä kerroksella: suhde ja syvyys. Pelkkä modulaattori merkitään `gain 0%` |
| `ring` | `ring` | rengasmodulaatio edellisellä kerroksella |
| `sync` | `sync` | edellinen kerros nollaa tämän vaiheen |
| `drive` | `drive 30%` | pehmeä särö ennen suodinta |

**Suodin:** `low`, `high`, `band` tai `notch` ja rajataajuus (`- saw C3 low 2.4khz q 0.9`). `q` on resonanssi (oletus 0.7), `sweep TAAJUUS AIKA` liu'uttaa rajataajuutta, `track P%` seuraa säveltä (100 % = oktaavi oktaavia kohti) ja `cutoff KÄYRÄ` käyttää piirrettyä käyrää. Kerroksella on yksi suodin.

**Verhokäyrä, paikka ja aika:**

| Kenttä | Muoto | Merkitys |
| --- | --- | --- |
| `env` | `env 2ms 60ms` | iskevä: lineaarinen nousu ja eksponentiaalinen lasku, joka vaimenee 60 dB laskun ajassa |
| `env` | `env 5ms 120ms 60% 200ms` | ADSR; tehosteessa pito kestää `length`-ajan, soittimessa nuotin loppuun |
| `env` | `env CURVE.BELL` | piirretty käyrä |
| `gain` | `gain 45%` | kerroksen voimakkuus |
| `pan` | `pan -30%` | panorointi −100 % (vasen) … 100 % (oikea) |
| `delay` | `delay 80ms` | kerros alkaa myöhemmin |
| `reverb` | `reverb 40%` | kerroksen oma lähetys kaikuun väylän lähetyksen lisäksi. Se soi myös kuivassa tilassa, jolloin jälkikaiunta-aika on edellisen tilan tai 1 s |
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

- **`curve NIMI length AIKA`** on verhokäyrä tai suotimen käyrä. Sarakkeet jakavat ajan tasan: ensimmäinen on alussa ja viimeinen `length`-ajan kohdalla, ja niiden välillä arvo muuttuu lineaarisesti. Ylin rivi on 100 % ja alin 0 %, joten sarake, jossa on vain alin rivi, on nolla kuten tyhjäkin. Piirros on 2–1024 saraketta leveä ja vähintään 2 riviä korkea. Leveys on pisimmän rivin pituus, joten tyhjät sarakkeet lopussa eivät näy: käyrä päättyy viimeiseen piirrettyyn sarakkeeseen, ja `length` on sen kohta.
- **Verhokäyränä** (`env KÄYRÄ`) käyrä on kerroksen voimakkuus. Kerros päättyy käyrän loppuun, ja jos viimeinen sarake ei ole nolla, se häivytetään 5 ms:ssa. Lopetus ei katkaise käyrää, kuten ei `env A D`:täkään.
- **Suotimen käyränä** (`low 4khz cutoff KÄYRÄ`) 100 % on suotimen taajuus ja 0 % 20 Hz, ja väli kulkee tasaisesti oktaaveina. `cutoff KÄYRÄ` ja `sweep` eivät käy samaan suotimeen. `track` ja `lfo cutoff` vaikuttavat käyrän päälle.
- **`wave NIMI`** on aaltomuodon yksi jakso. Piirroksen keskikohta on nolla, joten puolet riveistä on sen yläpuolella ja puolet alapuolella. Ylin rivi on 1 ja alin −1. Sarakkeen arvo on sen ylimmän `#`-merkin korkeus, ja jyrkkä reuna piirretään pystyviivana. Tyhjä sarake on nolla, ja sarakkeet yhdistetään suorilla viivoilla, myös viimeinen takaisin ensimmäiseen. Moottori tasoittaa aallon, joten korkeatkaan sävelet eivät laskostu: aallosta tehdään taulut puolen oktaavin välein (512 harmonista alaspäin), ja soiva sävel lukee kahta taulua, joiden ylin harmoninen on alle 19 kHz. Harmoniset häivyttyvät siksi pois viimeisellä puolella oktaavilla 19 kHz:n alapuolella.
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

- **`events:`** -alilohkon rivi on `- ÄÄNI every VÄLI [gain P%] [pan P%]`, ja väli arvotaan joka kerta uudelleen. Ensimmäinen soitto osuu satunnaiseen kohtaan ensimmäistä väliä, joten tapahtumat eivät ala yhtä aikaa taustaäänen kanssa. Tapahtumat soivat niin kauan kuin taustaääni soi, eikä niitä soiteta enää, kun se häivytetään pois. Tapahtuma on tavallinen tehoste (ei `loop`), ja rivejä on enintään 8.

**Tila** antaa kaiun pelaajan ympärille:

```
room ROOM.CAVE reverb 80% size 70% damp 30% predelay 20ms
room ROOM.HOLD reverb 18% size 30% damp 60%
room ROOM.DECK reverb 0%
```

- Kentät ovat `reverb` (kaiun määrä), `size` (tilan koko), `damp` (korkeiden vaimeneminen) ja `predelay` (viive ennen kaikua, enintään 250 ms). Oletukset ovat 0 %, 50 %, 50 % ja 0 ms. Koko on kaiun jälkikaiunta-aika: 0 % on 0,2 s ja 100 % 3,4 s (60 dB:n vaimeneminen). Arvot ovat kiinteitä eivätkä välejä.

**Kartan äänet.** Kartan otsikko saa määreet `room NIMI`, `ambience NIMI` ja `music NIMI` (luku [8.1](08-kartat-ja-prefabit.md#81-karttatiedosto)):

```
map CAVE.1 size 60x30 room ROOM.CAVE ambience AMB.CAVE music SONG.CAVE
```

- Nimetyn alueen rivi (luku [8.11](08-kartat-ja-prefabit.md#811-nimetyt-alueet-areas)) saa samat määreet, ja ne annetaan alueen yhdellä rivillä. Kun pelaajan ruudun tarkin alue, jolla määre on, antaa tilan, taustaäänen tai musiikin, se voittaa kartan.
- `ambience` on taustaääni (`sfx … loop` tai `audio … loop`) ja `music` kappale (`midi` tai `audio`).
- **Musiikki tilasta.** `game`-lohkon kenttä `music KYSELY` voittaa kartan ja alueen, kun kysely palauttaa kappaleen nimen, ja arvolla `none` soi kartan tai alueen musiikki. Musiikki ei tallennu, joten pelin tilasta riippuva musiikki kirjoitetaan kyselynä, ja se soi oikein myös latauksen jälkeen. Kysely on muotoa `query Q() -> name` eikä ota parametreja:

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

## 12.9 MIDI: kappaleet ja soittimet

MIDI-kappaleet ja `note`-kerrokset soittaa midisidious, ja soittimet kirjoitetaan sen avaimilla. Sama kappale kuulostaa samalta kuin midisidiouksen omilla työkaluilla.

**Kappale.** Kanavien soittimet tulevat General MIDI -oletuksista kappaleen soitinvaihtojen mukaan. Jos kappaleen vieressä on tiedosto `TIEDOSTO.cfg`, esimerkiksi `teema.mid.cfg` (midisidiouksen INI-asetukset), se luetaan. `midi`-ilmoituksen kohdat kirjoitetaan sen jälkeen, ja ne voittavat tiedoston:

```
midi "teema.mid" as SONG.THEME loop from 4s bus BUS_MUSIC bank scifi
- song reverb 0.3
- default release 0.2
- 1 wave saw cutoff 1800
- 2 program 33 wave triangle
- 3 volume 0.8 pan -0.3
- 10 kit orchestra
```

- `layer "RAITA" from P%` tuo raidan mukaan jännityksen noustessa, `vary` liu'uttaa ääntä sen mukana, ja `phrase N` on säkeen pituus tahteina (luku [12.12](#jännitys-ja-kerrokset)). Muu kohta alkaa osiolla, kuten tiedostossa: `song` (koko kappale), `default` (kaikki kanavat), kanava `1`–`16`, `program P` (soitin 1–128 millä tahansa kanavalla) tai `KANAVA program P`. Sen jälkeen tulevat arvoparit `avain arvo`. Avaimet, arvot ja rajat ovat samat kuin asetustiedostossa, ja virhe kertoo rivin.
- **Etusija** kasvaa tässä järjestyksessä: GM-oletus, äänipankin `[DEFAULT]`, äänipankin `[program P]`, `default`, `program P`, kanava ja lopuksi `KANAVA program P`.
- **`bank NIMI`** otsikossa valitsee äänipankin, kuten `[song] bank`. Midisidiouksen pankit ovat `scifi` (dronet ja avaruus), `fantasy` (keskiajan ja renessanssin soittimia), `chiptune` (C64, NES ja Game Boy, kaikki 128 soitinta), `popjazz` (67 jazz- ja popsoitinta) ja `gm` (tavalliset GM-soittimet, kun kappaleen asetuksissa on muu pankki). `popjazz` vaihtaa myös rumpusetiksi `pop`, ellei kappale valitse settiä itse.
- **`loop`** soittaa kappaleen silmukkana. Silmukka palaa kohtaan `loop from AIKA`, kappaleen merkkitapahtumaan (meta-tapahtuma marker) `loop` tai kappaleen alkuun, tässä järjestyksessä.
- **Kaiku.** Kappaleen oma kaiku (`song reverb`) soi midisidiouksen kaiulla. Väylän `reverb` lähettää kappaleen lisäksi tilan kaikuun (luku [12.8](#128-taustaäänet-ja-tilat)).

**Laulu.** Kohta `sing` antaa kappaleen sanat kuiskaajan laulettaviksi. Muu kappale soi ennallaan, ja peli soittaa sen kuten muunkin musiikin:

```
voice VOICE.BARDI base nainen

midi "vihreahiha.kar" as SONG.VIHREA loop bus BUS_MUSIC bank fantasy
- sing VOICE.BARDI gain 90%
```

- Kohta on `- sing ["RAITA"] [ÄÄNI] [from "TIEDOSTO"] [gain P%] [pan P%] [with melody]`. Ääni on `voice`-lohko. Sen voi jättää pois, jos tiedosto nimeää itse kuiskaajan äänen (tekstitapahtuma `kuiskaaja: voice=nainen`).
- **Sanat** ovat MIDI-tiedoston sanoitustapahtumissa (`.mid`) tai karaoketiedoston tekstissä (`.kar`). Jos sanoja ei ole, lataus antaa virheen. Ääntäminen on suomea.
- **Melodia** kuuluu laulajalle: raidan soitin vaikenee siltä kanavalta. `with melody` soittaa senkin. Tiedoston `from` melodiat eivät vaienna mitään.
- **Musiikkia, ei puhetta.** Laulu soi kappaleen väylällä sen kaiussa, silmukassa ja häivytyksissä, eikä asetus `speech` vaikuta siihen.
- **Laskenta.** Laulu lasketaan säe kerrallaan taustalla, kun kappale soitetaan ensimmäisen kerran, tai jo latauksessa ilmoituksella `preload midi`. Jos laskenta on kesken, laulu liittyy mukaan oikeasta kohdasta.
- **Kuoro.** Jokainen raita, jolla on sanat, on oma laulajansa. Kohta ilman raitaa koskee kaikkia, ja `"RAITA"` yhtä laulajaa raidan nimen mukaan. Väärä nimi on latausvirhe, joka luettelee laulajat. Kun laulajia on monta, tavut tasataan ja s:t pehmennetään.
- **`from "TIEDOSTO"`** lukee sanat ja sävelet toisesta MIDI-tiedostosta, esimerkiksi kun soittimet tarvitsevat kaikki kanavat. Ajat ovat molemmissa kappaleen alusta. Kohdan voi kirjoittaa yksinään, jos tiedosto antaa äänet.

```
midi "verdi.mid" as SONG.DIES_IRAE bus BUS_MUSIC bank fantasy
- sing from "verdi-kuoro.mid"
- sing VOICE.LUURANKO gain 80%
- sing "Sopraano 1" VOICE.NOITA pan -30%
```

- **Valmis laulu.** `from` ottaa myös äänitiedoston (`.ogg`, `.wav` tai `.mp3`), jolloin laulua ei lasketa pelissä: `- sing from "verdi-kuoro.ogg"`. Tiedosto alkaa kappaleen alusta ja soi kappaleen tahdissa, kaiussa, silmukassa ja häivytyksissä. Kentät `gain`, `pan` ja `with melody` toimivat, mutta raitaa tai ääntä ei voi antaa. Tiedoston tekee komento `rlml audio peli.rlml SONG.DIES_IRAE --singing -o verdi-kuoro.ogg`.
- **Etusija.** Ääni on raidan oman kohdan, sitten tiedoston ja viimeksi yhteisen kohdan. Yhteinen ja raidan `gain` kerrotaan keskenään. Raidan `pan` (-100–100 %) korvaa tiedoston arvon, ja yhteinen siirtää kaikkia.
- Kuorotiedoston muut asetukset, kuten `formant`, `delay` ja `even`, kuvaa kuiskaajan [README](https://github.com/Saamac1/kuiskaaja-rust#readme).

**Soitin** on midisidiouksen soitin tehosteita varten:

```
instrument INSTR.CHIME program 10 bank scifi
- release 0.6 fm_index 2

instrument INSTR.KIT drums orchestra
```

- Otsikko on `instrument NIMI [program P] [bank B] [drums [SETTI]]`. Pohjana on GM-soitin P (1–128, oletus 1) tai rumpusetti, ja sen päällä äänipankki B. Rumpusetit ovat `standard` (oletus), `orchestra`, `jazz`, `brush` ja `pop`.
- Kohdat ovat arvopareja `avain arvo` kanavaosion avaimilla.

**Nuotti tehosteessa.** Kerros `note` soittaa yhden nuotin soittimella:

```
sfx SFX.MENU.OK bus BUS_UI
- note INSTR.CHIME C5 vel 100 hold 80ms
- note INSTR.CHIME G5 vel 90 hold 80ms delay 60ms
- note GM 10 E6 hold 50ms delay 120ms
- note DRUMS 38 vel 110
- note DRUMS.ORCHESTRA 36 delay 100ms
```

- Soitin on `instrument`-lohkon nimi, `GM P` (General MIDI -soitin 1–128) tai `DRUMS` ja `DRUMS.SETTI`.
- **Sävel** on nuotti (`C5`, C4 on MIDI-nuotti 60), taajuus (`440hz`) tai MIDI-nuotti 0–127, joka rummuissa valitsee rummun. Väli `900..1800hz` arpoo minkä tahansa taajuuden ja väli `60..64` kokonaisen nuotin.
- **Nuotin omat kentät:** `vel` (1–127, oletus 100), `hold` (kuinka kauan nuotti pidetään, oletus 200 ms ja silmukassa koko ajan), `tune` (siirtymä sävelaskelina tai sentteinä, `tune -3..2st`) ja `with`.
- **`with avain arvo …`** säätää soitinta vain tässä kerroksessa samoilla avaimilla kuin `instrument`-lohko. Se on rivin viimeinen kenttä: kaikki sen jälkeen on soittimen avaimia. `with bank scifi` valitsee äänipankin.
- **Muut kerroksen kentät** (luku [12.5](#125-tehosteet-sfx)) toimivat nuotille kuten muillekin lähteille: `glide`, `vibrato`, `steps`, `ring`, `drive`, suodin, `env`, `lfo`, `gain`, `pan` ja `delay`. Nuotilla on aina soittimensa verhokäyrä, ja `env` kertoo sen päälle. `pwm`, `sync` ja `fm` tulevat soittimesta (`with sync 2`), eikä nuotti voi olla seuraavan kerroksen `fm`-modulaattori. Rumpuun sävel vaikuttaa vain lyöntihetkellä.
- **Välit soittimessa.** Lukuarvo saa olla väli sekä `with`-kentässä että `instrument`-lohkossa (`release 0.3..0.6`), ja jokainen arvotaan erikseen joka soitolla. Näin toistuva ääni ei kuulosta kahdesti samalta.
- Nuotti soi releasensa loppuun itse, joten tehoste ei tarvitse kenttää `length`. `play`-kutsun `pitch` siirtää nuottia, myös sävelaskelen osilla.

```
sfx SFX.SWORD bus BUS_SFX max 3
- noise band 1200hz q 1.4 sweep 5200hz 90ms env 45ms 70ms gain 26%
- note INSTR.FM 1750..2100hz delay 75ms hold 700ms gain 12% with fm_ratio 1.71..1.83 fm_env 3..5 decay 0.7 detune 14
```

- **Näpätty kieli** on soittimen aalto `wave string` (Karplus–Strong): `decay` on soinnin kesto, `strike` näppäilykohta (0–0,5), `hardness` kynnen terävyys, `damp` ylä-äänten vaimeneminen, `body` kaikukoppa, `stiff` jäykkyys ja `octave` oktaavia ylempi toinen kieli. Yhdessä tehosteessa soi enintään 8 kieltä, ja hiljaisin väistyy.
- **Isku ja hankaus** on `wave modal`: `material` on `bell`, `bar`, `coin`, `blade`, `wood`, `plank`, `glass` tai `stone`, ja `decay` soinnin kesto. `strike` on iskukohta, `hardness` kovuus ja `scatter` vaihtelu iskusta toiseen. `creak` hankaa kappaletta niin monta nykäystä sekunnissa kuin luku sanoo koko `hold`-ajan, ja `creak_var` on nykäysten epätasaisuus.
- GM-soittimet 7, 25, 31, 33–35 ja 47 ovat näpättyjä kieliä ja 10 ja 13 modaalisia. Niiden aiemmat versiot soivat pankista `chiptune` (`note GM 47 C5 with bank chiptune`).

```
sfx SFX.CREAK bus BUS_SFX
- note INSTR.MODAL Bb5 hold 900..1100ms gain 20% with material plank decay 0.025 attack 0.2 creak 65..85 creak_var 1
```

- Moottorin tukemat MIDI-viestit kuvataan moottoridokumentissa (luku [7.6](../moottori/07-esitys.md#76-ääni)).

## 12.10 Puhe: voice ja mood

```
voice VOICE.VILLE pitch 105hz formant 97% rate 100% bus BUS_SPEECH
voice VOICE.KOKKI base mies pitch 140hz formant 108% rate 115% breath 20%
voice VOICE.HAAMU base kuiskaus_selkea gain 80%

voice VOICE.HERO pitch 110hz
voice VOICE.HERO.SEAT2 pitch 135hz formant 106%

mood MOOD.ANGRY pitch +3st rate 110% range 140%
mood MOOD.TIRED pitch -2st rate 85% range 60% breath 30%

entity CREW.VILLE extends CREW
- voice VOICE.VILLE
```

- **`voice NIMI`** on puhesyntetisaattorin (kuiskaaja) ääni. `base` valitsee pohjaksi kuiskaajan esiasetuksen (`mies`, `nainen`, `lapsi`, `kuiskaus`, `kuiskaus_selkea`, `luuranko`, `kertoja`, `robotti` ja muut; oletus `mies`), ja muut kentät muuttavat sitä kirjoitusjärjestyksestä riippumatta. Kentät ovat `pitch` (perussävel), `formant` (formanttien skaala), `rate` (nopeus), `range` (intonaation laajuus), `breath` (hengittävyys), `natural` (luonnollisuus, 0 % on vanhanaikainen konepuhe), `whisper` (pelkkä kuiskaus, ei arvoa), `language` (oletus `fi`; kuiskaaja puhuu vain suomea, joten muu kieli tekee äänestä hiljaisen ja antaa latausvaroituksen), `bus` (oletus ensimmäinen väylä, jonka `role` on `speech`) ja `gain` (oletus 100 %).
- **Repliikit ja kertoja.** Kohtauksen `say`-repliikki puhutaan, kun sen ikkuna aukeaa, ja kuittaus katkaisee puheen 80 ms:n häivytyksellä. Ohitettua repliikkiä (RS 9.8) ei puhuta. Lokin viesti, jolle `log` antaa puhujan (`log(MESSAGE.MATE_NAV, speaker: mate)`), puhutaan puhujan äänellä samalla asetuksella `speech on`. Puhuttu osa alkaa tekstin merkistä `{>}` (luku [10](10-tekstit.md)), joten puhujan nimi näkyy lokissa mutta jää puhumatta. Asetuksella `speech all` (luku [12.11](#1211-piirin-ja-pelaajan-asetukset)) myös lokin viestit luetaan kertojan äänellä. Kertojan puhe odottaa repliikin ja edellisen viestin loppuun, ja samaan aikaan odottaneet viestit luetaan yhtenä ilmauksena. Jonossa yli 2 s odottanut viesti jätetään lukematta. Repliikki katkaisee kertojan.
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
| `echo AIKA [feedback P%] [damp P%]` | `3/16 feedback 35% damp 40%` | jaettu kaiutin; aika millisekunteina tai musiikin tahtina (`3/16` = kolme kuudestoistaosaa soivan kappaleen tempossa). Kun mikään kappale ei soi, tempo on 120 iskua minuutissa (`3/16` = 375 ms). Aika on 1 ms–2 s, ja pidempi tahtiaika lyhenee 2 sekuntiin. Tahtiaika on `N/D`, jossa N on 1–32 ja D 1, 2, 4, 8, 16 tai 32. `feedback` on enintään 95 %. Kun tempo vaihtuu, toistot liukuvat uuteen aikaan noin 50 ms:ssa |

Pelaajan asetukset (luku [3.2](03-tiedostot-ja-include.md#32-pelaajan-oma-data)):

```
settings
- volume 80%
- volume_music 100%
- volume_speech 100%
- speech on
- narrator STD.VOICE.NARRATOR
```

- `volume` on koko äänen voimakkuus, ja `volume_sfx`, `volume_music`, `volume_speech` ja `volume_ambience` kertovat väylät, joiden `role` on sama (oletus 100 %). `volume 0%` vaientaa äänen.
- `speech` valitsee, mitä puhutaan: `off` ei mitään (repliikit näkyvät silti), `on` kohtausten `say`-repliikit (oletus) ja `all` lisäksi lokin viestit kertojan äänellä. `narrator` on kertojan `voice` (oletus `STD.VOICE.NARRATOR`). Pelaaja vaihtaa tilaa moottorin toiminnolla `speech` (näppäin tai nappi, `- speech p`, `- p button speech text PAD.SPEECH`): `on` → `all` → `off` → `on`. Valinta säilyy profiilin vieressä seuraavaan istuntoon, ja peli voi antaa tiloille omat tekstinsä avaimilla `STD.SPEECH.ON`, `STD.SPEECH.ALL` ja `STD.SPEECH.OFF`.
- Voimakkuudet ovat 0–100 %. Kun pelaaja muuttaa niitä kesken pelin, muutos liukuu yhden ohjauslohkon (0,7 ms) ajan, joten se ei naksahda. Voimakkuus kertoo väylän myös sen kaiku- ja kaiutinlähetyksissä, mutta ei väylää väistön lähteenä: musiikin hiljentäminen ei muuta sitä, miten musiikki väistää muita.

## 12.12 Kappaleen osat ja tahti

Lohko `suite` kokoaa lyhyet MIDI-tiedostot yhdeksi kappaleeksi, jonka osat vaihtuvat tahdissa pelin mukaan:

```
suite SONG.CAVE bus BUS_MUSIC bank fantasy
- part CALM "rauha1.mid" "rauha2.mid" loop
- part RISE "nousu.mid" then FIGHT
- part LIFT "taytto.mid"
- part FIGHT "taistelu.mid" loop
- part WON "voitto.mid"
- CALM to FIGHT via RISE
- WON to FIGHT fill LIFT
- FIGHT to CALM at end
```

- **Otsikko** on `suite NIMI [bus N] [gain P%] [bank PANKKI]`. Kentät ja asetuskohdat ovat samat kuin `midi`-kappaleella (luku [12.9](#129-midi-kappaleet-ja-soittimet)), ja ne koskevat kaikkia osia. `sing` ei kuulu osiin.
- **`part NIMI "TIEDOSTO"… [loop | then OSA]`** on osa. Tiedostot soivat järjestyksessä. `loop` toistaa koko luettelon, ja `then` jatkaa toiseen osaan. Osilla saa olla eri tempo, tahtilaji ja soittimet.
- **`OSA to OSA [via OSA | fill OSA] [at KOHTA]`** kertoo, miten osasta siirrytään toiseen. `via` soittaa osan välissä kerran, joten uusi osa alkaa vasta sen jälkeen.
- **`fill`** on täyte: se soi vanhan osan päällä vaihtokohtaan asti eikä siirrä vaihtoa. Täyte alkaa seuraavalta iskulta, ja siitä soi vain loppu, joka ehtii ennen vaihtoa. Jos vaihtoa pyydetään tahdin toisella iskulla, 4/4-tahdin täytteestä soi kaksi viimeistä iskua. Viimeisellä iskulla pyydetty vaihto tapahtuu ilman täytettä. Täytteenä on osan ensimmäinen tiedosto, ja sen tempon pitää olla sama kuin osan, jonka päällä se soi. Kohta on `bar` tai `end`.
- **`at`** on `now`, `beat` (seuraava isku), `bar` (seuraava tahti) tai `end` (soivan tiedoston loppu). Oletus on `bar`.
- **Osan nimi** on `SONG.CAVE.FIGHT`, ja se kelpaa kaikkialla, missä kappale kelpaa. `SONG.CAVE` on ensimmäinen osa.
- **Vaihto.** Saman kokonaisuuden osat vaihtuvat ilman häivytystä: vanhan osan nuotit päästetään irti ja soivat loppuun uuden alla. Eri kappaleet ristihäivytetään. Viimeinen pyyntö voittaa, ja paluu soivaan osaan peruu vaihdon.
- **Kertaosa.** Kun logiikka soittaa osan, jolla ei ole sanaa `loop` eikä `then`, musiikki palaa sen jälkeen pelin tilan valintaan. Jos kertaosan valitsee pelin tila (kysely `music`, esimerkiksi pelaajan kuollessa), osa soi kerran ja sen jälkeen on hiljaista, kunnes tila valitsee muun musiikin.
- **Tahti** luetaan tiedoston tahtilajista ja tempoista. Ilman tahtilajia tahti on 4/4. Vajaa viimeinen tahti täydentyy tauolla. Kohotahdin jälkeen ensimmäisen täyden tahdin alku merkitään tapahtumalla `start` (meta-tapahtuma marker).

### Jännitys ja kerrokset

`game`-lohkon kenttä `tension KYSELY` antaa pelin jännityksen 0–100. Rivi `layer` kertoo, mistä jännityksestä alkaen raita kuuluu:

```
suite SONG.CAVE bus BUS_MUSIC bank fantasy
- part CALM "rauha1.mid" "rauha2.mid" loop
- layer "Rummut" from 30%
- layer "Vasket" from 70%

game …
- tension TENSION_NOW
```

- **`layer "RAITA" from P%`** kelpaa lohkoissa `suite` ja `midi`. P on 1–100. Raidan nimi on MIDI-tiedoston raidan nimi (meta-tapahtuma track name). Raita, jolla ei ole riviä, soi aina.
- **Kysely** on `query Q() -> number` ilman parametreja. Ilman kenttää jännitys on 0.
- **Kaikki osat.** Rivi koskee jokaista osaa, jossa on sen niminen raita. Jos nimeä ei ole missään tiedostossa, lataus antaa virheen, joka luettelee raidat. Anna raidalle eri nimi osassa, jossa sen pitää soida aina, esimerkiksi loppusoinnuissa.
- **Nousu ja lasku.** Raita soi koko ajan mutta hiljaa, joten se tulee mukaan oikeasta kohdasta. Se nousee seuraavalla iskulla. Se lähtee säkeen lopussa, kun jännitys on ollut rajan alla vähintään kaksi täyttä tahtia. Tiedoston loppu päättää säkeen aina. Lähtevän soittimen viimeinen nuotti soi loppuun. Kappaleen alussa kerrokset ovat heti jännityksen mukaiset.
- **`phrase N`** on säkeen pituus tahteina (1–64) tiedoston alusta laskien. Oletus on 4. Rivi kelpaa samoissa lohkoissa kuin `layer` ja koskee kaikkia osia. Arvolla 1 soitin lähtee heti kahden rauhallisen tahdin jälkeen.
- **Kanava.** Kerroksen yksikkö on MIDI-kanava. Saman kanavan raidat kuuluvat samaan kerrokseen, ja kaksi eri rajaa samalle kanavalle on latausvirhe.
- Hiljainenkin kerros kuluttaa laskentaa ja ääniä.

### Jännitys liu'uttaa ääntä

Kerros on mukana tai pois. Rivi `vary` muuttaa ääntä vähitellen jännityksen mukana:

```
- vary all reverb 100%..15%
- vary all low 700hz..12khz
- vary "Vielle" expression 60%..100%
- vary "Luuttu" detune 0c..18c
```

Alue on `A..B`: A on voimassa jännityksessä 0 ja B jännityksessä 100. Rivi kelpaa lohkoissa `suite` ja `midi`.

| Rivi | Vaikutus | Rajat |
|---|---|---|
| `vary "RAITA"\|all expression A..B` | ilmaisu: voimakkuus ja soittimen `filter_expr` | 0–100 % |
| `vary "RAITA"\|all reverb A..B` | soittimen osuus kappaleen kaiusta (`song reverb`) | 0–100 % |
| `vary "RAITA" detune A..B` | vire sentteinä, ei rumpuihin | -100c–100c |
| `vary all low A..B [q N]` | alipäästö koko kappaleen ja laulun päällä | 20 Hz – 20 kHz, `q` 0.5–10 |

- **Raita** on MIDI-raidan nimi, ja `all` tarkoittaa kaikkia. Raidan oma rivi voittaa rivin `all`. Muutoksen yksikkö on MIDI-kanava kuten kerroksilla.
- **Liuku.** Ääni liukuu uuteen jännitykseen pääosin yhdessä tahdissa. Kappaleen alussa se on heti jännityksen mukainen.
- **Suotimen luonne** tulee kappaleen äänipankista. Pankeissa `scifi` ja `chiptune` se on jyrkkä ja resonoiva (24 dB oktaavilla, `q` 3), muuten loiva (12 dB, `q` 0.7).
- **Kertaosa** (esimerkiksi voitto) soi sen jännityksen mukaan, joka oli sitä pyydettäessä, vaikka jännitys laskisi sen aikana.
- **Stingeri** (`stinger(SONG.HIT, at: "beat")`) voi odottaa musiikin iskua, tahtia tai tiedoston loppua. Se soi kuin jännitys olisi 100.
- **`fit KAPPALE [except "RAITA"…]`** `midi`-kappaleen kohtana sovittaa stingerin sävelet musiikkiin. Jokainen sävel siirtyy lähimpään säveleen, joka kuuluu kappaleen (`suite` tai `midi`) sointuun sillä iskulla, jolla stingeri alkaa. Ylä-äänet painavat enemmän kuin basso. Nopea juoksutus jää ennalleen, ja vain sen viimeinen sävel siirtyy. Kanavan 10 rummut eivät muutu eivätkä raidat, jotka luetellaan sanan `except` jälkeen (esimerkiksi rumpu, joka on tavallisen kanavan soitin). Samannimisiä raitoja ei lueta musiikin sointuunkaan. Versiot lasketaan latauksessa jokaiselle iskulle. Tempoa `fit` ei muuta.
- MIDI-tiedoston omat ohjaimet (CC 11, CC 91 ja taivutus) toimivat yhä, ja `vary` vaikuttaa niiden päälle.

### Kuuntelu ilman peliä

Vaihtoja voi kuunnella ilman peliä. Komento kertoo, milloin vaihtoa pyydettiin ja missä tahdissa se tapahtui:

```
rlml audio esimerkit/mini/music/trolls.rlml SONG.TROLLS --cue "10.7s FIGHT, 25s WON, 26s CALM" -o koe.wav
rlml audio esimerkit/mini/music/trolls.rlml SONG.TROLLS --cue "9s tension 25, 17s tension 65, 25s tension 0" -o koe.wav
```

Jännitys on vaihtoja soitettaessa 0, kunnes `tension` muuttaa sen. Ilman vaihtoja kappale soi kaikkine kerroksineen.

---

← [11. Käyttöliittymän data](11-kayttoliittyman-data.md) · [Sisällys](README.md) · [13. Avoimet kysymykset](13-avoimet-kysymykset.md) →

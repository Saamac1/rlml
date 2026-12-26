# RLML-reagoiva musiikki: osat, tahti ja jännitys

**Tila 27.12.2026: kaikki neljä vaihetta on toteutettu.** Osien ja tahtivaihdon ajatus on käyttäjän. Käyttäjä hyväksyi luvun [Päätökset](#päätökset) suositukset. Kun vaihe on tehty, sen syntaksi siirtyy lukuun [D 12](dataformaatit/12-aanten-ilmoitukset.md) ja funktiot lukuun [M 9.3](moottori/09-moottorin-funktiot-ja-tapahtumat.md#93-funktiot).

## Tavoite

Musiikki seuraa peliä katkeamatta tahdista. Kappale koostuu lyhyistä MIDI-tiedostoista kuin trackerin patterneista. Pelin tila tai tapahtuma valitsee osan, ja vaihto tapahtuu seuraavan tahdin alussa. Osan sisällä jännitys tuo mukaan soittimia ja vie niitä pois.

## Lähtötila

Tilanne ennen vaihetta 1.

Valmiina on:

- kappaleen valinta kartan, alueen, `music`-kyselyn ja funktion `music(…)` mukaan (M 7.6)
- ristihäivytys, `stinger` ja väistö (`duck`)
- kolme kappalesoitinta piirissä: kaksi musiikille ja yksi stingerille

Puuttuu:

- **Tahti.** midisidious muuttaa tapahtumat latauksessa millisekunneiksi eikä säilytä tempoa. Tahtilajia (meta `0x58`) se ei lue lainkaan. Siksi vaihto alkaa heti, keskeltä tahtiakin.
- **Osat.** Yksi `midi` on yksi kappale. Peräkkäin soivia tiedostoja ei voi ilmoittaa.
- **Kanavien voimakkuus.** Raidan voi vaientaa latauksessa (`SongOptions::mute`) mutta ei kesken soiton.
- **Kaiuttimen tempo.** D 12.11 lupaa kaiuttimelle soivan kappaleen tempon (`3/16`), mutta mikään ei välitä sitä moottorille (`Engine::set_tempo`). Kaiku soi aina tempossa 120. Vaihe 1 korjaa tämän samalla.

## 1. Kokonaisuus ja osat

Uusi lohko `suite` kokoaa osat yhdeksi kappaleeksi:

```
suite SONG.CAVE bus BUS_MUSIC bank fantasy
- part CALM "rauha1.mid" "rauha2.mid" loop
- part RISE "nousu.mid" then FIGHT
- part FIGHT "taistelu.mid" loop
- part WON "voitto.mid"
- CALM to FIGHT via RISE
- FIGHT to CALM at end
```

- **`part NIMI "TIEDOSTO"… [loop | then OSA]`** on osa. Tiedostot soivat luettelon järjestyksessä. `loop` toistaa koko luettelon, ja `then` jatkaa toiseen osaan. Sama tiedosto saa olla monessa osassa.
- **`OSA to OSA [via OSA] [at KOHTA]`** kertoo, miten osasta siirrytään toiseen. `via` soittaa osan välissä kerran. Ilman riviä vaihto tehdään seuraavan tahdin alussa.
- **`at`** on `now`, `beat`, `bar` tai `end` (soivan tiedoston loppu). Oletus on `bar`.
- **Otsikko** ottaa samat kentät kuin `midi`: `bus`, `gain`, `bank`. Tiedoston vieressä oleva `.mid.cfg` toimii kuten ennen.
- Osilla saa olla eri tempo, sävellaji, tahtilaji ja soittimet, koska ne soivat peräkkäin.

### Osa on kappaleen nimi

Osan täysi nimi on `SONG.CAVE.FIGHT`, ja se kelpaa kaikkialla, missä kappale kelpaa. Uutta kyselyä tai funktiota osien vaihtoon ei tarvita:

```
map CAVE.1 music SONG.CAVE

query MUSIC_NOW() -> name:
    if ENEMIES_NEAR() > 0:
        return SONG.CAVE.FIGHT
    return none

game …
- music MUSIC_NOW
```

- **Saman kokonaisuuden osat** vaihtuvat siirtymärivin mukaan ilman häivytystä. **Eri kappaleet** ristihäivytetään kuten nyt.
- **`SONG.CAVE`** yksinään tarkoittaa ensimmäistä osaa.
- **Kesken oleva siirtymä jatkuu.** Vaihto käynnistyy vain, kun valinta muuttuu, joten `RISE` ei katkea siihen, että kysely palauttaa yhä `FIGHT`.
- **Viimeinen valinta voittaa.** Jos valinta muuttuu ennen vaihtokohtaa, uusi korvaa odottavan. Jos valinta palaa soivaan osaan, vaihto perutaan.

### Tapahtumat

- **`music(SONG.CAVE.WON, at: "bar")`** soittaa osan logiikasta. Uusi parametri `at` voittaa siirtymärivin.
- **Kertaosa palauttaa vallan itse.** Kun osalla ei ole sanaa `loop` eikä `then`, se soi kerran, ja sen jälkeen musiikki palaa pelin tilan valintaan. `music(none)` tekee sen heti, kuten nyt.
- **`stinger(SONG.FOUND, at: "beat")`** soittaa lyhyen kappaleen musiikin päälle seuraavalla iskulla. Oletus on `now`, kuten nyt.

### Tallennus

Musiikkia ei tallenneta (RLML-aanipiiri, päätös 19.12.2026). Latauksen jälkeen soi osa, jonka kysely antaa, alusta ja ilman siirtymää. Siksi pitkä tila, kuten taistelu, kirjoitetaan kyselynä ja vain hetket tapahtumina.

## 2. Tahti

midisidious lukee tahtilajin ja säilyttää tempon:

- `Song::bars` ja `Song::beats` kertovat tahtien ja iskujen alut näytteinä tai millisekunnin osina. Kokonaiset millisekunnit eivät riitä, koska virhe kertyisi silmukassa.
- Ilman tahtilajia tahti on 4/4.
- **Osan pituus on täysiä tahteja.** Vajaa viimeinen tahti täydentyy tauolla, ja silmukka palaa täsmälleen tahtiviivalle. Nykyinen silmukka on yhden näytteen pidempi, kun viimeinen nuotti päättyy kappaleen loppuun. Osien silmukassa ero poistuu.
- **Kohotahti** ilmoitetaan merkillä `start` siihen, mistä ensimmäinen täysi tahti alkaa. Vaihdossa kohotahti soi vanhan osan viimeisen tahdin päällä, jos se ehtii.

**Vaihto** käyttää neljää vuorottelevaa musiikkisoitinta, jotta edellisen osan loppusointi ei katkea nopeassa vaihdossa. Moottori laskee seuraavan vaihtokohdan näytteen tarkkuudella, ja uusi osa alkaa toisella soittimella juuri siitä. Vanhasta osasta ei enää lueta nuotteja, mutta soivat äänet sammuvat omalla vaimenemisellaan ja kaiku soi loppuun. midisidious tarvitsee tätä varten pysäytyksen, joka vapauttaa nuotit häivyttämättä niitä (`release`).

Moottori ei varaa eikä vapauta muistia äänisäikeessä. Kaikki osat ladataan valmiiksi, ja vaihto on vain indeksin vaihto.

## 3. Jännitys ja kerrokset

`game`-lohkon kenttä `tension KYSELY` antaa luvun 0–100. Osan rivi `layer` kertoo, milloin raita kuuluu:

```
suite SONG.CAVE bus BUS_MUSIC bank fantasy
- part CALM "rauha.mid" loop
- layer "Rummut" from 30%
- layer "Vasket" from 70%

game …
- tension TENSION_NOW
```

- Raita soi koko ajan mutta on hiljaa rajan alla, joten se tulee mukaan tahdissa ja oikeasta kohdasta. Myös tavallinen `midi` ottaa rivin `layer`.
- Rivi koskee kaikkia osia, joissa on sen niminen raita. Jos nimi ei löydy mistään osasta, lataus antaa virheen, joka luettelee raidat.
- **Nousu ja lasku.** Kerros nousee seuraavalla iskulla ja laskee säkeen (neljä tahtia tai rivin `phrase N` mukaan) tai tiedoston lopussa, kun jännitys on ollut rajan alla kaksi täyttä tahtia. Näin musiikki ei sahaa rajan molemmin puolin.
- Kerroksen yksikkö on MIDI-kanava, joten kerroksia on enintään 16. Saman kanavan raidat kuuluvat samaan kerrokseen, ja eri rajat niille ovat latausvirhe.
- Hiljainenkin kerros kuluttaa laskentaa ja ääniä. Musiikin 32 ääntä soitinta kohti rajoittaa tiheitä kappaleita.
- Laulu (`sing`) ei kuulu kerroksiin ensimmäisessä versiossa. Se voi soida `midi`-kappaleessa kuten nyt mutta ei `suite`-osassa.

midisidious saa funktion `set_heard(kanava, kuuluuko)`. Hiljennettäessä soivat nuotit soivat loppuun, ja vasta uudet alkavat hiljaa.

## 4. Kuuntelu ilman peliä

`rlml audio` soittaa vaihdot tiedostoon, jotta niitä voi arvioida korvalla:

```
rlml audio peli.rlml SONG.CAVE --cue "0s CALM, 9.3s FIGHT, 30s WON" -o koe.wav
rlml audio peli.rlml SONG.CAVE --cue "0s tension 0, 10s tension 50, 20s tension 100" -o koe.wav
```

Komento kertoo jokaisesta vaihdosta, milloin sitä pyydettiin ja missä tahdissa se tapahtui.

## Vaiheet

1. **Tahti ja osat.**
   - midisidious: tahtilaji, tempo, tahtikartta, `release`, silmukka täysiin tahteihin.
   - RLML: `suite`, `part`, siirtymät, `music(…, at:)`, `check`, `rlml audio --cue` ja kaiuttimen tempo.
   - Kuunneltava näyte: osat vaihtuvat keskeltä tahtia pyydettyinä.
   - *Tehty:* syntaksi on luvussa [D 12.12](dataformaatit/12-aanten-ilmoitukset.md#1212-kappaleen-osat-ja-tahti) ja kokeilukappale minipelissä (`esimerkit/mini/music`), jossa kysely valitsee osan rottien mukaan.
2. **Jännitys ja kerrokset.** `set_heard`, `layer`, `phrase`, `tension` ja näyte, jossa jännitys nousee ja laskee.
   - *Tehty:* syntaksi on luvussa [D 12.12](dataformaatit/12-aanten-ilmoitukset.md#jännitys-ja-kerrokset). Täyte (`fill`) vie toiseen osaan seuraavan tahdin alussa (käyttäjän ajatus). Kuollessa soi kerran osa `DEAD`, Griegin *Åsen kuolema*. Rivi `vary` liu'uttaa ilmaisua, kaikua, virettä ja suodinta jännityksen mukana (käyttäjän ajatus ja näytteistä valitsemat). Tempo jäi pois. Kerros lähtee vasta säkeen lopussa, ei keskellä säettä (käyttäjän palaute). Minipelin musiikissa on kerrokset, ja kysely `TENSION_NOW` laskee jännityksen rotista.
3. **Stingerit iskulle.** `stinger(…, at:)`.
   - *Tehty:* minipelissä `SONG.KILL` soi taposta kesken taistelun ja `SONG.STAIRS` portaissa.
4. **Peli.** Luolasto-esimerkki (`esimerkit/luolasto`) saa kokonaisuuden ja kyselyt. Kokeilu selaimessa ja puhelimella.
   - *Tehty:* kokonaisuus `SONG.PICTURES` (`esimerkit/luolasto/music`) on sovitus Musorgskin *Näyttelykuvista*, jonka käyttäjä valitsi: *Katakombit* luolassa, *Baba Jaga* taistelussa, *Kiovan suuri portti* voitossa, *Promenadi* pinnalla ja *Con mortuis in lingua mortua* kuollessa. Rauhan tempo on puolet taistelun temposta, joten täyte soittaa Baba Jagan alkutahdit katakombien päällä. Jännitys kasvaa rauhassa syvyyden ja taistelussa rottien ja haavojen mukaan.
   - *Kokeiltu puhelimella:* käyttäjän iPhone 17:llä (Safari) musiikki ei pätkinyt, kun kaksi rottaa oli lähellä.

Jokainen vaihe tehdään omaan haaraansa, ja käyttäjä kuuntelee näytteen ennen seuraavaa.

### Testit

- Vaihto osuu tahtiviivalle näytteen tarkkuudella, myös tempon ja tahtilajin vaihtuessa kesken tiedoston.
- Silmukka pysyy tahdissa 1 000 kierroksen jälkeen.
- Pyyntö, joka tulee juuri ennen vaihtokohtaa tai juuri sen jälkeen, menee oikeaan tahtiin.
- Peruttu ja korvattu vaihto, `via`-ketju ja kertaosan paluu.
- Äänisäie ei varaa muistia (`tests/realtime.rs`).
- Latauksen jälkeen soi kyselyn osa.
- `midi`-kappaleet ilman uusia rivejä soivat täsmälleen kuten ennen.

### Kokeilumateriaali

Griegin *Vuorenpeikkojen luolassa* (1875) sovitettuna fantasy-pankille: hiipivä alku on `CALM`, kiihtyvä keskiosa `RISE` ja raju loppu `FIGHT`. Sävellys on vapaa tekijänoikeudesta. Sovitus tehdään sävellyksestä eikä kenenkään valmiista MIDI-tiedostosta.

## Riskit

- **Viive.** Hitaassa kappaleessa tahdin odotus kestää: tempossa 60 tahti 4/4 on neljä sekuntia. Heti soiva stinger tai `at beat` peittää sen.
- **Ääniraja vaihdossa.** Hetken aikaa soi kaksi soitinta. Laskenta mitataan puhelimella vaiheessa 4.
- **Materiaali.** Osat pitää sovittaa niin, että ne sopivat peräkkäin. Moottori hoitaa tahdin mutta ei sointuja.

## Päätökset

Käyttäjä hyväksyi nämä 26.12.2026.

1. **Vaihtokohdan oletus:** `bar`. Vaihtoehto on `beat`, joka on nopeampi mutta katkaisee useammin sävelen kesken.
2. **Jännityksen lasku:** kahden rauhallisen tahdin jälkeen, säkeen lopussa. Vaihtoehto on heti seuraavassa tahdissa.
3. **Kokeilukappale:** *Vuorenpeikkojen luolassa*. Vaihtoehto on jokin jo sovitetuista kappaleista.
4. **midisidiouksen C-versio:** muutokset tehdään ensin vain Rust-versioon, jota RLML käyttää.

## Myöhemmin

- Kaksi MIDI-tiedostoa päällekkäin samassa tahdissa (`layer from "taistelu.mid"`), jolloin toinen tuo omat 16 kanavaansa.
- Vaihto samaan kohtaan eikä alkuun: rauhallinen ja taisteluversio samasta kappaleesta.
- Laulu osissa.
- Kappaleen sovitus toisen tempoon ja transponointi, jotta stingerin sävellaji seuraa musiikkia.

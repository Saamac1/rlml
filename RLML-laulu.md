# RLML-laulu: kuiskaaja laulaa MIDI-kappaleen sanat

Suunnitelma, hyväksytty 24.12.2026. Syntaksin kuvaus on luvussa [D 12.9](dataformaatit/12-aanten-ilmoitukset.md#129-midi-kappaleet-ja-soittimet).

## Ajatus

`midi`-ilmoitus saa kohdan `sing`. Sama kappale soittaa soittimet, ja kuiskaaja laulaa MIDI-tiedoston sanat. Ilman kohtaa mikään ei muutu, ja peli soittaa kappaleen kuten ennenkin (`music SONG.VIHREA`).

```
midi "vihreahiha.kar" as SONG.VIHREA loop bus BUS_MUSIC bank fantasy
- sing VOICE.BARDI
```

Kuoro:

```
midi "verdi.mid" as SONG.DIES_IRAE bus BUS_MUSIC bank fantasy
- sing from "verdi-kuoro.mid"
- sing VOICE.LUURANKO gain 80%
- sing "Sopraano 1" VOICE.NOITA pan -30%
```

Ääni on tavallinen `voice`-lohko. Raidan nimi antaa yhdelle laulajalle oman äänen, ja muut saavat yleisen. `from` lukee sanat ja sävelet toisesta tiedostosta, kun soittimet tarvitsevat kaikki MIDI-kanavat.

## Päätökset

1. Laulajan melodiaa ei soiteta soittimella. `with melody` soittaa senkin.
2. Laulu on musiikkia: se seuraa musiikin voimakkuutta eikä vaikene, kun pelaaja sammuttaa puheen.
3. Jos tiedostossa ei ole sanoja, lataus antaa virheen, joka kertoo syyn.

## Toteutus

- `rlml_audio::singing::Singing` laskee laulun säe kerrallaan pois äänisäikeestä ja täyttää PCM:n alusta alkaen. PCM:n ensimmäinen näyte on kappaleen alku.
- Kappaleen soitin lukee laulua kappaleen omasta kohdasta (`Mds::position`), joten silmukka, häivytys ja aloitus kesken pitävät laulun ja soittimet yhdessä. Laskematon kohta on hiljaa.
- Ääni kulkee midisidiouksen läpi (`Mds::sample_with`), joten se saa kappaleen kaiun ja hiljennyksen.
- Kuiskaaja tuo jokaisen säkeen samaan äänekkyyteen, joten yksi vakio (`LEVEL`) sovittaa kaikki äänet soittimiin.
- Kuoron säkeet lasketaan alkamisjärjestyksessä samaan PCM:ään, joten laulu on valmis alusta alkaen, vaikka loppu olisi kesken.
- Muistia kuluu noin 10 Mt minuutissa, ja kaksinkertaisesti, jos joku laulaja on sivussa (stereo).
- Selaimessa laulun laskee oma työsäie (`singer.js`), joka lähettää säkeet pelin työsäikeelle. Yhden säkeen laskenta kestää kauemmin kuin äänipuskuri (93 ms) riittää. Neljä kertaa hidastetussa kokeessa ääni oli poikki 2,4 s, kun laulu laskettiin pelin työsäikeessä, ja 0 s, kun se laskettiin omassaan. Jos toinen työsäie ei käynnisty, pelin työsäie laskee laulun.

## Vaiheet

1. Yksi laulaja ja `rlml audio`. **Tehty.**
2. Kuoro, `from` ja äänet raidoittain. **Tehty.**
3. Selain ja puhelin. **Tehty.** Kohtauspeli (`esimerkit/kohtaus`) laulaa *Vihreähihan*. Se on todettu kuuntelemalla toimivaksi iPhone 17:n Safarissa 25.12.2026; laskenta-aikoja ei ole mitattu puhelimella. Pitkälle kuorolle voi tehdä valmiin tiedoston: `rlml audio … --singing -o kuoro.ogg` ja `sing from "kuoro.ogg"`. Se säästää laskennan muttei muistia, koska näytteet puretaan muistiin.

## Rajat

Ääntäminen on suomea, eikä laulu muutu kesken kappaleen pelin tilan mukaan.

# Ajastimet ja kiire – toteutusohje

Tämä on ohje Claude Codelle. Siinä kerrotaan, miten moottorin ajastimet järjestetään uudelleen ja miten peli saa kiireen eli maailman, joka etenee, vaikka pelaaja ei toimi. Pohjana on nykyinen koodi (commit `8fc002d`).

## Tavoite

1. **Kierrosajastimet vakiokirjastoon.** Moottorin `timer`-komponentti poistetaan. Speksi kuvaa sen vain puoliksi (M 3, M 11), ja ajo kaatuu siihen. Kierroksia laskeva ajastin on vakiokirjaston komponentti, joka on tehty samalla kaavalla kuin Kapteeni Aaltolan `FUSE`.
2. **Kiire.** Sytytetty tynnyri pakottaa juoksemaan: kun pelaaja ei toimi ajassa, moottori ajaa hänelle lepovuoron, ja maailma, sytytyslanka ja hirviöt etenevät. Tämä antaa saman tunteen kuin C + SDL -luolastoseikkailun reaaliaikaiset räjähdykset, mutta pysyy vuoropohjaisena.

## Päätökset (käyttäjän päätös 2.12.2026)

**Kierrosajastimet: kevyt vaihtoehto.**
- Moottorin komponentti `timer` poistetaan speksistä (D 5, M 3, M 6.1.4 vaihe 2, M 9, M 11).
- Vakiokirjasto saa komponentin `STD.TIMER(left: number, every: number = 0)`:
  - `on turn()` vähentää laskuria, ja nollassa se lähettää tapahtuman `STD.TIMER_DONE(e)`.
  - `every` aloittaa laskun uudelleen. Ilman sitä komponentti poistuu.
- Jäädytys ja aktiiviset kartat toimivat ilman lisätyötä, koska `turn` noudattaa niitä jo.

**Kiire, ei reaaliaika-ajastinta.**
- Reaaliaikaista lähtölaskentaa ei tehdä. Kiire ja kierroksia laskeva sytytyslanka antavat saman paineen:
  - Paikalleen jääminen ei pysäytä maailmaa.
  - Pakomatka on tasan sytytyslangan kierrokset riippumatta siitä, kuinka nopeasti pelaaja painaa. Pito-, hiiri- ja ohjainpelaajilla on siis sama aika.
- Kiire on sama mekanismi kuin pelaajan `idle`-asetus (M 6.1.2): istuinkohtainen, ja sen ajama vuoro kirjataan syötelokiin komentona (M 4.4).
- Toisin kuin `idle`-asetuksen, kiireen asettaa peli eikä pelaaja. Kiire kuuluu siksi pelin tilaan, ja se tallentuu.

## Malli

**Kutsut** (RS 6, M 9.3):
- `hurry(400ms)` aloittaa kiireen: vuorossa olevalle istuimelle ajetaan lepo, jos se ei toimi 400 ms:ssa. Aika kirjoitetaan esitysajan yksiköillä `ms` ja `s` (M 6.1.1). Uusi kutsu korvaa vanhan ajan.
- `calm()` lopettaa kiireen.
- Kentästä `game.hurry` voi lukea kiireen ajan millisekunteina, tai 0, kun kiirettä ei ole. Kenttä on vain luettava kuten muutkin moottorin kentät.

**Lepo.**
- Kiire ajaa `game`-lohkon `rest`-kentän komennon (D 3.3, jota seuraaminen jo käyttää), esimerkiksi `STD.WAIT`.
- Ilman `rest`-kenttää `hurry` on käyttöhetken virhe, ja lataus varoittaa, jos peli kutsuu `hurry`-funktiota ilman sitä.
- Komento ajetaan pelaajan komentona kuten `idle`: hinta 0 on sallittu, ja epäonnistunut komento ei kuluta aikaa.

**Kello.**
- Kiireen ajastin alkaa, kun moottori alkaa odottaa istuimen syötettä, ja vain vuorossa olevan istuimen painallus nollaa sen, kuten `idle` (M 6.1.10).
- Ajastin seisoo pausen, valikon, etualan kohtauksen, dialogin, inspectorin, breakpointin ja liittymisruudun aikana. Webissä se seisoo myös, kun välilehti on piilossa.
- Kun sekä pelaajan `idle` että pelin kiire ovat voimassa, lyhyempi aika ratkaisee.

**Syöteloki ja toisto.** Kiireen ajama lepo on lokin komentorivi kuten `idle`-komento. Toisto ei katso kelloa, joten peli toistuu identtisenä.

**Saavutettavuus.** Pelaajan asetus `hurry 1.5x` (D 3.2) pidentää kiireen aikaa, ja `hurry off` poistaa sen. Kiireen tila pelissä ei muutu, vain pelaajan kello. Toisto pysyy samana, koska lepovuorot ovat lokin rivejä.

## Vaikutukset

| Alue | Vaikutus |
| --- | --- |
| Toistettavuus | Säilyy: kiireen lepovuorot ovat lokin komentorivejä kuten `idle`-komennot. Uutta rivityyppiä ei tarvita. |
| Tallennus | Uusi tila: kiireen aika `game.hurry`. Ladattu peli jatkaa kiireessä. |
| Ajoitin | Ei muutu. Lepo on tavallinen pelaajan komento. |
| Pelattavuus | Vuoropohjaisuus säilyy, mutta pelaaja ei voi miettiä loputtomiin, kun peli pitää kiirettä. Pakomatka on kierroksina, joten tasapainotus on helppo. |
| Moninpeli | Kiire koskee vuorossa olevaa istuinta. Toisen istuimen painallus ei nollaa ajastinta. |
| Käyttöliittymä | Pääte ja web saavat kellon jo sovelluksen `tick`-kutsusta, ja `idle`-koodi on valmiina. Paneeli näyttää sytytyslangan kierrokset komponentista. |
| Kehitystyökalut | Inspector ja breakpoint seisauttavat kiireen ajastimen. Uudelleenlataus säilyttää kiireen. |
| Testit | `rlml run` ei tarvitse kelloa, koska näppäimet ovat vuoroja ja lepovuorot näkyvät lokissa. Kiireen sovellustestit käyttävät sovelluksen simuloitua aikaa (`tick`). Golden-transkriptit eivät muutu. |
| Lataus | `- timer …` -rivi entiteetissä on latausvirhe, joka neuvoo käyttämään komponenttia `STD.TIMER`. Yksikään nykyinen peli ei käytä sitä. |
| Suorituskyky | Ei muutosta. |

## Vaiheet

Jokaisen vaiheen jälkeen:
- `cargo test --workspace` on vihreä, ja `cargo fmt --all` on ajettu.
- Kapteeni Aaltolan testit ja golden-transkriptit eivät muutu.
- Vanhalla versiolla tehdyt tallennukset latautuvat.

### 0. Speksi

Tehty 2.12.2026 haarassa `claude/ajastimet-0`:
- **Moottorin `timer` poistettiin** kohdista M 3, M 6.1.1, M 6.1.4, M 6.1.7, M 6.1.8, M 9, M 11, D 5, RS 9 ja RS 13.
  - Mikroaskeleella on nyt kolme vaihetta: kierros, taustakohtaukset ja herätykset.
  - Avoin kysymys ajastimen tarkkuudesta poistui.
- **`STD.TIMER` ja `STD.TIMER_DONE`** kirjattiin lukuihin STD 3 ja STD 4 sekä vakiokirjaston moduulitaulukkoon (STD 1). Komponentin koodi on luvussa 3.
- **Kiire:**
  - M 6.1.2: säännöt kuten `idle`, `rest`-komento, lyhyempi aika ratkaisee, ei lopu itsestään
  - M 9.3: kutsut `hurry` ja `calm`
  - M 8: ajastin seisoo valikon aikana
  - M 4.4: lokin rivi
  - M 5.2: tallennus. Kiireen aika tallentuu, mutta ajastimen kulunut aika ei, joten ladattu peli aloittaa odotuksen alusta.
  - D 3.3: kenttä `game.hurry`
  - D 3.2: pelaajan asetus `hurry KERROIN|off`.
- **Muutoslokit:** moottori, datamuodot, RogueScript ja vakiokirjasto.

Koodia ei muutettu. `rs/check.rs` tuntee yhä `timer`-komponentin, ja ajo antaa siitä virheen, kunnes vaihe 1 poistaa ne.

Alla on alkuperäinen tehtävälista.

- Moottorin `timer` pois ja `STD.TIMER` vakiokirjastoon (STD), muutoslokeineen.
- Kiire:
  - kutsut `hurry` ja `calm` (RS 6, M 9.3) ja kenttä `game.hurry` (D 3.3)
  - kello ja sen seisahtuminen (M 6.1.2, M 6.1.10, M 8)
  - lokin rivi (M 4.4) ja tallennus (M 5.2)
  - pelaajan asetus `hurry` (D 3.2).
- Ratkaistut kysymykset kirjataan speksiin.

### 1. Kierrosajastin vakiokirjastoon

Tehty 2.12.2026 haarassa `claude/ajastimet-1`:
- **Vakiokirjasto.** `lib/std/core.rlml` sai komponentin `TIMER(left, every)` ja tapahtuman `TIMER_DONE(e)` speksin (STD 3) koodina.
- **Moottori.**
  - `timer` poistui moottorin komponenteista (`fields.rs`, `rs/check.rs`).
  - Ajon virhe "timers are not supported yet" poistui (`run.rs`).
  - Vaiheiden numerot koodin kommenteissa vastaavat kolmea vaihetta.
- **Lataus.** `- timer` entiteetin rivillä on latausvirhe: "`timer` is no engine component: a timer counting rounds is `STD.TIMER left N` (STD 3)".
- **Testit** (`crates/rlml-core/tests/std_timer.rs`):
  - kertalaukeava ajastin laukeaa kierroksella 3 ja poistuu
  - toistuva (`every 2`) laukeaa joka toinen kierros ja jää
  - jäädytetyn kartan ajastin seisoo
  - vanha `- timer` -rivi on latausvirhe.

Golden-transkriptit ja Aaltolan läpipeluut eivät muuttuneet.

Alla on alkuperäinen tehtävälista.

- `STD.TIMER` ja `STD.TIMER_DONE`.
- Ajon `timer`-virhe poistuu, ja `- timer` on latausvirhe.
- Testi: ajastin laukeaa, toistuu (`every`) ja seisoo jäädytetyllä kartalla.

### 2. Kiire ytimessä

Tehty 2.12.2026 haarassa `claude/ajastimet-2`:
- **Tila.** Pelin tila sai kentän `hurry` (millisekunteina, 0 ilman kiirettä), ja `game.hurry` luetaan kuten muut moottorin kentät. Tallennus kirjoittaa kentän vain kiireessä, joten vanhat tallennukset latautuvat sellaisinaan.
- **Kutsut.** `hurry(t)` ottaa ajan (`400ms`, `1s`) ja korvaa vanhan, ja `calm()` lopettaa kiireen. Ilman `game`-lohkon `rest`-kenttää `hurry` on käyttöhetken virhe.
- **Lataus.** RogueScript-tarkistin varoittaa `hurry`-kutsusta, kun pelillä ei ole `rest`-kenttää.
- **Speksin korjaus.** Kutsut `hurry` ja `calm` sekä kenttä `hurry` puuttuivat luvun M 9.1 sanastosta, ja testi `every_engine_function_has_a_signature` löysi sen.
- **Testit** (`crates/rlml-core/tests/hurry.rs`):
  - kiire ja `calm`, `game.hurry`, tallennus ja lataus
  - ilman `rest`-kenttää käyttöhetken virhe ja latauksen varoitus.

Itse lepovuorot ajetaan käyttöliittymässä vaiheessa 3, koska seinäkello on siellä.

Alla on alkuperäinen tehtävälista.

- `game.hurry` tilaan ja tallennukseen.
- Kutsut `hurry` ja `calm` sekä tarkistus `rest`-kentästä.
- Testit: kiireen tila, tallennus ja lataus kiireessä, `calm`.

### 3. Kiire käyttöliittymässä

Tehty 2.12.2026 haarassa `claude/ajastimet-3`:
- **Sovellus.** `tick` laskee sekä pelaajan `idle`-ajan että pelin kiireen, ja lyhyempi ratkaisee. Kiire ajaa `game`-lohkon `rest`-komennon samalla polulla kuin `idle`, joten komento kirjautuu syötelokiin ja toisto pysyy identtisenä. Tasatilanteessa kiire voittaa. `wait` herättää päätteen ajoissa myös kiireessä.
- **Istuimet.** Ajastin on sama `idle`-ajastin, joten vain vuorossa olevan istuimen painallus nollaa sen.
- **Seisahtumiset.**
  - Pause, valikko, lukunäkymä, inspector, kohtaus ja liittymisruutu pysäyttävät jo `idle`-ajastimen, ja kiire käyttää samaa.
  - Uusi `App::hidden` pysäyttää kellon kuten valikko. Web lähettää sivun `visibilitychange`-tapahtumasta viestin `hidden` workerille ja peliin (`WebGame::hidden`).
  - Breakpointin pysähdys tapahtuu moottorin sisällä. Pääte kutsuu sen jälkeen `App::resume_clock`, joka aloittaa odotukset alusta, joten pysähdyksen aika ei kuluta kiirettä.
- **Pelaajan asetus** `hurry 1.5x|off` luetaan asetuksista, ja lataus tarkistaa sen muodon.
- **Sovellustestit:**
  - `a_hurry_rests_the_player_who_does_not_act_in_time`: lepovuorot ajallaan, painallus aloittaa odotuksen alusta, valikko ja piilotettu sivu pysäyttävät kellon, `calm` lopettaa, ja toisto on identtinen
  - `the_players_hurry_setting_scales_or_ends_it`
  - `a_stop_outside_the_app_does_not_run_the_hurry_out`.

Alla on alkuperäinen tehtävälista.

- Sovelluksen `idle`-ajastin ottaa huomioon kiireen, ja lyhyempi aika ratkaisee.
- Seisahtumiset pausen, valikon, kohtauksen, inspectorin, breakpointin ja liittymisruudun aikana sekä webissä piilotetussa välilehdessä.
- Pelaajan asetus `hurry 1.5x|off`.
- Sovellustestit:
  - maailma etenee, kun pelaaja seisoo
  - toinen istuin ei nollaa ajastinta
  - paussi seisauttaa ajastimen
  - toisto lokista on identtinen.

### 4. Toteutustesti: Kapteeni Aaltola

Tehty 3.12.2026 Kapteeni Aaltolan haarassa `claude/kiire`. Moottoriin ei tarvittu muutoksia.
- **Muutokset peliin.**
  - `game`-lohko sai rivin `- rest STD.WAIT`.
  - Röykkiön viereen laskettu ja sytytetty tynnyri kutsuu `hurry(500ms)`.
  - Räjähdys kutsuu `calm()`, kun kartalla ei enää pala tynnyreitä.
  - Sytytyslanka pysyy pelin omana `FUSE`-komponenttina, ja tykin sydän ilman kiirettä.
- **Läpipeluut.** Kaikki menevät läpi ennallaan, myös `kuoppa-ja-paineaalto`, koska `rlml run` ajaa näppäimet vuoroina.
- **Kokeiltu sovelluksessa** väliaikaisella testillä, jota ei commitoitu, koska Aaltola on eri repossa. Läpipeluun näppäimet sytytykseen asti, ja sen jälkeen 8 sekuntia ilman painallusta:
  - Kiire ajoi lepovuorot.
  - Räjähdys tuli 9 kierroksen päästä, ja paikalleen jäänyt kapteeni lensi paineaallossa.
  - Kiire loppui räjähdykseen.

Alla on alkuperäinen tehtävälista.

- Räjähdystynnyrin sytytys kutsuu `hurry(500ms)`, ja räjähdys kutsuu `calm()`.
- Sytytyslanka pysyy kierroksina (`FUSE`) tai siirtyy komponenttiin `STD.TIMER`.
- `game`-lohko saa rivin `- rest STD.WAIT`.
- Läpipeluu `kuoppa-ja-paineaalto` pysyy ennallaan, koska näppäimet ovat vuoroja. Uusi sovellustesti tarkistaa, että paikalleen jäänyt kapteeni joutuu paineaaltoon.

## Ratkaistut kysymykset (käyttäjän päätös 2.12.2026, suositusten mukaan)

- **Kiireen laajuus:** koko peli (`hurry(400ms)`). Istuinkohtainen kiire tehdään vasta, kun sille on tarve.
- **Kiire kohtauksen aikana:** ajastin seisoo etualan kohtauksen ja dialogin aikana.
- **Lepo ilman `rest`-kenttää:** `hurry` on käyttöhetken virhe, ja lataus varoittaa.
- **Kiireen loppuminen:** ei lopu itsestään. Peli lopettaa sen `calm()`-kutsulla, ja ajastettu loppu syntyy, kun `calm()` kutsutaan `STD.TIMER_DONE`-käsittelijästä.

## Ei tässä suunnitelmassa

- Reaaliaikainen lähtölaskenta, jonka päättyminen olisi seinäkellon syöte. Se hylättiin 2.12.2026: kiire antaa saman paineen, ja pakomatka pysyy reiluna kaikilla syöttölaitteilla.
- Reaaliaikainen liike, jossa hirviöt liikkuvat ilman vuoroja.
- Mikroaskeltarkka kierrosajastin (M 11, avoin).

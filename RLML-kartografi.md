# Biomit, merikartta ja Kartografi – toteutusohje

Tämä on ohje Claude Codelle. Se kertoo, miten:
- STD saa biomit ja merikartan
- Kartografi (`~/repos/kartografi`) käyttää niitä RLML:n wasm-moduulin kautta
- Kartografista tulee itsenäinen selainsovellus, jossa on omat kuvat ja helppo palojen lisäys
- Kartografi generoi saumattoman biomiatlaksen
- Kartografilla muokataan RLML-projektin karttoja paikallisesti selaimessa ja terminaalissa.

Suunnitelma rakentuu [generointisuunnitelman](RLML-generointi.md) päälle, josta tarvitaan generoidun kartan lataus, primitiivit, ytimet, `field` ja `rlml gen` (vaiheet 0–4 ja 6). Pohjana ovat commitit:
- RLML `a8249fe`
- Kartografi `97b4242`
- Termplate `bebd8e3`, johon RLML on nyt lukittu.

## Tavoite

1. **Biomit ja merikartta STD:ssä.** Karttasyntetisaattorin suo, taiga ja tuhkaerämaa sekä Kartografin saaristomerikartta ovat STD:n RogueScript-koodia valinnaisessa `include`-tiedostossa.
2. **Kartografi käyttää samoja generaattoreita kuin peli.** Kartografi ajaa ne RLML:n wasm-moduulilla, joten editorissa generoitu kartta on bittitarkka pelin generoiman kanssa. Nupit ovat generaattorin parametreja, ja skooppi näyttää generaattorin muuttujat.
3. **Saumaton biomiatlas.** Kartografi generoi atlaksen, jossa biomit vaihtuvat ilmaston mukaan ja liittyvät toisiinsa ilman saumoja. Atlas jaetaan lehdiksi, kun se tallennetaan.
4. **Itsenäinen web-Kartografi.** Julkaistu PWA on sekä RLML:n esittely että karttageneraattori:
   - Symbolit ovat vaihdettavia SVG- tai PNG-kuvia.
   - Uuden palan lisää dialogilla.
   - Kartalla voi kävellä RLML-pelinä.
5. **Paikallinen karttaeditori.** `rlml mapeditor PROJEKTI [KARTTA]` avaa projektin kartat muokattaviksi ja kirjoittaa muutokset projektin tiedostoihin. Oletuseditori on Kartografi selaimessa. Editorin voi vaihtaa terminaali-Kartografiin tai tekstieditoriin (vi, nano …), joka muokkaa yhtä karttaa. Varatienä julkaistu PWA voi avata projektikansion selaimen kansio-oikeudella.
6. **Terminaali-Kartografi.** `rlml mapeditor --editor kartografi-term PROJEKTI` tarjoaa karttasyntetisaattorin ja karttaeditorin Termplatella ilman SVG-tulostusta.
7. **Ei uutta päällekkäisyyttä.** Kartan näkymä (vieritys, kursori, hiiri ja sivellin) on Termplaten yhteinen perusosa. Sitä käyttävät sekä terminaali-Kartografi että RLML:n pelinäkymä.

## Päätökset (käyttäjän päätös 3.12.2026)

**K1. Kartografi ajaa RLML:n wasmia.**
- Kartografi lataa `rlml-web`-paketin wasm-moduulin ja kutsuu sen rajapintaa (vaihe 3).
- Kartografin JS-generaattori (`src/generator.js`) poistetaan, kun STD tekee saman.
- Kartografi saa rakennusvaiheen vain wasm-tiedoston kopiointiin. Muu koodi pysyy tavallisina skripteinä.
- `file://`-osoitteessa wasm ei lataudu. Silloin generointi ei ole käytettävissä, mutta muokkaus toimii kuten nyt.

**K2. Biomien tilet ovat valinnaisessa includessa.**
- `lib/std/biomes.rlml` määrittelee biomien tilet, tilejoukot, ascii-glyfit ja paperityylin STD-nimiavaruudessa.
- Peli ottaa sen käyttöön `include`-rivillä. Ydin-STD ei sisällä sitä, joten ydin ei tunne tilejä.
- Peli voi vaihtaa tilen omaansa `override`-rivillä tai antaa biomifunktiolle tilen parametrina. Kaikilla tileparametreilla on oletus.

**K3. Atlas generoidaan ensin muokkausaikana.**
- Kartografi generoi koko atlaksen yhtenä isona karttana ja jakaa sen lehdiksi tallennettaessa, kuten se tekee jo piirretylle atlakselle (D 8.12).
- Biomit lasketaan silti maailman koordinaattien kentistä (generointisuunnitelman P5), jotta lehti kerrallaan generointi ajossa onnistuu myöhemmin.

**K4. Paikallinen käyttö kahdella tavalla.**
- Ensisijainen tapa on `rlml mapeditor PROJEKTI` oletuseditorilla: paikallinen palvelin, joka tarjoaa Kartografin, tarkistaa tallennukset ja ajaa generaattorit natiivisti (K11).
- Varatienä julkaistu PWA avaa kansion File System Access -rajapinnalla (Chrome ja Edge), ja tarkistus ja generointi ajetaan wasmilla.

**K5. Symbolit ovat kuvastossa.**
- Jokaisella piirtotyypillä on symboli: sisäänrakennettu piirtofunktio tai käyttäjän kuva.
  - SVG piirretään vektorina.
  - PNG upotetaan tulosteeseen data-URI:na (`<image>`).
- Symbolilla on ankkuri, skaalaus (kiinteä tai alueen koon mukaan) ja vaihtoehtoiset kuvat. Vaihtoehdoista arvotaan yksi kuhunkin kohtaan.
- Sisäänrakennetun symbolin voi viedä SVG-tiedostoksi muokattavaksi ja tuoda takaisin. Palautus tuo alkuperäisen takaisin.
- Projektissa kuvat ovat tiedostoja, joihin paperityyli viittaa (D 9.6). Itsenäisessä PWA:ssa ne ovat selaimen tallennuksessa ja kulkevat kartaston viennissä.

**K6. Piirto määräytyy datasta.**
- Nimeen perustuva päättely (`typeOf`: WATER, FOREST …) korvataan tyylin riveillä.
- Kartografin nykyiset oletukset ovat sisäänrakennettu paperityyli, ja projektin tyyli voittaa ne.
- Uuden palan dialogi kirjoittaa legendan rivin ja tyylin rivin.

**K7. Kävele kartalla.** Web-Kartografi avaa kartan RLML-pelinä samalla wasmilla. Kartta saa pelaajan, aloituspaikan ja STD:n liikkeen, joten Kartografi esittelee myös moottoria.

**K8. Terminaaliversio Termplatella.**
- `rlml mapeditor --editor kartografi-term` käyttää Termplaten moottoria Rust-isännän kautta (`termplate_core::host::Host`).
- Valikot, lomakkeet ja nupit ovat Termplate-tiedostossa.
- Generointi, tarkistus ja tallennus tehdään samassa prosessissa ilman koprosessia.

**K9. Kartan näkymä on Termplaten yhteinen perusosa.**
- Termplate-core saa `canvas`-perusosan: näkymä isompaan solukenttään, vieritys, kursori, hiiren osumat, veto ja sivellin. Solujen sisällön antaa kutsuja.
- `rlml-app` piirtää kartta-alueensa sen kautta ja pitää itse RLML:n säännöt:
  - kameran seuraustavat (M 7.1)
  - näkyvyyden ja muistin
  - glyfit.
- Valikoiden ja näppäinkontekstien yhdistäminen on myöhempi, oma työnsä (ks. Ei tässä suunnitelmassa). Siihen asti uutta valikko-ominaisuutta ei tehdä kumpaankaan erikseen.

**K10. Ydin omistaa tiedostomuodon.**
- `rlml-core` kertoo, missä tiedostossa ja millä riveillä kukin kartta on, ja korvaa kartan rivit uusilla (`patch_map`).
- Rajapinta tarjotaan kaikille kolmelle käyttäjälle: palvelimelle, wasmille ja terminaaliversiolle.
- Kartografin JS-jäsennin jäsentää vain yhden kartan lohkon. Sen ei tarvitse tuntea RogueScript-lohkoja, kerroksellisia legendejä eikä muita nykyisen RLML:n rakenteita.

**K11. `rlml mapeditor` ja vaihdettava editori.** (Käyttäjän ehdotus 3.12.2026.)
- **Komento:** `rlml mapeditor PROJEKTI [KARTTA] [--editor EDITORI]`.
- **Editorin valinta:** `--editor`, sitten ympäristömuuttuja `RLML_MAPEDITOR` ja lopuksi oletus `kartografi`.

| Editori | Mitä tekee | KARTTA |
| --- | --- | --- |
| `kartografi` (oletus) | paikallinen palvelin ja Kartografi selaimessa (vaihe 8b) | valinnainen: avaa suoraan sen kartan |
| `kartografi-term` | terminaali-Kartografi (vaihe 12) | valinnainen |
| `text` | tekstieditori `$VISUAL`, `$EDITOR` tai `vi` yhdelle kartalle (vaihe 8a) | pakollinen, tai valinta luettelosta |
| muu sana | komento, jota käytetään kuten `text` (`--editor nano`, `RLML_MAPEDITOR="code --wait"`) | kuten `text` |

- **Tekstieditori muokkaa yhtä karttaa** kuten `git commit` viestiä:
  1. Ydin kirjoittaa kartan lohkon (`map_text`) väliaikaiseen tiedostoon `KARTTA.rlml.md`.
  2. Editori avataan, ja komento odottaa sen sulkemista.
  3. Tallennettu lohko tarkistetaan koko projektin kanssa (`check`) ja kirjoitetaan alkuperäiseen tiedostoon (`patch_map`).
  4. Muuttamaton tiedosto ei kirjoita mitään.
- **Virheellinen kartta** tulostaa virheet, ja komento kysyy kuten `visudo`: muokkaa uudelleen, hylkää tai tallenna silti. Ei-interaktiivisessa ajossa virhe hylkää muutoksen.
- **Lohkon rajaus.** Väliaikaisessa tiedostossa on vain kartan otsikko, piirros ja kartan osiot. Muu tiedosto (RogueScript, muut kartat) ei näy eikä voi muuttua.
- **Mikä tahansa editori.** Tekstieditori toimii ilman selainta ja Termplatea, esimerkiksi SSH-yhteydellä, ja se on ensimmäinen paikallinen editori, koska se tarvitsee vain vaiheen 3a.

## Malli

### Ilmasto ja biomit

Biomiatlas tehdään kolmesta yhteisestä kentästä, jotka lasketaan maailman koordinaateista:

| Kenttä | Lähde | Mihin |
| --- | --- | --- |
| `height` | `value_noise` + saarisolut (merikartta) | meri, ranta, kukkulat ja vuoret |
| `cold` | pohjois–eteläsuuntainen `gradient`, korkeus ja kohina | lumi, jää ja taiga |
| `wet` | `value_noise` ja etäisyys mereen (`distance`) | suo, metsä ja aavikko |

- **Biomin valinta.** `STD.BIOME_OF(cold, wet, height)` palauttaa jokaiselle biomille alueen (Whittaker-tyyppinen taulukko). Pienen mittakaavan kohina tekee rajasta rosoisen.
- **Biomi on maalari, ei generaattori.**
  ```roguescript
  fn STD.BIOME.MARSH(area: area, height: field, wet: field, trees: percent = 40%, reeds: percent = 50%)
  ```
  Kaikki biomit lukevat samoja kenttiä, joten vesi, rannat ja joet jatkuvat biomirajan yli.
- **Siirtymävyöhyke.** Rajan molemmin puolin on kapea vyöhyke (`near(raja, 2)`), jossa kummankin biomin kasvillisuus harvenee `sprinkle`-funktiolla.
- **Erilliset generaattorit.** Jokaisella biomilla on myös oma generaattori (esim. `generator STD.MARSH_MAP(…) size 64x30`). Karttasyntetisaattorin kolme patchia ovat näitä.

### Merikartta

`STD.BIOME.ISLANDS` on Kartografin nykyisen generaattorin piirteet RogueScriptinä:
- **Saaret.** Saaristosolut sijoitetaan hajautettuun ruudukkoon maailman koordinaateissa, jolloin jokaisella solulla on saaren keskipiste. Ne yhdistetään kohinaan.
- **Maasto.**
  - Vuoret ja kukkulat saaren korkeuden persentiileistä.
  - Rantakalliot ja hiekkarannat kohinan pätkinä.
  - Palmut etelärannoille, metsät ja pensaikot.
- **Joet** kulkevat vuorilta alamäkeen mereen.
- **Piirteet:**
  - aarre pääsaaren sisämaahan
  - kylät joen varteen
  - rauniot ylängölle
  - kraken syvimpään kohtaan.
- **Nimetyt alueet.** Saaret, vuoristo ja syvänne saavat alueet (D 8.11). Nimet arvotaan parametrina annetusta listasta.

### Ytimen rajapinta

`rlml-core` tarjoaa nämä toiminnot natiivisti (`rlml`-CLI ja palvelin), wasmina (`rlml-web`) ja Rust-kutsuina (terminaaliversio):

| Toiminto | Tekee |
| --- | --- |
| `project(files) -> maps` | kartat tiedostoittain: nimi, koko, tiedosto ja rivit (K10) |
| `map_text(files, map) -> text` | kartan lohko tekstinä (D 8.1) |
| `patch_map(file_text, map, new_text) -> file_text` | korvaa kartan rivit; muu tiedosto pysyy tavulleen samana |
| `check(files) -> diagnostics` | latauksen virheet ja varoitukset |
| `generate(files, generator, args, seed, origin, want_locals) -> { map, areas, texts, warnings, locals }` | generointi; `map` on karttateksti, `locals` paikalliset `field`- ja `area`-muuttujat skooppia varten |

### Kuvasto

Paperityylin rivi viittaa kuvaan (D 9.6:n laajennus):

```
tiles.glyphs paper
- KRAKEN    symbol kuvat/kraken.svg anchor bottom scale area
- FOREST    symbol kuvat/kuusi-1.svg kuvat/kuusi-2.svg density 1
- VOLCANO   symbol builtin volcano scale area
```

| Osa | Merkitys |
| --- | --- |
| `symbol` | yksi tai useampi kuva. `builtin NIMI` on Kartografin piirtofunktio. |
| `anchor` | `bottom` (oletus), `center` tai `x,y` kuvan omissa koordinaateissa |
| `scale` | `fixed` (oletus, ruudun koko) tai `area` (kasvaa yhtenäisen alueen mukana kuten nyt tulivuori ja luola) |
| `density` | symboleja ruutua kohden, kuten metsissä nyt |

**Vienti.** Sisäänrakennettu symboli piirretään vertailukoossa (ruutu = 32 yksikköä) SVG-tiedostoksi. Ankkuri ja skaalaus kirjoitetaan `data-rlml-*`-attribuutteina, jotka tuonti lukee.

### Termplaten `canvas`

```
panel EDITOR
mmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmm
mmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmmm

legend:
- m canvas $MAP ansi cursor ROW COL brush BRUSH then PAINT
```

- **Solut.** Jokainen merkki on solu, ja `MAP`:n rivi on kartan rivi. Kenttä on näkymä kartan päälle, ja se vierii niin, että kursori pysyy näkyvissä.
- **Piirto.** Hiiren veto ja `paint`-näppäin ajavat `then`-toiminnon jokaiselle siveltimen alle tulevalle solulle. Koprosessitilassa ne lähettävät tapahtuman `paint PANEELI RIVI SARAKE`.
- **Rust-rajapinta.** `termplate_core::canvas::Canvas` (siirtymä, kursori, sivellin, osumat ja veto) ja trait `Cells` (solun merkki ja tyyli). Näin `rlml-app` antaa solut suoraan maailmasta rakentamatta merkkijonoja.
- **Desimaalisäätö.** Lisäksi tarvitaan `adjust WET 0..1 step .05` ja toiminto, joka ajetaan arvon muuttuessa (`on change`).

## Speksi (lähtökohta)

**RLML:**
- D 8.11–8.12: nimetyt alueet ja atlas.
- D 9.6: paperityyli.
- STD 1: STD:n rajaus.
- RS 8: generaattori.
- Generointisuunnitelma: ytimet ja P1–P6.

**Termplate** (`~/repos/termplate/termplate.md`):
- Luku 5.1: ruudukko.
- Luku 7: `adjust`.
- Luku 14: ajomallit ja testitila.
- Luku 16: `Host`.

RLML käyttää jo Termplaten `frame`-, `layout`-, `style`- ja `keys`-moduuleja, `panel::detect`-funktiota ja `termplate-term`-cratea. Valikot (`rlml-app/src/menu.rs`), paneelien täyttö (`panel.rs`) ja näppäinkontekstit (`input.rs`) ovat RLML:n omia.

**Kartografi:**
- `src/rlml.js` jäsentää ja kirjoittaa kokonaisia tiedostoja.
- `src/renderer.js` piirtää symbolit koodissa: `S.volcano`, `S.skull` ja kraken-lonkerot.
- `src/rlml.js` päättelee palan tyypin nimestä (`typeOf`).
- Esimerkit ovat RLML 0.3 -muotoa.
- Kapteeni Aaltolan nykyinen peli (`~/repos/kapteeni-aaltola/roguelike`) on nykymuotoa.

## Vaiheet

Kukin vaihe on oma committinsa omassa repossaan ja jättää testit vihreiksi. Repo on merkitty vaiheen otsikkoon. Suositeltu järjestys on luvussa [Arvio vaiheittain](#arvio-vaiheittain).

### 0. Speksi (RLML, Termplate)

**Tehty 3.12.2026.**
- **RLML:**
  - STD 10.3: biomien ja merikartan rajapinta (ilmasto, `BIOME_OF`, maalarit, generaattorit, `STD.WORLD`, tilet ja piirteet). Koodi tulee vaiheessa 2.
  - STD 1.3: valinnainen moduuli `lib/std/biomes.rlml`.
  - RS 8.4, M 6.5.3 ja M 9.3: vaiheen 1 lisäfunktiot `components`, `quantile`, `downhill`, `bounds`, `cells` ja `name_area` algoritmeineen. Signatuurit ja tarkistus ovat jo koodissa.
  - D 8.11: generaattorin alueet ja näkyvä nimi.
  - D 9.6: kuvasymbolit (`symbol` kuvatiedostoin, `anchor`, `scale`, `density`), Kartografin jo piirtämät lajit, biomien lajit ja työkalun oletustyyli.
  - `KEHITYSTYOKALUT.md`: luku "Karttaeditorit (suunnitteilla)".
  - Muutoslokit.
- **Termplate** (haara `claude/canvas`): `canvas` (luku 5.2), veto (`drag`, luku 9.1), `adjust … step N then TOIMINTO` (luku 7), tapahtuma `paint` (luku 14.3), testitilan veto (luku 14.4) sekä `Canvas` ja `Cells` (luku 16).
- **Poikkeamat:**
  - Avoin kysymys 1 (generoidut nimet) ratkaistiin suosituksen mukaan: `name_area(…, text:)`, ja kielitiedosto voittaa.
  - Säätimiin ei tarvita desimaaleja, koska nupit ovat prosentteja: `adjust WET 0..100 step 5`.
  - Parametrin väli tehtiin jo generoinnin vaiheessa 0.

**RLML:**
- **Uusi STD-luku "Biomit ja merikartta":**
  - `lib/std/biomes.rlml`, ilmastokentät ja `BIOME_OF`
  - maalarit ja generaattorit sekä `ISLANDS`
  - tilet ja paperityyli.
- **STD 1:** valinnainen include voi tuoda tilejä.
- **RS 8:** `name_area(alue, NIMI, text:)` ja kielitekstit: kielitiedosto voittaa generaattorin tekstin.
- **RS 2:** parametrin väli on tehty generoinnin vaiheessa 0 (`rivers: number in 0..3 = 1`, `percent` ilman väliä on 0–100 %).
- **D 9.6:** paperityylin kuvarivit `symbol`, `anchor`, `scale` ja `density`.
- **KEHITYSTYOKALUT.md:** luku karttaeditoreista: `rlml mapeditor`, `--editor`, `RLML_MAPEDITOR`, Kartografi selaimessa ja terminaalissa sekä tekstieditori.

**Termplate:** `canvas` (luku 5), desimaalinen `adjust` ja `on change` (luku 7), tapahtuma `paint` (luku 14.3) ja testitilan veto (`mouse drag X Y X2 Y2`).

### 1. Lisäytimet (RLML)

Biomit ja merikartta tarvitsevat ytimiä, joita generointisuunnitelman vaihe 4 ei tuo. Ne tehdään samoilla säännöillä (P2, P3, P5):

| Ydin | Tulos | Tarve |
| --- | --- | --- |
| `components(a: area) -> list area` | yhtenäiset osat kokojärjestyksessä | saaret, pääsaari |
| `f.quantile(a: area, p: percent) -> number` | kentän persentiili alueella | vuoret ja kukkulat |
| `downhill(from: pos, f: field, until: area) -> area` | jyrkimmän laskun reitti | joet |
| `a.bounds -> area` | rajaava suorakaide | nimetyt alueet |
| `cells(size:, key:) -> list pos` | hajautettu pisteruudukko maailman koordinaateissa | saaristosolut |
| `name_area(a: area, n: name)` | nimetty alue | saaret, salit |

Testit: testivektorit kuten generointisuunnitelman vaiheessa 4.

### 2. `lib/std/biomes.rlml` (RLML)

**Tehty 5.12.2026** (käyttäjän päätökset 5.12.2026: biomit vakiokirjastoon, esimerkit erikseen, lisää biomeja, yksi iso maailmakartta 256×120).
- **Moduuli** `lib/std/biomes.rlml`:
  - Tilet estoineen ja korkeuksineen sekä ASCII- ja paperityyli.
  - Ilmastofunktiot `HEIGHT`, `RELIEF`, `COLD`, `WET`, `SEA` ja `BIOME_OF`.
  - Kuusi maalaria: `ISLANDS`, `TAIGA`, `ASHLANDS`, `DESERT`, `MARSH` ja `WOODLAND`. Aavikko sekä lehtimetsä ja niitty ovat uusia.
  - `PAINT_WORLD`, `LAND_START`, `STD.WORLD` (256×120) ja kuusi yhden maaston generaattoria.
  - Speksi on kirjoitettu toteutuksen mukaan (STD 10.3).
- **Maalarit ovat `fn`-funktioita.** Moottori salli satunnaiset ytimet vain generaattorin rungossa, joten lataus sallii ne nyt myös funktiossa ja ajo tarkistaa, että generointi on käynnissä (M 9.3).
- **Biomien osuudet maasta** siemenillä 3–8: lehtimetsä 23–33 %, taiga 15–32 %, rannikko 13–21 %, aavikko 10–15 %, suo 11–15 % ja tuhka 6–11 %. Merta on noin 60 % (`land: 40%`). Maailma syntyy release-käännöksellä noin 0,12 sekunnissa.
- **Esimerkit:**
  - `esimerkit/biomit` on nyt maailmakartta `EARTH`.
  - `esimerkit/luolasto` saa pinnan: oma generaattori kutsuu `PAINT_WORLD`-funktiota ja lisää luolan suun. Ensimmäisen tason portaat ylös vievät sen viereen, ja syvemmillä tasoilla portaat ylös vievät edelliselle tasolle. Saapumisruudut ovat portaiden vieressä.
- **Testit:**
  - `tests/std_biomes.rs`: jokaisella biomilla on maata kolmella siemenellä, jokainen kartta saa aloitusruudun, ja sama siemen antaa saman maailman.
  - `tests/examples_gen.rs`: portaat ylös ja alas, edestakainen matka pinnalle ja kävely maailmassa.
  - Golden-transkriptit on päivitetty.
- **Ei vielä:**
  - Saumatesti 2×2 lehdellä, koska ajossa ei ole lehtien origoja. Lisäksi `HEIGHT` valitsee merenpinnan kartan kvantiilista (STD 14).
  - Siirtymävyöhyke.
  - Nimetyt alueet (`name_area`).
  - Kartografin merikartan muut piirteet: talo, rauniot, kalloluola ja tulivuori.

- **Sisältö:**
  - tilet, tilejoukot ja ascii-glyfit
  - paperityyli Kartografin nykyisille tyypeille ja uusille tyypeille (suo, lumi, laava …)
  - ilmastokentät ja `BIOME_OF`
  - maalarit MARSH, TAIGA, ASHLANDS ja ISLANDS
  - erilliset generaattorit ja `STD.WORLD`.
- **Testit** (`tests/std_biomes.rs`):
  - golden-kartat
  - `STD.REACHABLE` ja tilejen osuudet karttasyntetisaattorin mittareiden mukaan
  - **saumatesti:** 2×2-lehden maailma yhtenä karttana ja neljä lehteä erikseen omilla `origin`-arvoillaan tuottavat samat kentät ja biomit.

### 3. Ytimen rajapinta (RLML)

Vaiheella on kaksi osaa. Osa 3a ei riipu generoinnista, joten sen voi tehdä heti.

**3a. Tiedostomuoto** (K10):

**Tehty 3.12.2026.**
- **Ydin:** `rlml-core/src/carto.rs`.
  - `project(files, main)` listaa pelin omien tiedostojen kartat ja prefabit tiedostoineen, riveineen ja kokoineen. Generoidut kartat ovat lajia `generated` ilman rivejä. Moottorin ja pelaajan tiedostot jäävät pois.
  - `map_text` ja `find` rajaavat lohkon otsikosta viimeiseen piirroksen riviin, sulkevaan aitaan, riviin tai osioon. Ympäröivät kommentit kuuluvat tiedostolle.
  - `patch_map` vaatii, että uusi teksti on yksi samanlajinen ja -niminen lohko. Se säilyttää muun tiedoston ja rivinvaihdot (myös CRLF).
  - Tarkistus on nykyinen `check_game`.
- **Wasm:** `rlml-web/src/carto.rs` palauttaa tulokset JSON-muodossa ja on testattavissa natiivisti. `wasm.rs` saa funktiot `carto_project`, `carto_check`, `carto_map_text` ja `carto_patch_map`. Paketti annetaan samassa muodossa kuin `game.json`.
- **Testit:**
  - Yksikkötestit.
  - `tests/carto.rs`: jokainen esimerkkipelin kartta palaa muuttumattomana, ja yhden ruudun muutos muuttaa yhden rivin.
  - `RLML_CARTO_GAMES=~/repos/kapteeni-aaltola/roguelike` ajaa saman Kapteeni Aaltolalle, ja se menee läpi.
- **Ei vielä:** wasm-testi Nodella (`wasm-pack test`) tehdään vaiheessa 3b, kun generointikin tulee mukaan.
- `project`, `map_text`, `patch_map` ja `check` tehdään `rlml-core`en.
- `patch_map` korvaa kartan otsikon, piirroksen ja osiot `legend:`, `areas:`, `at:` ja `vars:` ja jättää muut rivit tavulleen ennalleen.
- **Testit:**
  - Kiertotesti: jokainen tiedosto hakemistoista `esimerkit/` ja `~/repos/kapteeni-aaltola/roguelike` kulkee `map_text` → `patch_map` muuttumattomana.
  - Yhden ruudun muutos muuttaa yhden rivin.

**3b. Generointi:**

**Tehty 5.12.2026.**
- **Ydin** (`rlml-core/src/carto.rs`):
  - `generators_json` luettelee pelin ja STD:n generaattorit kokoineen ja parametreineen. Parametrin oletus ja väli (`in a..b`) ovat nupin päät.
  - `generate_json` generoi generaattorin tai kartan yksinään siemenellä ja nuppien arvoilla. Tulos on karttateksti (`map_state_text`: piirros, legendi pelin ASCII-merkein ja `at:`-rivit entiteeteille, nimiöille, johtimille ja omille korkeuksille), tilastot, ruutujen korkeudet (korkeuskäyriä varten), valitun yrityksen paikalliset nimet lajeineen ja pyydettyjen nimien arvot.
  - `World::run_generator` ajaa generaattorin ilman karttariviä, ja `gen_capture` tallentaa valitun yrityksen paikalliset nimet.
- **CLI:** `rlml gen … --json` tulostaa saman rakenteen.
- **Wasm:** `carto_generators(bundle)` ja `carto_generate(bundle, name, args, seed, show)`.
- **Sama tulos:** `crates/rlml-web/node/compare.sh` kääntää wasmin Nodelle ja vertaa sen JSONia natiiviin. Pages-työnkulku ajaa vertailun ennen julkaisua.
  - Neljä tapausta tuottivat merkilleen saman tuloksen: biomimaailma, luolasto, luolaston pinta ja saaristokartta nupin kanssa.
  - Biomimaailma (256×120) syntyy Nodessa noin 0,26 sekunnissa, ja sen JSON on noin 114 kt.
- **Paketin koko:** wasm on 3,3 Mt, joten kevyttä `carto`-ominaisuutta ei tarvita nyt.
- **Testit** (`tests/carto.rs`):
  - Generoitu kartta (luolasto ja biomimaailma, omat korkeudet ja johdin mukana) ladataan tekstinä takaisin samoina tileinä, nimiöinä, entiteetteinä ja korkeuksina.
  - JSON-rakenne, nupit ja virheet.
- **Ei tehty:**
  - `origin` (lehden sijainti maailmassa), koska ajossa ei ole vielä lehtien origoja.
  - `areas` ja `texts`, koska `name_area` ei vielä toimi ajossa.
- **Poikkeama:** `wasm-pack test` korvattiin Node-skriptillä, koska ympäristössä ei ole `wasm-pack`ia.
- `gen::run(model, generator, args, seed, origin, want_locals)` jaetaan `rlml gen`-komennon kanssa. `rlml gen --json` tulostaa saman rakenteen kuin wasm.

**Molemmat wasmiin:**
- `rlml-web` saa `#[wasm_bindgen]`-funktiot, joille tiedostot annetaan JSON-objektina kuten pelin paketissa (`bundle.rs`).
- Paketin koko mitataan. Tarvittaessa tehdään kevyempi ominaisuus `--features carto`, josta esitys jää pois.
- **Testi:** sama tulos natiivisti ja wasmissa (`wasm-pack test --node`).

### 4. Kartografi: generointi wasmilla (Kartografi)

**Tehty 5.12.2026** (Kartografin haara `vaihe-4`).
- **Wasm:** `tools/build-rlml.js RLML_REPO` kääntää `rlml-web`in (`wasm-bindgen --target web`) hakemistoon `vendor/rlml/pkg/` ja kirjoittaa STD:n tiedostot tiedostoon `vendor/rlml/lib.json`. `tools/build-sw.js` lisää ne välimuistiin, joten generointi toimii ilman verkkoa.
- **`src/rlmlwasm.js`:**
  - Lataa moduulin selaimessa `import()`-kutsulla. Testit antavat sen Nodessa (`initSync`).
  - Pienin peli ottaa mukaan STD:n ja biomit.
  - Funktiot `generators`, `generate`, `knob` (nupin päät oletuksesta, välistä tai prosentista) ja `toDoc`. `toDoc` poistaa nimistä `STD.`-etuliitteen, jotta sisäänrakennettu paperityyli tunnistaa lajit, ja tuo korkeudet ja skoopin.
- **Uusi kartta → Sisältö: RLML-generaattori:**
  - Generaattorilista ja nupit liukusäätiminä. Koko tulee generaattorista.
  - Nupin, siemenen tai skoopin muutos generoi valitun kartan uudelleen. Ensimmäinen säätö menee Palauta edellinen -pinoon.
  - Tietorivillä ovat yritykset, hylkäykset ja aika.
  - Skooppi (”Näytä kartalla”) näyttää generaattorin paikallisen kentän harmaan sävyinä tai alueen punaisena.
- **Atlas:** `STD.WORLD` jaetaan lehdiksi nykyisellä lehtijaolla. Testi jakaa maailman 4×4 lehdeksi, ja kraken siirtyy lehdelleen.
- **Korkeuskäyrät:**
  - Tulostus → Mukaan → Korkeuskäyrät, oletuksena pois, muistetaan (`kg.contours`).
  - Marching squares jokaiselle kokonaiselle tasolle, joka viides taso paksumpana, rannan päällä ja symbolien alla.
  - Korkeudet tulevat generoinnista tai muuten lajista: kukkula 2, vuori 5, tunturi 3.
  - Tulostus ja vienti piirtävät käyrät vain, kun valinta on päällä.
- **`rlml.js`:** `at:`-rivin osat (`height`, `with`, `as`) missä järjestyksessä tahansa, ja legendin `height`.
- **Testit:**
  - `tests/rlmlwasm.test.js`, 8 testiä: generaattorit ja nupit, kartta ja korkeudet, siemen ja nuppi, maailma, korkeuskäyrät kahdesta lähteestä, skooppi ja atlas.
  - UI-testi palvelee sovelluksen omalla http-palvelimellaan. Ajettu headless Firefoxilla: nuppi generoi uudelleen, korkeuskäyrät ovat oletuksena pois ja tulevat valinnalla, ja skooppi piirtyy.
- **Poikkeamat:**
  - JS-generaattorit (`generate`, `generateCave`) jäävät rinnalle, koska STD:n saaristossa ei vielä ole nimiä, kyliä, raunioita eikä kalloluolaa, eikä STD:ssä ole luolageneraattoria.
  - Rinnevarjostusta ei tehty. Korkeuskäyrät riittävät käyttäjän pyyntöön.
  - Generaattorit olivat ensin vain vakiokirjaston. **Tehty 5.12.2026:** projektitilassa lista ja generointi tulevat palvelimelta (`GET /api/generators`, `GET /api/gen`), joten pelin omat generaattorit ovat mukana. Projektin generoitu kartta avautuu vain luku -tilaan generaattorinsa nupeilla; karttarivin argumentit pysyvät voimassa, ja vain liikutetut nupit lähetetään.
- **Maastonapit (6.12.2026).** RLML-generaattori on uuden merikartan oletussisältö, ja generaattori valitaan **Maasto**-napeista suomenkielisin nimin (pelin omat ensin). Vakiokirjastossa on kymmenen maastoa: saaristo, lehtimetsä, suo, taiga, tundra, vuoristo, aavikko, savanni, sademetsä ja tuhkamaa, sekä maailma.
- **Lisää nuppeja (7.12.2026).** Jokaisella maastolla on korkeuserot (`relief`) ja kumpareiden leveys (`scale`, saaristolla saarten koko `islands`) sekä 1–3 uutta biomin nuppia. Maailmalla on lisäksi lämpö (`warmth`) ja kosteus (`wetness`). Kartografi näyttää nuppien nimet suomeksi. Kartan koko on generaattorin nupit `width` ja `height` (`size width x height`), joten generaattori ei enää pakota kokoa 64 × 30.
- **Wasmin kopiointi.** `tools/build-rlml.sh RLML_REPO` kopioi wasm-paketin ja STD:n tiedostot hakemistoon `vendor/rlml/`, ja `tools/build-sw.js` lisää ne välimuistiin.
- **Uusi kartta → Generoi:**
  - generaattorilista
  - nupit parametrien välien mukaan
  - uudelleengenerointi jokaisella säädöllä
  - skooppi paikallisille muuttujille.
- **Generoi atlas:**
  - `STD.WORLD` generoidaan koko atlaksen kokoisena, ja tulos jaetaan lehdiksi nykyisellä atlaskoodilla.
  - Alueet tulevat atlaksen tai lehtien `areas:`-riveiksi, ja nimet kielitiedostoon.
- **JS-generaattorit poistuvat.**
  - `generate` poistuu, kun `STD.BIOME.ISLANDS` kattaa sen piirteet. Testi vertaa piirteiden olemassaoloa.
  - `generateCave` korvataan STD:n luolalla.
- **Testit:** generointi Nodessa wasmilla ja atlaksen jako. UI-testi: nupin säätö muuttaa karttaa.
- **Korkeuskäyrät** (käyttäjän päätös 4.12.2026, RLML-generointi.md vaihe 5b):
  - Kartografi piirtää korkeuskäyrät ja rinnevarjostuksen kartan korkeuksista (`heights()` wasmin kautta).
  - Ne kytketään päälle ja pois näkymän valinnasta. Oletus on pois päältä.
  - Valinta muistetaan selaimen asetuksissa kuten muut näkymän valinnat, eikä se muuta karttaa eikä tyyliä.
  - Tulostus ja SVG-vienti piirtävät käyrät vain, kun valinta on päällä.
  - UI-testi: käyrät puuttuvat oletuksena ja näkyvät valinnan jälkeen.

### 5. Kartografi: datapohjainen piirto ja uusi pala (Kartografi)

**Tehty 3.12.2026.**
- **Sisäänrakennettu paperityyli** on tiedostossa `src/style-default.js`: merikartan sekä luolan ja laivan `tiles.glyphs paper` -rivit RLML-tekstinä.
  - Suunnitelman `.rlml.md`-tiedosto vaihtui JS-tiedostoon, koska `file://`-sivu ei voi ladata tiedostoja.
  - Rivit jäsennetään Kartografin omalla `parseStyle`-funktiolla.
- **Merikartan laji** (`kindOf`): pelin tai kartaston rivi, sitten oletusrivi, kummassakin ensin `with`-kohteet ja sitten tile. Nimiavaruus ohitetaan. Viimeisenä on vanha nimen osiin perustuva arvaus (`guessKind`), joka on piirtäjän oma valinta D 9.6:n mukaan.
- Luolan ja laivan `DEFAULTS` ja `ENTITY` tulevat oletusriveistä. Rivi ilman lajia antaa vain määreet.
- **Kaikki 17 vertailukarttaa** (esimerkit ja generoidut) tuottavat tavulleen saman SVG:n kuin ennen.
- **Biomien lajit:** suo, kaislikko, lumi, jää, tunturi, kivikko, laava ja tuhka. Niillä on symbolit, selitemerkit ja editorin värit.
- **Uusi pala -dialogi** (Kartan muokkaus): tile, merkki, laji sekä luolassa ja laivassa kuvio ja symboli, koriste, muokkaus ja merkin vaihto. Ytimessä `setPiece` ja `pieceOf`. Tyylin rivi kirjoitetaan vain, kun piirtotapa eroaa oletuksesta.
- **Testit:** lajin haku, uusi pala, luolan pala. Selaimessa (headless Firefox) palan lisäys ja muokkaus ilman sivuvirheitä.
- Projektitilassa tyylin rivi tallentuu projektiin vaiheesta 6 alkaen.

- **Tyyli datana.**
  - `typeOf` ja `tiles.js`:n `DEFAULTS` siirretään sisäänrakennetuksi paperityyliksi (`src/default-style.rlml.md`).
  - Piirtäjä lukee tyypin, täytön ja symbolin tyylistä, ja projektin tyylin rivi voittaa oletuksen.
- **Uusi pala -dialogi** (Kartan muokkaus -välilehti) kysyy:
  - tilen nimen (muunnelma ja indeksi sallittuja, D 7.1)
  - merkin, jonka ehdotus on ensimmäinen vapaa
  - piirtoluokan (vesi, maa, lattia, seinä, ovi, portaat)
  - täytön (ei, vaakaviivat, pisteet)
  - symbolin kuvastosta (vaihe 6) ja tiheyden
  - nimen selitteeseen.

  Dialogi kirjoittaa legendan rivin ja tyylin rivin, ja olemassa olevan palan voi avata samaan dialogiin.
- **Uudet piirtotyypit** biomeille: suo, kaislikko, lumi, jää, tunturi, laava, tuhka ja kivikko.
- **Testit:** nykyiset renderöintitestit tuottavat saman SVG:n datapohjaisella tyylillä. Uusi pala piirtyy ja tallentuu.

### 6. Kartografi: kuvasto (Kartografi)

**Tehty 4.12.2026** (merikartat).
- **`src/symbols.js`:**
  - SVG:n puhdistus (skriptit, `foreignObject`, `on*`-attribuutit, ulkoiset `href`- ja `url()`-viittaukset).
  - Kuvan koko ja kiinnityskohta.
  - Tyylin rivin kuvat ja määreet (`symbol`, `anchor`, `scale`, `density`) edestakaisin.
  - `sheet`, joka tekee `<symbol>`/`<use>`-parit ja `<image>`-elementit.
- **Piirtäjä:**
  - Legendin palan rivi, jonka `symbol` on kuvatiedosto, korvaa piirretyn symbolin ruuduittain tai alueen kokoisena.
  - Kraken on nyt funktio `krakenAt`.
  - `renderer.symbolSvg(laji)` vie 17 lajin symbolit kartan yksiköissä `data-rlml-*`-attribuutein.
  - Ilman kuvia kaikki vertailukartat piirtyvät tavulleen samoin.
- **Kuvasto-välilehti:** kortti jokaiselle symbolilliselle palalle (esikatselu, Vie SVG, Lataa kuva…, Palauta oletus, kohta, koko ja tiheys). Tallenna lataa kuvat, ja Avaa… ottaa ne takaisin nimen perusteella.
- **Poikkeamat suunnitelmasta:**
  - Kuvat ovat selaimen `localStorage`-muistissa, ja täysi muisti ilmoitetaan. Suunnitelmassa oli IndexedDB.
  - Kartaston vienti ei ole zip, vaan kuvat ovat omia tiedostojaan. Ne yhdistetään riveihin nimen perusteella, koska ladatuilla tiedostoilla ei ole kansiota.
  - Luolat ja laivat (käyttäjän pyyntö 4.12.2026):
    - `dungeon.js` korvaa palan symbolit kuvalla ruudussa, `at:`-kohteissa ja selitteessä.
    - `dungeon.symbolSvg` vie 26 symbolia: ovet, portaat, luukku, tikkaat, poistuma, soihtu, tykki, arkku, tynnyri, kuviot ja muut.
    - Pelin omat kohteet (kirjaimet) saavat kuvan ja selitteen rivin.
    - Rivillä säilyy Kartografin oma symboli (`symbol barrel kuvat/tynnyri.svg`), joten kuvan poisto palauttaa sen.
    - RLML:n lataus piti paperityylin rivejä tilen määrittelyinä (`tile UP is also a entity`). D 9.6:n mukaan paperirivi voi nimetä entiteetin, joten ne ohitetaan tilen nimistä.
  - Projektitila (käyttäjän pyyntö 4.12.2026): kuva tallentuu heti pelin kansioon `kuvat/` (`PUT /api/file`). Tyylin rivit tallentuvat rivitarkasti pelin paperityyliin Tallenna projektiin -painikkeella (`patchStyle`). Palvelimen `GET /api/paper` kertoo tyylin tiedoston, tai tiedoston, jonka peli lataisi (`style/paper.rlml` tai `paper.rlml`). Kartan avaus lukee tyylin rivit, kartan piirtotavan (`maps.theme paper`) ja kuvat.
  - RLML:n lataus hylkäsi D 9.6:n otsikot `maps.theme paper` ja `areas.labels paper`. Ne ovat nyt tunnettuja osioita, ja muulla esitystavalla ne ovat latausvirheitä D 9.6:n mukaisesti.
- **Testit:**
  - `tests/symbols.test.js`: puhdistus, vienti, paluu `<use>`-elementiksi, PNG ja alueen kokoinen kuva, kraken ja rivin määreet.
  - Selaimessa (headless Firefox): kraken omalla kuvalla, puhdistus tallennetussa kuvassa, esikatselu kuvan kanssa, ja jokainen välilehti näyttää vain oman paneelinsa.

- **Kuvasto-välilehti** näyttää symbolit: sisäänrakennetut ja ladatut, ankkuri, skaalaus ja vaihtoehdot.
- **Lataus.** Tiedostovalinta tai vedä ja pudota, SVG tai PNG.
  - SVG puhdistetaan: skriptit, `on*`-attribuutit ja ulkoiset viittaukset poistetaan.
  - PNG muunnetaan data-URI:ksi.
- **Vienti ja paluu.**
  - Sisäänrakennettu tai ladattu symboli viedään SVG-tiedostoksi `data-rlml-*`-attribuutein.
  - Muokattu tiedosto tuodaan takaisin samalle symbolille.
  - Palauta oletus poistaa korvauksen.
- **Tallennus.**
  - Projektitilassa (vaihe 9) kuvat ovat tiedostoja hakemistossa `kuvat/`, ja tyyli viittaa niihin.
  - Itsenäisessä PWA:ssa kuvat ovat IndexedDB:ssä, ja kartaston vienti on zip, jossa ovat RLML-tiedostot ja kuvat. Zip luetaan myös takaisin.
- **Piirto.** SVG-symboli upotetaan `<symbol>`/`<use>`-parina, ja PNG `<image>`-elementtinä. Tulostus ja PNG-vienti toimivat kuten nyt.
- **Testit:**
  - kraken korvattuna SVG:llä ja PNG:llä
  - vienti → tuonti on tunnistettavasti sama kuin oletus
  - haitallinen SVG puhdistuu.

### 7. Kartografi: kävele kartalla (Kartografi, RLML)

- **RLML:** `rlml-web` saa tilan, joka käynnistää pelin yhdestä kartasta:
  - Pelin runko luodaan muistissa: `game` ja `start KARTTA`, `include lib/std.rlml`, STD:n oletuspelaaja ja ascii-glyfit.
  - Aloituspaikka on `START`, tai jos sitä ei ole, ensimmäinen kuljettava ruutu.
- **Kartografi:** painike Kävele kartalla avaa pelin omaan näkymäänsä nykyisellä web-pelin koodilla (`main.js`, `worker.js`). Paluu tuo takaisin editoriin.
- **Testi:** Nodessa käynnistetty peli liikkuu kartalla, ja kartta ei muutu.

### 8a. `rlml mapeditor` ja tekstieditori (RLML)

**Tehty 3.12.2026.**
- `crates/rlml/src/mapeditor.rs`:
  - editorin valinta (`--editor` > `RLML_MAPEDITOR` > `kartografi`; `text` on `$VISUAL`, `$EDITOR` tai `vi`)
  - komennon jako sanoiksi kuten shell
  - karttaluettelo ilman KARTTA-argumenttia
  - tekstieditorin kierros: väliaikainen tiedosto, tarkistus koko pelin kanssa muistissa, kysymys `e`/`d`/`s` päätteessä, ja ilman päätettä hylkäys niin, että tiedosto säilyy
  - kirjoitus vain, jos tiedosto ei muuttunut editoinnin aikana.
- Generoitu kartta neuvoo generaattoriin. `kartografi` ja `kartografi-term` kertovat vaiheensa ja neuvovat `--editor text`.
- **Testit:** `crates/rlml/tests/mapeditor.rs` (editorina skripti: yksi rivi muuttuu, rikkinäinen kartta hylätään, muuttamaton ei kirjoita, nimi säilyy, oletus, tuntematon kartta) ja valinnan ja jaon yksikkötestit. Kokeiltu myös Kapteeni Aaltolalla (luettelo ja muuttamaton kartta).
- **Ohje:** `KEHITYSTYOKALUT.md`.

- **Alikomento:** `rlml mapeditor PROJEKTI [KARTTA] [--editor EDITORI]`. Editori valitaan K11:n mukaan. Editorit `kartografi` ja `kartografi-term` antavat siihen asti virheen, joka kertoo vaiheen ja neuvoo `--editor text`.
- **Tekstieditori** (K11):
  - Väliaikainen tiedosto tehdään käyttäjän väliaikaishakemistoon.
  - Editorikomento jaetaan sanoiksi kuten shell, ja tiedostonimi lisätään viimeiseksi.
  - Ilman KARTTA-argumenttia komento tulostaa projektin kartat numeroituina ja kysyy numeron.
- **Tallennus.**
  - `check` ajetaan projektille, jossa kartan lohko on korvattu, ja virheessä kysytään (muokkaa / hylkää / tallenna silti).
  - Lopuksi `patch_map` kirjoittaa tiedoston, jos se ei ole muuttunut editoinnin aikana. Muuten komento tallentaa muokatun lohkon väliaikaiseen tiedostoon ja kertoo sen polun.
- **Testit:**
  - Editorina testiskripti, joka muuttaa yhden ruudun: yksi rivi muuttuu.
  - Rikkova skripti: virhe ja hylkäys ei-interaktiivisesti.
  - Muuttamaton tiedosto ei kirjoita.
  - Valintajärjestys `--editor` > `RLML_MAPEDITOR` > oletus.

**Uusi kartta** (käyttäjän pyyntö 3.12.2026, tehdään ennen vaihetta 8b):

**Tehty 3.12.2026.**
- Ydin: `carto::new_map`, `carto::wall_and_floor` ja `carto::add_map` (lohko loppuun tyhjän rivin jälkeen, samat rivinvaihdot; nimi ei saa olla tiedostossa).
- CLI: `--new`, `--size` ja `--file`.
  - Tarkistetaan nimen muoto ja varaus sekä se, että peli lataa tiedoston. Tarkistus kokeilee pohjaa muistissa, ja uusi tiedosto näkyy jokerin `include`-riville.
  - Muuttamaton pohja tallennetaan, koska se pyydettiin.
- **Testit:**
  - Uusi tiedosto, lisäys olemassa olevan tiedoston loppuun, varattu nimi ja lataamaton tiedosto.
  - Kokeiltu Kapteeni Aaltolan kopiolla: pohja sai tilet `WALL` ja `PLANKS`, ja `rlml check` meni läpi.
- `rlml mapeditor PELI --new NIMI [--size LxK] [--file POLKU]` tekee pohjan ja avaa sen samalla kierroksella kuin muokkauksen.
- **Pohja:** otsikko `map NIMI size LxK`, seinän ympäröimä lattia ja legendi. Seinän ja lattian tilet otetaan pelin karttojen legendeistä: yleisin `#`- ja `.`-merkin tile, tai `WALL` ja `FLOOR`. Oletuskoko on 20×10.
- **Tiedosto:**
  - Oletus on `maps/nimi.rlml` pienillä kirjaimilla.
  - `--file` voi nimetä uuden tai olemassa olevan tiedoston. Olemassa olevaan tiedostoon lohko lisätään loppuun tyhjän rivin jälkeen.
  - Jos peli ei lataa tiedostoa (ei sopivaa `include`-riviä), mitään ei kirjoiteta, ja komento kertoo, mikä rivi puuttuu.
- **Tarkistus** koko pelin kanssa kuten muokkauksessa. Jo olemassa oleva nimi on virhe ennen editorin avaamista.
- **Ydin:** `carto::new_map` (pohja) ja `carto::add_map` (lohko tiedoston loppuun samanlaisin rivinvaihdoin), jotta Kartografin palvelin (8b) käyttää samoja.

### 8b. Kartografin palvelin (RLML)

**Tehty 3.12.2026.**
- `crates/rlml/src/server.rs`: oma pieni HTTP/1.1-palvelin ilman riippuvuuksia, yksi pyyntö kerrallaan ja `Connection: close`.
- **Suojaus:**
  - Tunnus on osoitteessa, ja sivu saa sen evästeenä (`HttpOnly`, `SameSite=Strict`).
  - `Host` tarkistetaan DNS-rebindingin varalta.
  - Polut rajataan, ja kirjoitus sallitaan vain `.rlml`-, `.md`-, `.svg`- ja `.png`-tiedostoihin.
- **Rajapinta:**
  - `project`, `map` (GET, PUT `If-Match`-tiivisteellä, POST uudelle kartalle), `template`, `file` (GET `ETag`-otsakkeella, PUT `If-Match`- tai `If-None-Match: *` -otsakkeella), `check` ja `gen` (501).
  - `dry=1` tarkistaa kirjoittamatta, ja `force=1` kirjoittaa virheistä huolimatta.
  - Kartan tarkistus käyttää samaa muistikerrosta kuin tekstieditori.
- **Ydin:** JSON-muunnokset siirrettiin `rlml-core::carto`on, ja `rlml-web` käyttää niitä.
- `--new` kuuluu tekstieditorille. Kartografi tekee uudet kartat sivullaan rajapinnan kautta.
- **Testit:** `crates/rlml/tests/server.rs` (tunnus ja eväste, vieras `Host`, kartan luku ja kirjoitus, vanhentunut tiiviste, rikkinäinen kartta, kuivaharjoitus, uusi kartta, varattu nimi, lataamaton tiedosto, tiedostojen rajaus ja kirjoitettavat lajit), polkujen, dekoodauksen ja tiivisteen yksikkötestit.
- Kokeiltu oikealla Kartografilla ja Kapteeni Aaltolalla: sivu ja `src/main.js` latautuvat, ja `/api/project` listaa kartat.
- **Ei vielä:** Kartografin sivu ei käytä rajapintaa. Se on vaihe 9.

- **Käynnistys:** `rlml mapeditor PROJEKTI [KARTTA] [--port N] [--app KANSIO]` oletuseditorilla `kartografi`.
- **Sovelluksen kansio** on `--app`, ympäristömuuttuja `RLML_KARTOGRAFI` tai `../kartografi`.
- **Palvelin:**
  - kuuntelee vain osoitetta 127.0.0.1
  - käynnistyksessä arvottu tunnus on osoitteessa ja jokaisessa pyynnössä
  - polut rajataan projektikansioon
  - kirjoitus sallitaan vain `.rlml`-, `.md`-, `.svg`- ja `.png`-tiedostoihin
  - komento avaa selaimen.
- **Rajapinta** on vaiheen 3 toiminnot HTTP:nä:

| Pyyntö | Tekee |
| --- | --- |
| `GET /api/project` | `project` |
| `GET /api/map?name=` | `map_text` |
| `PUT /api/map?name=` | `patch_map` ja kirjoitus, jos tiedosto ei ole muuttunut lukemisen jälkeen (`If-Match`) |
| `GET`/`PUT /api/file?path=` | kuvat ja tyylitiedostot |
| `POST /api/check` | `check` muutokset mukaan lukien |
| `GET /api/paper` | paperityylin tiedostot ja uuden tyylin paikka (vaihe 6) |
| `GET /api/generators` | generaattorit ja nupit (`generators_json`) |
| `GET /api/gen?name=&seed=&arg=N=V&show=` | `generate_json`, sama JSON kuin `rlml gen --json`; virhe 422 |

- **Testit:** väliaikainen projekti, polun pako (`../`), tunnukseton pyyntö ja vanhentunut `If-Match`.

### 9. Kartografi: projektitila (Kartografi)

**Tehty 3.12.2026** (palvelinversio).
- **`src/project.js`:**
  - `blockDoc` jäsentää kartan lohkon Kartografin kartastoksi. Kartta, jonka otsikossa on muita määreitä tai jonka piirros ei ole aidassa, avataan vain luettavaksi.
  - `patchBlock` muuttaa lohkon tekstistä vain sen, mikä muuttui: piirroksen rivit, otsikon koon sekä legendin ja alueiden rivit. Säilyneet legendin rivit pysyvät sellaisinaan.
  - Palvelimen rajapinnan asiakas.
- **Tiedosto-välilehden Projekti-osio:** kartat tiedostoittain, avaus (myös `#map=NIMI`), Tallenna projektiin (myös yläpalkissa ja `Ctrl+S`, piste tallentamattomista muutoksista), virheet, tallennus virheistä huolimatta ja uusi kartta.
- Projektin karttaa ei tallenneta selaimen kartastoon.
- **Testit:**
  - `tests/project.test.js`: yksikkötestit.
  - `RLML_BIN` ja `RLML_GAMES` ajavat saman oikeaa palvelinta vasten. Kaikki 13 esimerkkien ja Kapteeni Aaltolan karttaa ovat muokattavia, palaavat muuttumattomina, ja yhden ruudun muutos on yksi rivi.
  - Selaimessa (headless Firefox puppeteer-corella) avaus, tallennus (tiedostossa muuttui yksi rivi), uusi kartta ja ei sivuvirheitä.
- **Ei vielä:**
  - Varatie File System Access tarvitsee wasmin (vaihe 4).
  - Kielitiedoston rivit projektiin. Paperityylin rivit tehtiin vaiheessa 6.
  - Vanhojen esimerkkien muunnos.
  - Projektitilan testi `tests/ui`-kansioon: tällä koneella ei ole Puppeteerin Chromea.

- **`src/project.js`** tarjoaa toiminnot `list`, `readMap`, `writeMap`, `readFile`, `writeFile`, `check` ja `gen`. Toteutuksia on kaksi:
  - palvelin (vaihe 8b)
  - File System Access, jossa wasm hoitaa `patch_map`-, `check`- ja `gen`-kutsut.
- **Tiedosto-välilehti** näyttää projektin kartat tiedostoittain, ja kartan valinta avaa sen editoriin.
- **Tallennus.** Editori muokkaa kartan lohkoa, ja tallennus lähettää sen `patch_map`-kutsulle. Tyylin ja kielitiedoston rivit kulkevat samoin.
- **Tarkistus.** Tallennus ajaa ensin `check`-kutsun. Virheellistä karttaa ei tallenneta ilman vahvistusta.
- **Vanhat esimerkit** muunnetaan nykymuotoon. Vanhan muodon luku säilyy.
- **Testit:** UI-testi palvelinta vasten. Kapteeni Aaltolan laiturin muutos näkyy `git diff`issä yhtenä rivinä.

### 10. Termplate: `canvas` (Termplate)

- `termplate_core::canvas`:
  - `Canvas`-tila: siirtymä, kursori, sivellin, veto ja osumat
  - `Cells`-trait
  - vieritys, joka pitää kursorin näkyvissä marginaalin verran.
- **Panel-kenttä** `canvas` (malli edellä): hiiren veto, `paint`-näppäin, `then`-toiminto ja `paint`-tapahtuma koprosessille.
- **`adjust`** saa desimaaliaskeleen ja `on change` -toiminnon.
- **Testit:** testitilan veto, vieritys reunalla, sivellin 1–5 ja `examples/paint`, pieni piirto-ohjelma.
- **Julkaisu:** RLML:n lukko nostetaan tähän committiin vasta vaiheessa 11.

### 11. `rlml-app`: kartta-alue `canvas`in kautta (RLML)

- **`draw.rs`:n kartta-alue käyttää `Canvas`ia:**
  - siirtymä, rajaus ja hiiren osumat
  - kamera (M 7.1) laskee halutun siirtymän ja antaa sen `Canvas`ille
  - solut tulevat `Cells`-toteutuksesta, joka lukee näkymän, muistin ja glyfit.
- **Katselukursori** (`cursor.rs`) käyttää `Canvas`in kursoria.
- **Termplaten lukko** nostetaan samassa commitissa.
- **Testit:**
  - kaikki golden-transkriptit pysyvät tavulleen samoina
  - `rlml bench` ei hidastu (nyt noin 0,30 ms painallusta kohden)
  - Kapteeni Aaltolan playthrough-testit.

### 12. Terminaali-Kartografi (RLML)

- Editori `kartografi-term` (K11).

- **Rakenne.** Uusi crate `crates/rlml-carto`, joka riippuu `rlml-core`sta, `termplate-core`sta ja `termplate-term`istä.
  - `kartografi.termplate` upotetaan binääriin.
  - Rust-isäntä toteuttaa `Host`-traitin. Lausekkeet ovat muuttujaviittauksia ja isännän nimettyjä funktioita, eikä shelliä ajeta.
- **Näkymät:**
  - projektin kartat
  - editori (`canvas`, paletti legendistä, sivellin, kumoa)
  - generaattori: valinta, nupit `adjust`-säätiminä, siemen, skooppi `canvas`issa ja Generoi atlas.
- **Tallennus** käyttää vaiheen 3 `patch_map`- ja `check`-toimintoja suoraan.
- **Komento:** `rlml mapeditor --editor kartografi-term PROJEKTI [KARTTA]`.
- **Testit:** `termplate render` -askeltiedostot: avaa kartta, maalaa, tallenna, generoi ja säädä nuppia.

### 13. Toteutustesti

- **Kapteeni Aaltola tekstieditorilla:** `rlml mapeditor ~/repos/kapteeni-aaltola/roguelike DOCK --editor nano`: laiturin muutos näkyy `git diff`issä vain kartan rivillä.
- **Kapteeni Aaltola selaimessa:** `rlml mapeditor ~/repos/kapteeni-aaltola/roguelike` avataan, laiturille lisätään laatikko, ja `git diff` näyttää vain sen rivin. Playthrough-testit menevät läpi.
- **Kapteeni Aaltola terminaalissa:** sama muutos tehdään editorilla `kartografi-term`.
- **Biomiatlas:**
  - Kartografissa generoidaan 3×2-lehden `STD.WORLD`-atlas, jossa on suota, taigaa, tuhkaa ja saaristoa.
  - Atlas tallennetaan hakemistoon `esimerkit/maailma`, ja `rlml check` menee läpi.
  - Lehdillä voi kävellä yksi kerrallaan.
- **Itsenäinen PWA:**
  - Asennuksen jälkeen ilman verkkoa: generointi, kävely ja kuvaston kraken omana PNG:nä tulosteessa.
  - Kansio-oikeudella avattu projekti tallentuu.

## Arvio vaiheittain

Koko on suhteellinen: S on noin yhden aiemman vaiheen kokoinen (esim. ajastimien vaihe 1), M kaksi tai kolme kertaa sen kokoinen ja L sitä suurempi.

| Vaihe | Koko | Riippuu | Suurin riski | Mitä vaihe todistaa |
| --- | --- | --- | --- | --- |
| 0 Speksi | M | – | Termplaten ja RLML:n speksit voivat erkaantua | rajapinnat ennen koodia |
| 1 Lisäytimet | M | generointi 0–4 | `downhill` ja `quantile` kiintopisteessä tasapelitilanteissa | ytimien laajennettavuus |
| 2 Biomit | L | 1 | taiteellinen viritys vie aikaa, eikä mittari kerro, onko tulos kaunis | saumattomuus ja ilmastomalli |
| 3a Tiedostomuoto | M | – | kartan rivien rajaus (mihin kartta päättyy) monimutkaisissa tiedostoissa | Kartografi ei tarvitse koko RLML-jäsennintä |
| 3b Generointi | S | generointi 6 | wasm-paketin koko | sama tulos kaikkialla |
| 4 Kartografi: generointi | M | 2, 3b | rakennusvaihe Kartografiin, jossa sitä ei ole ollut | K1 |
| 5 Datapohjainen piirto | M | – | nykyisten SVG-tulosteiden on pysyttävä samoina | K6 |
| 6 Kuvasto | M | 5 | SVG:n puhdistus ja ankkurien yhtenäisyys eri lähteistä | K5 |
| 7 Kävele kartalla | S | 3 | aloituspaikka ja kulkukelpoisuus ilman pelin omaa dataa | K7 |
| 8a `mapeditor` ja tekstieditori | S | 3a | editorikomennon jakaminen ja terminaalin palautus eri editoreilla | K11 |
| 8b Palvelin | S | 3a, 8a | turvallisuus: polut, tunnus ja kirjoitusoikeus | K4 |
| 9 Projektitila | M | 8b (3a wasmina varatielle) | kaksi tallennustapaa samalla rajapinnalla | paikallinen editori |
| 10 Termplate `canvas` | M | 0 | rajapinnan on sovittava sekä RLML:lle että editorille | K9 |
| 11 `rlml-app` siirto | M | 10 | piirron pienet erot rikkovat golden-transkriptit | ei päällekkäisyyttä |
| 12 Terminaali-Kartografi | L | 3, 10 (11 suositeltava ensin) | Termplaten lausekkeet Rust-isännällä ja valikkojen kypsyys | K8 |
| 13 Toteutustesti | S | kaikki | – | koko ketju |

**Havainnot:**
- **Kolme erillistä ketjua.** Paikallinen editori (3a → 8a → 8b → 9), generointi (generointisuunnitelma → 1 → 2 → 3b → 4) ja terminaali (10 → 11 → 12) etenevät toisistaan riippumatta. Web-version omat vaiheet 5–7 voi tehdä minkä tahansa niistä rinnalla.
- **K10 poistaa suunnitelman suurimman riskin.** Alkuperäisessä versiossa Kartografin JS-jäsentimen olisi pitänyt oppia nykyinen RLML ja kirjoittaa tiedostoja tavulleen oikein. Kun ydin rajaa kartan rivit ja korvaa ne, JS käsittelee vain yhden kartan lohkon. Sama koodi palvelee palvelinta, wasmia ja terminaaliversiota.
- **Pisin riippuvuus on generointisuunnitelma.** Sen vaiheet 0–4 ovat yhdessä suurempia kuin mikään tämän suunnitelman vaihe. Biomeja ei voi aloittaa ennen niitä, mutta editorin, kuvaston ja `canvas`in voi.
- **Vaihe 2 on vaikein arvioida.** Saumattomuuden ja mittarit voi testata, kauneutta ei. Karttasyntetisaattorin parametrit ovat hyvä lähtökohta, ja Kartografin nupit (vaihe 4) helpottavat viritystä. Siksi vaiheesta 2 kannattaa tehdä ensin yksi biomi ja siirtymä läpi koko ketjun ennen muita.
- **Vaihe 11 on ainoa, joka koskee pelien toimintaa.** Golden-transkriptit ja Aaltolan testit vahtivat sitä. Jos ero syntyy, kartta-alue siirretään ensin vain hiiren osumien osalta.
- **Vaihe 12 on suurin uusi koodi.** Se on myös ensimmäinen Rust-isäntä Termplatelle. Jos Termplaten moottori tarvitsee isännältä enemmän kuin luku 16 kuvaa, se kirjataan Termplaten speksiin eikä kierretä RLML:n puolella.
- **Kartografin repossa ei ole CI:tä.** Vaiheiden 4–7 ja 9 testit ajetaan käsin (`npm test` ja `npm run test:ui`). CI kannattaa lisätä vaiheen 4 yhteydessä, kun wasm tulee mukaan.

**Suositeltu järjestys:**
1. **0 → 3a → 8a → 8b → 9:** paikallinen editori Kapteeni Aaltolalle on heti hyödyllinen eikä odota generointia. Tekstieditori (8a) on käytettävissä heti 3a:n jälkeen.
2. **5 → 6:** web-version kuvasto ja palat.
3. **Generointisuunnitelma 0–4 ja 6 → 1 → 2 (ensin yksi biomi) → 3b → 4 → 7:** generointi ja esittely.
4. **10 → 11 → 12:** terminaaliversio.
5. **13.**

## Avoimet kysymykset

1. **Kartografin upotus.** Toimiiko `rlml mapeditor` oletuseditorilla ilman Kartografin checkoutia (`include_dir`)? Suositus: ensin `--app`, ja upotus tehdään, kun muoto vakiintuu. Terminaaliversion Termplate-tiedosto upotetaan heti, koska se on RLML:n repossa.
2. **Lehti kerrallaan ajossa.** Generoidaanko `STD.WORLD` myöhemmin myös ajossa lehti kerrallaan atlassuunnitelman jälkeen? Siitä tehdään oma suunnitelma.

## Ei tässä suunnitelmassa

- **Valikoiden ja näppäinkontekstien yhdistäminen.** Valikkopino, `hide when` ja `disabled when`, `final`, `open X stack` sekä kontekstipino on nyt toteutettu sekä Termplateen että `rlml-app`iin (`menu.rs`, `input.rs`). Ne siirretään Termplate-coreen niin, että lausekkeet arvioidaan `Host`-traitin kautta, ja `rlml-app` ottaa ne käyttöön vähitellen. Tästä tehdään oma suunnitelma.
- Ajonaikainen atlaksen generointi lehti kerrallaan ja atlaksen kulku pelissä (RLML-atlas.md).
- Laivojen generaattori.
- Karttasyntetisaattorin oman maalauslohkon käyttöliittymä. Kartografissa maalaus on generaattorin koodia.

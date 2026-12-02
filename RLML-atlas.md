# Atlas ja liitetyt kartat – toteutusohje

Tämä on ohje Claude Codelle. Siinä kerrotaan, miten moottori saa atlaksen eli karttalehdistä koostuvan ison maailman (D 8.12, M 6.10), ja missä järjestyksessä. Speksi kuvaa atlaksen jo. Tämä ohje sovittaa sen nykyiseen koodiin (commit `3f444ce`) ja kokoaa päätettävät kohdat lukuun [Avoimet kysymykset](#avoimet-kysymykset).

Samalla mekanismilla tehdään **liitetyt kartat** (vaihe 3b): peli asettaa kaksi tavallista karttaa vierekkäin kesken pelin, esimerkiksi laivan kannen satamaan, kun laiva saapuu. Kamera vierii kartalta toiselle, ja kulku, näkö ja haut ylittävät liitoksen.

Atlas rakentuu usean aktiivisen kartan päälle ([RLML-aktiiviset-kartat](RLML-aktiiviset-kartat.md)). Sen vaiheet 0 ja 1 tuovat aktiivisten karttojen joukon, yhteisen herätysjonon, jäädytyksen joukkojen erotuksena ja lähialueen käsitteen, ja ne tehdään ensin.

## Tavoite

Pelaaja kulkee isossa maailmassa ilman siirtymäruutuja:
- Lehtiraja ei näy eikä tunnu: kamera näyttää naapurilehdet, ja haut, reitit, näkö, valo ja ääni ulottuvat rajan yli.
- Pelaajan lehti ja sen naapurit, enintään 3 × 3 lehteä, ovat aktiivisia. Naapurilehden hirviö, joka näkee pelaajan, jahtaa sitä rajan yli.
- Rajan ylitys siirtää lähialuetta: pois jäävät lehdet jäädytetään, ja uudet ladataan tai sulatetaan.
- Peli lataa ja tallentaa vain lehdet, joilla on käyty tai jotka ovat olleet lähialueessa.

Nykyiset pelit eivät muutu: niissä ei ole atlasta, ja tavallisten karttojen haut ja aistit toimivat kuten ennen.

## Päätökset

**Kartat pysyvät erillisinä, ja geometria lasketaan yhteisessä koordinaatistossa.** Atlaksen lehtiä ja liitettyjä karttoja ei leivota yhdeksi isoksi kartaksi (päätetty 2.12.2026).
- **Tila pysyy paikallisena.** Jokainen ruutu on `Pos { map, x, y }` oman karttansa koordinaateissa. Paikallisina pysyvät:
  - nimiöt, `at:`-rivit, alueet, johtimet ja muuttujat
  - muutettujen ruutujen lista, muisti ja entiteettien paikat
  - tallennus ja syöteloki
  - skriptien `label` ja `pos`
  - kartan nimi (`who.map == DECK`).
- **`Space` hoitaa geometrian.** Se on luettelo karttoja ja niiden siirtymiä, ja vain geometria käyttää sitä: etäisyys, haut, näkö, valo, ääni, kamera ja askel reunan yli. Haun tulos voi sisältää naapurikartan ruutuja, mutta jokainen niistä kantaa karttansa.
- **Liitoksen purku on luettelon muutos.** Mitään ei palauteta.
- **Miksi ei yhtä isoa karttaa.** Yhdistetty kartta tekisi geometriasta helppoa, mutta:
  - Kartan nimi katoaisi. `who.map`, `scope: map`, `transient` ja pelin omat karttaehdot rikkoutuisivat.
  - Irrotus vaatisi jokaisen tallennetun ruudun uudelleenkirjoituksen: komponenttien kentät, odottavien komentojen nimet, aikajanat, syötelokin rivit sekä checkpointit ja tallennukset.
  - Samannimiset nimiöt törmäisivät.
  - Karttojen kellot eroavat.
  - Liitoskohdassa seisovan entiteetin kartta olisi irrotuksessa epäselvä.
- **Nopeus välimuistista.** Leipomisen etu on nopeus, ja sen saa välimuistilla. `Space` kokoaa estotiedot (`sight_blockers`, tilejen liputukset) yhteiseen ruudukkoon kerran, kun liitos tai lähialue syntyy, ja uudelleen tiedon muuttuessa. Näkö ja reitti lasketaan silloin kuin yhdellä kartalla.
- **Rajoitus, joka kirjataan speksiin (vaihe 0).** Paikallisilla koordinaateilla laskeminen toimii vain kartan sisällä. Esimerkiksi `a.x - b.x` ei kerro etäisyyttä, kun `a` ja `b` ovat eri kartoilla. Liitoksen ja lehtirajan yli lasketaan `distance`-funktiolla, `adjacent`-funktiolla ja hauilla.

## Speksi (lähtökohta)

**D 8.12 (data):**
- **Otsikko:** `atlas NIMI sheet LxK grid SxR [fill TILE]`.
- **Lehdet:**
  - Lehtien nimet ovat muotoa `NIMI.<sarake><rivi>`, esimerkiksi `MAAILMA.B10`.
  - Lehti perii atlaksen legendin, muuttujat ja alueet.
  - Atlaksen alueet ovat atlaksen koordinaateissa.
  - Puuttuva lehti on `fill`-tileä.
- **Tarkistukset ja tekstit:**
  - Lataus varoittaa, jos säde on suurempi kuin lehden pienempi mitta.
  - Lehdelle `wrap` on virhe.
  - Tekstiavaimet: `<ATLAS>.NAME` ja `<ATLAS>.<ALUE>.NAME`.

**M 6.10 (ajo):**
- **Reunan ylitys:** naapurilehden vastaava ruutu, vinossa myös kulman yli. Ylitys on siirto toiminnon lopussa tapahtumineen `leave`, `depart` ja `arrive`. Esto tarkistetaan naapurilehdeltä.
- **Puuttuva lehti** luodaan `fill`-tilestä, kun se tulee ensimmäisen kerran lähialueeseen.
- **Lähialueen haut:**
  - `near`, `from`, `rect`, `line`, `ray`, `path`, `adjacent`, etäisyys, näkö, valo ja ääni lasketaan atlaksen koordinaateissa yhden lehtirajan yli.
  - `tiles()`, `at(HAKU)`, `label` ja `edge` koskevat kontekstin lehteä.
- **Aktiiviset lehdet:** pelaajan lähialue, moninpelissä jäsenten lähialueiden yhdiste.

**M 7.1 (esitys):** kamera näyttää lähialueen naapurilehdet kartta-alueen reunassa.

**M 6.9 (kiertävä kartta)** tarvitsee saman reunan yli jatkuvan geometrian yhdelle kartalle.

## Lähtötilanne (commit `3f444ce`)

- **Atlasta ei ole** lataajassa, mallissa eikä ajossa.
- **Kiertävää karttaa ei ole ajossa.** RogueScriptin `map`-määrittely jäsentää `wrap`-sanan (`rs/ast.rs`), mutta ajo ei käytä sitä, eikä piirretyn kartan otsikko lue sitä.
- **Ruutu.**
  - `Pos { map, x, y }`.
  - `Pos::distance` on Chebyshev-etäisyys, ja eri karttojen ruudut ovat äärettömän kaukana.
  - `Pos::step` laskee naapuriruudun ilman maailmaa, joten se ei tiedä reunoista.
- **Paikkafunktiot:**
  - `eval.rs`: `near`, `distance`, `adjacent`, `line`, `path`, `ray` ja `tiles`.
  - `senses.rs`: näkökenttä (`field_of_view`, `line_of_sight`), valo (`lit`, `light_reach_with`), reitti (`route`, `route_within`) ja kuuleminen (`listen`).
  - Kaikki käsittelevät yhtä karttaa: rajat ovat `MapState::inside`, ja estotiedot tulevat välimuistista `sight_blockers(map)`.
- **Ruutujoukko** `Area` on "yhden kartan ruudut lukujärjestyksessä".
- **Kamera** (`rlml-app/src/draw.rs`, `camera`) laskee yhden kartan suorakulmion, ja piirto käy läpi yhden kartan ruudut.
- **Kartan lataus** `World::load_map(nimi)` lataa piirretyn kartan. Generoidut kartat eivät ole tuettuja ajossa.

## Vaiheet

**Järjestys.** Liitetyt kartat eivät tarvitse atlaksen dataa, joten Kapteeni Aaltolan satama voi tulla ensin:
1. 0 → 2 → 3b → 4 → 5 → 6 → 6b (liitokset ja Aaltolan toteutustesti)
2. sen jälkeen 1 → 3 → 7 (atlas).

Vaiheiden 4–6 säännöt koskevat sekä atlaksen lehtiä että liitettyjä karttoja.

Jokaisen vaiheen jälkeen:
- `cargo test --workspace` on vihreä, ja `cargo fmt --all` on ajettu.
- Kapteeni Aaltolan testit ja golden-transkriptit eivät muutu.
- Vanhalla versiolla tehdyt tallennukset latautuvat.

Jokainen vaihe on oma haaransa ja commitinsa.

### 0. Edellytykset ja speksin tarkennukset

- **Aktiiviset kartat** ([RLML-aktiiviset-kartat](RLML-aktiiviset-kartat.md)), vaiheet 0 ja 1: aktiivisten karttojen joukko ja lähialue. Atlaksen lehdelle moottori antaa lähialueen itse, ja pelin `neighbors`-kysely laajentaa sitä samalla tavalla kuin tavallista karttaa.
- **Speksiin kirjattavat päätökset** (avoimet kysymykset alla):
  - monen lehden ruutujoukon järjestys
  - täyttölehden tallennus
  - kiertävän kartan paikka järjestyksessä
  - liitetyt kartat: kutsut `join`, `unjoin` ja `joined` (RS 6.4, M 9.3), liitos lähialueena (M 6.1.10) ja reunan ylitys liitoksen yli (M 6.7, M 6.10), kirjoitusasu avoimen kysymyksen mukaan
  - paikalliset koordinaatit (Päätökset): `x` ja `y` ovat oman kartan koordinaatteja, ja karttojen välillä lasketaan `distance`-funktiolla, `adjacent`-funktiolla ja hauilla (RS 6).

### 1. Data ja lataus

- **Malli.**
  - `atlas`-lohko jäsennetään: koko, ruudukko, `fill`, legendi, muuttujat ja alueet.
  - Lehtien nimet tunnistetaan ja niiden paikka ruudukossa lasketaan: sarakekirjaimet ja vähintään kaksinumeroinen rivi.
  - Lehti on tavallinen `map`-lohko, joka perii atlaksen legendin, muuttujat ja alueet kuten perivä kartta (D 8.10).
- **Tarkistukset:**
  - lehti ruudukon ulkopuolella ja sama lehti kahdesti
  - väärän kokoinen piirros ja `size`, joka eroaa atlaksen koosta
  - `wrap` lehdellä
  - atlaksen ja lehden samanniminen alue
  - atlas `game`-lohkon aloituskarttana
  - varoitus säteestä, joka on suurempi kuin lehden pienempi mitta (`sight`, `light`, `hearing`).
- **Ajo:**
  - `World::load_map` lataa lehden kuten kartan.
  - Täyttölehti luodaan `fill`-tilestä, ja sillä on atlaksen legendi, muuttujat ja alueet.
  - Atlaksen alue näkyy lehdellä lehteen osuvina ruutuina.
  - `travel(x, MAAILMA.B10, at: START)` toimii.
- **Tekstit:** `<ATLAS>.NAME` ja alueiden avaimet.
- **Testit:** lataus ja virheet, perintä, täyttölehti ja atlaksen alue lehdellä.

**Valmis, kun** atlaksen lehdet latautuvat ja niille voi siirtyä tavallisina karttoina ilman reunan ylitystä.

### 2. Geometrian kerros

Reunan yli jatkuvaa geometriaa tarvitsevat kiertävä kartta ja atlas. Se tehdään yhdeksi kerrokseksi, jota kaikki paikkafunktiot käyttävät.

- **`Space`** on lähialue yhden kartan näkökulmasta. Se on luettelo karttoja ja niiden siirtymiä yhteisessä koordinaatistossa sekä kiertävän kartan modulo.
  - `space.global(p: Pos) -> Option<(i32, i32)>` ja `space.local(x, y) -> Option<Pos>`.
  - Tavallisen kartan `Space` on kartta itse ilman siirtymää. Silloin tulokset ovat samat kuin nyt.
- **Kuka sen muodostaa:** `World::space(map)` muodostaa sen kontekstin kartasta (`env.map` tai entiteetin kartta) ja pitää sen välimuistissa mikroaskeleen ajan.
- **Paikkafunktiot laskevat `Space`-koordinaateissa:**
  - etäisyys (`World::distance` korvaa `Pos::distance`-kutsut ajossa)
  - `near`, `from`, `rect`, `line`, `ray`, `path` ja `adjacent`
  - näkökenttä, valo ja kuuleminen
  - `Pos + suunta` (`World::step` korvaa ajon `Pos::step`-kutsut).
- **Estotiedot.** `sight_blockers` ja muut välimuistit pysyvät kartoittain. `Space` kokoaa ne lähialueen kartoista yhteiseen ruudukkoon kerran, kun liitos tai lähialue syntyy, ja uudelleen tiedon muuttuessa (Päätökset).
- **Ruutujoukko** saa ruutuja usealta kartalta vaiheen 0 järjestyksessä.
- **Kiertävä kartta (M 6.9)** on tämän vaiheen ensimmäinen käyttäjä. Piirretyn kartan otsikko lukee `wrap`, ja `Space` laskee modulo kartan koko. Se on pieni ja testaa kerroksen ennen atlasta. Avoin kysymys: tehdäänkö se tässä vai erikseen.
- **Testit:**
  - Nykyisten pelien transkriptit ovat ennallaan. Tämä on vaiheen tärkein ehto, koska jokainen paikkafunktio vaihtuu.
  - Kiertävä kartta: etäisyys, `line`, `path` ja näkö reunan yli.
  - `rlml bench` Aaltolassa ei hidastu yli 5 %.

**Valmis, kun** tavallisten karttojen tulokset ovat bitilleen samat ja kiertävä kartta toimii M 6.9:n mukaan.

### 3. Atlaksen lähialue geometriassa

- **Lähialueen `Space`:**
  - Atlaksen lehdellä `Space` on lehti ja sen enintään kahdeksan naapuria. Siirtymät tulevat lehden paikasta ruudukossa ja lehden koosta.
  - Ruudukon ulkoreuna on tavallinen kartan reuna.
- **Rajan yli toimivat:**
  - Haut ja aistit ulottuvat yhden lehtirajan yli.
  - Lähialueen ulkopuolelle osuvat ruudut putoavat pois kuten kartan reunan yli.
- **Kontekstin lehteä koskevat:** `tiles()`, `at(HAKU)`, `label`, `edge` ja datan paikkahaku.
- **Lehtien lataus.**
  - Lähialueen lehdet ladataan, kun `Space` muodostetaan: piirretty lehti piirroksesta ja puuttuva `fill`-tilestä, `created`-tapahtumineen.
  - Lataus tehdään vain aktiivisille kartoille (vaihe 5), ei jokaisen haun yhteydessä.
- **Testit** pienellä 3 × 3 -atlaksella:
  - näkö ja valo rajan yli
  - `path` rajan yli
  - `near` naapurilehdeltä
  - ääni kuuluu rajan yli
  - kahden lehtirajan päässä oleva ruutu ei ole lähialueessa.

### 3b. Liitetyt kartat

Peli liittää kaksi karttaa vierekkäin ja purkaa liitoksen. Liitos on pelin tilaa, ja se tallentuu.

**Kutsut** (RS 6.4 ja M 9.3 saavat ne vaiheessa 0):
- `join(A, at: NIMIÖ_A, to: B, at: NIMIÖ_B)` asettaa kartan `A` niin, että sen nimiö `NIMIÖ_A` osuu kartan `B` nimiöön `NIMIÖ_B`. Nimiöiden on oltava yhden ruudun nimiöitä, ja ne määräävät siirtymän.
- `unjoin(A, B)` purkaa liitoksen.
- `joined(A) -> list name` kertoo kartat, joihin `A` on liitetty.

**Geometria.**
- `Space` kokoaa kartan ja siihen liitetyt kartat siirtymineen samalla tavalla kuin atlaksen naapurilehdet.
- Laajennus on yksi askel kuten lähialueessa: liitetyn kartan oma liitos ei tule mukaan.
- Karttojen ruudut eivät saa mennä päällekkäin. Päällekkäinen liitos on käyttöhetken virhe, joka kertoo ensimmäisen yhteisen ruudun. Kartan ulkopuolinen `none`-ruutu ei ole päällekkäinen.

**Aktiivisuus.** Liitetyt kartat kuuluvat toistensa lähialueeseen (RLML-aktiiviset-kartat). Pelin `neighbors`-kysely tarvitaan enää kartoille, jotka eivät ole liitettyjä mutta joiden pitää olla aktiivisia, kuten Aaltolan ruuman.

**Kiertävä kartta ja atlaksen lehti.** Ensimmäisessä versiossa kumpaakaan ei voi liittää. Avoin kysymys alla.

**Testit:**
- liitos, purku ja tallennus
- näkö, `path` ja `near` liitoksen yli
- päällekkäisen liitoksen virhe
- yhden askeleen laajennus.

### 4. Reunan ylitys

- **Ylitys.** `move` ja reitin askel naapurilehden ruutuun on siirto toiminnon lopussa.
  - Mekaniikka on sama kuin `travel`-kutsussa (`World::end_action`): herätys muunnetaan kohdekartan kelloon, ja tapahtumat ovat `leave`, `depart` ja `arrive`.
  - Saapumisruutu on naapurilehden vastaava ruutu, ei nimiö.
- **Esto.** Liikekomento kysyy eston naapurilehdeltä kuten lehden sisällä, ja törmäys lähettää `STD.BUMP`. Ylitys estyy, jos `fill` estää liikkeen tai puuttuu.
- **Vinoliike** kulman yli vie vinossa olevalle lehdelle.
- **Vakiokirjasto.** `STD.MOVE` ja `STD.STEP` toimivat sellaisinaan, koska `actor.at + dir` antaa vaiheen 2 jälkeen naapurilehden ruudun. Testit varmistavat tämän.
- **Moninpeli.** Jäsenet voivat olla eri lehdillä. Hihnan suorakulmio lasketaan `Space`-koordinaateissa.
- **Testit:**
  - ylitys neljään suuntaan ja kulman yli
  - esto naapurilehdeltä
  - ruudukon ulkoreuna
  - tapahtumat ja herätyksen säilyminen
  - tallennus ja toisto.

### 5. Aktiivinen lähialue

- Aktiivisten karttojen joukko (RLML-aktiiviset-kartat, vaihe 1) saa atlaksen lehdille moottorin lähialueen: jäsenen lehti ja sen naapurit. Pelin `neighbors`-kysely laajentaa sitä kuten muitakin karttoja.
- Rajan ylitys siirtää lähialuetta:
  - Pois jäävät lehdet jäädytetään mikroaskeleen lopussa.
  - Uudet lehdet ladataan tai sulatetaan.
  - Kartan kello jatkaa siitä, mihin se jäi, ja uusi lehti aloittaa hetkestä `game.time`.
- **Testit:**
  - naapurilehden hirviö jahtaa pelaajaa rajan yli
  - kaukainen lehti jäädytetään ja sulatetaan kello jatkuen
  - kahden jäsenen lähialueiden yhdiste.

### 6. Esitys

- **Kamera ja piirto:**
  - Kamera laskee suorakulmion `Space`-koordinaateissa.
  - Piirto hakee jokaisen ruudun omalta lehdeltään.
  - Kartta-alueen reunassa näkyvät naapurilehdet.
- **Muisti, sumu ja hover.**
  - Muisti on lehtikohtainen.
  - Yhteinen näkökenttä on lähialueen ruutuja, joten sumu, hover, `look` ja klikkausmatka toimivat rajan yli.
- **Kamera jäsenten mukana.** Kameran ryhmäsuorakulmio ja `follow(camera, e)` toimivat lehtien yli.
- **Inspector:**
  - `atlas`-juuri näyttää ladatut ja aktiiviset lehdet.
  - `map.NIMI` toimii lehdille.
- **Testit:** sovellustesti kamerasta lehtirajalla ja klikkausmatkasta rajan yli.

### 6b. Toteutustesti: Kapteeni Aaltolan satama

- **Liitos.** Kun laiva saapuu satamaan (`ARRIVE`), peli kutsuu `join(DECK, at: GANGWAY, to: SATAMA, at: PIER)`, ja lähtiessä (`USE_HELM`) `unjoin`.
- **Kartat sovitetaan.** Laiturin yläreunan laivan kylki (`SHIP_SIDE`-rivi) ja laskusillan pää (`EXIT_SHIP`) poistuvat, koska kansi piirtyy niiden paikalle. Kannen laskusilta (`PORT_GANGWAY`) vie suoraan laiturille. Molempiin satamiin tulee laiturin nimiö `PIER`.
- **Kulku.** Kapteeni kävelee laskusiltaa pitkin laiturille ilman siirtymäruutua. Kamera vierii, ja laituri ja kansi näkyvät yhtä aikaa.
- **Kantajat** kulkevat reitinhaun mukaan liitoksen yli. Kysely `EXIT_TOWARD` tarvitaan enää ruuman ja kannen välillä.
- **`WORKSITE`** supistuu ruumaan ja tähystyskoriin, koska kansi ja satama ovat jo toistensa lähialueessa.
- **Valmis, kun** Aaltolan läpipeluut menevät läpi, ja laiturin kantajat näkyvät kannelta.

### 7. Toteutustesti

- **Pieni avoimen maailman esimerkki** `esimerkit/atlas`:
  - 4 × 3 lehteä, joista osa on piirretty ja osa `fill`-merestä
  - saari, joka ulottuu usealle lehdelle (atlaksen alue)
  - hirviöitä, jotka jahtaavat rajan yli
  - valonlähteitä lehtirajalla.
- **Mittaus:** `rlml bench` tavalliseen karttaan verrattuna.
- **Löydökset** raportoidaan kuten aiemmissa testeissä, ja päätökset viedään speksiin.

## Avoimet kysymykset

- **Monen lehden ruutujoukon järjestys.** Suositus: lukujärjestys atlaksen koordinaateissa (rivi, sitten sarake), joten `first` ja `for` kulkevat maailman järjestyksessä eivätkä lehti kerrallaan.
- **Täyttölehden tallennus.** Suositus: muuttamaton täyttölehti tallennetaan pelkkänä merkintänä, ja sen ruudut luodaan latauksessa uudelleen. Muutetut ruudut tallentuvat muutettujen ruutujen listaan (M 5.7), joka on jo olemassa.
- **Kiertävä kartta.** Suositus: vaiheessa 2 geometrian kerroksen ensimmäisenä käyttäjänä, koska se on pieni ja varmistaa kerroksen ennen atlasta.
- **Kulu.** Yhdeksän aktiivista lehteä herättää niiden toimijat. Jos mittaus näyttää ongelman, harkitaan kaukaisten lehtien harvempaa `turn`-tapahtumaa. Ei kuitenkaan ennen mittausta, koska se muuttaisi speksiä.
- **Liitoksen kirjoitusasu.** Suositus: `join(A, at:, to: B, at:)` kahdella yksiruutuisella nimiöllä, koska nimiöt ovat jo piirroksessa ja siirtymä seuraa niistä. Vaihtoehto on siirtymä lukuina (`join(A, to: B, dx: 0, dy: -12)`), joka on lyhyempi mutta rikkoutuu, kun piirros muuttuu.
- **Liitos vai atlas.** Liitos on ajonaikainen ja vapaa, atlas datassa ja ruudukossa. Suositus: molemmat käyttävät samaa `Space`-kerrosta, mutta ne pidetään erillisinä käsitteinä speksissä.
- **Liitos kiertävään karttaan tai atlaksen lehteen.** Suositus: ei ensimmäisessä versiossa.
- **Lehtirajan yli kulkeva taustakohtaus.** `scope: map` ja aikajanan `pan` lehtirajalla. Suositus: `scope: map` koskee lehteä, ja `pan` käyttää `Space`-koordinaatteja.

## Ei tässä suunnitelmassa

- Generoidut lehdet. Generaattorit eivät ole tuettuja ajossa (M 6.5).
- Kiertävä atlas, jossa maailman reunat liittyvät toisiinsa.
- Jaettu ruutu ja istuinkohtaiset kamerat.
- Web-version optimoinnit isolle maailmalle.

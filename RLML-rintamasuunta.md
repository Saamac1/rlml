# Rintamasuunta ja ensimmäisen persoonan näkymä – suunnitelma

Tämä on ohje Claude Codelle. Siinä kerrotaan, miten olennot saavat rintamasuunnan, jota kääntyminen ja askel muuttavat, ja miten moottori piirtää pelin Dungeon Masterin kaltaisena ensimmäisen persoonan näkymänä. Pohjana on nykyinen koodi (commit `ed32782`).

## Tavoite

1. **Kapteeni Aaltolan FPS-versio.** Kapteeni Aaltolan seikkailusta tehdään ensimmäisen persoonan versio RLML-moottorille. C + SDL -peli on jo sellainen: askel eteen ja taakse, sivuaskel, käännös ja 56 × 40 merkin raycast-näkymä PETSCII-tekstuureilla (`kapteeni-aaltola/src/game/view.*`). RLML-versio on nyt ylhäältä kuvattu (`kapteeni-aaltola/roguelike`).
2. **Pelin logiikka on puhdasta RLML:ää.** Peli ei tarvitse omaa Rust- tai C-koodia. Rintamasuunta on pelin tilaa ja vakiokirjaston sääntöjä. Näkymä on moottorin esitystä, jonka peli kuvaa tyylitiedostossa samoin kuin ASCII-merkit ja paperikartan.
3. **Sama peli, kaksi näkymää.** Ylhäältä kuvattu ja ensimmäisen persoonan versio käyttävät samaa `logic/`-kansiota. Ne eroavat asettelun, tyylin ja näppäinten osalta, ja asettelu voi näyttää molemmat rinnakkain kuten C-pelin automaattinen kartta.
4. **Dungeon Master -tyyppiset pelit yleensä.** Rintamasuunta ei ole Aaltolan erikoisuus: se palvelee myös selkään hiipimistä, kilpeä, suunnattua näkökenttää ja sprittejä, jotka näyttävät, mihin olento katsoo.

## Päätökset

Käyttäjän päätös 7.12.2026:
- Rintamasuunnasta tehdään oma suunnitelma, eikä huoneen reunan ulospäin-ehto nojaa siihen. Reunat ovat vakiokirjaston `EDGE_STEP`, joka lukee askeleen suunnan (STD 5).
- **Tavallinen askel kääntää.** Kun olento astuu absoluuttiseen suuntaan (`MOVE.NORTH`, tekoälyn `APPROACH`), se kääntyy kulkusuuntaan.
- Ensimmäinen toteutustesti on Kapteeni Aaltolan FPS-versio, ja sen logiikka on puhdasta RLML:ää.

## Lähtötilanne

- **Moottorin komponentti `facing`** (kenttä `dir`, ei `none`; M 3.4, D 5.3) on olemassa. Se antaa suhteellisille suunnille vertailukohdan paikkahaussa (`from(a, 2, front)`, RS 6.1, D 8.8).
- **Tyyppi `side`** (`front`, `frontright`, `right`, …, `frontleft`) on kielessä (RS 2.6), ja `-front` on `back` (RS 5.3). Moottorissa on muunnos `Side::turn(facing) -> Dir` (`rt/value.rs`).
- **Mikään ei päivitä `facing`-komponenttia.** `STD.MOVE`, `STEP` ja tekoälyn liikkeet käyttävät absoluuttisia suuntia, eikä komento voi saada suhteellista suuntaa `dir`-parametriinsa.
- **Näkökentällä on suunta ja kaari** (`sight arc 90 dir south`, D 5.3), mutta suunta on kiinteä eikä seuraa rintamasuuntaa.
- **Esitystavat** ovat ASCII, kuva-arkki ja paperikartta (D 9). Kuvatiedostoja (`.png`, `.svg`) luetaan jo paperikartan symboleissa (D 9.6).

## Ehdotettu malli

### Rintamasuunta on tilaa

- Olennolla on rintamasuunta, jos sillä on komponentti `facing`. Ilman sitä mikään tämän suunnitelman sääntö ei koske olentoa, joten nykyiset pelit ja golden-transkriptit eivät muutu.
- Suunta on yksi kahdeksasta. Kääntö etenee olennon suuntajoukon mukaan: `movement dirs 4` kääntää 90° kerrallaan, muuten 45°.

### Suhteellinen suunta komennolle (moottori)

- **`dir`-parametri hyväksyy `side`-arvon.** Kun komentoa kutsutaan suhteellisella suunnalla (`MOVE(front)`), moottori muuntaa sen absoluuttiseksi toimijan rintamasuunnasta kutsuhetkellä. Näin sidonta `command GO.FRONT = GO(front)` toimii ilman uutta syntaksia, ja komennon runko näkee aina absoluuttisen suunnan.
- Toimija ilman `facing`-komponenttia ja suhteellinen suunta on käyttöhetken virhe. Lataus varoittaa, jos sidonta antaa suhteellisen suunnan pelissä, jossa yhdelläkään entiteetillä ei ole `facing`-komponenttia.
- **Funktio `toward(e: entity, s: side) -> dir`** tekee saman muunnoksen logiikassa, esimerkiksi `actor.at + toward(actor, left)`.
- **Syöteloki** kirjaa muunnetun absoluuttisen suunnan. Toisto ei silloin riipu siitä, missä järjestyksessä muunnos ja kääntö tapahtuvat.

### Kääntyminen ja askel (vakiokirjasto)

- **Ydin `FACE(who: entity, d: dir)`** asettaa rintamasuunnan, jos olennolla on `facing`, ja lähettää tapahtuman `TURNED(who, from, to)`, kun suunta muuttuu.
- **`STEP(to: pos, turn: bool = true)`** kääntää askeltajan askeleen suuntaan ennen askelta. Näin `MOVE.NORTH`, `APPROACH`, `FLEE` ja `WANDER` kääntävät kulkijan, ja lohikäärmeen tai luurangon sprite näyttää sen suunnan. Kääntö tehdään myös, kun askel törmää seinään tai olentoon, joten törmääjä katsoo kohdetta.
- **Suhteelliset askeleet eivät käännä:** `GO(dir)` on `STEP(actor.at + dir, turn: false)`. Sidonnat `GO.FRONT`, `GO.BACK`, `GO.LEFT` ja `GO.RIGHT` ovat Dungeon Masterin askel eteen, taakse ja sivuille.
- **Kääntökomennot** `TURN.LEFT`, `TURN.RIGHT` ja `TURN.BACK` kääntävät suuntajoukon askeleen verran tai puolikierroksen.
- **Kosketus edessä.** `FRONT(who) -> pos` on ruutu rintamasuunnassa. Pelin oma "käytä"-komento (Aaltolan KÄYTÄ) kohdistuu siihen.

### Näkökenttä

- **`sight` ilman `dir`-kenttää seuraa rintamasuuntaa,** kun olennolla on `facing`. Kiinteä `dir` pysyy kiinteänä. Vartija, jolla on `sight arc 90`, näkee siis eteensä, ja selän takaa voi hiipiä.
- Pelaajan näkökenttä päivittää muistin kuten ennen (M 7.2). FPS-pelin pelaaja voi pitää kaaren 360°, jolloin automaattinen kartta täyttyy ympäriltä, tai 90°, jolloin kartalle tulee vain se, mitä näkymä näytti, kuten C-pelissä.

### Ensimmäisen persoonan näkymä (moottori ja esitys)

- **Asettelun alue `view`** (`- v view size 56x40`, D 11.1) piirtää pelin pelaajan ruudusta rintamasuunnan mukaan. Kartta-alue (`map`) voi olla samassa asettelussa automaattisena karttana.
- **Raycast ruudukossa** kuten C-pelissä: seinät, matalat laatikot (kaide), lattiat, katot, taivas ja meri. Ruutu on seinä, kun sen esto sisältää `sight`-arvon (sama sääntö kuin näköyhteydessä, M 7.2). Entiteetit piirretään sprittinä ruutunsa keskelle etäisyysjärjestyksessä.
- **Solut, ei pikseleitä.** Näkymä on merkkiruudukko kuten muukin esitys: jokainen solu on merkki ja kaksi väriä. Tekstuurit ovat merkkipiirroksia, joten näkymä toimii sellaisenaan päätteessä ja webissä, ja PETSCII-ilme säilyy. Webin myöhempi pikselitila on mahdollinen mutta ei tässä suunnitelmassa.
- **Ulkoasu on tyylitiedostossa:** uusi esitystapa `tiles.view` (D 9.7). Rivi kertoo tilen lajin (`wall`, `floor`, `ceiling`, `box KORKEUS`, `sky`, `sea`) ja tekstuurin, entiteetin rivi spriten. Haku on sama kuin muissa esitystavoissa (tile, välirivit, perusnimi, `default`), ja entiteetin spriten haku voi käyttää katsojaan nähden suhteellista suuntaa (`GLYPH.CREW.back`).
- **Valaistus** muuttaa vain sävyjä: valaistu ruutu, `light`-lähteet ja etäisyys tummentavat tekstuurin värejä (M 7.2:n valaistu ruutu).
- **Liike näkymässä.** `smooth` liu'uttaa askeleen ja käännöksen välikehysten aikana. Tahtipelissä (RLML-tahti) liike näytetään aikataulussa.
- **Esitys ei vaikuta pelin kulkuun:** näkymä lasketaan tilasta, eikä mikään säännöistä riipu siitä.

## Vaiheet

Jokaisen vaiheen jälkeen `cargo test --workspace` on vihreä ja `cargo fmt --all` ajettu, ja golden-transkriptit pysyvät ennallaan, koska nykyisissä peleissä millään ei ole `facing`-komponenttia.

### 0. Speksi

- M 3.4 ja D 5.3: rintamasuunnan merkitys, kääntöaskel suuntajoukon mukaan.
- M 9.3 ja RS 7.1: `side` `dir`-parametrissa ja funktio `toward`. M 4.4: lokin muunnettu suunta. M 2.5: tarkistukset.
- M 7.2 ja D 5.3: näkökenttä seuraa rintamasuuntaa.
- STD 3, 4 ja 5: `FACE`, `TURNED`, `STEP`-komennon `turn`, `GO`, `TURN.*` ja `FRONT`.
- D 9.7, D 11.1 ja M 7.1–7.2: `view`-alue ja esitystapa `tiles.view`.
- Muutoslokit ja avoimien kysymysten ratkaisut.

### 1. Rintamasuunta ytimessä

- `side`-argumentin muunnos komennon kutsussa, `toward`, lokin rivi ja tarkistukset.
- Näkökenttä seuraa rintamasuuntaa.
- **Testit:** muunnos ja virhe ilman `facing`-komponenttia, toisto lokista, vartijan kaari kääntyy.

### 2. Vakiokirjasto

- `FACE`, `TURNED`, `STEP(…, turn:)`, `GO.*`, `TURN.*` ja `FRONT`. Tekoälyn askeleet kääntävät.
- **Testit:** askel kääntää, sivuaskel ei käännä, törmäys kääntää, olento ilman `facing`-komponenttia ei muutu, Dungeon Master -kierros (eteen, käännös, sivuaskel) pienellä kartalla.

### 3. Näkymän laskenta

- Raycast `rlml-app`-kerroksessa käyttöliittymästä riippumatta: solupuskuri (merkki, edusta, tausta) tilasta, pelaajan ruudusta ja rintamasuunnasta.
- Tyylin `tiles.view` jäsennys ja tarkistukset, tekstuurit ja spritet.
- **Testit:** golden-kuvat solupuskurina (seinä edessä, käytävän haara, sprite etäisyyksillä, kaide, valaistus).

### 4. Pääte ja web

- `view`-alue päätteessä ja webissä, `smooth`-liike.
- **Valmis, kun** pieni testikartta pyörii molemmissa samalla tavalla.

### 5. Toteutustesti: Kapteeni Aaltola FPS

- Aaltolan repossa: `facing` sankarille ja miehistölle, FPS-asettelu (näkymä, automaattinen kartta ja loki), näppäimet kuten C-pelissä (W/S eteen ja taakse, A/D sivuaskel, Q/E käännös, välilyönti käytä) ja tyyli `tiles.view` PETSCII-tekstuureineen.
- `logic/` muuttuu vain, jos rintamasuunta vaatii sitä, esimerkiksi kun KÄYTÄ kohdistuu ruutuun `FRONT(actor)`. Jokainen muutos kirjataan löydöksenä.
- Raportti kuten aiemmissa toteutustesteissä: mikä toimi sellaisenaan, mikä vaati kiertotien ja mitä puuttuu.

## Ratkaistut kysymykset

Käyttäjän päätös 7.12.2026: kaikki ratkaistiin Clauden ehdotusten mukaan, eli kunkin kohdan ensimmäinen vaihtoehto. Avoimia kysymyksiä ei ole.

1. **Kääntymisen hinta.** `TURN.*` on maksuton (`cost 0`), kuten katse, vai maksaa askeleen verran? Ehdotus: maksuton. Vuoropohjaisessa pelissä maailma ei etene käännöksen aikana, joten ilmainen kääntö ei anna etua, ja tahtipelissä tahti rajaa käännökset.
2. **Kääntääkö epäonnistunut askel?** Ehdotus: kyllä, jotta seinään tai olentoon törmännyt katsoo kohdetta ja "käytä" osuu siihen. Epäonnistunut pelaajan komento ei vie aikaa, joten kääntö on silloin ilmainen kuten kohdassa 1.
3. **Tekstuurien muoto.** Ehdotus: moottori lukee Playscii-tiedostot (`.psci`) suoraan, kuten paperikartta lukee kuvat, koska Aaltolan grafiikat ovat jo Playsciissä. Pienet tekstuurit voi kirjoittaa myös RLML-piirroksena väriselitteineen. Vaihtoehto on muunnostyökalu, joka kirjoittaa `.psci`-tiedostoista RLML:ää.
4. **Neljä vai kahdeksan suuntaa näkymässä.** Ehdotus: näkymä käyttää olennon suuntajoukkoa, joten Aaltola (`movement dirs 4`) kääntyy 90°, ja muut pelit saavat myös vinot katseet.
5. **Hiiri näkymässä.** Ehdotus: ei tässä suunnitelmassa. Myöhemmin klikkaus spriteen tai seinään voisi avata verbivalikon (M 8.1).
6. **Viivamallit, äänet ja C-pelin muut tehosteet** (olkihimmelit, taustaäänet, puhe). Ehdotus: eivät kuulu tähän suunnitelmaan, ja toteutustesti kirjaa ne puutteina.

## Ei tässä suunnitelmassa

- Vapaa kulma ja liike ruudun sisällä. Näkymä on ruudukossa kuten Dungeon Masterissa ja C-pelissä.
- Korkeuserot näkymässä (D 7.5:n `height`), portaat ja kuilut. Ne tehdään omana vaiheenaan, kun perusnäkymä toimii.
- Webin pikselitila, jossa tekstuurit olisivat kuvia eivätkä merkkejä.

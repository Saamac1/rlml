# Adventure-toteutustesti – suunnitelma

Tämä on ohje Claude Codelle. Siinä kerrotaan, miten tehdään Atari 2600:n Adventuren (1980) kaltainen peli päätteeseen tahtitilan ensimmäiseksi testiksi, ja missä järjestyksessä. Pohjana on nykyinen koodi (commit `a56901b`) ja tahdin suunnitelma ([RLML-tahti](RLML-tahti.md)).

Testi mukailee alkuperäisen mekaniikkaa: huoneet, linnat ja avaimet, lohikäärmeet, miekka, lepakko, magneetti, silta ja malja. Huoneet, nimet ja tekstit ovat omia.

## Tavoite

- **Tahdin ensimmäinen peli.** Adventure on reaaliaikainen mutta yksinkertainen: ei painovoimaa, ei kaivamista eikä taistelulukuja.
- **Nykyinen speksi koetukselle.** Testi käyttää lähes pelkkiä olemassa olevia osia: useita aktiivisia karttoja ja `neighbors`-kyselyä (M 6.1.10), siirtymää nimiöiden kautta (`travel … align: true`, M 6.7), pimeää näkökenttää (`sight dark`, M 7.2), kokoelmia (M 3.3), aikajanoja (RS 9) ja `final`-valikkoa (D 11.2).
- **Löydökset.** Testi tuottaa raportin kuten Ultima 1-, Rogue- ja robotfindskitten-testit. Odotetut löydökset ovat luvussa [Mitä testi mittaa](#mitä-testi-mittaa).

Testi ei kata moninpeliä, painovoimaa eikä atlasta. Lode Runner kattaa myöhemmin painovoiman ja kahden pelaajan tahdin.

## Ratkaisut

### Maailma: huone on kartta

- **Jokainen huone on oma karttansa,** koko 40 × 12 (`map ROOM.GOLD_HALL size 40x12`). Huoneen nimi säilyy, joten `who.map`, `scope: map` ja huonekohtaiset ehdot toimivat.
- **Koko maailma on aktiivinen.** `game`-lohkon `neighbors` palauttaa kaikki huoneet, joten lepakko ja lohikäärmeet elävät myös huoneissa, joissa pelaaja ei ole:

  ```roguescript
  query WORLD(m: name) -> list name:
      return game.WORLD.rooms
  ```

  Maailmassa on noin 30 huonetta. Jos se on liian raskas, lähialue rajataan pelaajan huoneeseen ja niihin, joissa lepakko tai jahtaava lohikäärme on (löydös).
- **Kamera.** Kartta-alue on huoneen kokoinen (`- m map size 40x12`), joten koko huone näkyy, eikä huonekameraa tarvita.
- **Reunat ovat nimiöitä.** Huoneen reunojen aukot ovat nimiöryhmiä `N`, `S`, `E` ja `W`, ja naapurit ovat kartan muuttujissa:

  ```
  vars:
  - N ROOM.GOLD_CASTLE
  - E ROOM.CORRIDOR.EAST
  - W ROOM.CORRIDOR.WEST
  ```

  Vakiokirjaston `EDGE_STEP` (STD 5) siirtää kenet tahansa, myös lohikäärmeen ja lepakon, joka astuu reunaruutuun ulospäin: `travel(who, map.W, at: E, align: true)`. Käsittelijä tehtiin vaiheessa 1 pelin omana ja siirrettiin vakiokirjastoon käyttäjän päätöksellä 7.12.2026. Epäloogiset yhteydet (labyrintit, Atarin kiertävät reunat) ovat vain eri nimiä muuttujissa. Saapumisruudussa ei lähetetä `enter`-tapahtumaa (M 6.7), joten kukaan ei pomppaa takaisin.
- **Valo.** Tavalliset huoneet ovat valaistuja (`- default lit`). Katakombien lattiat eivät ole valaistuja, ja pelaajalla on `sight dark 3`, joten hän näkee pienen alueen ympärillään kuten alkuperäisessä.
- **Näköyhteys.** Valaistussakin huoneessa pelaaja näkee vain sen, mihin on näköyhteys, toisin kuin Atarissa. Käyttäjän päätös 7.12.2026: näköyhteys on hyvä lisä, eikä testin tarvitse jakaa alkuperäisen rajoitteita.

### Ohjaus ja aika

- **Tahti** `- pace 100ms` ja `- rest STD.WAIT`. Vaiheisiin 1–5 asti testi käytti kiirettä (`begin` kutsui `hurry(100ms)`), jossa nopea painaja kiihdytti maailmaa.
- **Liike:** `STD.MOVE` kahdeksaan suuntaan, kaikki suunnat `latch`-sidonnalla, `stop` välilyönnillä ja pudotus `DROP_HELD` näppäimellä `d`. Peliohjaimella, webissä, kosketusnapeilla ja kitty-protokollaa tukevassa päätteessä `latch` on pito kuten Atarin ohjaimessa, muualla näpytys (RLML-tahti; lukitus asetuksella `latch on`).
- **Nopeudet:** pelaaja 10, keltainen lohikäärme 8, vihreä 9, punainen 12 ja lepakko 15. Tasapainotus tehdään testissä.

### Kädessä oleva esine

Alkuperäisessä esine kulkee pelaajan vieressä, ja juuri se lyö lohikäärmettä tai avaa portin. Kokoelmassa oleva esine ei ole kartalla, joten se ei voisi koskea mihinkään. Siksi:
- Komponentti `HOLDING(item: entity, off: …)` muistaa esineen ja sen suhteellisen paikan.
- Pelaajan askeleen jälkeen esine siirretään kutsulla `move(item, to: player.at + off)`. Moottorin `move` ei tarkista estoa, joten esine kulkee seinän läpi kuten alkuperäisessä.
- Esine otetaan astumalla sen ruutuun, ja vanha jää paikalleen. `DROP_HELD` pudottaa sen.
- Esineen ja olennon kohtaaminen huomataan molemmista suunnista `enter`-tapahtumalla: miekka osuu, kun lohikäärme astuu sen ruutuun tai kun esine siirretään lohikäärmeen ruutuun.

### Lohikäärmeet

- **Tekoäly:** jahtaa pelaajaa kutsulla `path(…, for: self)`, kun pelaaja on samassa huoneessa, ja muuten vartioi esinettään. Vaikeuskytkin `FEAR_SWORD` saa sen pakenemaan miekkaa.
- **Purema:** viereen päässyt lohikäärme avaa suunsa (aikajana), ja jos pelaaja on yhä vieressä, se nielee hänet: `move(player, to: dragon.BELLY.items)`. Pelaaja on silloin kokoelmassa, joten kamera ja aktiivinen kartta seuraavat ylintä kantajaa (M 6.1.8).
- **Miekka** tuhoaa lohikäärmeen, ja sen tilalle syntyy kuollut lohikäärme `DRAGON.DEAD`, jota lepakko voi kantaa.
- **Uudelleensyntymä:** komento `RESET` (alkuperäisen reset-kytkin) palauttaa pelaajan keltaiseen linnaan ja herättää kuolleet lohikäärmeet.

### Muut esineet

- **Avaimet ja portit:** värin mukainen avain portin vieressä vaihtaa portin tilen aikajanalla (`GATE.1..3`). Portti on linnan huoneen nimiö `GATE`.
- **Lepakko** lentää satunnaisesti kohti esineitä huoneesta toiseen ja vaihtaa kantamansa esineen siihen, johon se törmää. Se voi viedä pelaajan kädestä esineen tai kantaa kuolleen lohikäärmeen.
- **Magneetti** vetää huoneensa irrallisia esineitä askeleen kohti itseään joka kierros (`on turn`).
- **Silta** tekee seinästä kuljettavan. Silta on usean ruudun kokoinen. Moottorin `shape`-komponenttia ei ole kuvattu, joten testi tekee sillan ensin yhden ruudun osista (löydös). Toteutus vaihtaa kannen alla olevan seinän tilen, koska `CAN_STEP` ei riitä (vaihe 5).
- **Malja** keltaiseen linnaan käynnistää voittokohtauksen ja `final`-valikon `VICTORY`.
- **Salahuone** (valinnainen): piste-esine avaa seinän, kun huoneessa on tarpeeksi esineitä. Se on hyvä testi entiteetin estolle (`blocks`), joka riippuu tilasta.

### Pelivaihtoehdot

- Alkuvalikko (`title`) valitsee vaihtoehdon 1–3 ja vaikeuskytkimet (`adjust`), ja valinnat tallentuvat `game`-komponenttiin. Alkuvalikko ei pysty siihen, joten toteutuksessa valinta on aloituskohtaus `GAME_SELECT` (vaihe 5). Vaikeuskytkimet tulevat vaiheessa 7.
- **1:** pieni maailma, **2:** koko maailma, **3:** esineet satunnaisiin paikkoihin. Vaihtoehdossa 3 `begin` valitsee esineille paikat nimiöryhmästä `ITEM_SPOT` (`pick`), joten sama siemen tuottaa saman pelin.

### Tiedostot

```
esimerkit/adventure/
    game.rlml          game-lohko, neighbors, pace, rest, include-rivit
    logic/*.rogue      reunat, HOLDING, lohikäärmeet, lepakko, magneetti, silta, voitto
    maps/*.rlml        huoneet, yksi tiedosto aluetta kohti (linnat, labyrintit, katakombit)
    style/ascii.rlml   tilet ja esineet; linnojen värit
    text/fi.rlml       nimet, kuvaukset ja viestit
    ui/*.rlml          asettelu (kartta 40 × 12, statusrivi, loki), valikot, näppäimet
```

## Mitä testi mittaa

Testi kirjaa jokaisesta kohdasta, toimiko nykyinen speksi sellaisenaan, tarvittiinko kiertotie vai puuttuuko jotain. Odotetut löydökset:

1. **Tahti:** tuntuma, puskurin syvyys kulmissa ja ovissa sekä pidon ja lukituksen ero samassa pelissä (peliohjain tai kitty-pääte verrattuna tavalliseen päätteeseen). Lisäksi kokeillaan joustavaa tahtia (`pace` ja `hurry` yhdessä) ja kirjataan, kumpi tuntuu Adventuressa paremmalta.
2. **Kaikki huoneet aktiivisina:** suorituskyky noin 30 kartalla ja tarve rajata lähialuetta.
3. **Siirtymä tekoälylle:** toimiiko `travel` reunoilla lohikäärmeelle ja lepakolle samoin kuin pelaajalle, ja jahtaako lohikäärme huoneesta toiseen.
4. **Kädessä oleva esine:** riittääkö `move` jokaisen askeleen jälkeen, vai tarvitaanko moottoriin liitos, joka liikuttaa entiteettiä toisen mukana.
5. **Usean ruudun esine:** silta ja `shape`-komponentin puuttuva kuvaus.
6. **Nielty pelaaja:** kamera, näkökenttä ja hover, kun pelaaja on kokoelmassa.
7. **Reitinhaku huoneen sisällä:** riittääkö `path`, kun kohde on toisessa huoneessa.
8. **Aikajanat reaaliajassa:** portin avautuminen ja lohikäärmeen purema pelin ajan taustakohtauksina tahdin kanssa.

## Vaiheet

Jokaisen vaiheen jälkeen:
- `cargo test --workspace` on vihreä, ja `cargo fmt --all` on ajettu.
- Testin oma läpipeluu (`rlml run`, golden-transkriptina) on ajan tasalla.

### 1. Kolme huonetta

Tehty 7.12.2026 haarassa `claude/tahti-adventure` (`esimerkit/adventure/`):
- **Huoneet:** `ROOM.GOLD_CASTLE` (linna, portti vielä kiinni), `ROOM.GOLD_HALL` (linnan edusta) ja `ROOM.CORRIDOR.EAST`. Hallin ja käytävän itä- ja länsireunat kiertävät toisiinsa, joten kolme huonetta on kehä. Vaihe 5 vaihtaa käytävän naapurit.
- **Reunat:** nimiöryhmät `N`, `S`, `E` ja `W` ja naapurit kartan muuttujissa. Neljä pelin omaa `enter`-käsittelijää kutsuivat `travel(who, map.N, at: S, align: true)` ja vastaavat; ne korvautuivat vakiokirjaston `EDGE_STEP`-käsittelijällä. `neighbors WORLD` antaa kaikki huoneet. Kiire `hurry(100ms)` tulee `begin`-käsittelijästä.
- **Testit** (`crates/rlml-core/tests/run_mini.rs`): `adventure_rooms_join_at_the_same_place_both_ways` kiertää kehän kumpaankin suuntaan ja tarkistaa jokaisen saapumisruudun, myös vinoaskeleen ja reunaa pitkin kulkevan askeleen. Golden-läpipeluu `adventure` käy linnasta hallin kautta käytävään ja takaisin linnaan.
- **Löydökset tähän asti:**
  - Kartan muuttuja käy kohdekartan nimeksi (`- S ROOM.GOLD_HALL`, `map.S`), ja yleisen `enter`-käsittelijän `map` on siirtyjän kartta. Toimi sellaisenaan.
  - **Ulospäin-ehto tarvitaan.** Saapumisruutu on itse naapurin reunaryhmässä, joten pelkkä `p in label(N)` siirtäisi takaisin heti, kun saapunut astuu reunaa pitkin. Käsittelijä vertaa siksi askeleen suuntaa (`p.y < prev.y`). Jokainen huonepeli tarvitsee saman, ja RS 6.4:n esimerkissä oli sama vika. **Tehty:** vakiokirjaston `EDGE_STEP` ja `EDGE_CROSSES` (STD 5), ja RS 6.4:n esimerkki korjattiin. Rintamasuuntaa ei käytetty, koska ulospäin tarkoittaa askeleen suuntaa: sivuaskel ulos kelpaa, ja Dungeon Master -tyyppisessä pelissä rintamasuunta ei seuraa askelta. Rintamasuunnasta tehdään oma suunnitelma ([RLML-rintamasuunta](RLML-rintamasuunta.md)).
  - **Näkökenttä aukossa.** Kun pelaaja seisoo reunan aukossa, varjonheitto näyttää valaistusta huoneesta vain kartion, koska aukon reunat ovat seiniä. Atarissa koko huone näkyy. Käyttäjän päätös 7.12.2026: näköyhteys jää, eikä tähän tarvita muutosta.
  - Vakiopelaajan näkösäde oli liian lyhyt 40 solun huoneelle, joten sankari saa oman `sight`-rivinsä.

Alla on alkuperäinen tehtävälista.

- Keltainen linna, sen halli ja käytävä. Reunat, `neighbors` ja valo.
- Kiire `hurry(100ms)` tahdin tilalla, ellei tahti ole vielä valmis.
- **Valmis, kun** pelaaja kiertää huoneet kumpaankin suuntaan ja saapuu reunalla vastaavaan kohtaan.

### 2. Esineet ja voitto

Tehty 8.12.2026 samassa haarassa:
- **Esineet** (`logic/items.rlml`): `HOLDING` muistaa esineen ja sen suunnan pelaajasta, `CARRIED` merkitsee kannetun esineen. Esine otetaan astumalla sen ruutuun, ja se pysyy askeleen suunnassa pelaajan vieressä (`move` ilman estotarkistusta, joten esine kulkee seinän läpi kuten alkuperäisessä). Uuden esineen ottaminen jättää vanhan paikalleen (vaihto), ja `d` pudottaa (`DROP_HELD`, hinta 0).
- **Huoneesta toiseen:** kantajaa ei siirretä vakiokirjaston reunasiirrolla esineen mukana, vaan `EDGE_CROSSES` ohitetaan kannetulle esineelle, ja `arrive`-käsittelijä siirtää esineen saman reunan nimiöön ja sieltä kantajan viereen.
- **Avain ja portti:** linnan avain (kartan muuttuja `KEY`) portin ruudussa käynnistää taustakohtauksen, joka nostaa tai laskee portin kolmessa kierroksessa (`GATE.1`–`GATE.3`). Linnan takana on uusi huone `ROOM.GOLD_INSIDE`, ja halliin tuli malja.
- **Voitto:** malja sisähuoneessa asettaa `game.QUEST.won`, lopettaa kiireen (`calm()`) ja käynnistää kohtauksen `CHALICE.HOME`, joka päättyy `final`-valikkoon `VICTORY`.
- **Testit:** `adventure_the_chalice_comes_home` kulkee avaimen portille, odottaa portin aukeamista, pudottaa avaimen, hakee maljan hallista ja vie sen sisään; testi tarkistaa portin vaiheet, avaimen ja maljan paikat, kiireen ja voiton. Golden-läpipeluu `adventure_chalice` on sama polku. Vaihtoa ei vielä kokeilla testissä.
- **Testiapuri:** tallennus jokaisella syötteen odotuksella osui voittokohtauksen sisään, ja ladattu peli erosi muistetuista soluista. M 5.2 kieltää tallennuksen etualan kohtauksen aikana, joten apuri ohittaa ne kohdat (`in_scene()`).
- **Löydökset:**
  - Kahden ruudun välistä suuntaa ei saanut moottorilta, joten peli kirjoitti `STEP_DIR`-kyselyn. **Korjattu:** kysely `dir_to(a, b)` (M 9.3).
  - Nimiö ei ollut arvo, joten reunan nimiötä ei voinut palauttaa kyselystä, ja `travel(item, m, at: …)` tarvitsi neljä kirjaimellista haaraa. **Korjattu:** paljas nimi on nimiö siellä, missä tyyppi on `label` (parametri, `-> label`-paluuarvo, vertailu; RS 2.6).
  - `move` ei siirrä kartalta toiselle, joten kannettu esine tarvitsi `travel`-kutsun nimiöön ja `arrive`-käsittelijän, joka siirsi sen sieltä kantajan viereen. **Korjattu:** `travel(e, to: p)` vie suoraan toisen kartan ruutuun (RS 6.4), ja esine saapuu kantajan viereen yhdellä kutsulla. Saapuminen ei ole astuminen, joten voiton tarkistaa myös `arrive`.
  - Solulla oli yksi nimiö, ja porttisolut ovat reunaryhmä `N`, joten portti löytyi vain tileistään (`at(GATE)`). **Korjattu:** `as` voi toistua (`- G GATE as N as DOOR`, D 8.5), ja `travel(…, align: N)` nimeää lähtöryhmän, jota vakiokirjaston `EDGE_STEP` nyt käyttää. Portti on ryhmä `DOOR`.
  - Testit: `crates/rlml-core/tests/map_values.rs`.

Alla on alkuperäinen tehtävälista.

- `HOLDING`, ottaminen, pudotus ja vaihto. Avain, portti ja malja, voittokohtaus ja `final`-valikko.
- **Valmis, kun** läpipeluu hakee maljan ja voittaa.

### 3. Lohikäärmeet

Tehty 8.12.2026 samassa haarassa:
- **Lohikäärme** (`logic/dragons.rlml`): keltainen lohikäärme käytävässä, nopeus 8. Tekoäly `DRAGON.AI` vain valitsee komennon, ja komennot `DRAGON.HUNT`, `DRAGON.TRACK` ja `DRAGON.GAPE` muuttavat tilaa (RS 7.2). Vihreä ja punainen sekä vaikeuskytkin `FEAR_SWORD` tulevat vaiheissa 5 ja 7.
- **Jahti reunan yli:** kun pelaaja lähtee huoneesta (`depart`), jahtaava lohikäärme muistaa lähtöruudun ja kulkee sinne, ja vakiokirjaston `EDGE_STEP` vie sen perään. Jos se pääsee ruutuun ylittämättä reunaa, se luovuttaa.
- **Purema:** viereen päässyt lohikäärme avaa suunsa, ja taustakohtaus `DRAGON.BITE` katsoo kahden kierroksen päästä, onko pelaaja yhä vieressä. Nielty pelaaja on lohikäärmeen kokoelmassa `BELLY.items`, ja kamera näyttää lohikäärmeen huoneen (M 6.1.8).
- **Miekka** tappaa lohikäärmeen kumpaan suuntaan tahansa (`enter` kummaltakin). Kuollut lohikäärme on sama entiteetti kuolleessa tilassa, eikä uutta `DRAGON.DEAD`-entiteettiä synny, joten herätys säilyttää sen. Lepakko voi kantaa sitä vaiheessa 4.
- **Uusi yritys:** `r` (`RESET`, `anytime`) palauttaa pelaajan linnaan ja herättää kuolleet lohikäärmeet, myös lohikäärmeen vatsasta. Tappion kohtaus `EATEN` avaa valikon `DEFEAT`.
- **Testit:** `adventure_a_dragon_hunts_over_the_edge_and_swallows` ja `adventure_the_sword_slays_a_dragon_and_reset_wakes_it`, ja golden-läpipeluut `adventure_eaten` ja `adventure_slay`. Huoneiden testit (`adventure`, kehätesti) käyttävät maailmaa ilman lohikäärmettä, koska ne kulkevat käytävän kautta.
- **Löydökset:**
  - **Korjattu:** `e.at` antoi kokoelman jäsenelle ylimmän kantajan ruudun, vaikka RS 2.6 sanoo `none`. Lohikäärme yritti siksi purra vatsassaan olevaa pelaajaa.
  - **Korjattu:** `travel` kokoelmasta kartalle ei antanut toimijalle herätystä, toisin kuin `move` (M 6.1.2). Lisäksi se lähetti `leave`- ja `depart`-tapahtumat kantajan ruudusta. Vapautettu pelaaja jäi ilman vuoroja.
  - **Saapuminen ei katsonut estoa.** Pelaajan perään reunan yli tullut lohikäärme saapui samaan ruutuun pelaajan kanssa (molemmilla `blocks move`), koska `travel` valitsi ruudun nimiöryhmästä estoa katsomatta. **Korjattu:** estävä siirtyjä saapuu ryhmän lähimpään vapaaseen ruutuun (M 6.7). Lohikäärme tulee nyt pelaajan viereen.
  - **Toimijat kaikilla kartoilla.** `entities()` näkee vain kontekstin kartan, joten peli pitää lohikäärmeistä kirjaa listassa, jonka `created` täyttää. D 5.1 ei luetellut entiteettiä listakentän jäseneksi, vaikka RS 2.6 ja toteutus sallivat sen, joten ensimmäinen versio käytti sanakirjaa. **Korjattu:** D 5.1 sallii `list entity` -kentän, ja peli käyttää sitä.
  - **Vuoroton pelaaja ei voinut painaa mitään.** Nielty pelaaja on kokoelmassa eikä saa vuoroa, joten alkuperäisen reset-kytkin ei toiminut näppäimenä. **Korjattu:** komennon määre `anytime` (RS 7.1) ottaa maksuttoman komennon vastaan ilman vuoroa, ja syöteloki toistaa sen. `RESET` on `anytime`, ja `r` toimii myös vatsassa.
  - **Valikot ilman näyttöä.** Ilman näyttöä ajettava istunto (`rlml run`, golden-testit) ei tukenut valikoita, joten tappion valinta oli kohtauksen dialogi. **Korjattu:** valikkojen malli siirtyi sovelluksesta ytimeen (`rt::menu`), ja istunto valitsee rivin numerolla. Tappio avaa valikon `DEFEAT` (`RESET`, uusi peli, poistu).
  - **Korjattu samalla:** toimija, joka siirsi itsensä kokoelmaan omalla komennollaan, sai silti seuraavan herätyksen.
  - **Ruudun piirto.** Samassa ruudussa olevista lohikäärme peittää pelaajan, ja vatsassa ollessa kehys näyttää lohikäärmeen huoneen. Ei muutosta.
  - Taustakohtauksen kello kierroksina sopii puremaan. Kohtaus jatkuu lohikäärmeen kuoltua, koska `bind` päättää sen vain tuhoon, joten pureman loppu tarkistaa kuoleman itse.

Alla on alkuperäinen tehtävälista.

- Tekoäly, purema, nielaisu, miekka ja `RESET`.
- Lohikäärme jahtaa reunan yli.
- **Valmis, kun** transkripti näyttää sekä tappion että lohikäärmeen surman.

### 4. Lepakko ja magneetti

Tehty 8.12.2026 samassa haarassa:
- **Lepakko** (`logic/bat.rlml`): nopeus 15, ei estä liikettä. Se kantaa samalla `HOLDING`-mekaniikalla kuin pelaaja, joten vaihto (uusi esine, vanha jää), kulku reunan yli ja esineen seuraaminen tulivat valmiina. Tekoäly `BAT.AI` hakee huoneen lähimmän esineen (`BAT.SEEK`), ja vaihdon jälkeen se lentää `BAT_REST` toimintoa kohti satunnaista reunaa, josta pääsee naapuriin (`BAT.ROAM`). Suljettu portti ei kelpaa, koska reittiä ei ole. Lepakko aloittaa käytävän itäpäästä.
- **Kantajan vaihto:** toisen kantama esine vaihtaa kantajaa (`TAKE` vapauttaa edellisen kantajan), joten lepakko vie esineen pelaajan kädestä ja pelaaja ottaa sen lepakolta. Pelin tapahtuma `TOOK` kertoo otosta, ja lepakon lepo alkaa siitä. Kysely `CAN_TAKE` päättää, mitä kukin voi ottaa: kuollut lohikäärme on esine vain lepakolle.
- **Kuollut lohikäärme** ei estä liikettä (`remove(d, blocks)`), joten lepakko voi lentää sen ruutuun ja kantaa sitä. `RESET` palauttaa eston ja irrottaa herätetyn lohikäärmeen lepakolta.
- **Magneetti** (komponentti `PULL`, `on turn`) vetää huoneensa irrallisia esineitä askeleen kohti itseään joka kierros, kunnes ne ovat sen vieressä. Seinä pysäyttää vedon. Magneetti on hallin kaakkoiskulmassa, ja se on itse esine, jonka voi kantaa ja jonka lepakko voi viedä.
- **Testit:** `adventure_the_magnet_pulls_the_chalice`, `adventure_the_bat_carries_things_where_the_player_is_not` (pelaaja odottaa linnassa, ja lepakko vie esineen kahden muun huoneen välillä), `adventure_the_bat_carries_a_dead_dragon` (testin oma komento kutsuu lepakon surmapaikalle) ja golden-läpipeluu `adventure_bat`, jossa lepakko tuo magneetin linnaan odottavan pelaajan luo. Vaiheiden 2 ja 3 testit kulkevat kiinteää polkua, joten ne käyttävät maailmaa ilman lepakkoa ja magneettia.
- **Löydökset:**
  - **Korjattu:** `arrive`-käsittelijän `travel` jäi seuraavan toiminnon loppuun, vaikka M 6.1.7 sanoo siirtojen käsittelijöiden kuuluvan samaan toimintoon. Lepakko (nopeus 15) ehti astua uudessa huoneessa ennen kuin sen kantama esine oli perillä, ja `move` esineelle vanhalla kartalla oli ajon virhe. Toiminnon loppu tekee nyt siirtoja, kunnes jono on tyhjä (M 6.7). Samasta syystä maljan voitto tulee nyt samalla askeleella, jolla pelaaja tuo sen sisään, eikä kierrosta myöhemmin.
  - **Korjattu:** estoa ei voinut poistaa eikä lisätä ajossa, koska kysely `blocks(p, what)` peitti samannimisen komponentin: `remove(d, blocks)` oli tarkistimen virhe. Nyt `add`- ja `remove`-kutsun komponenttiargumentissa moottorin komponentin nimi on komponentti (M 9.5, RS 3.1), ja `add(d, blocks(move))` kirjoitetaan kuten datan rivi.
  - Entiteetti ja komponentti eivät voi jakaa nimeä (kuten miekka vaiheessa 3), joten lepakon ja magneetin komponentit ovat `WINGS` ja `PULL`.
  - `travel` reunan yli toimii lepakolle sellaisenaan (testin kohta 3): vakiokirjaston `EDGE_STEP` siirtää kenet tahansa.
  - Huoneen reunojen luettelemiseen ei ole kyselyä, joten `BAT.EDGE` käy läpi nimiöt `N`, `S`, `E` ja `W` kiinteinä haaroina.
  - Golden-apuri toistaa lokin ja tallentaa jokaisessa leikkauskohdassa, joten pelkkiä odotuksia sisältävä pitkä läpipeluu on hidas (130 odotusta vei 105 s debug-käännöksellä). Läpipeluu on 72 odotusta.

Alla on alkuperäinen tehtävälista.

- Lepakko lentää ja vaihtaa esineitä myös huoneissa, joissa pelaaja ei ole.
- **Valmis, kun** testi osoittaa, että lepakko siirtää esineen huoneesta toiseen pelaajan ollessa muualla.

### 5. Koko maailma

Tehty 8.12.2026 samassa haarassa:
- **Maailma:** 13 huonetta viidessä karttatiedostossa: keltainen, sininen ja musta linna sisähuoneineen, linnan edusta, itäinen ja läntinen käytävä, kaksi labyrinttiä (`maps/mazes.rlml`, generoitu kerran siemenellä ja piirretty) ja kaksi pimeää katakombia. Linnojen muurit ovat omia tilejään (`WALL.GOLD`, `WALL.BLUE`, `WALL.BLACK`), ja portin logiikka on kaikille sama: kartan muuttuja `KEY` nimeää avaimen. Uudet lohikäärmeet ovat vihreä (nopeus 9, ylempi labyrintti) ja punainen (12, mustan linnan piha).
- **Pelivaihtoehdot** (`logic/world.rlml`): pelin alkuvalikko `TITLE` (löydösten korjauksen jälkeen; ensin kohtaus `GAME_SELECT` pelin alussa). Vaihtoehto 1 on pieni maailma (keltainen ja sininen linna, labyrintit ja itäinen käytävä, joka kiertää edustaan kuten vaiheissa 1–4); sininen avain on alemmassa labyrintissä ja malja sinisessä linnassa. Vaihtoehto 2 on koko maailma: sininen avain katakombeissa, musta avain sinisessä linnassa ja malja mustan linnan taskussa, jonne pääsee vain sillalla. Vaihtoehto 3 sijoittaa seitsemän esinettä eri huoneisiin satunnaisesti (`pick`) nimiöryhmän `ITEM_SPOT` ruutuihin. Paikat ovat vain huoneissa, joihin pääsee ilman avainta ja siltaa, joten peli on aina voitettavissa. Lähialue (`WORLD`) on vaihtoehdon huoneet.
- **Pienen maailman reunat:** kartan muuttujat `W1` ja `E1` ovat vaihtoehdon 1 naapurit, ja peli korvaa vakiokirjaston kyselyn `EDGE_TO`, joka katsoo ne (ensin koko `EDGE_STEP`-käsittelijän).
- **Silta** (`logic/bridge.rlml`): kahva `BRIDGE` on esine ja sen itäpuolella neljän ruudun kansi pohjoiseen (`BRIDGE.DECK`, syntyy kahvan `created`-tapahtumasta). Laskettu kansi vaihtaa alla olevan seinän tileksi `BRIDGEWAY` ja nostettu palauttaa alkuperäisen (`tile_original`). Kannettu silta ei avaa seiniä, joten sillä ei kaiveta, eikä se ohita portteja. Pelin tapahtumat `TOOK` ja `LET_GO` nostavat ja laskevat kannen.
- **Pimeys:** katakombien lattia ja seinät ovat `lit false forget`, joten pelaaja näkee vain säteellä 3.
- **Testit** (`crates/rlml-core/tests/run_mini.rs`): `adventure_options_place_the_things` tarkistaa vaihtoehtojen sijoitukset ja sen, että sama siemen antaa saman sijoituksen. `adventure_the_bridge_opens_walls_only_where_it_lies` tarkistaa sillan nostamisen ja laskemisen. **Valmis-ehto:** testin oma pelaaja (`adventure_bot`) pelaa jokaisen vaihtoehdon läpi ilman lohikäärmeitä, lepakkoa ja magneettia: se lukee kartan tilet, nimiöt ja muuttujat, hakee reitin huoneesta toiseen ja huoneen sisällä, avaa portit avaimilla, laskee sillan ja vie maljan kotiin (`adventure_option_1_can_be_won`, `…_2_…`, `…_3_…` kolmella siemenellä). Golden-läpipeluu `adventure_world` valitsee koko maailman ja kulkee linnasta katakombeihin; se korvaa vaiheen 4 lepakon läpipeluun, joka ei enää näyttänyt lepakkoa. Vaiheiden 2–4 testit käyttävät näiden vaiheiden maailmaa (`adventure_step4`: pienen maailman kehä ilman valintaa ja malja edustalla).
- **Suorituskyky** (testin kohta 2): kaikki 13 huonetta aktiivisina 300 kierrosta vie 1,3 ms kierrokselta julkaisukäännöksellä (`rlml bench`), kun kierroksen aika on 100 ms. Noin 30 huoneella lähialuetta ei tarvitse rajata.
- **Löydökset:**
  - **Alkuvalikko ei voi asettaa pelin tilaa.** `title`-valikko avautuu ennen pelin luontia, eikä sen valinta voi kirjoittaa `game`-komponenttiin, kuten suunnitelma oletti. Kiertotie: valinta on aloituskohtaus. **Korjattu:** alkuvalikon `new_game`-kohdan avain on uuden pelin kenttä `game.choice` (D 3.3, M 8), jonka `begin` lukee; tarkistin hylkää vertailun nimeen, jota valikossa ei ole. Valinta kuuluu aloituksen syötteisiin: tallennus ja syöteloki säilyttävät sen, ja kehitystyökalut antavat sen valitsimella `--choice`. Adventuressa on nyt alkuvalikko `TITLE`. Samalla `begin` näkee lähialueen kartat ja sen `travel`-kutsut tehdään ennen ensimmäistä vuoroa (M 5.1); kohtauksessa ne tulivat ensimmäisen toiminnon lopussa.
  - **Vakiokirjaston `STEP` katsoo tilen eston `CAN_STEP`-kyselyn jälkeen,** joten suunnitelman `CAN_STEP`-korvaus ei tee seinästä kuljettavaa. Kiertotie: kansi vaihtaa tilen. Tilenvaihto toimii myös reitinhaulle ja tekoälylle, joten se on ehkä parempikin. **Korjattu:** `STEP` kysyy tilen eston vakiokirjaston kyselyltä `PASSABLE(who, to)`, jonka peli voi korvata (STD 5). Silta pysyy tilen vaihtona tekoälyn takia.
  - **Naapurin valintaa ei voi korvata erikseen.** Pieni maailma tarvitsi vaihtoehtokohtaiset naapurit, ja koko `EDGE_STEP`-käsittelijä piti kopioida. **Korjattu:** vakiokirjaston kysely `EDGE_TO(who, side)` antaa naapurin, ja Adventure korvaa vain sen (STD 5).
  - **Listoja ei voi yhdistää** (`a + b` on luvuille, teksteille ja ruudun ja suunnan summalle, RS 5.3). Maailman lista kirjoitettiin kahdesti. **Korjattu:** `a + b` yhdistää kaksi saman jäsentyypin listaa (RS 5.3), ja `WORLD` käyttää sitä.
  - Moottorin `shape`-komponenttia ei ole kuvattu (testin kohta 5), joten silta on tehty yhden ruudun osista. Osien seuraaminen, kulku huoneesta toiseen ja nosto vaativat kuusi käsittelijää. Kuvattu `shape` säästäisi ne. **Avoin:** moottorin avoin kysymys (M 11); kuvaus tarvitsee oman suunnitelmansa.
  - Nimen osa ei voi olla luku (`ROOM.CATACOMB.1`, D 2.1), joten holvit ovat `NEAR` ja `FAR`. Tarkoituksellinen: lukuosa on tilen indeksi.
  - Pimeä tile tarvitsee rivin `lit false`, koska `default lit` periytyy (D 7.5), ja myös seinät pitää pimentää: valaistu seinä näyttää naapurinsa koko näkösäteellä. Toimi speksin mukaan, mutta se on helppo unohtaa. **Korjattu:** D 7.5 sanoo sen nyt suoraan.
  - `rlml inspect … map.NIMI` ei löydä karttaa, jonka nimessä on piste (`map.ROOM.MAZE.B` → `no map ROOM`). **Korjattu:** polku ottaa pisimmän osien jonon, joka nimeää ladatun kartan.
  - Kaikki lähialueen kartat ladataan alussa, joten esineet ovat olemassa, kun valinta sijoittaa ne. Toimi sellaisenaan.

Alla on alkuperäinen tehtävälista.

- Muut linnat, labyrintit, katakombit, silta ja pelivaihtoehdot 1–3.
- Valinnainen salahuone.
- **Valmis, kun** kaikki kolme vaihtoehtoa voi pelata läpi.

### 6. Tahti

Tehty 8.12.2026 samassa haarassa, kun RLML-tahdin vaiheet 1–4 oli tehty ensin:
- **Peli** (ennen käyttäjän kokeilua): `- pace 100ms` pelin kentissä, ja `hurry(100ms)` poistui `begin`-käsittelijästä. Liikkeen kahdeksan suuntaa näppäimistöllä ja neljä peliohjaimella saivat `latch`-merkinnän, ja välilyönti on `stop`. Muutos oli kolme riviä ja merkinnät; lataus ei anna varoituksia, koska pelissä ei ole kysyviä komentoja eikä `repeat`-sidontoja.
- **Testit:** `the_adventure_walks_at_its_pace_on_a_latch` (`crates/rlml-app/tests/app.rs`) valitsee alkuvalikosta pelin 1, painaa kerran länteen ja tikittää simuloitua kelloa: pelaaja kulkee ruudun 100 ms:n välein, välilyönti pysäyttää sen, ja maailma kulkee edelleen tahdissa. Ytimen testit ja golden-läpipeluut eivät muuttuneet, koska ytimen ajo on vuoro kerrallaan; ne tarkistavat nyt `game.pace`-kentän kiireen sijaan, ja vaiheen 4 maailma ei enää kutsu kiirettä.
- **Pääte** käynnistyi pseudopäätteessä tahdissa ja piirsi pelin. Pseudopääte ei vastaa kitty-protokollan kyselyyn, joten se ajoi lukituksella.
- **Tuntumaa ei voitu kokeilla käsin** tässä ympäristössä, ei päätteessä eikä webissä. Se jää käyttäjän kokeiltavaksi: `rlml play esimerkit/adventure/game.rlml` kitty-protokollaa tukevassa päätteessä (pito) ja muussa (lukitus), sekä web (`crates/rlml-web/build.sh esimerkit/adventure`).
- **Löydökset:**
  - **Lukitus seinää vasten jatkuu.** Jatkuva askel seinään epäonnistuu joka vuoro ja jatkuu, kun tie aukeaa (RLML-tahti vaihe 3). Atarin ohjainta seinään painava pelaaja tekee saman, joten se on tarkoitus, mutta lukituksella pelaaja voi unohtaa liikkeen päälle. Kokeiltava käsin, tarvitaanko lukitukselle pysähdys seinään (pelaajan asetus).
  - **Välilyönti kahdessa roolissa:** valikoissa se on vahvistus ja pelissä `stop`. Konteksti erottaa ne, eikä tarkistin varoita. Toimi sellaisenaan.
  - Selaimen ja päätteen omat näppäintoistot ohitetaan tahdin aikana, koska jatkuva komento hoitaa toiston. Ilman `latch`-merkintää pidetty näppäin ei siis toista tahdissa. Tarkoituksellinen (M 8).

**Käyttäjän kokeilu ja korjaukset 8.12.2026.** Käyttäjä pelasi päätteessä ja webissä. Palaute ja mitä tehtiin:
- **Päätteessä näpytys on parempi kuin lukitus.** **Korjattu moottorissa:** laitteella, joka ei kerro näppäimen vapautusta, jatkuva komento ajetaan kerran painallusta kohti. Lukitus tulee vain pelaajan asetuksesta `latch on` (M 8, D 3.2, D 11.3).
- **WezTermissä pito ei toiminut.** WezTerm tukee kitty-protokollaa vain asetuksella `config.enable_kitty_keyboard = true` (`~/.wezterm.lua`); ilman sitä pääte ei vastaa kyselyyn, ja peli ajaa näpytyksellä.
- **Liian nopea.** Alkuvalikon pelin jälkeen valitaan vaikeus: helppo 300 ms, normaali 200 ms (pelin oma tahti) ja vaikea 100 ms. **Moottoriin:** alkuvalikon kohta voi avata toisen valikon, ja `game.choices` on polku alkuvalikosta `new_game`-kohtaan (`[GAME_1, HARD]`); `game.choice` on edelleen alkuvalikon oma kohta (D 3.3, D 11.2). Tarkistin hylkää jäsenyyden `X in game.choices` nimellä, jota valikkopolussa ei ole. Kehitystyökaluissa `--choice "GAME_1 HARD"`.
- **Reunasiirron jälkeen saapumisruudusta ei päässyt takaisin.** Saapumisruutu on kartan reunalla, joten askel ulospäin meni kartan ulkopuolelle eikä tullut `enter`-tapahtumaa. **Korjattu vakiokirjastossa:** `STEP` kutsuu `EDGE_LEAVE`-funktiota, kun askel ei pääse perille, ja se siirtää naapuriin, jos askel reunaruudusta vie ulospäin (STD 5). Huoneen reunat siirtyivät moduuliin `move.rlml`. Vanha reunatesti oli kirjannut vian odotetuksi käytökseksi.
- **Kosketusnapit:** pystyssä olevan puhelimen asettelu `PHONE`: suuntanapit kahdeksaan suuntaan pudotusnapin ympärillä sekä valikko ja ohje. **Löydös ja korjaus:** paneelin nappi ajoi komennon heti tahdista välittämättä, joten napautus olisi kiihdyttänyt maailmaa. Nyt napin komento menee tahdin aikana puskuriin, ja pidetty suuntanappi kulkee, kunnes sormi nousee (M 8).
- **Löydös testeistä:** pidon vapautus ennen komennon ensimmäistä vuoroa perui komennon, joten nopea napautus webissä tai kosketusnapilla ei tehnyt mitään. **Korjattu:** vapautus ennen ensimmäistä ajoa jättää komennon ajettavaksi kerran.
- **Ohjesivu:** alkuvalikon ensimmäinen kohta, taukovalikko ja näppäin `?` avaavat paneelin `HELP`: tavoite, merkit tyylin väreissä (`{#GLYPH…}`) ja näppäimet.
- **Lepakko:** vaihtoehdossa 1 ei ole lepakkoa, kuten alkuperäisen ensimmäisessä pelissä, ja lepakon lepo vaihdon jälkeen on kolminkertainen (`BAT_REST 90`).
- **Valoisat huoneet näkyviin.** **Moottoriin:** `sight`-komponentin kenttä `room true`: valaistulla ruudulla seisova näkee huoneensa (siihen yhtyvät valaistut ruudut ja niiden reunat) ja huoneessa olevat rakennelmat kokonaan näköyhteydestä riippumatta (M 7.2, D 5). Pimeä ruutu katkaisee huoneen, joten katakombit toimivat kuten ennen. Sääntö on valinnainen, koska `default lit` -peleissä (mini, luolasto) se näyttäisi koko luolan seinien läpi.
- **Lokiin selitykset:** "Otit keltaisen avaimen.", "Pudotit maljan.", "Lepakko vei miekan!" ja "Keltainen lohikäärme on voitettu!" (passiivi, koska lepakon kantama miekka voi tappaa sen). Taivutetut muodot ovat tekstiavaimissa `<ESINE>.ACC` ja `<LOHIKÄÄRME>.CAP` (`{ITEM:ACC}`, D 10).
- **Esine seinän päältä** (toinen kokeilu): seinään jäänyt esine piti hakea magneetilla. **Vakiokirjastoon:** `STEP` lähettää tapahtuman `BUMP_WALL(who, to)`, kun maasto estää askeleen eikä askel vie reunan yli (STD 4). Adventure ottaa sen käsittelijässä esineen seinästä pelaajan eteen, kuten alkuperäisessä, eikä pelaaja astu seinään, joten ohuen seinän läpi ei pääse. Testi `adventure_a_thing_on_a_wall_is_taken_by_a_step_toward_it`.
- **Esine kääntyy kulkusuuntaan** (käyttäjän toive, esikuvasta poiketen): kädessä oleva esine on joka askeleella pelaajan edessä kulkusuuntaan. Avain osuu porttiin ja miekka lohikäärmeeseen kävelemällä niitä kohti. Testin oma pelaaja avaa portin nyt kahden ruudun päästä askeleella pohjoiseen, ja surmaava läpipeluu kääntää miekan lohikäärmeeseen askeleella pois ja takaisin.
- **Nopeudet uudelleen** (kolmas kokeilu): helppo on vuoropohjainen (`pace(none)`, maailma odottaa siirtoa), normaali on alkuperäisen nopeus 100 ms (pelin oma tahti) ja vaikea 70 ms.
- **Lepakko harhaili liian usein linnoissa:** harhaileva lepakko liikkuu nyt vain joka kolmannella toiminnollaan (`BAT_ROAM_EVERY 3`), joten se kiertää huoneita hitaammin kuin pelaaja. Esineen perään se lentää täyttä vauhtia.
- **Vaikeusvalikon oletus Normaali:** **moottoriin** valikon otsikon määre `cursor KOHTA`, josta kursori alkaa (D 11.2).
- **Voiton paletinpyöritys:** ensimmäinen versio vaihtoi salin seinät sateenkaaren värisiin tileihin etualan aikajanalla, ja pyöritys päättyi ennen voittovalikkoa, koska tosiaikainen taustakohtaus ei saa muuttaa tilejä. **Löydös:** `tile(alue, t)` vaihtaa vain yhden arvotun ruudun, ja koko joukon vaihtaa `carve`; nimi johti ensin harhaan. **Moottoriin** (toinen kokeilu): esitysfunktio `palette(VÄRI, to: TOINEN)` vaihtaa tyylin nimetyn värin, ja kestollisella aikajanan rivillä väri liukuu (M 9.3, D 9.1, RS 9.9). Voitto veistää huoneen seinät tileksi `WALL.GLOW`, jonka väri on `GLOW`, ja esitysajan taustakohtaus `VICTORY.GLOW` kierrättää väriä silmukassa. Kierto jatkuu voittotekstin ja valikon alla. Tilejä tarvitaan nyt yksi kuuden sijaan. Vaihto on esitystä, joten se ei tallennu, ja uusi peli palauttaa tyylin värit. Testi `a_palette_turns_a_style_color_in_a_realtime_scene`.
- **Lohikäärme söi heti jatkamisen jälkeen** (kolmas kokeilu): `RESET` herätti vain kuolleet lohikäärmeet, ja elävä nielijä jäi linnan oven eteen, joten se nieli pelaajan uudelleen kahden kierroksen päästä. Nyt elävät lohikäärmeet unohtavat jahdin ja palaavat kotiruutuunsa (`CALM`, kenttä `BEAST.home`). Lohikäärmeet siirretään ennen pelaajaa: aloitusruudussa seisova lohikäärme työnsi pelaajan viereiseen ruutuun (`travel` lähimpään vapaaseen), suoraan sen kitaan. Katoava tappiovalikko kolmannella jatkamisella oli web-asiakkaassa; se ei toistunut web-työläisen silmukan simulaatiossa (`the_worker_shows_the_defeat_each_time_the_dragon_swallows`: neljä nielaisua, liikenäppäin pohjassa, piirretyt solut tarkistettu), joten syy jäi auki. Huomio: kohtauksen aikana `r` on kohtauksen `restart`, ei `RESET`. **Löydös:** web-työläinen tikitti avoimen valikon aikana 500 ms:n välein, joten esitysajan taustakohtaus nyki valikon alla; nyt `wait` antaa kohtauksen tahdin, kun sellainen on käynnissä.
- **Jumi vatsassa puhelimella** (web, neljäs kokeilu): napautus tappiovalikon viereen, esimerkiksi padin nappeihin, on `back`, ja se sulki valikon. `open` palasi, kohtaus päättyi, ja pelaaja jäi vatsaan ilman vuoroa ja valikkoa. Myös padin taukovalikkonappi toimi vain pelaajan vuorolla. Korjaukset: kohtaus `EATEN` avaa valikon uudelleen niin kauan kuin pelaaja on vatsassa, ja **moottorissa** valikon avaava nappi toimii aina kuten `ALWAYS`-näppäin (M 7.7). Testi `on_a_phone_a_tap_beside_the_defeat_menu_keeps_it`. Huomio: valikon `final` ei sovi tappiovalikkoon, koska `final`-valikon komentokohta ei sulje valikkoa.
- **Perintä** (käyttäjän toive): lohikäärmeet perivät yhteisen entiteetin `DRAGON` (`entity DRAGON.RED extends DRAGON`), ja lapsi antaa vain ulkoasunsa ja nopeutensa. Seinätilet `WALL.GOLD` ym. perivät `WALL`-tilen estot ilman omia ominaisuuksia (D 7.5). **Löydös:** entiteetti ja komponentti eivät voi jakaa nimeä, joten lohikäärmeen tila-komponentti nimettiin `BEAST`iksi.
- **Miekka koskettaa** (käyttäjän toive): lohikäärme kuolee, kun miekka on samassa tai viereisessä ruudussa, myös vinottain (`near(p, 1)`), kun jompikumpi liikkuu. Surmaava läpipeluu on nyt lyhyempi: kannettu miekka koskettaa lähestyvää lohikäärmettä vinottain.
- **Keltainen pelkää kultaista avainta** kuten alkuperäisessä: komponentti `FEAR of KEY.GOLD`, ja tekoäly pakenee pelättyä esinettä samassa huoneessa (`STD.FLEE`). Testi `adventure_the_yellow_dragon_fears_the_gold_key`.
- **Lepakko ryöstää miekan heti alkuun** vaihtoehdoissa 2 ja 3: sen ensimmäinen saalis on miekka, ja toisesta huoneesta se syöksyy miekan viereen (`BAT.SWOOP`). Testi `adventure_the_bat_robs_the_sword_at_the_start`. **Löydös (toteutuksen virhe):** `game.SETUP.bat.WINGS.prey = …` kirjoitti kentän `prey` `game`-komponenttiin `SETUP`; nyt polku johtaa lepakkoon (testi `game_paths.rs`).
- **Selaimessa:** peli julkaistaan Pagesissa osoitteessa <https://saamac1.github.io/rlml/adventure/> muiden esimerkkien rinnalla.
- **Linna täytettynä:** huoneen rakennelmat näkyvät kokonaan (yllä), joten linna on umpinainen eikä ääriviivat.
- **Testit:** `adventure_a_lit_room_is_seen_whole`, vaihtoehtotestin lepakko ja vaikeus, sovellustestit vaikeudelle, ohjeelle, kosketusnapeille tahdissa, näpytykselle ja nopealle napautukselle, sekä päivitetyt golden-läpipeluut (linna näkyy kokonaan, lokiviestit).

Alla on alkuperäinen tehtävälista.

- Kiire vaihdetaan tahtiin (`- pace 100ms`), kun RLML-tahdin vaiheet 1–3 ovat valmiit, ja liike lukitusohjaukseen.
- Pelataan päätteessä ja webissä, ja tuntuma kirjataan raporttiin.

### 7. Raportti

Kirjoitettu 10.12.2026. Testi tehtiin 7.–10.12.2026. Käyttäjä pelasi päätteessä, työpöydän selaimessa ja puhelimessa, ja peli on julkaistu osoitteessa <https://saamac1.github.io/rlml/adventure/>.

**Tulos.**
- Adventuren kaltainen peli syntyi nykyisestä speksistä ilman uusia käsitteitä. Siinä on 13 huonetta, kolme pelivaihtoehtoa ja kolme vaikeutta, kolme lohikäärmettä, lepakko, magneetti, silta ja voittokohtaus.
- Moottori, vakiokirjasto ja speksi saivat kymmeniä pieniä korjauksia. Ne ovat vaiheiden löydöksissä, ja kaikki on tehty.
- Käyttäjän kokeilun jälkeen moottoriin tuli neljä uutta osaa:
  - `sight room true`
  - valikon `cursor`
  - `palette`
  - alkuvalikon polku `game.choices`.
- Suuria puutteita löytyi yksi: kuvaamaton `shape`.

**Mitä testi mittasi** (luku [Mitä testi mittaa](#mitä-testi-mittaa)):
1. **Tahti.**
   - Päätteessä näpytys tuntui paremmalta kuin lukitus, joten ilman vapautuksia `latch` on nyt näpytys. Lukitus tulee vain asetuksesta.
   - Pito toimi webissä, kosketusnapeilla ja kitty-protokollaa tukevassa päätteessä. WezTerm tarvitsee siihen asetuksen.
   - Alkuperäisen nopeus 100 ms on normaali. Helppo on vuoropohjainen (`pace(none)`) ja vaikea 70 ms.
   - Yhden komennon puskuri riitti: kulmissa tai ovissa ei tullut esiin jonon tarvetta.
   - Joustavaa tahtia (`pace` ja `hurry` yhdessä) ei kokeiltu käsin. Kiire poistui vaiheessa 6, ja vaikeus vaihtaa tahdin.
2. **Kaikki huoneet aktiivisina.** 13 huonetta vie 1,3 ms kierrokselta, joten lähialuetta ei tarvitse rajata noin 30 huoneella.
3. **Siirtymä tekoälylle.**
   - `travel` reunoilla toimii lohikäärmeelle ja lepakolle samoin kuin pelaajalle.
   - Jahti huoneesta toiseen toimii, kun lohikäärme muistaa pelaajan lähtöruudun.
   - Korjaukset: estävä saapuja tulee lähimpään vapaaseen ruutuun, ja `arrive`-käsittelijän siirto tehdään samassa toiminnossa.
4. **Kädessä oleva esine.**
   - `move` jokaisen askeleen jälkeen riittää, eikä liitosta tarvita.
   - Huoneesta toiseen esine kulkee kutsulla `travel(e, to: p)`.
5. **Usean ruudun esine.** Silta tehtiin yhden ruudun osista kuudella käsittelijällä. `shape` on suositus H1.
6. **Nielty pelaaja.**
   - Kamera ja näkökenttä seuraavat ylintä kantajaa sellaisenaan.
   - Vuoroton pelaaja tarvitsi `anytime`-komennon.
   - Tappiovalikon piti kestää `back` (H2).
7. **Reitinhaku.**
   - `path` huoneen sisällä riittää.
   - Karttojen välinen reitti on pelin asia, kuten tarkoitus on. Testin oma pelaaja hakee sen itse kartan muuttujista.
8. **Aikajanat reaaliajassa.**
   - Portti ja purema toimivat taustakohtauksina kierroksen kellolla.
   - Esitysajan kohtaus valikon alla tarvitsi web-työläiseltä kohtauksen tahdin.
   - Värin vaihto tuli `palette`-funktiona.

**Pienet korjaukset (P).** Tehty testin aikana. Tarkemmin vaiheiden löydöksissä.
- **Kieli ja funktiot:**
  - `dir_to`
  - paljas nimiö arvona
  - `travel(e, to: p)`
  - toistuva `as`
  - `list entity` -kenttä
  - listojen `+`
  - `add`- ja `remove`-kutsun komponenttinimi
  - `anytime`
  - pitkän `game`-polun kirjoitus entiteetin kenttään
- **Ajo:**
  - `e.at` kokoelmassa on `none`
  - herätys kokoelmasta kartalle
  - estävä saapuja
  - `arrive`-siirto samassa toiminnossa
  - `begin` ennen ensimmäistä vuoroa
  - alkuvalikon `game.choice` ja `game.choices`
  - valikkokomennon ja kohtauksen järjestys
- **Vakiokirjasto:**
  - `EDGE_STEP`, `EDGE_CROSSES`, `EDGE_TO` ja `EDGE_LEAVE`
  - `PASSABLE`
  - `BUMP_WALL`
- **Syöte:**
  - näpytys ilman vapautuksia
  - vapautus ennen ensimmäistä ajoa
  - kosketusnapit puskuriin
  - valikkonappi ilman vuoroa
- **Esitys:**
  - `sight room true`
  - valikon `cursor`
  - `palette`
  - web-työläisen tahti kohtauksen aikana
- **Speksi ja työkalut:**
  - D 7.5 pimeän tilen ohje
  - `rlml inspect` pisteellisellä karttanimellä
  - RS 6.4:n reunaesimerkki

**Suositukset (H).** Avoinna. Speksin kohdat on kirjattu avoimiin kysymyksiin.
- **H1. `shape`-komponentin kuvaus** (M 11).
  - Silta tarvitsi kuusi käsittelijää osien seuraamiseen, kulkuun huoneesta toiseen ja nostoon.
  - Kuvaus tarvitsee oman suunnitelmansa.
- **H2. Kohtauksen valikko, joka ei sulkeudu `back`-toiminnolla** (M 11).
  - Puhelimella napautus valikon viereen sulki tappiovalikon, ja pelaaja jäi vatsaan.
  - Kiertotie on silmukka, joka avaa valikon uudelleen.
- **H3. Esitysaikainen merkki** (M 11, esitysaikainen ulkoasu). `palette` vaihtaa värin mutta ei merkkiä.
- **H4. `tile` alueelle** (M 11). Yhden ruudun arvonta ja koko alueen `carve` sekoittuivat.
- **H5. Huoneen reunat luettelona** (STD 14). Lepakko käy reunat läpi neljällä kiinteällä haaralla.
- **H6. Golden-apurin nopeus.**
  - Apuri tallentaa ja lataa jokaisella odotuksella, joten pitkä odotusten läpipeluu on hidas: 130 odotusta vei 105 s debug-käännöksellä.
  - Tallennuksen tarkistus harvemmin, esimerkiksi joka kymmenennellä odotuksella, nopeuttaisi apuria. Asia koskee testejä, ei speksiä.
- **H7. Katoava tappiovalikko työpöydän selaimessa.**
  - Ei toistunut työläisen simulaatiossa, ja todennäköinen syy, lohikäärme aloitusruudussa, on korjattu.
  - Seurataan: jos vika palaa, kirjataan selain ja tapahtumajärjestys.

**Pelin avoimet kohdat.** Nämä eivät ole moottorin löydöksiä.
- Alkuperäisen vaikeuskytkimiä (`adjust`, lohikäärmeen miekan pelko `FEAR_SWORD`) ei tehty, koska vaikeus on nyt tahti.
- Valinnainen salahuone jäi tekemättä.
- Lukituksen pysähdystä seinään ei tarvittu, koska lukitus tulee vain pelaajan asetuksesta.

**Speksiin viety 10.12.2026:**
- H2 ja H4 moottorin avoimiin kysymyksiin.
- H3 esitysaikaisen ulkoasun kohtaan.
- H5 vakiokirjaston avoimiin kysymyksiin.
- RLML-tahdin ratkaistut kysymykset 3 ja 8 saivat Adventuren tuloksen, ja tahdin vaihe 5 kirjaa käsin kokeillun tuntuman.

Alla on alkuperäinen tehtävälista.

- Löydökset kuten aiemmissa toteutustesteissä: jokaisesta suositus (H) tai pieni korjaus (P).
- Vahvistetut päätökset viedään speksiin ja RLML-tahdin avoimiin kysymyksiin.

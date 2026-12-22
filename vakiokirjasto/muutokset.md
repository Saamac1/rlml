# RLML-vakiokirjasto (STD): muutokset

[RLML](../README.md) › [RLML-vakiokirjasto (STD)](README.md) › Muutokset

Uusin ensin. Lisää uusi merkintä listan alkuun.

**Muutokset 22.12.2026 (kielet ja modaalisynteesi):** tehosteiden pohjasoittimet `INSTR.STRING` ja `INSTR.MODAL` (luku [9](09-aanet-viestit-ja-tekstit.md)). `SFX.SWORD`, `SFX.CHEST`, `SFX.DOOR`, `SFX.COINS` ja `SFX.TRAVEL` soivat uusilla malleilla. Samoin `SFX.CHEST.EMPTY`, `SFX.DOOR_CLOSE`, `SFX.TRAVEL.DOWN`, `SFX.PICKUP`, `SFX.TREASURE`, `SFX.UNLOCK`, `SFX.HEAL` ja `SFX.CURSE`.

**Muutokset 19.12.2026 (äänipiiri):** MIDI-oletussoittimet `STD.INSTR.GM.*` ja rummut `STD.DRUMS.GM` (luku [9](09-aanet-viestit-ja-tekstit.md)). Tiedosto `lib/std/instruments.rlml` tehdään äänipiirin toteutuksen yhteydessä ([RLML-äänipiiri](../RLML-aanipiiri.md)).

**Muutokset 10.12.2026 (Adventuren raportti):** avoimiin kysymyksiin huoneen reunojen luettelo (luku [14](14-avoimet-kysymykset.md)).

**Muutokset 8.12.2026 (Adventuren vaiheen 6 palaute):** `STEP` siirtää naapuriin myös, kun askel reunaruudusta ulospäin ei pääse perille (`EDGE_LEAVE`), joten saapunut pääsee takaisin samasta kohdasta. Tapahtuma `BUMP_WALL(who, to)` kertoo askeleesta, jonka maasto estää (luku [4](04-tapahtumat.md)). Huoneen reunat siirtyivät moduuliin `lib/std/move.rlml`, koska `STEP` käyttää niitä (luvut [1](01-rajaus-periaatteet-ja-lataus.md) ja [5](05-komennot.md)).

**Muutokset 8.12.2026 (Adventuren vaiheen 5 löydökset):** korvattava kysely `EDGE_TO` antaa huoneen reunan naapurin, ja `EDGE_STEP` kysyy sitä. `STEP` kysyy tilen eston korvattavalta kyselyltä `PASSABLE` (luvut [5](05-komennot.md) ja [1.3](01-rajaus-periaatteet-ja-lataus.md#13-lataus-ja-moduulit)). Löydös Adventure-testistä ([RLML-adventure](../RLML-adventure.md)).

**Muutokset 8.12.2026 (reunan lähtöryhmä):** `EDGE_STEP` nimeää lähtöryhmän (`align: N` jne.), joten reunaruudulla voi olla muitakin nimiöitä, kuten portti (luku [5](05-komennot.md)).

**Muutokset 7.12.2026 (huoneen reunat):** uloskäyntimoduuli sai huonepelien reunat: käsittelijä `EDGE_STEP` siirtää reunan aukkoon (`N`, `S`, `E`, `W`) ulospäin astuvan naapurihuoneeseen, jonka kartan samanniminen muuttuja nimeää, ja korvattava kysely `EDGE_CROSSES` rajaa siirtyjät (luvut [5](05-komennot.md) ja [1.3](01-rajaus-periaatteet-ja-lataus.md#13-lataus-ja-moduulit)). Löydös Adventure-testistä ([RLML-adventure](../RLML-adventure.md)).

**Muutokset 7.12.2026 (tahti):** tahtipeli käyttää lepona `game`-lohkon `rest`-komentoa, tavallisesti `STD.WAIT`, kuten kiire ja seuraaminen. Talutushihna (`CAN_STEP`) on tahtipelissä oletuksena pois, koska estetty askel näyttäisi jumittumiselta ([RLML-tahti](../RLML-tahti.md)). Kirjaston koodi ei muutu.

**Muutokset 7.12.2026 (biomien nupit):** generaattoreilla on enemmän nuppeja (luku [10.3](10-generointi.md#103-biomit-ja-maailma)). Oletusarvoilla kartat ovat samat kuin ennen.
- Maaston korkeuserot: `RELIEF` saa nupit `relief` (tasainen–jyrkkä) ja `scale` (kumpareiden leveys), `HEIGHT` nupin `relief`. Yhden maaston kartoilla on molemmat nupit, saaristolla `relief` ja `islands`.
- `WORLD` ja `PAINT_WORLD` saavat nupit `islands`, `relief`, `warmth` ja `wetness`. Uusi funktio `SHIFT` siirtää kenttää kohti ääripäätä.
- Kartan koko on generaattorin parametreina `width` ja `height` (`size width x height`, RogueScript luku [8.1](../roguescript/08-generointi.md#81-generaattorit)). Generaattorien paikallinen korkeuskenttä on siksi nimeltään `ground`.
- Maalareille uusia nuppeja: järvet, lammet, lumi, laava, kivikot, kukkulat, palmut, pensaat, aluskasvillisuus, ruoho ja niityt.

**Muutokset 6.12.2026 (uudet biomit):** biomimoduulissa on neljä uutta biomia, ja maailma jakautuu kymmeneen biomiin (luku [10.3](10-generointi.md#103-biomit-ja-maailma)).
- Uudet maalarit `BIOME.TUNDRA` (tundra ja jäätikkö), `BIOME.MOUNTAINS` (vuoristo), `BIOME.JUNGLE` (sademetsä) ja `BIOME.SAVANNA` (savanni), sekä niiden kartat `TUNDRA_MAP`, `MOUNTAINS_MAP`, `JUNGLE_MAP` ja `SAVANNA_MAP`.
- `BIOME_OF` saa uudet rajat: korkea maa on vuoristoa ja korkein tuhkaerämaata, kylmin maa tundraa, ja kuuma maa jakautuu sademetsään ja savanniin. Sama siemen antaa siksi eri maailman kuin ennen.
- Uudet tilet `GRASS.dry`, `LICHEN`, `FOREST.jungle`, `FOREST.acacia`, `MOUNTAIN.peak`, `SCREE` ja `GLACIER` sekä piirre `STD.RUINS`.

**Muutokset 5.12.2026 (selite):** kysely `SEEN` luettelee näkyvien merkkien nimet paneelin selitettä varten. STD:n ja biomimoduulin merkeillä on selitetekstit (luku [9](09-aanet-viestit-ja-tekstit.md)).

**Muutokset 5.12.2026 (biomit ja maailma):** moduuli `lib/std/biomes.rlml` on tehty (luku [10.3](10-generointi.md#103-biomit-ja-maailma)).
- Uudet biomit: aavikko (`BIOME.DESERT`) sekä lehtimetsä ja niitty (`BIOME.WOODLAND`).
- `BIOME_OF` saa järjestyksessä haettavat rajat, ja sen avaimet ovat maalarien nimet.
- Ilmastokentät ja maalarit ovat `fn`-funktioita, koska ne käyttävät satunnaisia ytimiä. Moottori sallii ytimet generaattorin kutsumassa funktiossa (moottoridokumentti, luku [9.3](../moottori/09-moottorin-funktiot-ja-tapahtumat.md#93-funktiot)).
- `COLD`-funktion parametri on `pole`, koska `north` peittäisi suunnan.
- Uudet funktiot `RELIEF`, `PAINT_WORLD` ja `LAND_START`.
- Maailma on 256×120.
- Tilet saavat eston ja korkeuden. Uudet tilet ovat `SAND.dune`, `GRASS.meadow` ja `GRASS.flowers`.
- Siirtymävyöhyke ja lehti kerrallaan generoinnin saumat ovat avoimia kysymyksiä (luku [14](14-avoimet-kysymykset.md)).

**Korjaus 4.12.2026 (`TILE_SHARE`):** ehto vertasi osuutta sadalla kerrottuun määrään, vaikka `luku * prosentti` on jo osuus luvusta, joten 30 % tarkoitti käytännössä 0,3 %:a ja 70 % 0,7 %:a. Vertailu on nyt `h.count >= cells * min` (luku [10.1](10-generointi.md#101-ehdot-ja-mittarit)).

**Muutokset 4.12.2026 (korkeus):** askel maksaa noususta: vakio `CLIMB` (oletus 0) ja kysely `CLIMB_WAIT`, jota `STEP` odottaa ennen siirtoa (luku [5](05-komennot.md)).

**Muutokset 3.12.2026 (biomit ja merikartta):** valinnainen moduuli `lib/std/biomes.rlml` ja sen rajapinta: ilmastokentät, `BIOME_OF`, maalarit, generaattorit, `STD.WORLD`, tilet ja piirteet (luvut [1.3](01-rajaus-periaatteet-ja-lataus.md#13-lataus-ja-moduulit) ja [10.3](10-generointi.md#103-biomit-ja-merikartta)).

**Muutokset 3.12.2026 (generointi ajossa):** generointialgoritmit siirtyivät moottorin ytimiksi, ja luvun [10](10-generointi.md) koodi on nyt niiden normatiivinen kuvaus. Uudet ehdot ja mittarit `REACHABLE`, `TILE_SHARE`, `PATH_LENGTH` ja `DEAD_ENDS`.

**Muutokset 2.12.2026 (ajastin):** komponentti `TIMER(left, every)` ja tapahtuma `TIMER_DONE(e)` korvaavat moottorin poistetun `timer`-komponentin (luvut [3](03-komponentit-ja-oletuspelaaja.md) ja [4](04-tapahtumat.md)).

**Muutokset 2.12.2026 (yksin uloskäynnistä):** dialogissa `EXIT.LEAVE_OTHERS` on vaihtoehto `ALONE`, joka siirtää vain lähtijän ja sen vieressä olevat seuraajat (`TRAVEL_ALONE`). Ryhmä voi siis hajota eri kartoille, ja moottori pitää molemmat kartat aktiivisina. Kysymys on nyt "Lähdetäänkö koko ryhmänä vai yksin?" (luvut [5](05-komennot.md) ja [9](09-aanet-viestit-ja-tekstit.md)).

**Muutokset 26.11.2026 (hihna moottoriin):** `LEASHED` kutsuu moottorin kyselyä `leashed`, joten hihna noudattaa kameran suorakulmiota myös kiertävällä kartalla (luvut [5](05-komennot.md) ja [13](13-muutokset-muihin-dokumentteihin.md)). Avoimiin kysymyksiin lisättiin `LISTENER`, `SOLO`-haarat, `SWITCH` ja `AMMO` moottorin rajan kannalta (luku [14](14-avoimet-kysymykset.md)).

**Muutokset 25.11.2026 (dialogi uloskäynnillä):** kohtaukset toimivat, joten `USE_EXIT` käynnistää taas dialogin `EXIT.LEAVE_OTHERS`, kun muut jäsenet ovat kaukana. Väliaikainen viesti `MESSAGE.EXIT.OTHERS_AWAY` poistuu (luvut [5](05-komennot.md), [9](09-aanet-viestit-ja-tekstit.md) ja [14](14-avoimet-kysymykset.md)).

**Muutokset 25.11.2026 (ryhmä uloskäynnillä):** kunnes kohtaukset toimivat, `USE_EXIT` kirjoittaa viestin `MESSAGE.EXIT.OTHERS_AWAY` ja epäonnistuu, kun muut jäsenet ovat kaukana, sen sijaan että käynnistäisi dialogin `EXIT.LEAVE_OTHERS`. Aiemmin peli kaatui siihen (luvut [5](05-komennot.md), [9](09-aanet-viestit-ja-tekstit.md) ja [14](14-avoimet-kysymykset.md)).

**Muutokset 25.11.2026 (portaat askeleella):**
- `EXIT`-komponentilla on kenttä `step`. Istuimen jäsen, joka astuu tällaisen uloskäynnin ruutuun, käyttää sitä (`EXIT_STEP`).
- `TAKE_EXIT`-komennon runko on ydin `USE_EXIT`.
- `EXIT_CELL` on valmis `walk_avoid`-kysely.
- Kirjattiin avoin kysymys siitä, miten muut kuin jäsenet käyttävät portaita, kun moottori ajaa useaa aktiivista karttaa (luvut [3](03-komponentit-ja-oletuspelaaja.md), [5](05-komennot.md), [8](08-kasittelijat.md) ja [14](14-avoimet-kysymykset.md)).
- Minipelin portaat toimivat askeleella, ja sen napeista poistuivat portaat ja ohita (luku [12](12-minipeli-std-lla.md)).

**Muutokset 25.11.2026 (minipelin kosketusnapit):** minipelissä on pystyssä olevan puhelimen asettelu `PHONE` kosketusnappeineen, `walk STD.MOVE` karttaa napauttamalla kävelyyn ja taukovalikon `SAVE` (luku [12](12-minipeli-std-lla.md)).

**Muutokset 17.11.2026 (seurattava):** `LEADER_OF` antaa ensin lähimmän ihmisen ohjaaman jäsenen (`controlled`) ja vasta sitten lähimmän muun jäsenen, joten `follow` ei ala seurata toisen istuimen seuraajaa, joka seisoo yhtä lähellä (luku [6.1](06-tekoaly.md#61-seuraaja)).

**Muutokset 8.11.2026 (ohjaus lyhyillä vuoroilla):** `LEADER_OF`, `WAIT` ja `FOLLOWER` moottorin seuraamisen kenttinä `leader`, `rest` ja `follow_ai` (luku [6.1](06-tekoaly.md#61-seuraaja)).

**Muutokset 7.11.2026 (tanssijumi):** `STEP` ei vaihda paikkaa kahden ihmisen ohjaaman hahmon välillä (`controlled`), joten samaan suuntaan kulkevat pelaajat eivät jää vaihtamaan paikkaa keskenään (luku [5](05-komennot.md)).

**Muutokset 7.11.2026 (ryhmäesimerkki):** paikanvaihto ystävän kanssa ei enää esty törmääjän omasta estosta (`except: actor`, luku [5](05-komennot.md)), ja `LEADER_OF` ei anna jäsenelle johtajaksi jäsentä itseään (luku [6.1](06-tekoaly.md#61-seuraaja)).

**Muutokset 6.11.2026 (moninpeli):** `SPAWN_PLAYER` luo hahmon jokaiselle istuimelle, `JOIN_PLAYER` liittyvälle ja `PART_PLAYER` tekee poistuvan istuimen jäsenistä seuraajia (luvut [6.1](06-tekoaly.md#61-seuraaja) ja [8](08-kasittelijat.md)). `LEADER_OF` palauttaa ilman kohdetta lähimmän jäsenen (luku [6.1](06-tekoaly.md#61-seuraaja)). Talutushihna `LEASHED`, paikanvaihto jäsenen kanssa, ryhmän `TAKE_EXIT` ja `GROUP_ARRIVAL` sekä `SWITCH` ja `SWITCH.PREV` ovat uusia (luku [5](05-komennot.md)). Jäsenet eivät suutu toisiinsa (`PROVOKE`, luku [7](07-suhteet-ja-vihamielisyys.md)). `WITNESSED` käyttää yhteistä näkökenttää, viestit nimeävät jäsenen, kun pelaajia on useampi (`SOLO`, `ALLY_PICKUP`, `ALLY_DROP`), ja kuuloviesti kirjataan kerran ajanhetkessä ryhmälle (luvut [8](08-kasittelijat.md) ja [9](09-aanet-viestit-ja-tekstit.md)). Moduulit ja prioriteetit ovat luvuissa [1.3](01-rajaus-periaatteet-ja-lataus.md#13-lataus-ja-moduulit) ja [2](02-prioriteettivyohykkeet.md), avoimet kysymykset luvussa [14](14-avoimet-kysymykset.md).

**Muutokset 31.10.2026 (ajon ensimmäinen versio):** viestien järjestys kuolemassa on avoin kysymys (luku [14](14-avoimet-kysymykset.md)). Minipelin luolat ovat valaistuja (`default … lit`, luku [12](12-minipeli-std-lla.md)).

**Muutokset 31.10.2026 (tyyppitarkistus):** `SPAWN_PLAYER` ottaa hallintaan kortista syntyneen kokoelman ensimmäisen jäsenen (`spawn(…).first`), koska kortin `spawn` palauttaa kokoelman ja `control` ottaa entiteetin (luku [8](08-kasittelijat.md); moottoridokumentti, luku [9.3](../moottori/09-moottorin-funktiot-ja-tapahtumat.md#93-funktiot)).

**Muutokset 31.10.2026 (lataajan ensimmäinen versio):** STD on tiedostoina kansiossa `lib/std/`. `FLEE`-komennon parametri on taulukossa `threat` kuten koodissa, koska `from` on parametrin lähteen avainsana (luku [5](05-komennot.md)). Lataajan löytämät avoimet kohdat ovat luvussa [14](14-avoimet-kysymykset.md).

**Muutokset 30.10.2026 (kielitiedoston otsikko):** STD:n kielitiedosto alkaa rivillä `language fi` (luku [9](09-aanet-viestit-ja-tekstit.md)). Minipeli on kokonaisena kansiossa `esimerkit/mini/` karttoineen, ja luku [12](12-minipeli-std-lla.md) viittaa siihen eikä enää testidokumenttiin.

**Muutokset 25.10.2026 (robotfindskitten-toteutustesti):** moduulin `move` riippuvuudet ovat relations, combat ja sound (luku [1.3](01-rajaus-periaatteet-ja-lataus.md#13-lataus-ja-moduulit)). Oletussuhteen ja paikanvaihdon sääntö on kirjattu törmäykseen (luku [5](05-komennot.md)), ja paikanvaihdon ehto on avoin kysymys (luku [14](14-avoimet-kysymykset.md)).

**Muutokset 25.10.2026 (Rogue-toteutustesti):** tapahtumat `HIT` ja `DIED` sekä funktio `HURT` saavat viimeiseksi parametrin `cause`, jonka käsittelijä saa jättää pois (luvut [4](04-tapahtumat.md) ja [8](08-kasittelijat.md)). Liikkeen ja iskun säännöt ovat ytimissä `CAN_STEP`, `BLOCKER`, `DO_STEP` ja `STRIKE`, joita `STEP`, `ATTACK` ja pelin omat silmukat kutsuvat (luku [5](05-komennot.md)). `PICK_UP` siirtää esineen kutsulla `move(…, to:)` (luku [5](05-komennot.md)).

**Muutokset 25.10.2026 (Ultima 1 -toteutustesti):** seuraajan tekoäly `FOLLOWER` ja komponentti `FOLLOW` moduulissa `lib/std/ai.rlml` (luku [6.1](06-tekoaly.md#61-seuraaja)).

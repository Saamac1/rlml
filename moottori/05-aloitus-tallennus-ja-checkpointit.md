[RLML](../README.md) › [RLML-moottorin vastuut](README.md)

# 5. Aloitus, tallennus ja checkpointit

## 5.1 Uusi peli

Uuden pelin tila on laskettu oletustallennus, checkpoint 0 ([D 3.3](../dataformaatit/03-tiedostot-ja-include.md#33-aloitus), [RS 10](../roguescript/10-aloitus-ja-checkpointit.md)). Moottori laskee sen järjestyksessä:

1. siemen: `game`-lohkon `seed`, tai uusi arvottu siemen, jos kenttä puuttuu; käyttöliittymä näyttää arvotun siemenen, jotta saman pelin voi pelata uudelleen, ja kehitystyökalut (`rlml run`, `inspect`, `bench`, `gen`) aloittavat toistettavasti siemenestä 1,
2. profiilin tilannekuva: moottorin profiilitiedosto tai, jos sitä ei ole, `profile`-lohkon alkuarvot (luku [5.6](#56-profiili)),
3. `shuffled`-pakkojen sekoitus täysien nimien aakkosjärjestyksessä,
4. `game`-lohkon alkuarvot ja kokoelmien täyttö,
5. aloituskartan valinta (`start` kartta, pakka tai taulu) kenttään `game.start`,
6. aloituskartan lataus: legend tai generaattori, `with`-entiteetit, kokoelmien täyttö ja kerrosten `fill`,
7. aloituskohdan haku (`at` tai nimiö `START`) ruutujoukoksi kenttään `game.at`,
8. aloituskartan lähialue: `neighbors`-kyselyn kartat ladataan ([D 3.3](../dataformaatit/03-tiedostot-ja-include.md#33-aloitus), luku [6.1.10](06-ajo.md#6110-istuimet-ja-ryhmä)), joten `begin` näkee niiden entiteetit,
9. tapahtuma `begin`, jonka käsittelijät luovat pelaajan ja kutsuvat `control` ([RS 10.1](../roguescript/10-aloitus-ja-checkpointit.md#101-aloitus)). `begin` päättyy kuten toiminto: sen `travel`-kutsut tehdään ennen ensimmäistä vuoroa (luku [6.1.7](06-ajo.md#617-toiminto)). Moninpelissä liitetyt istuimet ovat tiedossa ennen tätä vaihetta, ja liitettyjen istuinten määrä kuuluu aloituksen syötteisiin kuten profiili (luku [8.2](08-syote.md#82-istuimet-ja-laitteet)). Samoin pelin alkuvalikon kohta, josta peli aloitettiin, on kentässä `game.choice` ([D 3.3](../dataformaatit/03-tiedostot-ja-include.md#33-aloitus)), ja tallennus säilyttää sen.

Aloituksessa `game.time` on 0. Kartan latauksessa syntyneet toimijat saavat ensimmäisen herätyksensä hetkeen 0 + viive(oletushinta), ja `control` antaa pelaajalle herätyksen hetkeen 0 (luku [6.1.2](06-ajo.md#612-toimijat-ja-ajoitin)).

Checkpoint 0 on tila `begin`-käsittelijöiden jälkeen. Jonoon laitetut etualan kohtaukset kuuluvat siihen nimenä ja argumentteina. Uutta peliä varten checkpointia 0 ei tallenneta etukäteen, vaan moottori laskee sen datasta, siemenestä ja profiilista. Kun peli on alkanut, checkpoint 0 tallentuu pelin mukana (luku [5.3](#53-checkpointit)). Datan muutokset näkyvät siksi heti uudessa pelissä.

## 5.2 Tallennus

- **Tilannekuva.** Tallennus sisältää koko tilan (luku [3.1](03-pelin-tila.md#31-tilan-osat)), myös `game`-kentät, pelaajan ja istuimet, ajoituksen ja profiilin näkymän. Laitteet eivät kuulu tallennukseen (luku [8.2](08-syote.md#82-istuimet-ja-laitteet)). Ladattu peli käyttää siksi aloitushetken `game`-arvoja, vaikka data tai pelaajan `overrides/` olisi sen jälkeen muuttunut. Muoto on moottorin oma, ja tiedostot ovat käyttäjädatakansion `saves/`-kansiossa.
- **Tallennuskohta.** Pelaaja voi tallentaa vain toimintojen välissä, käytännössä silloin, kun moottori odottaa pelaajan syötettä (luku [6.1.7](06-ajo.md#617-toiminto)). Etualan kohtauksen, dialogin ja `open`-valikon aikana tallennus on estetty. Moottori voi tallentaa kohtausta edeltävän tilan automaattisesti (luku [5.4](#54-automaattinen-tallennus)).
- **Kohtauksista kuvaus.** Pysyvä tila muuttuu vasta kokonaisen toiminnon lopussa, joten moottori tallentaa kohtauksista vain kuvauksen ([RS 11.1](../roguescript/11-tallennus-ja-korvaaminen.md#111-tallennus)). Ainoa tallennettava suorituskohta on odottavan komennon polku (luku [6.1.6](06-ajo.md#616-monivaiheinen-komento)):

| Rakenne | Tallennetaan |
| --- | --- |
| etualan kohtaus, dialogi ja open-valikko | ei mitään: tallennus on estetty, ja automaattinen tallennus ottaa kohtausta edeltävän tilan (luku [5.4](#54-automaattinen-tallennus)) |
| jonossa oleva etualan kohtaus | nimi ja argumentit |
| kohtausten käynnistyslaskuri | seuraava järjestysnumero esityksen virralle (luku [4.1](04-satunnaisuus-ja-toistettavuus.md#41-satunnaisvirrat)) |
| taustakohtaus | kahva, nimi, argumentit, `scope`, `bind`, kellon arvo ja silmukoiden vaiheet; `realtime`-kohtauksen kello on esitystä, joten se alkaa ladattaessa alusta |
| pakka | nostopinon järjestys ja poistopakka |
| taulu | ei mitään |
| ajoitus | `game.time`, herätysjono järjestysnumeroineen, seuraava järjestysnumero ja karttojen kellot (luku [6.1.8](06-ajo.md#618-aktiiviset-kartat-ja-jäädytys)) |
| kiire | `game.hurry`, kiireen aika; ajastimen kulunut aika ei tallennu, joten ladattu peli aloittaa odotuksen alusta (luku [6.1.2](06-ajo.md#612-toimijat-ja-ajoitin)) |
| tahti | `game.pace`; syötepuskurit ja aikataulun ankkuri eivät tallennu, koska tallennus tehdään pysähdyksessä, joten ladattu peli aloittaa aikataulun alusta (luku [6.1.2](06-ajo.md#612-toimijat-ja-ajoitin)) |
| odottava komento (`wait N`, `wait scene`, `wait confirm` tai `open`) | nimi, rungon tiiviste, argumentit, paikalliset nimet, suorituskohta rakenteellisena polkuna ja `wait N` -odotuksessa jatkoherätys (luku [6.1.6](06-ajo.md#616-monivaiheinen-komento)) |
| checkpoint | viimeisin checkpoint tilannekuvana (luku [5.3](#53-checkpointit)) |
| muutetut ruudut | jokaisen pelin muuttaman ruudun alkuperäinen arvo kerroksittain; kartan lataus tai generointi ei ole muutos, ja ruutu, joka palaa alkuperäiseen arvoonsa, poistuu listasta (luku [5.7](#57-uudelleenlataus-kehitystilassa)) |
| keskeneräinen tweeni pelin ajan taustakohtauksessa | jäljellä oleva reitti tai ruudut ([RS 9.1](../roguescript/09-kohtaukset-ja-aikajanat.md#91-rivi)) |
| profiili | aloitushetken tilannekuva ja pelikerran omat kirjoitukset (luku [5.6](#56-profiili)) |
| kuollut kahva | laji ja tuhohetken nimi (luku [9.5](09-moottorin-funktiot-ja-tapahtumat.md#95-ilmentymän-elinkaari-ja-komponentit)) |
| äänet ja kuulo | soivat äänet ja kuulijoiden herätysvälit (luku [3.1](03-pelin-tila.md#31-tilan-osat)) |
| pelaajan viimeinen näkökenttä | ruudut, kun pelaajaa ei ole (luku [7.2](07-esitys.md#72-kartan-piirtäminen)) |
| viestiloki | lokin muistissa olevat viestit (`history`, [D 11.4](../dataformaatit/11-kayttoliittyman-data.md#114-viestit-ja-loki)); ne ovat esitystä eivätkä vaikuta ajoon, mutta ladattu peli näyttää ne lukunäkymässä |
| syöteloki | ei mitään: tallennus on lähtötila, ja ladattu peli aloittaa uuden lokin (luku [4.4](04-satunnaisuus-ja-toistettavuus.md#44-syöteloki)) |

- **Lataus.** Ladattu peli jatkaa tilannekuvasta. Tapahtuma `begin` ei laukea. Odottava komento jatkaa suorituskohdastaan, tai se hylätään, jos komennon runko on muuttunut tallennuksen jälkeen (luku [6.1.6](06-ajo.md#616-monivaiheinen-komento)).

**Tallennuksen rajaus.** Kartan otsikon määre `nosave` ([D 8.1](../dataformaatit/08-kartat-ja-prefabit.md#81-karttatiedosto)) estää pelaajan oman tallennuksen ja `quit`-tallennuksen, kun pelaaja on kartalla, moninpelissä kun yksikin jäsen on kartalla, ja valikon `save`-kohta näkyy himmennettynä. Automaattinen tallennus ja checkpoint noudattavat kohtiaan normaalisti.

## 5.3 Checkpointit

- `checkpoint()` ottaa tilannekuvan, mukaan lukien pelin virran tilan ja ajoituksen. Kuva otetaan sen toiminnon lopussa, jossa kutsu tehtiin (luku [6.1.7](06-ajo.md#617-toiminto)). Milloin sitä kutsutaan, on logiikan päätös. Viimeisin checkpoint kuuluu tallennukseen, joten `rollback()` toimii myös ladatussa pelissä. Checkpoint 0 tallentuu samoin, kun peli on alkanut.
- `rollback()` lataa viimeisimmän checkpointin sellaisena kuin se tallennettiin. Istuintaulu palautuu checkpointin mukaiseksi. Istuin, joka on liitetty checkpointin jälkeen, säilyy liitettynä tyhjänä, eivätkä laitteet muutu. Lataus tehdään toiminnon lopussa, joten käynnissä oleva käsittelijäketju ajetaan loppuun. Jos sama toiminto kutsuu molempia, viimeinen kutsu ratkaisee. Profiilin kirjoitukset eivät peruunnu (luku [5.6](#56-profiili)). Viestiloki on esitystä eikä palaa checkpointin mukaiseksi, joten pelaaja näkee yhä, mitä ennen paluuta tapahtui. Matkat ja ennakkokäskyt päättyvät (luku [8.1](08-syote.md#81-hiiri)).
- Moottori ei päätä, mitä kuolemassa tapahtuu, eikä kuolema päätä peliä. Kun pelaajaa ei ole, maailma jatkaa kulkuaan (luku [6.1.2](06-ajo.md#612-toimijat-ja-ajoitin)), ja pelistä poistutaan taukovalikosta (luku [8](08-syote.md)).

## 5.4 Automaattinen tallennus

Moottori tallentaa pelin automaattisesti kohdissa, jotka peli valitsee. Paikkamäärä ja kohdat ovat dataa ([D 3.4](../dataformaatit/03-tiedostot-ja-include.md#34-automaattinen-tallennus-autosave)), ja logiikka voi pyytää tallennuksen funktiolla `autosave()`.

- **Paikat.** `slots 0` ei tallenna automaattisesti. `slots 1` on permadeath: yksi paikka, jonka jokainen tallennus korvaa, ja pelaajan oma `save` tallentaa samaan paikkaan ja lopettaa pelin, moninpelissä kaikilta istuimilta. `slots N` on pino: uusin menee päälle, ja vanhin putoaa pois, kun paikat ovat täynnä. Pelaajan omat tallennukset ovat silloin omissa paikoissaan pinon ulkopuolella. Omien paikkojen määrä on autosave-osion manual N (oletus 3, 0 = ei omaa tallennusta). Oma tallennus menee ensimmäiseen vapaaseen omaan paikkaan ja paikkojen ollessa täynnä vanhimpaan. quit noudattaa riviä quit: save (oletus) tallentaa moodissa 0 omaan lopetuspaikkaansa ja moodissa N pinoon, none ei tallenna. Moodissa 1 oma tallennus ja quit käyttävät aina ainoaa paikkaa. Ilman autosave-osiota pätevät slots 0 ja oletukset.
- **Lukitus.** Paikkamäärä luetaan uuden pelin alussa ja tallentuu pelikerran mukana, joten `overrides/` ei muuta sitä kesken pelin. Tallennuskohdat luetaan aina datasta.
- **Rajalla.** Automaattinen tallennus tehdään aina toimintojen rajalla, joten tila on eheä. Kohdat ovat:

| Kohta | Milloin |
| --- | --- |
| `input` | moottori odottaa pelaajan syötettä; `every N` tallentaa joka N:nnellä kerralla, ja moninpelissä kaikkien istuinten odotukset lasketaan yhteen |
| `scene` | ennen etualan kohtausta, dialogia tai `open`-valikkoa |
| `checkpoint` | kun `checkpoint()` toteutuu toiminnon lopussa |
| `arrive` | pelaaja saapuu kartalle, myös `travel`-kutsulla nykyiseen karttaan (luku [6.7](06-ajo.md#67-siirtyminen-kartalta-toiselle)); ryhmän siirto tallentaa kerran toiminnossa |

- **Logiikka.** `autosave()` tehdään toiminnon lopussa kuten `checkpoint()`. Monta pyyntöä samassa toiminnossa tuottaa yhden tallennuksen.
- **Haarautuminen.** Kun pelaaja lataa pinosta vanhemman tallennuksen ja jatkaa, uudemmat tallennukset jäävät pinoon. Pino järjestyy kirjoitusajan mukaan.
- **Kirjoitus.** Moottori ottaa tilannekuvan rajalla ja kirjoittaa sen taustalla. Jos uusi tallennus pyydetään ennen kuin edellinen on kirjoitettu, välissä oleva jätetään kirjoittamatta. Tiedosto kirjoitetaan ensin väliaikaisena ja nimetään lopuksi oikeaksi, joten kaatuminen ei jätä rikkinäistä tallennusta.
- **Kohtaus ladattaessa.** Kohtausta edeltävä tallennus sisältää jonossa olevan kohtauksen tai sitä odottavan komennon, joten ladattaessa kohtaus ajetaan alusta. Odottava komento jatkaa `wait scene`-, `wait confirm`- tai `open`-kohdastaan (luku [6.1.6](06-ajo.md#616-monivaiheinen-komento)).

## 5.5 Tallennuksen poisto

`delete_save(kohde)` poistaa tallennuksia. Se tehdään toiminnon lopussa kuten `checkpoint()`.

| Kohde | Mitä poistetaan |
| --- | --- |
| `checkpoint` | viimeisin checkpoint; sen jälkeen `rollback()` ei tee mitään ja kirjaa ajon varoituksen |
| `auto` | pelikerran automaattiset tallennukset (moodissa 1 ainoa paikka); automaattinen tallennus loppuu tältä pelikerralta, eikä `quit` moodissa 1 tallenna |
| `all` | molemmat |

Pelaajan omat tallennukset (moodi N) jäävät aina, samoin profiili (luku [5.6](#56-profiili)). Funktiota kutsuu logiikka, esimerkiksi permadeath-pelin kuolemassa (`delete_save(all)`) tai valikon kohdassa, jolla pelaaja poistaa oman checkpointinsa (`delete_save(checkpoint)`).

## 5.6 Profiili

Profiili on pelin pysyvä tila pelikertojen yli ([D 3.5](../dataformaatit/03-tiedostot-ja-include.md#35-profiili-profile), [RS 10.4](../roguescript/10-aloitus-ja-checkpointit.md#104-profiili-profile)). Moottori omistaa sen tallennuksen kokonaan.

- **Tiedosto.** Moottori kirjoittaa profiilin käyttäjädatakansioon asetusten viereen (`<käyttäjädata>/PELI/profile`, [D 3.2](../dataformaatit/03-tiedostot-ja-include.md#32-pelaajan-oma-data)) omassa muodossaan. Profiili ei ole RLML:ää, joten `overrides/` ja modit eivät paikkaa sitä.
- **Suojaus.** Tiedostossa on tarkistussumma, joka lasketaan sisällöstä ja pelin nimestä. Jos summa ei täsmää, moottori kirjaa ajon varoituksen, nimeää tiedoston varmuuskopioksi ja aloittaa profiilin alkuarvoista. Suojaus estää helpon muokkauksen, ei määrätietoista.
- **Alkuarvot ja rakenne.** Ilman tiedostoa profiili saa `profile`-lohkon alkuarvot. Kun data lisää komponentin tai kentän, moottori lisää sen olemassa olevaan profiiliin oletusarvoineen. Datasta poistettu komponentti säilyy tiedostossa näkymättömänä, kunnes se palaa tai profiili nollataan.
- **Näkymä pelikerrassa.** Uuden pelin alussa moottori ottaa profiilista tilannekuvan (luku [5.1](#51-uusi-peli)). Pelikerta lukee tilannekuvaa ja omia kirjoituksiaan, eikä se näe muiden pelikertojen myöhempiä muutoksia. Näkymä tallentuu pelikerran mukana (luku [5.2](#52-tallennus)), joten ladattu peli ja sen toisto toimivat samoin toisella koneella.
- **Kirjoitus.** Logiikan kirjoitus profiiliin näkyy pelikerran näkymässä heti, ja moottori kirjoittaa sen profiilitiedostoon toiminnon lopussa kuten `autosave()` (luku [6.1.7](06-ajo.md#617-toiminto)). Moottori kirjoittaa vain pelikerran muuttamat kentät tiedostoon sellaisena kuin se on kirjoitushetkellä, joten toisen pelikerran kentät säilyvät. Etualan kohtauksessa kirjoitus tehdään luonnoksen kirjauksessa. Tiedosto kirjoitetaan väliaikaisena ja nimetään lopuksi oikeaksi kuten tallennus (luku [5.4](#54-automaattinen-tallennus)).
- **Pysyvyys.** `rollback`, `delete_save` ja pelikerran lataus eivät peru profiilin kirjoituksia tiedostosta. Vanhan tallennuksen lataus palauttaa pelikerran oman näkymän, mutta profiilitiedosto säilyy.
- **Nollaus.** Profiilin voi nollata vain moottorin valikosta, ei logiikasta.

## 5.7 Uudelleenlataus kehitystilassa

Kehitystilassa (`rlml play --dev`) pelin tiedostot voi ladata uudelleen kesken pelin. Julkaistu peli ja selainversio eivät lataa uudelleen.

- **Hetki.** Lataus tehdään toimintojen välissä, kun tallennuskin olisi sallittu: ei etualan kohtauksen, dialogin eikä `open`-valikon aikana (luku [5.2](#52-tallennus)). Pyyntö odottaa siihen asti.
- **Tarkistus.** Moottori lataa ja tarkistaa kaikki tiedostot uudelleen. Jos tulee latausvirhe, vanha versio jää voimaan ja virheet näytetään.
- **Tila säilyy.** Pelin tila siirtyy uuteen versioon kuten tallennuksen latauksessa. Komennot, käsittelijät, tekoälyt, kyselyt ja tekstit vaihtuvat seuraavasta toiminnosta alkaen. Määrittelyjen muutokset koskevat vain uusia ilmentymiä.
- **Odottava komento**, jonka rungon tiiviste muuttui, hylätään varoituksella (luku [6.1.6](06-ajo.md#616-monivaiheinen-komento)).
- **Taustakohtaus**, joka on käynnissä, jatkaa vanhalla aikajanallaan loppuun, ja uudet käynnistykset käyttävät uutta.
- **Kartat** yhdistetään uuteen piirrokseen muutettujen ruutujen avulla (luku [5.2](#52-tallennus)). Ruutu, jota peli ei ole muuttanut, saa uuden piirroksen arvon. Pelin muuttama ruutu säilyy. Jos piirroksen arvo on muuttunut ruudussa, jonka peli on muuttanut, pelin arvo jää voimaan ja siitä tulee varoitus. Ruutujen omat korkeudet ([D 7.5](../dataformaatit/07-tilet-maastokerrokset-tilejoukot-ja-ominaisuudet.md#75-tilen-ominaisuudet-tiles)) yhdistetään samoin: korkeus, jota peli ei ole muuttanut (`set_height`), tulee uudesta piirroksesta, ja pelin muuttama säilyy, myös poistettu. Nimiöt tulevat uudesta piirroksesta, ja kadonneesta nimiöstä tulee varoitus. Lopuksi moottori varoittaa entiteetistä, jonka oma ruutu estää sen liikkeen. Piirroksen uudet `with`-entiteetit syntyvät vain kartan ensimmäisessä latauksessa.
- **Tallennuksen lataus.** Samat yhdistämisen säännöt ja varoitukset pätevät, kun tallennettu peli ladataan ja kartan piirros on muuttunut tallennuksen jälkeen.
- **Syöteloki** alkaa latauksesta uuden jakson (luku [4.4](04-satunnaisuus-ja-toistettavuus.md#44-syöteloki)).
- **Kehitysmodit** ([D 3.6](../dataformaatit/03-tiedostot-ja-include.md#36-kehitysmodit-dev)). Aktiivisten modien vaihto on uudelleenlataus. Tallennus kirjaa aktiiviset modit tiivisteineen. Jos tallennuksen lataa ilman samoja modeja, lataus varoittaa ja peli jatkuu nykyisillä määrittelyillä.
- **Inspectorin muokkaus.** Kehitystilassa inspector voi kirjoittaa arvon polulla: `game`-lohkon tai entiteetin komponentin kenttään (`entity#12.HP.now`) tai odottavan komennon paikalliseen nimeen (`wait#12.locals.target`). Kirjoitus tehdään toimintojen välissä kuten tallennus, ja arvo tarkistetaan kentän tyypin mukaan. Muokkaus on syötelokin rivi (luku [4.4](04-satunnaisuus-ja-toistettavuus.md#44-syöteloki)), ja tallennus merkitään inspectorilla muokatuksi. Määrittelystä tuleva entiteetin kentän arvo voidaan kirjoittaa myös `patch`-riviksi kehitysmodiin ([D 3.6](../dataformaatit/03-tiedostot-ja-include.md#36-kehitysmodit-dev)), jolloin uudet ilmentymät saavat sen. Ilmentymän oma, pelin aikana muuttunut tila ei ole määrittelyä.
- **Breakpointit ja askellus.** Kehitystilassa breakpoint pysäyttää pelin ennen RogueScript-rivin lausetta. Se asetetaan muodossa `TIEDOSTO:RIVI`, ja tiedoston voi nimetä polun lopulla. Rivi, jolla ei ole lausetta, siirtyy saman määrittelyn seuraavaan lauseeseen.
  - Pysähdys näyttää paikan, kutsuketjun ja rungon nimet arvoineen.
  - Tilaa voi lukea mutta ei kirjoittaa, koska toiminto on kesken.
  - Askellus perustuu kutsusyvyyteen (`game.call_depth`): *into* pysähtyy seuraavaan lauseeseen, *over* seuraavaan saman tai kutsujan rungon lauseeseen ja *out* seuraavaan kutsujan lauseeseen.
  - Pysähdys ei muuta tilaa eikä syötelokia, joten peli ja sen toisto ovat samat kuin ilman breakpointteja.
- **Olemassa olevien päivitys.** Kun modi on merkitty `update existing`, lataus päivittää myös jo luotujen ilmentymien kentät, jotka modi muuttaa. Päivitys koskee vain kenttiä, joiden arvo on yhä vanhan määrittelyn mukainen, joten peli ei ole muuttanut niitä: haavoittuneen rotan `HP` ei palaudu. Muuten määrittelyjen muutokset koskevat vain uusia ilmentymiä.

---

← [4. Satunnaisuus ja toistettavuus](04-satunnaisuus-ja-toistettavuus.md) · [Sisällys](README.md) · [6. Ajo](06-ajo.md) →

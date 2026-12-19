# sfxlab – suunnitelma

Tämä on suunnitelma ja ohje Claude Codelle. Siinä kuvataan kehitystyökalu `rlml sfxlab`, joka tekee malliäänestä tai olemassa olevasta tehosteesta valittavan setin `sfx`-ehdokkaita ([D 12.5](dataformaatit/12-aanten-ilmoitukset.md#125-tehosteet-sfx)) ja iteroi valinnan pohjalta eteenpäin. Työkalu tehdään äänipiirin ([RLML-äänipiiri](RLML-aanipiiri.md), `crates/rlml-audio`) jälkeen, koska se renderöi ehdokkaat samalla piirillä kuin peli.

## Tavoite

1. **Malliäänestä tehoste.** WAV-, OGG- tai MP3-tiedostosta tulee `sfx`-lohko, joka kuulostaa mallilta piirin keinoin.
2. **Monimutkaiset äänet chiptuneksi.** Lasi, räjähdys, eläin tai kone mallinnetaan osasävelinä, kaistoina tai aaltotauluina ja karkeistetaan chiptune-tyyliin säädettävästi.
3. **Valinta ja iterointi.** Ohjelma ehdottaa 8–9 erilaista ehdokasta, pelintekijä valitsee parhaan, ja seuraava kierros muuntelee sitä.
4. **Tulos on dataa.** Valinta kirjoitetaan peliin tavallisena `sfx`-lohkona, jota voi muokata käsin. Ehdokas soi työkalussa täsmälleen kuten pelissä.

## Käyttö

```
rlml sfxlab PELI malli.wav [--as SFX.NIMI] [--to sfx/lasi.rlml]
rlml sfxlab PELI --from SFX.DOOR
```

- Ensimmäinen muoto analysoi malliäänen ja tekee siitä ensimmäisen setin.
- `--from` aloittaa pelin olemassa olevasta tehosteesta ilman mallia, jolloin työkalu on pelkkä muuntelija.
- Lopuksi työkalu kirjoittaa valitun lohkon tiedostoon (`--to`, oletus `sfx/sfxlab.rlml`) ja näyttää muutoksen diffinä ennen kirjoitusta, kuten `rlml mod merge` ([KEHITYSTYOKALUT](KEHITYSTYOKALUT.md)). Olemassa oleva nimi korvataan vain hyväksynnällä.

**Näkymä** on päätenäkymä:

```
 malli: lasi.wav  0,82 s          kierros 3   karkeistus ▮▮▮▮▮▯▯▯ chip
 ─────────────────────────────────────────────────────────────────────
 0  malli        ▁▃█▇▅▄▃▂▂▁▁▁
 1  ★ valittu    ▁▃█▆▅▄▂▂▁▁▁▁   etäisyys 0,21   vokooderi 8 kaistaa
 2               ▁▄█▇▄▃▂▁▁▁▁▁   0,24            + pulssi C6
 3               ▁▃█▇▆▅▄▃▂▁▁▁   0,26            pidempi häntä
 …
 9               ▂▅█▅▃▂▁▁▁▁▁▁   0,41            3 osasäveltä, arpeggio
 ─────────────────────────────────────────────────────────────────────
 0–9 kuuntele  enter valitse  m muuntele  +/− muuntelun voima
 l lukitse kerros  c karkeistus  x risteytä  u kumoa  t teksti  w tallenna
```

- `0` soittaa mallin ja `1`–`9` ehdokkaat. Vertailu kannattaa tehdä samalla voimakkuudella, joten työkalu normalisoi kuuntelun.
- `enter` valitsee ehdokkaan, ja `m` tekee siitä uuden setin. `+` ja `−` säätävät muuntelun voimaa (pieni = hienosäätö, suuri = uusia suuntia).
- `l` lukitsee kerroksen tai kentän, jolloin muuntelu ei koske siihen. `x` risteyttää kaksi valittua ehdokasta.
- `c` säätää karkeistusta (luku 3). `t` näyttää ehdokkaan `sfx`-tekstin, jota voi muokata editorissa (`$EDITOR`), ja muokattu teksti palaa settiin.
- `u` palaa edelliseen kierrokseen. Kierrokset tallentuvat työkalun historiaan (`dev/.sfxlab/`), joten istunnon voi jatkaa myöhemmin.

## 1. Analyysi

Malli muutetaan monoksi, normalisoidaan ja analysoidaan lyhytaikaisella Fourier-muunnoksella (STFT, ikkuna 2048 näytettä, hyppy 5 ms). Analyysi tuottaa kolme mallia, joista ehdokkaat rakennetaan:

| Malli | Mitä se tekee | Sopii |
| --- | --- | --- |
| **Osasävelet ja kohina** | Huiput seurataan ikkunasta toiseen osasäveliksi (McAulay–Quatieri). Osasävelet vähennetään, ja jäljelle jäävä kohina mitataan kaistoittain (spektrimallinnus, SMS). | kellot, kilahdukset, eläimet, moottorit, piippaukset |
| **Kaistavokooderi** | Ääni jaetaan 4–16 kaistaan (kolmasosaoktaavit yhdistettyinä), ja jokaisen kaistan voimakkuus mitataan ajassa. | lasi, räjähdys, roiske, isku, ovi, tuuli |
| **Aaltotaulusarja** | Perussävel seurataan (YIN), ja jokaisesta kehyksestä otetaan yksi aaltomuodon jakso. | vokaalimaiset ja sointiväriltään muuttuvat äänet |

- **Lisäksi mitataan** verhokäyrä, iskun kohta, kesto, spektrin painopiste ja kohinaisuus (spektrin litteys). Niistä valitaan, mitä malleja ensimmäiseen settiin otetaan ja missä suhteessa.
- **Kerrokset.** Osasävelistä otetaan voimakkaimmat (karkeistuksen mukaan 1–4). Aaltomuoto valitaan osasävelen harmonisten mukaan: pelkkä perussävel → `sine`, parittomat → `triangle` tai `pulse`, kaikki → `saw`. Kaistat yhdistetään 2–6 `noise band` -kerrokseksi.
- **Tulos** on `sfx`-lohko, jonka kerrosten arvot ovat aikasarjoja `frames:`-alilohkossa (luku 2).

## 2. Aikasarjat: `frames:`

Analyysi tuottaa vapaita aikasarjoja (sävel, voimakkuus, rajataajuus, pulssinleveys), joita nykyiset kentät `glide`, `steps` ja `curve` eivät kuvaa. Ehdotus on tracker-taulukko kerroksen arvoille. Se on avoin kysymys speksissä ([D 13](dataformaatit/13-avoimet-kysymykset.md)):

```
sfx SFX.GLASS bus BUS_SFX
- noise band 3.2khz q 2 as A
- noise band 7khz q 3 as B
- pulse 25% as C
frames: 20ms
- A 100%  B 60%  C C6 40%
- A 70%   B 80%  C G5 30%
- A 45%   B 50%  C E5 15%
- 60ms A 20%  B 25%  C -
- 120ms A 5%  B 10%
```

- **Kerroksen nimi** annetaan kerrosrivin lopussa sanalla `as` (`as A`), samalla sanalla kuin nimiö ja ilmoituksen nimi. Nimi on lohkon sisäinen, ja sitä tarvitaan vain, kun lohkossa on `frames:`-taulukko (päätös 19.12.2026).
- **`frames: AIKA`** aloittaa taulukon, ja AIKA on rivin oletuskesto. Rivi on `- [KESTO] NIMI arvot [NIMI arvot …]`: rivin alussa oleva aika on sen rivin kesto, ja ilman sitä rivi kestää oletusajan (päätös 19.12.2026). Yllä kaksi viimeistä riviä kestävät 60 ja 120 ms ja muut 20 ms. Arvot ovat kerroksen ensimmäisten kenttien arvoja ilman kentän nimeä: voimakkuus prosenttina, sävel tai taajuus, ja nimetyt kentät kuten `cutoff 2khz` tai `pw 12%`.
- **Puuttuva kerros** rivillä pitää edellisen arvonsa, ja `-` sammuttaa kerroksen rivin ajaksi. Taulukon loppu päättää tehosteen, ellei `length` ole pidempi.
- **Siirtymä.** Arvot vaihtuvat rivin alussa askeleena, kuten trackerissa. `frames: 20ms smooth` liu'uttaa arvot rivistä seuraavaan lineaarisesti rivin keston aikana.
- **Silmukka.** `frames: 20ms loop 3` palaa lopussa riville 3. Taustaäänet voivat tehdä näin jatkuvan kuvion.
- **Suhde muihin kenttiin.** Taulukko asettaa kerroksen perusarvon, ja kerroksen oma `env`, `vibrato` ja `lfo` vaikuttavat sen päällä. Näin taulukko voi olla karkea ja vibrato silti sileä.
- Taulukko kelpaa myös soittimeen (`instrument`), jolloin sävel on siirtymä nuotista (`C +12st`). Se on SID-musiikin tuttu "aaltotaulukko".

Ilman `frames:`-alilohkoa sfxlab käyttäisi vain nykyisiä kenttiä: liu'ut ja piirretyt käyrät. Ne riittävät yksinkertaisiin ääniin, mutta analyysin tulos jää karkeaksi.

## 3. Karkeistus

Karkeistus on yksi säädin (0–7), joka kulkee uskollisesta chiptuneen. Jokainen porras tiukentaa rajoja:

| Porras | Kehys | Voimakkuus | Kerroksia | Muuta |
| --- | --- | --- | --- | --- |
| 0 uskollinen | 5 ms, `smooth` | jatkuva | 8 + kohina | kaikki mallit |
| 3 | 10 ms | 32 tasoa | 4 + kohina | |
| 5 | 20 ms (50 Hz) | 16 tasoa | 3 + kohina | soinnut arpeggiona |
| 7 chip | 20 ms | 16 tasoa | 2 + kohina | pulssi, kolmio ja kohina; sävelet puolisävelaskeliin |

- **Arpeggio.** Kun karkeistus rajaa kerroksia ja samaan aikaan soi useampi osasävel, ne soitetaan yhdellä kerroksella vuorotellen kehys kerrallaan, kuten C64:n soinnut.
- **Sävelet** pyöristetään portaasta 5 alkaen lähimpään puolisävelaskeleeseen. Liu'ut säilyvät liukuina.
- Karkeistus on säätö eikä analyysi, joten sen vaihtaminen ei aja analyysia uudelleen.

## 4. Sovitus ja setti

- **Etäisyys** mitataan usean ikkunakoon STFT-vertailulla (64, 256 ja 1024 näytettä) log-magnitudeista ja mel-kaistoista, ja lisäksi verhokäyrän ja iskun kohdan erolla. Karkeistetulla portaalla vertailu tehdään sumennetusta spektristä, jotta karkeistus ei näytä virheeltä.
- **Optimointi.** CMA-ES säätää lohkon numeeriset kentät (taajuudet, liu'ut, rajataajuudet, Q-arvot, verhokäyrät, tasot ja `frames:`-arvojen skaalaukset). Rakenne (lähteet, kerrosten määrä) pysyy kierroksen ajan samana. Jokainen kokeilu renderöidään piirillä ilman äänilaitetta. Lyhyen tehosteen renderöinti vie alle millisekunnin, joten kierrokseen mahtuu satoja kokeiluja alle kahdessa sekunnissa.
- **Setin valinta.** Hyvistä tuloksista valitaan 9 keskenään erilaista: lähin, ja muut eri rakenteilla tai eri suuntiin (terävämpi, matalampi, lyhyempi, enemmän kohinaa, vähemmän kerroksia). Erilaisuus mitataan samalla etäisyydellä kuin sovitus (farthest-point-valinta).
- **Muuntelu** (`m`) siirtää valittua ehdokasta satunnaisesti muuntelun voiman verran, ja suuri voima vaihtaa myös rakennetta: lisää tai poistaa kerroksen, vaihtaa aaltomuodon tai mallin. Mallin kanssa muunnelmat sovitetaan vielä kevyesti kohti mallia, ilman mallia ei.
- **Risteytys** (`x`) yhdistää kahden ehdokkaan kerrokset ja kentät.
- **Satunnaisuus.** Työkalu käyttää omaa siementä, joka näkyy näkymässä, joten saman istunnon voi toistaa.

## 5. Tulos

- Valittu lohko kirjoitetaan siistinä tekstinä: arvot pyöristetään järkeviin numeroihin (`1480hz` → `1.5khz`, kun ero ei kuulu), ja turhat kentät jätetään pois.
- **Vaihtelu.** Valinnaisesti työkalu kirjoittaa vaihtelun väleinä (`1.4..1.6khz`, `gain 40..50%`) niistä kentistä, joiden muuttaminen ei kasvattanut etäisyyttä paljon. Tehoste ei silloin kuulosta joka soitolla samalta.
- **Monimutkainen malli.** Jos paras ehdokas jää kauas mallista ja karkeistus on matala, työkalu ehdottaa `sample`-kerrosta: mallin lyhennetty ja suodatettu osa, jonka päälle synteesi tulee. Kirjoittaja päättää, otetaanko näyte peliin.

## 6. Toteutus

- Työkalu on `crates/rlml-audio`-cratessa moduulina `lab` ja `rlml`-binäärin alikomentona. Analyysi, sovitus ja setin valinta eivät tarvitse äänilaitetta, joten ne voi testata ilman sitä. Kuuntelu käyttää piirin tavallista ulostuloa.
- **Riippuvuudet:** realfft (STFT), cmaes tai oma pieni CMA-ES (noin 300 riviä), samat purkukirjastot kuin piirillä. Päätenäkymä ratatui tai crossterm, kuten `rlml-tui`.
- **Testit:** synteettiset mallit, joiden oikea vastaus tiedetään (piiri renderöi tunnetun `sfx`-lohkon, ja sfxlabin pitää löytää lähelle). Esimerkiksi Kapteeni Aaltolan askel, ovi ja aarre. Lisäksi `frames:`-jäsennyksen ja kirjoituksen edestakaisuus.
- **Vaiheet:**
  1. `frames:`-alilohko piiriin ja speksiin (kun avoin kysymys on ratkaistu).
  2. Analyysi ja tulos tekstinä: `rlml sfxlab --dump malli.wav`.
  3. Etäisyys ja CMA-ES, yksi ehdokas.
  4. Setti, muuntelu ja päätenäkymä.
  5. Karkeistus, risteytys, historia ja tallennus diffillä.
  6. Aaltotaulusarja ja `sample`-ehdotus.

## Avoimet kysymykset

- **Mallin tekijänoikeus.** Malliääni voi olla jonkun toisen äänitys. Synteesilohko ei sisällä näytettä, mutta `sample`-ehdotus sisältää, joten työkalu kysyy sen kohdalla erikseen.
- **Selainversio.** Kartografin tapaan sama työkalu voisi olla selaimessa, jolloin ehdokkaita voi kuunnella myös puhelimella.

#!/usr/bin/env python3
"""Tekee osien MIDI-tiedostot (tarvitsee paketin mido).

Modest Musorgski: Näyttelykuvia (1874), sovitettu pianosatsista fantasy-pankin soittimille.
Rauha on Katakombit, taistelu Baba Jaga, voitto Kiovan suuri portti, pinta Promenadi ja kuolema
Con mortuis in lingua mortua. Nuotit on luettu Lammin laitoksesta (Mutopia 475).

Aika on neljännesosina. Rauhan tempo on puolet taistelun temposta, joten rauhan kuudestoistaosa
on taistelun kahdeksasosa ja täyte voi soittaa Baba Jagan alkutahdit katakombien päällä.

Raidan nimi on kerros (`layer`, kuvia.rlml): sama soitin on samanniminen joka osassa.
Lopun, kuoleman ja pinnan nimet ovat omansa, jotta ne soivat aina kokonaan.
"""
import mido

NIMET = {n: i for i, n in enumerate("C C# D Eb E F F# G Ab A Bb B".split())}
DIV = 480
RAUHA, TAISTELU = 72, 144


def k(s):
    return NIMET[s[:-1]] + 12 * (int(s[-1]) + 1)


def rivi(teksti):
    """`B2 G3/B3:2 -:2`: soinnut kahdeksasosina, `:n` on kesto, `-` tauko -> [(aika, sävelet, kesto)]"""
    t, out = 0.0, []
    for sana in teksti.replace("|", " ").split():
        n, _, d = sana.partition(":")
        d = float(d or 1) / 2
        if n != "-":
            out.append((t, [k(s) for s in n.split("/")], d))
        t += d
    return out


class Osa:
    """`tahdit` on [(tahtien määrä, iskuja tahdissa)]"""

    def __init__(self, tahdit, tempot):
        self.tahdit, self.raidat, self.tempot = tahdit, {}, tempot
        self.pituus = sum(n * iskuja for n, iskuja in tahdit)

    def soitin(self, nimi, kanava, gm, taso, pan=64):
        self.raidat[nimi] = (kanava, gm, taso, pan, [])

    def n(self, nimi, t, savel, kesto, voima, pituus=0.9):
        # sama sävel vain kerran, kun soinnun oktaavi siirtyy toisen sävelen päälle
        nuotit = self.raidat[nimi][4]
        if not any(n[:2] == (t, savel) for n in nuotit[-8:]):
            nuotit.append((t, savel, kesto * pituus, voima))

    def kirjoita(self, tiedosto):
        m = mido.MidiFile(ticks_per_beat=DIV)
        ev, t = [], 0
        for n, iskuja in self.tahdit:
            ev.append((t * DIV, mido.MetaMessage("time_signature", numerator=iskuja, denominator=4)))
            t += n * iskuja
        ev += [(round(t * DIV), mido.MetaMessage("set_tempo", tempo=mido.bpm2tempo(bpm))) for t, bpm in self.tempot]
        t0, nyt = mido.MidiTrack(), 0
        for a, e in sorted(ev, key=lambda e: e[0]):
            t0.append(e.copy(time=a - nyt))
            nyt = a
        m.tracks.append(t0)
        loppu = self.pituus * DIV
        for nimi, (ch, gm, taso, pan, nuotit) in self.raidat.items():
            ev = []
            for t, s, d, v in nuotit:
                a = max(0, round(t * DIV))
                v = max(1, min(127, round(v)))
                ev.append((a, 1, mido.Message("note_on", channel=ch, note=s, velocity=v)))
                ev.append((min(loppu, round((t + d) * DIV)), 0, mido.Message("note_off", channel=ch, note=s)))
            r = mido.MidiTrack([
                mido.MetaMessage("track_name", name=nimi),
                mido.Message("program_change", channel=ch, program=gm - 1),
                mido.Message("control_change", channel=ch, control=7, value=taso),
                mido.Message("control_change", channel=ch, control=10, value=pan),
            ])
            nyt = 0
            for a, _, e in sorted(ev, key=lambda e: e[:2]):
                r.append(e.copy(time=a - nyt))
                nyt = a
            # raidan loppu on tahtiviivalla, joten tauko lopussa kuuluu osaan
            r.append(mido.MetaMessage("end_of_track", time=loppu - nyt))
            m.tracks.append(r)
        m.save(tiedosto)


# ---- rauha: Katakombit ----------------------------------------------------------------------

# tahti: yläsoinnut, basson oktaavit, munkkien ääni, voima (ff ja p tasattu puhelimen kaiuttimelle).
# Fermaatit tahdeissa 11 ja 14 ovat kokonaisia tahteja, joten säkeet ovat neljän tahdin mittaisia.
KATAKOMBIT = [
    ("B3:6", "B1/B2:6", "B3:6", 112),
    ("G3:6", "G1/G2:6", "G3:6", 84),
    ("G4:6", "G2/G3:6", "G4:6", 96),
    ("G3/B3/F#4:6", "D2/D3:6", "B3:6", 110),
    ("G3/B3/F#4:6", "C#2/C#3:6", "B3:6", 88),
    ("G3/Bb3/F#4:6", "C2/C3:6", "Bb3:6", 106),
    ("G3/B3/F#4:6", "B1/B2:6", "B3:6", 88),
    ("G3/C#4/F#4:6", "Bb1/Bb2:6", "C#4:6", 110),
    ("F#3/D4/F#4:6", "A1/A2:6", "D4:6", 98),
    ("F#3/B3/F#4:6", "G1/G2:6", "B3:6", 90),
    ("F#3/C#4/F#4:12", "F#1/F#2:12", "C#4:10", 82),
    (None, None, None, 80),
    ("B2/G3/B3:6", "G1/G2:6", "B3:6", 112),
    ("Bb2/G3/Bb3:6", "G1/Bb1/G2:6", "Bb3:6", 98),
    ("Bb3/G4/Bb4:12", "G2/Bb2/G3:12", "Bb4:10", 104),
    (None, None, None, 84),
    ("E3/A3/D4/E4:6", "A1/E2/A2:6", "D4:6", 84),
    ("E3/A3/C#4/E4:6", "A1/E2/A2:6", "C#4:6", 80),
    ("A3/C#4/F4/A4:6", "A1/F2/A2:6", "C#4:6", 86),
    ("A3/D4/F4/A4:6", "A1/F2/A2:6", "D4:4 A4:2", 92),
    ("C4/D4/A4/D5:6", "A1/F#2/A2:6", "D5:6", 100),
    ("C4/D4/A4/C#5:4 D5:2", "A1/F#2/A2:6", "C#5:4 D5:2", 104),
    ("D4/G4/C5:6", "A1/G2/D3:6", "C5:6", 98),
    ("D4/G4/Bb4:3 -:1 G3:2", "A1/G2/D3:3 -:1 G1/G2:2", "Bb4:3", 92),
    ("G4/Bb4/Eb5/G5:6", "G2/Eb3/G3:6", "Eb4:6", 114),
    ("G3/C4/E4/G4:6", "G2/E3:6", "E4:6", 84),
    ("Bb3/E4/G4:6", "F#2/C3:2 F#2/C#3:4", "E4:6", 100),
    ("B3/D4/F#4:6", "F#2/D3:6", "D4:6", 90),
    ("G3/C#4/E4:6", "F#2/E3:6", "C#4:6", 84),
    ("Ab3/B3/D4:6", "F#2/F3:6", "B3:6", 82),
    ("F3/Ab3/B3/D4:10", "F#2/B2/D3:10", "D4:10", 108),
    (None, None, None, 78),
]


def rauha():
    o = Osa([(32, 3)], [(0, RAUHA)])
    o.soitin("Gambat", 0, 50, 46, 78)
    o.soitin("Bassogamba", 1, 44, 56, 60)
    o.soitin("Munkit", 2, 53, 60, 64)
    o.soitin("Kello", 3, 15, 74, 50)
    o.soitin("Nakkarat", 4, 48, 74, 58)
    o.soitin("Luut", 5, 14, 92, 90)
    o.soitin("Vielle", 6, 41, 72, 84)
    yla = basso = None
    for i, (soinnut, matala, laulu, voima) in enumerate(KATAKOMBIT):
        t0 = i * 3
        for t, savelet, d in rivi(soinnut or ""):
            yla = savelet
            for s in savelet:
                o.n("Gambat", t0 + t, s, d, voima * 0.86, 0.98)
        for t, savelet, d in rivi(matala or ""):
            basso = savelet
            for s in savelet:
                o.n("Bassogamba", t0 + t, s, d, voima * 0.95, 0.98)
        for t, (s,), d in rivi(laulu or ""):
            o.n("Munkit", t0 + t, s, d, 40 + voima * 0.7, 0.96)
        if i in (0, 2, 7, 12, 14, 24):
            o.n("Kello", t0, basso[0] + 24, 3, voima - 14)
        # kerrokset: sydän basson sävelellä, luut soinnun sävelillä ja viellen vapina
        # (Con mortuis in lingua mortua) soinnun ylimmällä sävelellä
        juuri = basso[0] + (12 if basso[0] < k("E2") else 0)
        for s in (juuri, juuri + 12):
            o.n("Nakkarat", t0, s, 0.5, 118)
            o.n("Nakkarat", t0 + 0.5, s, 0.5, 98)
        for j, t in enumerate((1.5, 1.75, 2.5) if i % 2 == 0 else (0.75, 2, 2.25, 2.5, 2.75)):
            o.n("Luut", t0 + t, yla[-1 - j % len(yla)] + 12, 0.2, 92 + 8 * (j % 2))
        huippu = yla[-1] + 12
        while huippu > k("G5"):
            huippu -= 12
        for j in range(24):
            o.n("Vielle", t0 + j / 8, huippu + 12 * (j % 2), 0.125, 74 + 16 * abs((j % 24) / 12 - 1), 0.95)
    o.kirjoita("katakombit.mid")


# ---- taistelu: Baba Jaga ---------------------------------------------------------------------

# tahdit 25–72: oikea ja vasen käsi neljä tahtia rivillä
BABA = [
    ("E5/C6/E6 -:1 F5/Ab5/C#6 -:1 D5/F#5/C6 -:1 Bb4/G5/Bb5 -:1 E4/C5/E5 -:1 F4/Ab4/C#5 -:1 D4/F#4/C5 -:1 Bb3/G4/Bb4 -",
     "G1/G2 C2/C3 Ab1/Ab2 C#2/C#3 A1/A2 D2/D3 Bb1/Bb2 Eb2/Eb3 G1/G2 C2/C3 Ab1/Ab2 C#2/C#3 A1/A2 D2/D3 Bb1/Bb2 Eb2/Eb3"),
    ("E3/C4/E4 -:1 F3/Ab3/C#4 -:1 D3/F#3/C4 -:1 Bb2/G3/Bb3 -:1 G3 C4 Ab3 C#4 A3 D4 Bb3 Eb4",
     "G1/G2 C2/C3 Ab1/Ab2 C#2/C#3 A1/A2 D2/D3 Bb1/Bb2 Eb2/Eb3 G1/G2 C2/C3 Ab1/Ab2 C#2/C#3 A1/A2 D2/D3 Bb1/Bb2 Eb2/Eb3"),
    ("C4/E4/G4/C5 -:1 G4/C5/E5/G5:2 G4/C5/E5/G5:2 G4/C5/E5/G5:2 G4/G5 -:1 C4/E4/G4/C5:2 D4/F4/Ab4/D5:3 -",
     "G1/G2 F#2 G1/G2 F#2 G1/G2 F#2 G1/G2 F#2 G1/G2 F#2 G1/G2 F#2 C2/C3 Bb1/Bb2 A1/A2 Ab1/Ab2"),
    ("C4/E4/G4/C5 -:1 G4/C5/E5/G5:2 G4/C5/E5/G5:2 G4/C5/E5/G5:2 G4/G5 -:1 C4/E4/G4/C5:2 D4/F#4/A4/D5:3 -",
     "G1/G2 F#2 G1/G2 F#2 G1/G2 F#2 G1/G2 F#2 G1/G2 F#2 G1/G2 F#2 C2/C3 B1/B2 Bb1/Bb2 A1/A2"),
    ("A4/Eb5/F#5 -:1 A4/Eb5/F#5/A5:2 A4/Eb5/F#5/A5:2 A4/Eb5/F#5/A5:2 "
     "G5/Bb5/Eb6/G6 D5/D6 Eb5/Eb6 Bb4/Bb5 G5/Bb5/Eb6/G6 D5/D6 Eb5/Eb6 Bb4/Bb5",
     "-:2 C3/C4:2 C2/C3:2 C3/C4:2 -:2 G2/G3:2 G1/G2:2 G2/G3:2"),
    ("A4/Eb5/F#5 -:1 A4/Eb5/F#5/A5:2 A4/Eb5/F#5/A5:2 A4/Eb5/F#5/A5:2 "
     "Bb5/Eb6/G6/Bb6 -:1 Bb5/Bb6 F5/F6 G5/Bb5/Eb6/G6 Eb5/Eb6 D5/D6 Bb4/Bb5",
     "-:2 C3/C4:2 C2/C3:2 C3/C4:2 -:2 G2/G3:2 G1/G2:2 G2/G3:2"),
    ("B4/Eb5/A5/B5 -:1 Eb5/F#5/B5/Eb6:2 Eb5/F#5/B5/Eb6:2 Eb5/F#5/B5/Eb6:2 "
     "G5/C6/E6/G6 D5/D6 E5/E6 C5/C6 G5/C6/E6/G6 D5/D6 E5/E6 C5/C6",
     "-:2 A2/A3:2 A1/A2:2 A2/A3:2 -:2 E2/E3:2 E1/E2:2 E2/E3:2"),
    ("B4/Eb5/A5/B5 -:1 Eb5/F#5/B5/Eb6:2 Eb5/F#5/B5/Eb6:2 Eb5/F#5/B5/Eb6:2 "
     "C6/E6/G6/C7 -:1 C6/C7 G5/G6 A5/C6/E6/A6 F5/F6 E5/E6 C5/C6",
     "-:2 A2/A3:2 A1/A2:2 A2/A3:2 -:2 E2/E3:2 E1/E2:2 E2/E3:2"),
    ("G3/G4 -:1 G6 D6 Eb6 D6 Bb5 G5 Ab5 Eb6 B5 Eb6 D6 -:1 G5 -",
     "G1/G2 -:1 G5 D5 Eb5 D5 Bb4 G4 Ab4 Eb5 B4 Eb5 D5 -:1 G4 -"),
    ("G5/G6:2 G5/G6 D5/D6 Eb5/Eb6 D5/D6 Bb4/Bb5 G4/G5 Ab4/Ab5 Eb5/Eb6 B4/B5 Eb5/Eb6 D5/D6 -:1 G4/G5 -",
     "G3/G4:2 G3/G4 D3/D4 Eb3/Eb4 D3/D4 Bb2/Bb3 G2/G3 Ab2/Ab3 Eb3/Eb4 B2/B3 Eb3/Eb4 D3/D4 -:1 G2/G3 -"),
    ("G4/G5:2 G4/G5 D4/D5 Eb4/Eb5 D4/D5 Bb3/Bb4 G3/G4 F#3:2 G4/G5 D4/D5 Eb4/Eb5 D4/D5 Bb3/Bb4 G3/G4",
     "G2/G3:2 G2/G3 D2/D3 Eb2/Eb3 D2/D3 Bb1/Bb2 G1/G2 F#1/F#2:2 G2/G3 D2/D3 Eb2/Eb3 D2/D3 Bb1/Bb2 G1/G2"),
    ("F3:2 G4/G5 D4/D5 Eb4/Eb5 D4/D5 Bb3/Bb4 G3/G4 E3:2 G4/G5 D4/D5 Eb4/Eb5 D4/D5 Bb3/Bb4 G3/G4",
     "F1/F2:2 G2/G3 D2/D3 Eb2/Eb3 D2/D3 Bb1/Bb2 G1/G2 E1/E2:2 G2/G3 D2/D3 Eb2/Eb3 D2/D3 Bb1/Bb2 G1/G2"),
]
# etuheleet tahdeissa 25–30 ja 35 ja 39: (aika osan alusta, sävel)
HELEET = [(t, k(s) - 12 * o) for o in range(3) for t, s in
          ((o * 4, "F6"), (o * 4 + 1, "Eb6"), (o * 4 + 2, "D6"), (o * 4 + 3, "C6"))]
HELEET += [(20, k("Ab5")), (28, k("A5"))]

ORKESTERI = [
    ("Vielle", 0, 41, 118, 84),
    ("Dulciaani", 1, 71, 122, 54),
    ("Basso", 2, 46, 127, 60),
    ("Nakkarat", 3, 48, 112, 58),
    ("Luut", 4, 14, 116, 90),
    ("Skalmeija", 5, 69, 112, 44),
    ("Sotarumpu", 6, 117, 98, 64),
    ("Torvet", 7, 61, 64, 60),
    ("Tiu'ut", 8, 113, 92, 76),
]


def orkesteri(o, nimi="{}"):
    for r in ORKESTERI:
        o.soitin(nimi.format(r[0]), *r[1:])


def alas(s, katto):
    while s > katto:
        s -= 12
    return s


def taistelu():
    """Kuusi kahdeksan tahdin jaksoa: huuto ylhäältä, marssi kahdesti nousten ja teema unisonossa."""
    for jakso in range(6):
        o = Osa([(8, 2)], [(0, TAISTELU)])
        orkesteri(o)
        for puoli in range(2):
            oikea, vasen = BABA[jakso * 2 + puoli]
            t0 = puoli * 8
            for t, savelet, d in rivi(oikea):
                paa = t % 2 == 0 or d > 0.5
                v = 106 if paa else 94
                huippu = savelet[-1]
                # viellet soittavat soinnun kaksi ylintä ääntä, pitkät iskut kaksoisjousella
                kerrat = 2 if d >= 1 else 1
                for s in savelet[-2:]:
                    s = alas(s, k("G6"))
                    s += 12 if s < k("G3") else 0
                    for i in range(kerrat):
                        o.n("Vielle", t0 + t + i * d / kerrat, s, d / kerrat, v - 8 * i, 0.75)
                o.n("Skalmeija", t0 + t, alas(huippu, k("D6")), d, v - 6, 0.6)
                o.n("Luut", t0 + t, alas(huippu, k("G6")) + (12 if huippu < k("C5") else 0), 0.2, v + 4)
                if len(savelet) >= 3:
                    for s in savelet:
                        o.n("Torvet", t0 + t, alas(s, k("G4")), min(d, 1), 100 if paa else 90, 0.6)
            for t, savelet, d in rivi(vasen):
                v = 112 if t % 2 == 0 else 100
                for s in savelet:
                    o.n("Basso", t0 + t, s, d, v)
                o.n("Dulciaani", t0 + t, savelet[-1], d, v - 8, 0.6)
                # torvet kaksintavat unisonoteeman vain matalalla
                if jakso == 5:
                    o.n("Torvet", t0 + t, savelet[-1] + (12 if savelet[-1] < k("C3") else 0), d, v - 8, 0.7)
        for t, s in HELEET if jakso == 0 else ():
            if t < 12:
                o.n("Vielle", t - 0.06 if t else 0, alas(s, k("G6")), 0.06, 88)
        juuri = {2: "C3", 3: "A2"}.get(jakso)
        for i in range(16):
            # patarummut marssin tahtiin, unisonoteemassa vain tahdin pääiskulla
            if jakso in (4, 5):
                if i % 2 == 0:
                    o.n("Nakkarat", i, k("G2"), 0.5, 112)
            else:
                b = juuri if juuri and i < 4 or juuri and 8 <= i < 12 else ("E3" if jakso == 3 else "G2")
                o.n("Nakkarat", i, k(b), 0.5, 112 if i % 2 == 0 else 96)
                o.n("Nakkarat", i + 0.5, k(b), 0.25, 84)
            if i % 2 == 0:
                o.n("Sotarumpu", i, 41, 1, 112 if i % 4 == 0 else 98)
            if i % 4 == 3:
                o.n("Sotarumpu", i + 0.5, 41, 0.5, 84)
            o.n("Tiu'ut", i + 0.5, 76, 0.4, 88)
            if i % 2 == 1:
                o.n("Tiu'ut", i, 76, 0.4, 72)
        o.kirjoita(f"baba-{'abcdef'[jakso]}.mid")


def taytto():
    """Baba Jagan tahdit 1 ja 3 katakombien päälle: fis–g ja fis-fis–g viimeisillä iskuilla."""
    o = Osa([(1, 3)], [(0, RAUHA)])
    o.soitin("Täyte: Nakkarat", 6, 48, 92, 58)
    o.soitin("Täyte: Vielle", 1, 41, 84, 84)
    o.soitin("Täyte: Dulciaani", 2, 71, 92, 54)
    o.soitin("Täyte: Sotarumpu", 7, 117, 96, 64)
    o.soitin("Täyte: Luut", 5, 14, 96, 90)
    for i in range(24):
        o.n("Täyte: Nakkarat", i / 8, k("G2"), 0.125, 48 + 2.6 * i)
    for t, fis, d, v in ((1, True, 0.5, 92), (1.5, False, 0.5, 100),
                         (2, True, 0.25, 100), (2.25, True, 0.25, 104), (2.5, False, 0.5, 112)):
        for nimi, s in (("Dulciaani", "F#2"), ("Dulciaani", "F#3"), ("Vielle", "F#4"), ("Vielle", "F#5"), ("Luut", "F#5")):
            o.n("Täyte: " + nimi, t, k(s) + (0 if fis else 1), d, v, 0.6)
        if not fis:
            o.n("Täyte: Sotarumpu", t, 41, 0.5, v)
    o.kirjoita("taytto.mid")


# ---- voitto: Kiovan suuri portti ---------------------------------------------------------------

def voitto():
    """Tahdit 1–4 ja kappaleen loppusointu; puolinuotti on 76."""
    o = Osa([(6, 4)], [(0, 152), (15, 140), (16, 132)])
    for r in (("Voitto: Fanfaari", 0, 62, 84, 52), ("Voitto: Urut", 1, 20, 40, 70), ("Voitto: Basso", 2, 44, 112, 60),
              ("Voitto: Kello", 3, 15, 84, 50), ("Voitto: Nakkarat", 4, 48, 104, 58),
              ("Voitto: Sotarumpu", 5, 117, 110, 64), ("Voitto: Vielle", 6, 41, 84, 84)):
        o.soitin(*r)
    yla = rivi("Eb4/G4/Bb4/Eb5:8 F4/Bb4/D5/F5:8 G4/Bb4/Eb5/G5:4 Eb4/G4/C5/Eb5:2 G4/G5:2 F4/Bb4/D5/F5:4 Bb3/Bb4:4 "
               "Eb4/G4/Bb4/Eb5:14")
    ala = rivi("G2/Bb2/Eb3/G3:8 F2/Bb2/D3/F3:8 Eb2/G2/Bb2/Eb3:4 C2/Eb2/G2/C3:4 D2/F2/Bb2/D3:4 Bb2:4 Eb1/Eb2/Bb2/Eb3:14")
    for t, savelet, d in yla:
        for s in savelet:
            o.n("Voitto: Fanfaari", t, s, d, 104, 0.92)
            o.n("Voitto: Urut", t, s, d, 90, 0.98)
        o.n("Voitto: Vielle", t, savelet[-1] + 12, d, 98, 0.95)
    for t, savelet, d in ala:
        for s in (savelet[0], savelet[-1]):
            o.n("Voitto: Basso", t, s, d, 110, 0.95)
        o.n("Voitto: Sotarumpu", t, 41, 1, 108)
    for t, s in ((0, "Eb4"), (4, "Bb4"), (8, "Eb4"), (12, "Bb3"), (16, "Eb4")):
        o.n("Voitto: Kello", t, k(s), 4, 110)
        o.n("Voitto: Nakkarat", t, k("Eb3") if s != "Bb3" else k("Bb2"), 0.5, 112)
    for i in range(8):
        o.n("Voitto: Nakkarat", 14 + i / 4, k("Bb2"), 0.25, 70 + 5 * i)
    o.kirjoita("portti.mid")


# ---- pinta: Promenadi ----------------------------------------------------------------------------

# tahdit 1–24: iskuja, oikea ja vasen käsi
PROMENADI = [
    (5, "G4:2 F4:2 Bb4:2 C5 F5 D5:2", ""),
    (6, "C5 F5 D5:2 Bb4:2 C5:2 G4:2 F4:2", ""),
    (5, "Bb3/D4/G4:2 A3/C4/F4:2 Bb3/D4/Bb4:2 C4/A4/C5 F5 F4/A4/D5:2", "G2/G3:2 A2/F3:2 G2/G3:2 F2/F3:2 D2/D3:2"),
    (6, "C4/A4/C5 F5 F4/Bb4/D5:2 D4/G4/Bb4:2 E4/G4/C5:2 G3/C4/G4:2 A3/C4/F4:2",
     "F2/F3:2 Bb2/Bb3:2 G2/G3:2 C2/C3:2 E2/E3:2 F2/F3:2"),
    (5, "F4:2 G4:2 D4:2 F4 G4 C4:2", ""),
    (6, "G4 A4 F4:2 F4/F5:2 F4/D5:2 F4/C5 Bb4 F4:2", "-:4 F2/F3:2 Bb2/Bb3:2 G2/G3:2 F2/F3:2"),
    (5, "F4:2 G4:2 D4:2 F4 G4 Eb4:2", ""),
    (6, "Bb4 C5 Ab4:2 Ab4/Ab5:2 Ab4/F5:2 Ab4/Eb5 C#5 Ab4:2", "-:4 Ab2/Ab3:2 C#3/C#4:2 Bb2/Bb3:2 Ab2/Ab3:2"),
    (6, "Ab3/Eb4/Ab4:2 Bb3/Eb4/Bb4:2 Ab3/Eb4/Ab4:2 Bb3/Eb4/Bb4 C4/C5 Eb4/Eb5 Bb3/Bb4 Ab3/Eb4/Ab4:2",
     "F#1/F#2:4 F1/F2:2 F#1/F#2:2 F#1/F#2:2 F#2/F#3:2"),
    (6, "C#4/F4/Ab4/C#5 Eb4/Ab4/C5/Eb5 F4/Ab4/C#5/F5 Ab4/Ab5 F#4/Bb4/Eb5/F#5 F4/Ab4/C#5/F5 "
        "Eb4/Ab4/C5/Eb5 F#4/F#5 F4/Bb4/C#5/F5 C#4/C#5 Eb4/Ab4/C5/Eb5:2",
     "F2/F3 Eb2/Eb3 C#2/C#3:2 Eb2/Eb3 F2/F3 Ab2/Ab3:2 Bb2/Bb3:2 Ab2/Ab3:2"),
    (5, "Ab3/Eb4/Ab4:2 Bb3/Eb4/Bb4:2 Ab3/Eb4/Ab4:2 Bb3/Eb4/Bb4 C4/C5 Eb4/Eb5 Bb3/Bb4",
     "F#1/F#2:4 F1/F2:2 F#1/F#2:2 F#2/F#3 -"),
    (6, "C4/G4/C5:2 D4/G4/D5:2 C4/G4/C5:2 D4/G4/D5 F4/F5 G4/G5 D4/D5 C4/G4/C5:2",
     "Bb1/Bb2:4 A1/A2:2 Bb1/Bb2:2 Bb1/Bb2:2 Bb2/Bb3:2"),
    (6, "F4/A4/C5/F5 G4/C5/E5/G5 A4/C5/F5/A5 C5/C6 Bb4/D5/G5/Bb5 A4/C5/F5/A5 "
        "G4/C5/E5/G5 Bb4/Bb5 A4/D5/F5/A5 F4/F5 G4/C5/E5/G5:2",
     "A2/A3 G2/G3 F2/F3:2 G2/G3 A2/A3 C3/C4:2 D3/D4:2 C3/C4:2"),
    (6, "A4/C5/A5 E5 F4/D5/F5:2 A4/C5/A5:2 E4/Bb4/D5:2 A4/C5/A5:2 E4/Bb4/D5:2",
     "A2/A3:2 Bb2/Bb3:2 F2/F3:2 G2/G3:2 F2/F3:2 G2/G3:2"),
    (6, "F4/A4/F5 C5 F4/Bb4/D5:2 F4/A4/F5:2 F4/Bb4/D5:2 F4/A4/F5 C5 F4/Bb4/D5:2",
     "D2/D3:2 G2/G3:2 D2/D3:2 G2/G3:2 D2/D3:2 G2/G3:2"),
    (6, "Eb4/G4/C5 E4/G4/C5 C4/F4/A4:2 D4/F4/Bb4:2 Eb4/G4/C5 E4/G4/C5 C4/F4/A4:2 D4/F4/Bb4 D5",
     "C2/C3:2 F2/F3:2 G2/G3:2 C2/C3:2 F2/F3:2 G2/G3:2"),
    (6, "E4/G4/C5:2 C4/D4/F4/A4:2 E4/G4/C5:2 F4/F5:2 Eb4/G4/Bb4/Eb5 D4/D5 C4/F4/A4/C5 D4/F4/Bb4",
     "C2/C3:2 F2:2 C2/C3:2 F1/F2:2 G1/G2:2 A1/A2 Bb1/Bb2"),
    (6, "C4/F4/C5:2 D4/F4/D5:2 F4/A4/C5/F5:2 G4/Bb4/Eb5/G5 Bb4/Bb5 F4/F5:2 G4/G5:2",
     "A1/A2:2 Bb1/Bb2:2 A1/A2:2 G1/G2:2 F1/F2:2 G1/G2:2"),
    (6, "F4/F5:2 Eb4/G4/Bb4/Eb5 D4/D5 C4/F4/A4/C5 D4/F4/Bb4 C4/F4/C5:2 D4/F4/D5:2 F4/A4/C5/F5:2",
     "F1/F2:2 G1/G2:2 A1/A2 Bb1/Bb2 A1/A2:2 Bb1/Bb2:2 A1/A2:2"),
    (6, "G4/Bb4/Eb5/G5 Bb4/Bb5 F4/F5:2 G4/G5:2 F4/F5:2 G4:2 F4:2", "G1/G2:2 F1/F2:2 G1/G2:2 F1/F2:2 G3:2 F3:2"),
    (6, "G4/Bb4/E5/G5 Bb4/Bb5 F4/F5:2 G4/G5:2 F4/F5:2 Bb3/Eb4/G4:2 A3/C4/F4:2",
     "C2/C3:2 F1/F2:2 G1/G2:2 F1/F2:2 Eb2/Eb3:2 F2/F3:2"),
    (6, "Bb3/F4/Bb4:2 C4/F4/A4/C5 F4/F5 D4/F4/Bb4/D5:2 C4/F4/A4/C5 F4/F5 D4/F4/Bb4/D5:2 Bb3/D4/F4/Bb4:2",
     "D2/D3:2 C2/C3:2 Bb1/Bb2:2 A1/A2:2 G1/G2:2 G2/G3:2"),
    (6, "C4/Eb4/G4/C5:2 G3/C4/E4/G4:2 A3/C4/F4:2 G3/D4/G4:2 A3/C4/F4:2 Bb3/D4/Bb4:2",
     "C2/C3:2 E2/E3:2 F2/F3:2 Bb1/Bb2:2 A1/A2:2 G1/G2:2"),
    (6, "C4/F4/A4/C5 F4/F5 D4/F4/Bb4/D5:2 Bb3/D4/G4/Bb4:2 Eb4/G4/C5/Eb5:2 C4/F4/A4/C5:2 D4/F4/Bb4:2",
     "F1/F2:2 Bb1/Bb2:2 G2/G3:2 C2/C3:2 F2/F3:2 Bb2/Bb3:2"),
]


def promenadi():
    """Huilu aloittaa yksin, ja kuoro vastaa: gambat, luuttu ja basso."""
    o = Osa([(1, iskuja) for iskuja, _, _ in PROMENADI], [(0, 104)])
    o.soitin("Pinta: Huilu", 0, 74, 66, 64)
    o.soitin("Pinta: Gambat", 1, 49, 74, 78)
    o.soitin("Pinta: Luuttu", 2, 25, 72, 46)
    o.soitin("Pinta: Basso", 3, 44, 84, 60)
    o.soitin("Pinta: Kehärumpu", 4, 118, 120, 70)
    t0 = 0
    for iskuja, oikea, vasen in PROMENADI:
        yksin = not vasen
        for t, savelet, d in rivi(oikea):
            v = 100 if t % 1 == 0 else 90
            huippu = savelet[-1]
            o.n("Pinta: Huilu", t0 + t, huippu + (12 if huippu < k("E5") else 0), d, v + (6 if yksin else 0), 0.92)
            for s in savelet if len(savelet) > 1 or not yksin else ():
                o.n("Pinta: Gambat", t0 + t, s, d, v - 14, 0.92)
            for i, s in enumerate(savelet):
                o.n("Pinta: Luuttu", t0 + t + 0.02 * i, s, d, v - 10)
        for t, savelet, d in rivi(vasen):
            for s in savelet:
                o.n("Pinta: Basso", t0 + t, s, d, 98, 0.92)
            if d >= 1:
                o.n("Pinta: Kehärumpu", t0 + t, 50, 0.5, 92 if t == 0 else 72)
        t0 += iskuja
    o.kirjoita("promenadi.mid")


# ---- kuolema: Con mortuis in lingua mortua -------------------------------------------------------

def kuolema():
    """Alku (yläsoinnut ja basson vastaus) ja lopun H-duuriin valkeneva tahtipari."""
    o = Osa([(10, 6)], [(0, 84), (48, 78), (54, 66)])
    o.soitin("Kuolema: Vielle", 0, 41, 70, 84)
    o.soitin("Kuolema: Gambat", 1, 50, 78, 78)
    o.soitin("Kuolema: Munkit", 2, 53, 96, 64)
    o.soitin("Kuolema: Bassogamba", 3, 44, 88, 60)
    o.soitin("Kuolema: Harppu", 4, 47, 124, 46)
    # vapina: fis pysyy, ja basson vastauksen päällä se laskee puoliaskelin
    vapina = rivi("F#5:30 F5:2 E5:2 D5:2 | B4:2 Bb4:2 A4:2 Ab4:2 G4:4 | F4:4 F#4:2 F#5:4 F5:2 | "
                  "F#5:12 F#5:12 F#5:12 F#5:12 F#5:6")
    for t, (s,), d in vapina:
        for i in range(round(d * 8)):
            o.n("Kuolema: Vielle", t + i / 8, s + 12 * (i % 2), 0.125, 66 + 8 * (i % 8 == 0), 0.95)
    for t, savelet, d in rivi("-:2 B3/E4/G4:2 Bb3/C#4/F#4:2 D4/F#4/B4:2 F#4/Bb4/C#5:2 F#4/Bb4/F#5:2 "
                              "G4/B4/D5:2 F4/B4/C#5:2 F#4/Bb4/F#5:2 B4/D5:2 F#4/C#5:2 G4/B4:2 F#4:4"):
        for s in savelet[:-1] or savelet:
            o.n("Kuolema: Gambat", t, s, d, 88, 0.97)
        o.n("Kuolema: Munkit", t, savelet[-1], d, 112, 0.97)
    for t, savelet, d in rivi("-:26 G1/G2:2 F#1/F#2:2 B1/B2:2 C#2/C#3:2 F#2/F#3:2 D2/D3:2 C#2/C#3:2 F#2/F#3:2 "
                              "D2/D3:4 B1/B2:2 C#2/C#3:2 B1/B2:2 F#1/F#2:6"):
        for s in savelet:
            o.n("Kuolema: Bassogamba", t, s, d, 104, 0.97)
        o.n("Kuolema: Gambat", t, savelet[-1] + 12, d, 76, 0.97)
    # loppu: melodia e–cisis–his–cis ja dis–gisis–ais urkupisteen fis päällä
    for t, savelet, d in rivi("-:60 E4/E5:6 D4/D5:4 C4/C5:2 C#4/C#5:8 -:4 C#4/Eb5:6 A3/A4:4 Bb3/Bb4:2 Bb3/C#5:10 -:2"):
        o.n("Kuolema: Munkit", t, savelet[0], d, 110, 0.97)
        o.n("Kuolema: Gambat", t, savelet[-1], d, 84, 0.97)
    for t, savelet, d in rivi("-:60 D3/A3/F#4:12 F#3/Bb3/F#4:10 -:2 B2/F#3/F#4:12 F#3/Bb3/F#4:10 -:2 F#3/B3/Eb4/F#4:12"):
        for s in savelet:
            o.n("Kuolema: Gambat", t, s, d, 72, 0.97)
    for t, savelet, d in rivi("-:60 D2:12 F#2:12 B1:12 F#1/F#2:6 B1/F#2:6 B1/B2:12"):
        for s in savelet:
            o.n("Kuolema: Bassogamba", t, s, d, 92, 0.97)
    for t, (s,), d in rivi("-:74 F#2:2 C#3:2 F#3:2 Bb3:2 C#4:2 -:34"):
        o.n("Kuolema: Harppu", t, s + 12, 2, 92)
    for i, s in enumerate("B2 F#3 Eb4 B4 Eb5 F#5".split()):
        o.n("Kuolema: Harppu", 54 + i * 0.75, k(s), 5, 100 - 4 * i)
    o.kirjoita("con-mortuis.mid")


# ---- iskut ---------------------------------------------------------------------------------------

def tappo():
    """Baba Jagan kolmas tahti taistelun päälle; `fit` sovittaa sen sointuun."""
    o = Osa([(1, 2)], [(0, TAISTELU)])
    orkesteri(o)
    for t, d, v in ((0, 0.5, 106), (0.5, 0.5, 108), (1, 1, 124)):
        for nimi, s in (("Torvet", "G3"), ("Torvet", "G4"), ("Vielle", "G5"), ("Skalmeija", "G5")):
            o.n(nimi, t, k(s), d, v, 0.8 if t == 1 else 0.5)
        o.n("Nakkarat", t, k("G2"), d, v)
        o.n("Luut", t, k("G5"), 0.2, v)
    o.n("Sotarumpu", 1, 41, 1, 120)
    o.n("Tiu'ut", 1, 76, 1, 104)
    o.kirjoita("tappo.mid")


def portaat():
    """Promenadin alku alaspäin askeltaen katakombien päälle: harppu ja kello."""
    o = Osa([(2, 3)], [(0, RAUHA)])
    o.soitin("Harppu", 0, 47, 116, 74)
    o.soitin("Kello", 1, 15, 88, 50)
    for i, s in enumerate("D6 Bb5 F5 D5 Bb4 F4 D4 Bb3".split()):
        o.n("Harppu", i / 4, k(s), 2, 110 - 3 * i)
    o.n("Harppu", 2, k("Bb2"), 3, 112)
    o.n("Harppu", 2, k("Bb3"), 3, 100)
    o.n("Kello", 2, k("Bb4"), 3, 98)
    o.kirjoita("portaat.mid")


rauha()
taistelu()
taytto()
voitto()
promenadi()
kuolema()
tappo()
portaat()

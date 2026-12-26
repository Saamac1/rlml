#!/usr/bin/env python3
"""Tekee osien MIDI-tiedostot (tarvitsee paketin mido).

Edvard Grieg: Vuorenpeikkojen luolassa (Peer Gynt, 1875), sovitettu sävellyksestä
fantasy-pankin soittimille. Aika on neljännesosina, ja osa on aina täysiä tahteja.

Raidan nimi on kerros (`layer`, trolls.rlml): sama soitin on samanniminen joka osassa.
Lopussa nimet ovat omansa, jotta sen soinnut soivat kokonaan jännityksen laskiessakin.
"""
import mido

NIMET = {n: i for i, n in enumerate(["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"])}
DIV = 480


def k(s):
    return NIMET[s[:-1]] + 12 * (int(s[-1]) + 1)


def rivi(teksti):
    """`B2 C#3:2 -:2`: nuotit kahdeksasosina, `:n` on kesto, `-` tauko -> [(aika, sävel, kesto)]"""
    t, out = 0.0, []
    for sana in teksti.split():
        n, _, d = sana.partition(":")
        d = float(d or 1) / 2
        if n != "-":
            out.append((t, k(n), d))
        t += d
    return out


# teema h-mollissa ja sama kvinttiä ylempänä
A = rivi("B2 C#3 D3 E3 F#3 D3 F#3:2  F3 C#3 F3:2 E3 C3 E3:2  "
         "B2 C#3 D3 E3 F#3 D3 F#3 B3  A3 F#3 D3 F#3 A3:4")
B = rivi("F#3 G#3 A#3 B3 C#4 A#3 C#4:2  D4 A#3 D4:2 C#4 A#3 C#4:2  "
         "F#3 G#3 A#3 B3 C#4 A#3 C#4:2  D4 A#3 D4:2 C#4:4")
# basson iskut ja jälki-iskujen kaksoisäänet tahdin puolikkaittain
A_BASSO, B_BASSO = ("B1", "F#2"), ("F#1", "C#2")
A_SOINNUT = [("B3", "D4")] * 2 + [("C#4", "F4"), ("C4", "E4")] + [("B3", "D4")] * 2 + [("A3", "D4")] * 2
B_SOINNUT = [("A#3", "C#4")] * 2 + [("A#3", "D4"), ("A#3", "C#4")] + [("A#3", "C#4")] * 2 + [("A#3", "D4"), ("A#3", "C#4")]


class Osa:
    def __init__(self, tahteja, tempot):
        self.tahteja, self.raidat, self.tempot = tahteja, {}, tempot

    def soitin(self, nimi, kanava, gm, taso, pan=64):
        self.raidat[nimi] = (kanava, gm, taso, pan, [])

    def n(self, nimi, t, savel, kesto, voima, pituus=0.9):
        self.raidat[nimi][4].append((t, savel, kesto * pituus, voima))

    def teema(self, nimi, nuotit, voima, oktaavi=0, pituus=0.55, tuplaa=False, alku=0.0):
        for t, s, d in nuotit:
            # tahdin pääiskut hiukan kovempaa
            v = voima + (10 if t % 2 == 0 else 0)
            kerrat = 2 if tuplaa and d <= 0.5 else 1
            for i in range(kerrat):
                self.n(nimi, alku + t + i * d / kerrat, s + 12 * oktaavi, d / kerrat, v, pituus)

    def kirjoita(self, tiedosto):
        m = mido.MidiFile(ticks_per_beat=DIV)
        t0 = mido.MidiTrack([mido.MetaMessage("time_signature", numerator=4, denominator=4)])
        edellinen = 0
        for t, bpm in self.tempot:
            tick = round(t * DIV)
            t0.append(mido.MetaMessage("set_tempo", tempo=mido.bpm2tempo(bpm), time=tick - edellinen))
            edellinen = tick
        m.tracks.append(t0)
        loppu = self.tahteja * 4 * DIV
        for nimi, (ch, gm, taso, pan, nuotit) in self.raidat.items():
            ev = []
            for t, s, d, v in nuotit:
                a = round(t * DIV)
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


def hiipii(teema, basso, soinnut, tiedosto):
    o = Osa(4, [(0, 116)])
    o.soitin("Fagotti", 0, 71, 100, 54)
    o.soitin("Luuttu", 1, 29, 96, 74)
    o.soitin("Basso", 2, 46, 100, 60)
    o.soitin("Nakkarat", 3, 48, 104, 58)
    o.soitin("Vielle", 4, 41, 92, 84)
    o.soitin("Skalmeija", 5, 69, 84, 44)
    o.teema("Fagotti", teema, 104)
    # kerrokset kaksintavat teemaa oktaavia ylempänä ja rummut bassoa
    o.teema("Vielle", teema, 112, 2, 0.7)
    o.teema("Skalmeija", teema, 80, 1, 0.5)
    for i in range(16):
        b = k(basso[i % 2]) + 12
        o.n("Nakkarat", i, b, 0.5, 124 if i % 4 == 0 else 100)
        if i % 4 == 3:
            o.n("Nakkarat", i + 0.5, b, 0.25, 88)
    for i in range(16):
        o.n("Basso", i, k(basso[i % 2]), 0.5, 108 if i % 2 == 0 else 92)
        for s in soinnut[i // 2]:
            o.n("Luuttu", i + 0.5, k(s), 0.4, 74)
    o.kirjoita(tiedosto)


ORKESTERI = [
    ("Skalmeija", 0, 69, 88, 44),
    ("Vielle", 1, 41, 96, 84),
    ("Vielle 2", 2, 41, 84, 100),
    ("Torvet", 3, 61, 62, 52),
    ("Basso", 4, 46, 104, 60),
    ("Kampiliira", 5, 22, 60, 70),
    ("Nakkarat", 6, 48, 104, 58),
    ("Sotarumpu", 7, 117, 110, 64),
    ("Symbaali", 10, 113, 90, 76),
]


def orkesteri(o, nimi="{}"):
    for rivi in ORKESTERI:
        o.soitin(nimi.format(rivi[0]), *rivi[1:])


def raivo(teema, basso, soinnut, tiedosto):
    o = Osa(4, [(0, 176)])
    orkesteri(o)
    o.teema("Skalmeija", teema, 92, 1)
    o.teema("Vielle", teema, 96, 2, 0.8, tuplaa=True)
    o.teema("Vielle 2", teema, 84, 1, 0.8, tuplaa=True)
    for i in range(16):
        b = k(basso[i % 2])
        o.n("Basso", i, b, 0.5, 108)
        o.n("Basso", i, b + 12, 0.5, 90)
        o.n("Nakkarat", i, b if i % 2 == 0 else b - 5, 0.5, 92)
        o.n("Symbaali", i + 0.5, 76, 0.4, 84)
        for s in soinnut[i // 2]:
            o.n("Torvet", i + 0.5, k(s) - 12, 0.4, 88)
            o.n("Torvet", i + 0.5, k(s), 0.4, 80)
        # pääiskulla basson sävel sitoo takapotkut muuhun soittoon
        o.n("Torvet", i, b + 12, 0.45, 100)
        if i % 4 == 0:
            o.n("Sotarumpu", i, 41, 1, 112)
        if i % 4 == 2:
            o.n("Sotarumpu", i, 41, 0.5, 92)
            o.n("Sotarumpu", i + 0.5, 41, 0.5, 80)
    for tahti in range(4):
        o.n("Kampiliira", tahti * 4, k(basso[0]) + 12, 4, 70, 0.98)
    o.kirjoita(tiedosto)


def nousu():
    """Teeman loppupuoli kiihtyen, kahdesti: se johtaa hiipivästä raivoon."""
    tempot = [(t / 2, 116 + 60 * (t / 16) ** 1.3) for t in range(16)]
    o = Osa(2, tempot)
    orkesteri(o)
    alku = [(t, s, d) for t, s, d in A if t < 4]
    for kerta in range(2):
        o.teema("Skalmeija", alku, 92 + 8 * kerta, kerta, alku=kerta * 4)
        o.teema("Vielle", alku, 84 + 12 * kerta, 1 + kerta, 0.8, tuplaa=True, alku=kerta * 4)
    for i in range(8):
        o.n("Basso", i, k(A_BASSO[i % 2]), 0.5, 100 + i)
    for i in range(32):
        o.n("Nakkarat", i / 4, k("F#2"), 0.25, 38 + 2 * i)
    o.n("Sotarumpu", 7, 41, 1, 100)
    o.kirjoita("nousu.mid")


def taytto():
    """Täyte hiipivän teeman päälle: patarummun ja viellen fis kasvaa tahtiviivaan.

    Fis on yhteinen h-mollille ja fis-duurille, joten se sopii teeman joka tahtiin.
    """
    o = Osa(1, [(0, 116)])
    o.soitin("Täyte: Nakkarat", 6, 48, 90, 58)
    o.soitin("Täyte: Vielle", 1, 41, 82, 84)
    o.soitin("Täyte: Sotarumpu", 7, 117, 82, 64)
    for i in range(16):
        o.n("Täyte: Nakkarat", i / 4, k("F#2"), 0.25, 58 + 4.5 * i)
        o.n("Täyte: Vielle", i / 4, k("F#4"), 0.25, 40 + 5 * i, 0.8)
        o.n("Täyte: Vielle", i / 4, k("F#5"), 0.25, 30 + 5 * i, 0.8)
    for t, v in ((2, 70), (3, 90), (3.5, 105)):
        o.n("Täyte: Sotarumpu", t, 41, 0.5, v)
    o.kirjoita("taytto.mid")


def loppu():
    """Sävellyksen lopun iskut: h-mollisoinnut, joiden väliin jää hiljaisuus."""
    o = Osa(5, [(0, 176), (12, 160)])
    orkesteri(o, "Loppu: {}")
    o.soitin("Loppu: Torvet", 3, 61, 92, 52)

    def isku(t, kesto, voima):
        for nimi, savelet in (("Torvet", "B2 F#3 B3 D4"), ("Vielle", "D5 F#5 B5"), ("Vielle 2", "B4 D5"),
                              ("Skalmeija", "F#5 B5"), ("Basso", "B1 B2")):
            for s in savelet.split():
                o.n("Loppu: " + nimi, t, k(s), kesto, voima)
        o.n("Loppu: Nakkarat", t, k("B2"), 0.5, voima)
        o.n("Loppu: Sotarumpu", t, 41, 1, voima)
        o.n("Loppu: Symbaali", t, 76, 0.5, voima)

    juoksu = rivi("B3 C#4 D4 E4 F#4 D4 F#4 B4")
    for tahti in (0, 1):
        isku(tahti * 4, 0.5, 112)
        isku(tahti * 4 + 1, 0.5, 104)
        # juoksu iskujen perässä, toisella kerralla oktaavia ylempänä
        for t, s, d in juoksu[:4]:
            o.n("Loppu: Vielle", tahti * 4 + 2 + t, s + 12 * tahti + 12, d, 96, 0.8)
            o.n("Loppu: Skalmeija", tahti * 4 + 2 + t, s + 12 * tahti, d, 90, 0.7)
    for i in range(16):
        o.n("Loppu: Nakkarat", 8 + i / 4, k("F#2") if i < 12 else k("B2"), 0.25, 60 + 3 * i)
    isku(8, 0.5, 112)
    isku(12, 0.5, 118)
    isku(14, 3, 124)
    o.kirjoita("loppu.mid")


def kuolema():
    """Åsen kuolema (Peer Gynt, 1875), tahdit 1–8 Griegin omasta pianosatsista.

    Nuotit on luettu Kunkelin laitoksesta (1891), ja gambat soittavat äänet kuten
    jouset alkuperäisessä. Jokainen ääni on (sävelet, kesto) tahti kerrallaan.
    """
    # melodia, sen alla olevat äänet, tenori ja basso; `/` erottaa tahdit
    melodia = """F#3:2 B3:2 C#4:4 / F#3:2 B3:2 C#4:4 / D4:2 C#4:2 B3:2 C#4 D4 / E4:2 D4:2 C#4:3 -
                 F#3:2 B3:2 C#4:4 / F#3:2 B3:2 C#4:4 / E4:2 D4:2 C#4:2 D4 E4 / A#3:2 B3:4 -:2"""
    keski = """D3:2 F#3:2 A#3:4 / D3:2 F#3:2 A#3:4 / D3:2 E3 F#3 G3:2 F#3:2 / E3:2 F#3 G#3 A#3:3 -
               D3:2 F#3:2 B3:4 / D3:2 F#3:2 B3:4 / B3:2 B3:2 A#3:2 B3 C#4 / F#3 E3 F#3:4 -:2"""
    alempi = """-:4 F#3:4 / -:4 F#3:4 / -:8 / -:4 C#3:3 -
                -:4 E#3:4 / -:4 E#3:4 / E3:2 F#3 G#3 C#3:2 G#3 G3 / -:2 D3:4 -:2"""
    tenori = """B2:4 C#3:4 / B2:4 C#3:4 / B2:4 B2:4 / B2:4 -:4
                B2:4 C#3:4 / B2:4 C#3:4 / C#3:2 D3 E3 F#3:2 E3:2 / D3 C#3 B2:4 -:2"""
    basso = """B1:2 D2:2 F#2:4 / B1:2 D2:2 F#2:4 / B1:2 C#2 D2 E2:2 D2:2 / C#2:2 D2 E2 F#2:3 -
               B1:2 D2:2 G2:4 / B1:2 D2:2 G2:4 / C#2:2 D2 E2 F#2:2 E2:2 / D2 C#2 B1:4 -:2"""

    def voima(t):
        """p, joka paisuu säkeen puoliväliin; kertaus pp ja sen soinnut painolla"""
        tahti, isku = divmod(t, 4)
        if tahti < 2:
            return 78 + 4 * isku
        if tahti < 4:
            return 92 + 3 * (t - 8) if t < 12 else 104 - 5 * isku
        if tahti < 6:
            return 92 if isku == 2 else 68 + 3 * isku
        return 90 - 3 * (t - 24) if t < 28 else 76 - 5 * isku

    # loppu hidastuu
    o = Osa(8, [(0, 54), (27, 51), (28, 46), (29, 42)])
    o.soitin("Kuolema: Fiideli", 0, 42, 112, 50)
    o.soitin("Kuolema: Munkit", 1, 53, 124, 64)
    o.soitin("Kuolema: Gambat", 2, 50, 104, 78)
    o.soitin("Kuolema: Tenorigamba", 3, 43, 100, 86)
    o.soitin("Kuolema: Bassogamba", 4, 44, 112, 60)
    o.soitin("Kuolema: Nakkarat", 6, 48, 84, 58)

    def aani(nimi, teksti, oktaavi=0, eka=1.0, kertaus=1.0):
        """Osuudet voimasta tahdeissa 1–4 ja 5–8, 0 = vaiti"""
        for t, s, d in rivi(teksti.replace("/", " ").replace("E#", "F")):
            osuus = eka if t < 16 else kertaus
            if osuus:
                o.n(nimi, t, s + 12 * oktaavi, d, voima(t) * osuus, 0.98)

    # kertauksessa munkit laulavat melodian, ja soittimet säestävät
    aani("Kuolema: Munkit", melodia, 0, 0, 1.35)
    aani("Kuolema: Fiideli", melodia, 1, 1, 0.55)
    aani("Kuolema: Gambat", melodia, 0, 0.9, 0)
    aani("Kuolema: Gambat", keski, 0, 0.8, 0.6)
    aani("Kuolema: Gambat", alempi, 0, 0.8, 0.6)
    aani("Kuolema: Tenorigamba", tenori, 0, 0.85, 0.7)
    aani("Kuolema: Bassogamba", basso, 0, 1, 0.85)
    for t in (0, 4, 16, 20, 29):
        o.n("Kuolema: Nakkarat", t, k("B2"), 2, 56 if t else 80)
    o.kirjoita("kuolema.mid")


def tappo():
    """Isku taistelun päälle (`stinger`): teeman kohotus h:sta fis:iin.

    Fis sopii taisteluteeman molempiin sointuihin (h-molli ja Fis-duuri).
    """
    o = Osa(1, [(0, 176)])
    orkesteri(o)
    for nimi, s in (("Torvet", "F#3"), ("Torvet", "F#4"), ("Vielle", "F#5"), ("Skalmeija", "F#5")):
        o.n(nimi, 0, k(s), 0.5, 116)
        o.n(nimi, 1, k(s), 1.5, 124)
    o.n("Nakkarat", 0, k("F#2"), 0.5, 116)
    o.n("Nakkarat", 1, k("F#2"), 1, 124)
    o.n("Sotarumpu", 1, 41, 1, 118)
    o.n("Symbaali", 1, 76, 1, 104)
    o.kirjoita("tappo.mid")


def portaat():
    """Portaat hiipivän teeman päälle: teeman viisi ensimmäistä säveltä harpulla."""
    o = Osa(2, [(0, 116)])
    o.soitin("Harppu", 0, 47, 112, 74)
    o.soitin("Kellot", 1, 15, 84, 50)
    for i, s in enumerate("B3 C#4 D4 E4 F#4 B4 C#5 D5 E5 F#5".split()):
        o.n("Harppu", i / 5, k(s), 2, 84 + 4 * i)
    o.n("Harppu", 2, k("F#6"), 3, 112)
    o.n("Harppu", 2, k("F#3"), 3, 100)
    o.n("Kellot", 2, k("F#5"), 3, 96)
    o.kirjoita("portaat.mid")


hiipii(A, A_BASSO, A_SOINNUT, "hiipii-a.mid")
hiipii(B, B_BASSO, B_SOINNUT, "hiipii-b.mid")
raivo(A, A_BASSO, A_SOINNUT, "raivo-a.mid")
raivo(B, B_BASSO, B_SOINNUT, "raivo-b.mid")
nousu()
taytto()
loppu()
kuolema()
tappo()
portaat()

/* aaltola_ref – renders every Kapteeni Aaltola effect with the original synth.c
 * into mono 16-bit 44.1 kHz WAV files: the reference for RLML-aanipiiri, step 1.
 *
 *   make -C crates/rlml-audio/tools AALTOLA=../../../../kapteeni-aaltola
 *
 * One file per SfxId/arg: NAME.wav (arg 0) or NAME.ARG.wav. Seed 1, ambience off,
 * so the reverb is dry, as in a plain `sfx` render. */
#include <math.h>
#include <stdio.h>
#include <string.h>
#include "audio/synth.h"

static Synth syn;
static float buf[1024 * 2];

static void put16(FILE *f, int v) { fputc(v & 255, f); fputc((v >> 8) & 255, f); }
static void put32(FILE *f, long v) { put16(f, (int)(v & 0xFFFF)); put16(f, (int)((v >> 16) & 0xFFFF)); }

/* wet: the reverb's level (0 = dry), set directly with no ambience loops */
static void render_wet(const char *dir, const char *name, SfxId id, int arg, float wet);

static void render(const char *dir, const char *name, SfxId id, int arg)
{
    render_wet(dir, name, id, arg, 0.0f);
}

static void render_wet(const char *dir, const char *name, SfxId id, int arg, float wet)
{
    char path[512];
    snprintf(path, sizeof path, "%s/%s.wav", dir, name);
    FILE *f = fopen(path, "wb");
    if (!f) { perror(path); return; }
    const int rate = 44100;
    synth_init(&syn, rate, 1);
    syn.wet = syn.wet_target = wet;
    synth_trigger(&syn, id, arg);
    fwrite("RIFF\0\0\0\0WAVEfmt ", 1, 16, f);
    put32(f, 16); put16(f, 1); put16(f, 1); put32(f, rate); put32(f, rate * 2L); put16(f, 2); put16(f, 16);
    fwrite("data\0\0\0\0", 1, 8, f);
    long frames = 0;
    do {
        synth_render(&syn, buf, 1024);
        for (int i = 0; i < 1024; i++)
            put16(f, (int)lrintf(buf[2 * i] * 32767.0f));   /* effects are centred: L = R */
        frames += 1024;
    } while ((synth_active_voices(&syn) > 0 || (wet > 0 && frames < rate * 3L)) && frames < rate * 10L);
    fseek(f, 4, SEEK_SET);  put32(f, 36 + frames * 2);
    fseek(f, 40, SEEK_SET); put32(f, frames * 2);
    fclose(f);
    printf("%s %.3f s\n", path, (double)frames / rate);
}

/* an ambience: its loops and events, (L + R) / 2, for `seconds` */
static void ambience(const char *dir, const char *name, Ambience a, int seconds)
{
    char path[512];
    snprintf(path, sizeof path, "%s/%s.wav", dir, name);
    FILE *f = fopen(path, "wb");
    if (!f) { perror(path); return; }
    const int rate = 44100;
    synth_init(&syn, rate, 1);
    synth_set_ambience(&syn, a);
    long frames = (long)rate * seconds;
    fwrite("RIFF\0\0\0\0WAVEfmt ", 1, 16, f);
    put32(f, 16); put16(f, 1); put16(f, 1); put32(f, rate); put32(f, rate * 2L); put16(f, 2); put16(f, 16);
    fwrite("data\0\0\0\0", 1, 8, f);
    for (long n = 0; n < frames; n += 1024) {
        synth_render(&syn, buf, 1024);
        for (int i = 0; i < 1024; i++)
            put16(f, (int)lrintf((buf[2 * i] + buf[2 * i + 1]) * .5f * 32767.0f));
    }
    fseek(f, 4, SEEK_SET);  put32(f, 36 + frames * 2);
    fseek(f, 40, SEEK_SET); put32(f, frames * 2);
    fclose(f);
    printf("%s %d s\n", path, seconds);
}

int main(int argc, char **argv)
{
    const char *dir = argc > 1 ? argv[1] : ".";
    render(dir, "STEP", SFX_STEP, 0);
    render(dir, "STEP.CAVE_FLOOR", SFX_STEP, 1);
    render(dir, "BUMP", SFX_BUMP, 0);
    render(dir, "TREASURE", SFX_TREASURE, 0);
    render(dir, "KEY", SFX_KEY, 0);
    render(dir, "AMULET", SFX_AMULET, 0);
    render(dir, "CHEST", SFX_CHEST, 0);
    render(dir, "DOOR", SFX_DOOR, 0);
    render(dir, "DOOR_CLOSE", SFX_DOOR_CLOSE, 0);
    render(dir, "UNLOCK", SFX_UNLOCK, 0);
    render(dir, "HIMMELI", SFX_HIMMELI, 0);
    render(dir, "TRAVEL", SFX_TRAVEL, 0);
    /* the reverb as AMB_CAVE (0.8) and AMB_HOLD (0.18) set it */
    render_wet(dir, "REVERB.CAVE.KEY", SFX_KEY, 0, .8f);
    render_wet(dir, "REVERB.HOLD.KEY", SFX_KEY, 0, .18f);
    render_wet(dir, "REVERB.CAVE.TREASURE", SFX_TREASURE, 0, .8f);
    ambience(dir, "AMB.DECK", AMB_DECK, 12);
    ambience(dir, "AMB.HOLD", AMB_HOLD, 12);
    ambience(dir, "AMB.CAVE", AMB_CAVE, 12);
    return 0;
}

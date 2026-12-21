# Reference renders of Kapteeni Aaltola's synth.c (RLML-aanipiiri, step 1).
AALTOLA ?= ../../../../kapteeni-aaltola
OUT ?= ../tests/reference/aaltola
SRC = $(AALTOLA)/src

reference: aaltola_ref
	./aaltola_ref $(OUT)

aaltola_ref: aaltola_ref.c $(SRC)/audio/synth.c $(SRC)/audio/midisidious.c
	cc -std=c99 -O2 -Wall -I$(SRC) aaltola_ref.c $(SRC)/audio/synth.c $(SRC)/audio/midisidious.c -lm -o $@

.PHONY: reference

# Test Cart

A small NES program that plays Cartwave's **Export ▸ For a game** files the way a homebrew game does. It is
Cartwave's own test of that export (`crates/ui/tests/test_cart.rs`), written for it; no third-party code.

- `main.s`: reset as NESdev's [Init code](https://www.nesdev.org/wiki/Init_code) describes, then `cw_start` with
  `CW_STOP`; the NMI draws the song number and the state (in the ROM player's font), reads the pad (twice, until two
  reads agree) and calls `cw_update`. Left and Right pick a song, A plays it (`cw_start` in the NMI, then that frame's
  `cw_update`), B stops.
- `layout_a.cfg`: today's places. The player and its songs at $8000, zero page from $00, RAM from $0300, the DMC
  samples from $C000.
- `layout_b.cfg`: everything moved. The player and its songs at $C000, zero page from $80, RAM from $0600, the
  samples right after the songs. It holds 15 KB in all, so big songs fit layout A only.

The cart's own code and tables sit at $FC00-$FFFF. With `-D VRC6=1` the header says mapper 24 and the reset sets the
VRC6's banks so $8000-$FFFF reads straight through.

## Building it by hand

Next to an export (its `cartwave.inc` and `.s` files), with `font.chr` holding the 8 KB of tiles (the test writes
`ui::rom::art::chr()` there):

```
ca65 cartwave_player.s && ca65 cartwave_songs.s && ca65 cartwave_samples.s
ca65 main.s                      # a 2A03 export; for a VRC6 export: ca65 -D VRC6=1 main.s
ld65 -C layout_a.cfg -o cart.nes cartwave_player.o cartwave_songs.o cartwave_samples.o main.o
```

The export's objects go first, so the player gets the first bytes of the zero page and of the RAM.

## What the test checks

Each export, built in both layouts (layout A only where it doesn't fit B), runs in Cartwave's console
(`ui::rom::Player`). A is pressed on frame 2 (after Right for a later song), and every APU and VRC6 write is logged
for the song's length and two seconds more (15 s in a debug build). Per frame, the writes must equal the NSF export's,
with each $4012 taken as the sample whose bytes it points at; layout B must give the same writes as layout A; the
player's bytes must be where the exporter places them (in layout A with one song: exactly the engine's). B then
silences every voice and nothing more is written.

The check's own proof: one pointer in the songs file left unrelocated (its layout A address written as a number)
builds the same ROM in layout A and must fail in layout B.

Without ca65 and ld65 ([cc65](https://cc65.github.io/)) on PATH the tests say so and pass without checking;
`TEST_CART_REQUIRE_CC65=1` makes them fail instead. `EE3_ALL=1` runs every NES song of the corpus through the cart.

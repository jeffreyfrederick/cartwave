# Changelog

## 1.0.0 (2026-12-17)

The first release of Cartwave, on Linux, macOS and Windows.

### Write

- **Start a song** on the new-project screen: just music, NES, or NES with an extra sound chip (the Famicom's VRC6);
  start empty or from a style (Adventure, Battle, Town, Spooky, Dance) with drums, bass and chords written for you;
  start from a MIDI file; or open an example song.
- **Parts named by role** (Melody, Harmony, Bass, Drums, Samples, and more), each on one of the console's voices,
  assigned automatically and changeable in the part's header.
- **Arrange** MIDI clips: draw, move, resize, split, duplicate, rename, select time and loop it; the grid can follow the
  zoom.
- **Loop a clip:** turn on Loop in the piano roll, set the loop with its brace, then drag the clip longer in the
  arrangement and it repeats. Every export plays the repeats exactly as the editor does.
- **Piano roll:** draw, move, resize and quantize notes, a volume for every note, drum rows named by drum.
- **Time signatures and scales:** meter changes follow the ruler, the grid and the clock; pick a scale and stay in
  key.

### Play and record

- **Computer MIDI Keyboard** (`M`): play notes from your computer's keys. A MIDI keyboard works too (Settings > MIDI).
- **Record** (`F9`) into the armed part, with a metronome and count-in.
- **Capture:** played something good while not recording? Capture keeps it.

### Sound

- **Chip Synth** (pulse, triangle, noise, VRC6 pulse and saw) and **DPCM Sampler** on every part, with a preset
  browser of ready sounds.
- **Devices** on any part and on Main: MIDI effects (Chip Arp, Chord, Scale) and audio effects (Compressor, Limiter,
  Delay, Reverb), all automatable.
- **Mixer** with faders, pan, mute, solo, meters and automation.

### Hear it on the NES

- **Studio | NES:** Studio plays every part as written, with no limits; NES plays exactly what the console plays, from
  the same engine the exports use.
- **The fix list** names each difference in plain words and offers a fix you can listen to before you apply it. Every
  fix keeps a copy of your original part.

### Export

- **Audio file (WAV)**, with stems and a loudness target.
- **NES music file (NSF**, or NSFe with song names and lengths) and **NES cartridge (ROM)**, which play exactly like the
  NES side.
- **For a game:** the music and its player as source code for your own NES game.
- **MIDI file** of the notes as you wrote them.

### Files

- Projects save as `.cartwave`; files from before the rename (`.chipdaw`) still open.
- A project with a looped clip saves in file format 16, which this release introduced. Every other project keeps
  the older format it was saved in.

### Linux

- An AppImage for x86_64. It needs glibc 2.35 and libstdc++ from GCC 12 or newer (Ubuntu 22.04, Debian 12,
  Fedora 36 or newer), ALSA through PipeWire or PulseAudio, and X11 or Wayland.
- `.cartwave` files open in Cartwave from a desktop that installs its file type.
- Every download comes with a SHA-256 checksum file.

### macOS

- A zip for Macs with Apple silicon (M1 or newer), macOS 11 or newer: `Cartwave-1.0.0-macos-arm64.zip`, holding
  `Cartwave.app`. Not notarized by Apple: the first time (macOS 15 and later), open Cartwave and click **Done** when
  macOS says it can't verify the developer, then click **Open Anyway** next to Cartwave in **System Settings →
  Privacy & Security** (under **Security**) and confirm with your password. From then on it opens normally.

### Windows

- A zip for 64-bit Windows 10 and 11: `cartwave.exe` with its icon and version details, the licenses
  and the third-party notices; no installer. It opens no console window, and `cartwave --version`
  and `--help` still print in a terminal. Not signed: SmartScreen asks once (More info, Run anyway).

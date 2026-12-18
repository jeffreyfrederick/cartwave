# Cartwave

**Cartwave** is a chiptune DAW, made by **Jeffrey Scott Frederick**, free and open source
(MIT OR Apache-2.0). You write music the way you would in a modern DAW, with an arrangement, a
piano roll, a mixer and a preset browser, and one switch, **Studio | NES**, lets you hear the song
exactly as a real NES plays it. The NES music file and cartridge it exports run the same sound
engine as the editor, so what you hear on the NES side is what the console plays.

![Cartwave playing the example song "Night Drive": eight parts named by role, each with its own named MIDI clips over 24 bars, the browser open on the left and the meters moving](docs/screens/readme/hero-arrangement.png)

## Download

Cartwave 1.0 is on the [releases page](https://github.com/jeffreyfrederick/cartwave/releases), for
Linux, macOS and Windows:

- **Linux (x86_64):** `Cartwave-1.0.0-x86_64.AppImage`. See [Linux](#linux).
- **macOS (Apple silicon, M1 or newer; macOS 11 or newer):** `Cartwave-1.0.0-macos-arm64.zip`. It isn't notarized
  by Apple: see [macOS](#macos-why-cartwave-isnt-notarized-by-apple-yet) for how to open it the first time.
- **Windows (64-bit Windows 10 or 11):** `Cartwave-1.0.0-windows-x86_64.zip`. See [Windows](#windows).

A SHA-256 checksum file is published beside each download. What's new: [CHANGELOG.md](CHANGELOG.md).

## What you can do

- **Start a song** on the new-project screen: just music, NES, or NES with an extra sound chip (the
  Famicom's VRC6), empty or from a style with drums, bass and chords written for you; from a MIDI
  file; or open an example song.
- **Arrange** MIDI clips on parts named by role, each on one of the console's voices. **Loop a
  clip** and drag it longer to repeat it.
- **Write notes** in the piano roll, with a volume for every note, in your song's time signature
  and scale.
- **Play it in** from your computer's keys or a MIDI keyboard: record with the metronome, or
  **Capture** what you just played.
- **Shape the sound:** Chip Synth and DPCM Sampler on every part, about 200 presets, MIDI and
  audio effects, a mixer with meters and automation.
- **Export** audio, an NES music file, a cartridge ROM, code for your own NES game, or MIDI.
- Undo and redo everything. Projects save as `.cartwave` (`.chipdaw` files from before the rename
  still open).

![The new-project screen: NES with an extra sound chip, the Dance style chosen, and the eight parts it starts with](docs/screens/readme/new-project.png)

![The piano roll open on the "Night Hook" melody, playing, with a volume for every note](docs/screens/readme/hero-piano-roll.png)

![A looped clip: the piano roll's loop brace over the first two bars of "Last Call", and the clip stretched in the arrangement so it plays three passes](docs/screens/readme/loop.png)

![The control bar while playing: the Capture key lit and ready, after notes were played on the computer keyboard](docs/screens/readme/capture.png)

![Melody's device chain: Chip Synth, Delay and Reverb, under the arrangement](docs/screens/readme/devices.png)

**Help ▸ Keyboard Shortcuts** in the app lists every key. The common ones: `Space` play / stop,
`F9` record, `M` the computer keyboard, `Tab` mixer, `Shift`+`Tab` the clip's notes or its device,
`Ctrl`+`Alt`+`B` browser, `B` draw mode, `Ctrl`+`L` loop the selection, `Ctrl`+`Z` undo. On macOS,
`Cmd` stands for `Ctrl` and `Option` for `Alt`.

## Hear it on the NES

**Studio** plays every part as written, with no limits. **NES** plays exactly what the console
plays. Where they differ, a banner says how many things change, and the **fix list** names each one
in plain words, with a fix you can listen to before you apply it. Every fix keeps a copy of your
original part.

![The Studio side: the "Verse Lead" melody as written, chords and all](docs/screens/readme/switch-studio.png)

![The same clip on the NES side: the banner, and three chord notes marked because the NES plays one note at a time on a part](docs/screens/readme/switch-nes.png)

![The fix list: two fixes, the first one being listened to before it is applied](docs/screens/readme/fix-list.png)

## Export

`Ctrl`+`Shift`+`R`, or the export key in the top bar:

- **Audio file (WAV)** of the whole song, with stems if you want them and a loudness target;
- **NES music file (NSF**, or NSFe with song names and lengths), for NES music players;
- **NES cartridge (ROM)**, for emulators and flash cartridges;
- **For a game:** the music and its player as source code for your own NES game;
- **MIDI file** of the notes as you wrote them.

The NES music file and the cartridge play exactly like the NES side.

![The export dialog: audio file, NES music file, NES cartridge, for a game, and MIDI](docs/screens/readme/export.png)

## Linux

Download `Cartwave-1.0.0-x86_64.AppImage`, check it, make it executable and run it:

```sh
sha256sum -c Cartwave-1.0.0-x86_64.AppImage.sha256
chmod +x Cartwave-1.0.0-x86_64.AppImage
./Cartwave-1.0.0-x86_64.AppImage
```

It runs on x86_64 Linux with **glibc 2.35 and libstdc++ from GCC 12 or newer** (Ubuntu 22.04,
Debian 12, Fedora 36 or newer), **ALSA** for sound, which PipeWire and PulseAudio serve through
their ALSA plugins (`pipewire-alsa` or `alsa-plugins`), and **X11 or Wayland** with OpenGL,
fontconfig and FreeType.

The AppImage carries Cartwave's licenses and the third-party notices (`usr/share/doc/cartwave`) and
the `.cartwave` file type, so a desktop tool that integrates AppImages opens projects in Cartwave
with a double-click. Where FUSE isn't available (some containers), run it with
`--appimage-extract-and-run`.

## macOS: why Cartwave isn't notarized by Apple (yet)

Cartwave is free and open source. On a Mac, an app only opens without warnings if its developer
pays Apple $99 every year for a developer membership and sends each release to Apple for
notarization. There is no free route for an open-source project like ours: Apple's fee waiver
covers only nonprofits, schools and government bodies.

We don't think a yearly fee should stand between free software and the people who use it. So until
donations or sponsorship cover it, Cartwave's macOS builds are not notarized. Each one has its checksum
published beside the download, and you can build it yourself from source.

Download `Cartwave-1.0.0-macos-arm64.zip`, check it against the `.sha256` file beside it, unzip it
and move `Cartwave.app` to Applications:

```sh
shasum -a 256 -c Cartwave-1.0.0-macos-arm64.zip.sha256
```

**Opening it the first time (macOS 15 and later):**

1. Open Cartwave. macOS says it can't verify the developer; click **Done**.
2. Open **System Settings → Privacy & Security**, scroll to **Security**, and click **Open Anyway**
   next to Cartwave.
3. Confirm with your password. From then on it opens normally.

## Windows

Download `Cartwave-1.0.0-windows-x86_64.zip`, unzip it anywhere and run `cartwave.exe`. The zip
holds the app, its licenses and the third-party notices; there is nothing to install. To check the
download first, compare `certutil -hashfile Cartwave-1.0.0-windows-x86_64.zip SHA256` with the
`.sha256` file beside it.

Cartwave isn't signed with a code-signing certificate, for the same reason it isn't notarized on
macOS. The first time you run it, Microsoft Defender SmartScreen may say that Windows protected your
PC: click **More info**, then **Run anyway**. From then on it starts normally.

If **Smart App Control** is on (Windows 11), it blocks unsigned apps like Cartwave outright: its
message has no **Run anyway** button.

## Build from source

Requires a recent stable Rust toolchain (built with rustc 1.100). On Linux you also need
`pkg-config` and the development files for ALSA, fontconfig and FreeType (on Debian and Ubuntu:
`libasound2-dev libfontconfig1-dev libfreetype-dev`).

```sh
cargo run --release -p app                      # builds and runs target/release/cartwave(.exe)
cargo run --release -p app -- --size 1200x800   # initial logical window size
cargo run --release -p app -- song.cartwave     # opens a project
```

`cartwave --help` lists the options. `packaging/linux/build-appimage.sh --old-base` builds the
release AppImage (on Ubuntu 22.04, rootless, through bubblewrap); `packaging/macos/build-app.sh`
builds the Mac app; `packaging/windows/build-zip.sh` (in Git Bash) builds the Windows zip.

Vizia, the GUI toolkit, comes from a fork, pinned by commit in `[patch.crates-io]` in
`Cargo.toml`: [jeffreyfrederick/vizia](https://github.com/jeffreyfrederick/vizia) (tag 0.4.0 plus
focused fixes: performance, frame pacing, macOS color, input timing). The first build compiles
Skia through `skia-safe`, which downloads prebuilt binaries when they are available for your
target.

Layout:

- `crates/chip`: the emulator (NES 2A03 + VRC6) and sound driver (`no_std`, no dependencies).
- `crates/engine`: the real-time host (cpal output, lock-free queues, song snapshots).
- `crates/ui`: the library (views, theme, state, the checker and the exports).
- `crates/app`: the standalone window (the `cartwave` executable).

## Documents

- [CHANGELOG.md](CHANGELOG.md): what each release brings.
- The listening pack is in [`docs/audio/`](docs/audio/), and the tuning table is in
  [`docs/tuning.md`](docs/tuning.md).
- [`docs/ASSETS.md`](docs/ASSETS.md): where every non-code file came from.

## Not affiliated

Cartwave is not affiliated with, endorsed or sponsored by Nintendo or any other console maker.
Console names are used only to say what hardware a song plays on.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT), at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion
in this work by you, as defined in the Apache-2.0 license, shall be dual licensed as above,
without any additional terms or conditions.

Third-party components keep their own licenses: see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
The bundled fonts (Inter and JetBrains Mono) are under the SIL Open Font License 1.1; see
`assets/fonts/*-OFL.txt`. Some dependencies (including Vizia's CSS stack) are MPL-2.0, which is
file-level copyleft and compatible with this license choice.

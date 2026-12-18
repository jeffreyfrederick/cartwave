# Third-party notices

Cartwave is MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`). This file lists third-party code, fonts and data that
ship inside Cartwave's release files, with their licenses. Cartwave's own assets and where they came from are in
[`docs/ASSETS.md`](docs/ASSETS.md).

Contents: the fonts; Skia and the libraries inside it; the Linux AppImage runtime; the window toolkit and
accessibility; every Rust crate from `Cargo.lock`.

## Fonts

Embedded in every Cartwave program, unmodified and under their original names, as the SIL Open Font License 1.1
allows. The license texts are in the repository next to the fonts.

| Font | Version | Copyright | License | License text |
|---|---|---|---|---|
| Inter (Regular, Medium, SemiBold, Bold, ExtraBoldItalic) | 4.001 | Copyright 2016 The Inter Project Authors | SIL OFL 1.1 | `assets/fonts/Inter-OFL.txt` |
| JetBrains Mono (Regular, Medium, SemiBold) | 2.304 | Copyright 2020 The JetBrains Mono Project Authors | SIL OFL 1.1 | `assets/fonts/JetBrainsMono-OFL.txt` |

## Skia, and the libraries inside it

Cartwave draws through **Skia** (via the `skia-safe` and `skia-bindings` crates, rust-skia, MIT), linked statically
from rust-skia's prebuilt binaries (https://github.com/rust-skia/skia-binaries). Skia is BSD-3-Clause
(https://skia.googlesource.com/skia/+/main/LICENSE). The prebuilt libraries also contain these libraries from Skia's
`third_party` folder (read from the symbols the Linux x86_64 libraries define; the Windows and macOS builds use the same
feature set):

| Component | License | License text |
|---|---|---|
| Skia | BSD-3-Clause | https://skia.googlesource.com/skia/+/main/LICENSE |
| HarfBuzz (text shaping) | MIT ("Old MIT") | https://github.com/harfbuzz/harfbuzz/blob/main/COPYING |
| ICU (line breaking; its data is embedded) | Unicode License v3 | https://github.com/unicode-org/icu/blob/main/LICENSE |
| libjpeg-turbo | IJG, BSD-3-Clause and zlib | https://github.com/libjpeg-turbo/libjpeg-turbo/blob/main/LICENSE.md |
| libpng | libpng License (PNG Reference Library License v2) | http://www.libpng.org/pub/png/src/libpng-LICENSE.txt |
| zlib | zlib | https://zlib.net/zlib_license.html |
| Expat (SVG parsing) | MIT | https://github.com/libexpat/libexpat/blob/master/expat/COPYING |
| Wuffs (image decoding) | Apache-2.0 OR MIT | https://github.com/google/wuffs/blob/main/LICENSE |

On Linux, FreeType and fontconfig come from the system and are not shipped.

## The Linux AppImage

Every AppImage (`packaging/linux/build-appimage.sh`) starts with the **AppImage type2 runtime**, the small program that
mounts or extracts the image and runs Cartwave from it. It is downloaded from the AppImage project's releases at build
time (release 20251108, pinned by its SHA-256 in `build-appimage.sh`) and is not part of this repository. Source and
build instructions: https://github.com/AppImage/type2-runtime

The runtime is one statically linked program containing code from:

| Component | License | License text |
|---|---|---|
| AppImage type2 runtime | MIT | https://github.com/AppImage/type2-runtime/blob/main/LICENSE |
| libfuse (libfuse3) | LGPL-2.1 | https://github.com/libfuse/libfuse/blob/master/LGPL2.txt |
| squashfuse | BSD-2-Clause | https://github.com/vasi/squashfuse/blob/master/LICENSE |
| musl libc | MIT | https://git.musl-libc.org/cgit/musl/tree/COPYRIGHT |
| zstd (libzstd) | BSD-3-Clause (or GPL-2.0) | https://github.com/facebook/zstd/blob/dev/LICENSE |
| zlib | zlib | https://zlib.net/zlib_license.html |

The runtime prints the same list itself: run the AppImage with `--appimage-help`. libfuse is LGPL-2.1: its source, and
the runtime's source and build scripts that link it, are available from the links above, so you can rebuild the
runtime with a modified libfuse and repack the AppImage with `appimagetool --runtime-file`.

## The window toolkit and accessibility

Cartwave's window, drawing and input come from **vizia**, built from Cartwave's fork of it (vizia 0.4.0 plus focused
commits), pinned to one commit in `Cargo.toml`. vizia connects the window to the system's screen readers through
**AccessKit**. Both are compiled into every Cartwave program.

| Component | Version | Licence | Licence text and source |
|---|---|---|---|
| vizia (fork: vizia, vizia_core, vizia_winit, vizia_style, vizia_reactive, vizia_storage, vizia_input, vizia_window, vizia_id) | 0.4.0 + fork commits (`Cargo.toml` rev) | MIT | https://github.com/jeffreyfrederick/vizia/blob/main/LICENSE (upstream: https://github.com/vizia/vizia) |
| accesskit | 0.24.1 | MIT OR Apache-2.0 | https://github.com/AccessKit/accesskit |
| accesskit_winit | 0.33.2 | Apache-2.0 | https://github.com/AccessKit/accesskit/tree/main/adapters/winit |
| accesskit_consumer | 0.38.0 | MIT OR Apache-2.0 | https://github.com/AccessKit/accesskit/tree/main/accesskit_consumer |
| accesskit_unix (Linux) | 0.22.1 | MIT OR Apache-2.0 | https://github.com/AccessKit/accesskit/tree/main/adapters/unix |
| accesskit_atspi_common (Linux) | 0.19.1 | MIT OR Apache-2.0 | https://github.com/AccessKit/accesskit/tree/main/adapters/atspi-common |
| accesskit_windows (Windows) | 0.34.0 | MIT OR Apache-2.0 | https://github.com/AccessKit/accesskit/tree/main/adapters/windows |
| accesskit_macos (macOS) | 0.26.3 | MIT OR Apache-2.0 | https://github.com/AccessKit/accesskit/tree/main/adapters/macos |

| Parts of accesskit_windows and accesskit_atspi_common, derived from Chromium | (in the crates above) | BSD-3-Clause | https://github.com/AccessKit/accesskit/blob/main/LICENSE.chromium |

AccessKit's licence texts are at the root of its repository (`LICENSE-MIT`, `LICENSE-APACHE`, `LICENSE.chromium`):
https://github.com/AccessKit/accesskit. The exact versions are in `Cargo.lock`.

## Every Rust crate

Generated from `Cargo.lock` by `python3 tools/notices/cargo_deps.py` (rerun it after any dependency change; a test
fails until you do). Most crates are MIT, Apache-2.0 or both; each crate's license text and copyright line are in its
source package (crates.io, or the git source named). "Built for" says which release programs compile it in.

<!-- cargo-deps:begin (tools/notices/cargo_deps.py writes this section) -->

352 crates are compiled into Cartwave's release programs (Linux, Windows and macOS together; build
scripts and code generators included). Licenses as each crate declares them, by count:

- MIT OR Apache-2.0: 151
- MIT: 102
- Apache-2.0 OR MIT: 35
- Apache-2.0: 16
- Zlib OR Apache-2.0 OR MIT: 9
- MPL-2.0: 5
- Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT: 4
- BSD-3-Clause: 3
- BSL-1.0: 3
- MIT OR Apache-2.0 OR Zlib: 3
- Unicode-3.0: 3
- Unlicense OR MIT: 3
- (MIT OR Apache-2.0) AND Unicode-3.0: 2
- BSD-2-Clause: 2
- MIT OR Zlib OR Apache-2.0: 2
- Zlib: 2
- (MIT OR Apache-2.0) AND Unicode-DFS-2016: 1
- 0BSD OR MIT OR Apache-2.0: 1
- Apache-2.0 AND MIT: 1
- Apache-2.0 OR GPL-2.0-only: 1
- BSD-2-Clause OR Apache-2.0 OR MIT: 1
- BSD-2-Clause OR MIT OR Apache-2.0: 1
- ISC: 1

| Crate | Version | License | Built for | Source |
|---|---|---|---|---|
| ab_glyph | 0.2.32 | Apache-2.0 | Linux | https://github.com/alexheretic/ab-glyph |
| ab_glyph_rasterizer | 0.1.10 | Apache-2.0 | Linux | https://github.com/alexheretic/ab-glyph |
| accesskit | 0.24.1 | MIT OR Apache-2.0 | all | https://github.com/AccessKit/accesskit |
| accesskit_atspi_common | 0.19.1 | MIT OR Apache-2.0 | Linux | https://github.com/AccessKit/accesskit |
| accesskit_consumer | 0.38.0 | MIT OR Apache-2.0 | all | https://github.com/AccessKit/accesskit |
| accesskit_macos | 0.26.3 | MIT OR Apache-2.0 | macOS | https://github.com/AccessKit/accesskit |
| accesskit_unix | 0.22.1 | MIT OR Apache-2.0 | Linux | https://github.com/AccessKit/accesskit |
| accesskit_windows | 0.34.0 | MIT OR Apache-2.0 | Windows | https://github.com/AccessKit/accesskit |
| accesskit_winit | 0.33.2 | Apache-2.0 | all | https://github.com/AccessKit/accesskit |
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 | all | https://github.com/oyvindln/adler2 |
| ahash | 0.8.13 | MIT OR Apache-2.0 | Linux | https://github.com/tkaitchuck/ahash |
| aho-corasick | 1.1.5 | Unlicense OR MIT | all | https://github.com/BurntSushi/aho-corasick |
| allocator-api2 | 0.2.21 | MIT OR Apache-2.0 | all | https://github.com/zakarumych/allocator-api2 |
| alsa | 0.11.0 | Apache-2.0 OR MIT | Linux | https://github.com/diwic/alsa-rs |
| alsa-sys | 0.4.0 | MIT | Linux | https://github.com/diwic/alsa-sys |
| arrayref | 0.3.9 | BSD-2-Clause | Linux | https://github.com/droundy/arrayref |
| arrayvec | 0.7.8 | MIT OR Apache-2.0 | Linux | https://github.com/bluss/arrayvec |
| as-raw-xcb-connection | 1.0.1 | MIT OR Apache-2.0 | Linux | https://github.com/psychon/as-raw-xcb-connection |
| async-broadcast | 0.7.2 | MIT OR Apache-2.0 | Linux | https://github.com/smol-rs/async-broadcast |
| async-channel | 2.5.0 | Apache-2.0 OR MIT | Linux | https://github.com/smol-rs/async-channel |
| async-executor | 1.14.1 | Apache-2.0 OR MIT | Linux | https://github.com/smol-rs/async-executor |
| async-io | 2.6.0 | Apache-2.0 OR MIT | Linux | https://github.com/smol-rs/async-io |
| async-lock | 3.5.0 | Apache-2.0 OR MIT | Linux | https://github.com/smol-rs/async-lock |
| async-process | 2.5.0 | Apache-2.0 OR MIT | Linux | https://github.com/smol-rs/async-process |
| async-recursion | 1.2.0 | MIT OR Apache-2.0 | Linux | https://github.com/dcchut/async-recursion |
| async-signal | 0.2.14 | Apache-2.0 OR MIT | Linux | https://github.com/smol-rs/async-signal |
| async-task | 4.7.1 | Apache-2.0 OR MIT | Linux | https://github.com/smol-rs/async-task |
| async-trait | 0.1.92 | MIT OR Apache-2.0 | Linux | https://github.com/dtolnay/async-trait |
| atomic-waker | 1.1.2 | Apache-2.0 OR MIT | Linux | https://github.com/smol-rs/atomic-waker |
| atspi | 0.29.0 | Apache-2.0 OR MIT | Linux | https://github.com/odilia-app/atspi |
| atspi-common | 0.13.0 | Apache-2.0 OR MIT | Linux | https://github.com/odilia-app/atspi |
| atspi-proxies | 0.13.0 | Apache-2.0 OR MIT | Linux | https://github.com/odilia-app/atspi |
| autocfg | 1.5.1 | Apache-2.0 OR MIT | all | https://github.com/cuviper/autocfg |
| base64 | 0.22.1 | MIT OR Apache-2.0 | all | https://github.com/marshallpierce/rust-base64 |
| bindgen | 0.72.1 | BSD-3-Clause | all | https://github.com/rust-lang/rust-bindgen |
| bitflags | 1.3.2 | MIT OR Apache-2.0 | all | https://github.com/bitflags/bitflags |
| bitflags | 2.13.2 | MIT OR Apache-2.0 | all | https://github.com/bitflags/bitflags |
| block2 | 0.5.1 | MIT | macOS | https://github.com/madsmtm/objc2 |
| block2 | 0.6.2 | MIT | macOS | https://github.com/madsmtm/objc2 |
| blocking | 1.7.0 | Apache-2.0 OR MIT | Linux | https://github.com/smol-rs/blocking |
| bytemuck | 1.25.2 | Zlib OR Apache-2.0 OR MIT | Linux | https://github.com/Lokathor/bytemuck |
| byteorder | 1.5.0 | Unlicense OR MIT | all | https://github.com/BurntSushi/byteorder |
| calloop | 0.13.0 | MIT | Linux | https://github.com/Smithay/calloop |
| calloop | 0.14.5 | MIT | Linux | https://github.com/Smithay/calloop |
| calloop-wayland-source | 0.3.0 | MIT | Linux | https://github.com/smithay/calloop-wayland-source |
| calloop-wayland-source | 0.4.1 | MIT | Linux | https://github.com/smithay/calloop-wayland-source |
| caseless | 0.2.2 | MIT | all | https://github.com/unicode-rs/rust-caseless |
| cc | 1.11.3 | MIT OR Apache-2.0 | all | https://github.com/rust-lang/cc-rs |
| cexpr | 0.6.0 | Apache-2.0 OR MIT | all | https://github.com/jethrogb/rust-cexpr |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 | all | https://github.com/rust-lang/cfg-if |
| cfg_aliases | 0.2.2 | MIT | all | https://github.com/katharostech/cfg_aliases |
| cgl | 0.3.2 | MIT OR Apache-2.0 | macOS | https://github.com/servo/cgl-rs |
| chrono | 0.4.45 | MIT OR Apache-2.0 | all | https://github.com/chronotope/chrono |
| clang-sys | 1.9.1 | Apache-2.0 | all | https://github.com/KyleMayes/clang-sys |
| clipboard-win | 5.4.3 | BSL-1.0 | Windows | https://github.com/DoumanAsh/clipboard-win |
| comrak | 0.51.0 | BSD-2-Clause | all | https://github.com/kivikakk/comrak |
| concurrent-queue | 2.5.0 | Apache-2.0 OR MIT | Linux | https://github.com/smol-rs/concurrent-queue |
| copypasta | 0.10.2 | MIT OR Apache-2.0 | all | https://github.com/alacritty/copypasta |
| core-foundation | 0.10.1 | MIT OR Apache-2.0 | macOS | https://github.com/servo/core-foundation-rs |
| core-foundation | 0.9.4 | MIT OR Apache-2.0 | macOS | https://github.com/servo/core-foundation-rs |
| core-foundation-sys | 0.8.7 | MIT OR Apache-2.0 | macOS | https://github.com/servo/core-foundation-rs |
| core-graphics | 0.23.2 | MIT OR Apache-2.0 | macOS | https://github.com/servo/core-foundation-rs |
| core-graphics-types | 0.1.3 | MIT OR Apache-2.0 | macOS | https://github.com/servo/core-foundation-rs |
| coreaudio-rs | 0.14.2 | MIT OR Apache-2.0 | macOS | https://github.com/RustAudio/coreaudio-rs.git |
| coremidi | 0.9.2 | MIT | macOS | https://github.com/chris-zen/coremidi |
| coremidi-sys | 3.2.1 | MIT | macOS | https://github.com/jonas-k/coremidi-sys |
| cpal | 0.18.2 | Apache-2.0 | all | https://github.com/RustAudio/cpal |
| crc32fast | 1.5.5 | MIT OR Apache-2.0 | all | https://github.com/srijs/rust-crc32fast |
| crossbeam-channel | 0.5.17 | MIT OR Apache-2.0 | all | https://github.com/crossbeam-rs/crossbeam |
| crossbeam-utils | 0.8.23 | MIT OR Apache-2.0 | all | https://github.com/crossbeam-rs/crossbeam |
| cssparser | 0.35.0 | MPL-2.0 | all | https://github.com/servo/rust-cssparser |
| cssparser-color | 0.3.0 | MPL-2.0 | all | https://github.com/servo/rust-cssparser |
| cssparser-macros | 0.6.1 | MPL-2.0 | all | https://github.com/servo/rust-cssparser |
| cursor-icon | 1.2.0 | MIT OR Apache-2.0 OR Zlib | all | https://github.com/rust-windowing/cursor-icon |
| dasp_frame | 0.11.0 | MIT OR Apache-2.0 | all | https://github.com/rustaudio/dasp.git |
| dasp_sample | 0.11.0 | MIT OR Apache-2.0 | all | https://github.com/rustaudio/sample.git |
| derive_more | 2.1.1 | MIT | all | https://github.com/JelteF/derive_more |
| derive_more-impl | 2.1.1 | MIT | all | https://github.com/JelteF/derive_more |
| dispatch | 0.2.0 | MIT | macOS | http://github.com/SSheldon/rust-dispatch |
| dispatch2 | 0.3.1 | Zlib OR Apache-2.0 OR MIT | macOS | https://github.com/madsmtm/objc2 |
| displaydoc | 0.2.7 | MIT OR Apache-2.0 | all | https://github.com/yaahc/displaydoc |
| dlib | 0.5.3 | MIT | Linux | https://github.com/elinorbgr/dlib |
| downcast-rs | 1.2.1 | MIT OR Apache-2.0 | Linux | https://github.com/marcianx/downcast-rs |
| dpi | 0.1.2 | Apache-2.0 AND MIT | all | https://github.com/rust-windowing/winit |
| dtoa | 1.0.11 | MIT OR Apache-2.0 | all | https://github.com/dtolnay/dtoa |
| dtoa-short | 0.3.5 | MPL-2.0 | all | https://github.com/upsuper/dtoa-short |
| ebur128 | 0.1.11 | MIT | all | https://github.com/sdroege/ebur128 |
| either | 1.19.0 | MIT OR Apache-2.0 | all | https://github.com/rayon-rs/either |
| endi | 1.1.1 | MIT | Linux | https://github.com/zeenix/endi |
| entities | 1.0.1 | MIT | all | https://github.com/p-jackson/entities |
| enumflags2 | 0.7.12 | MIT OR Apache-2.0 | Linux | https://github.com/meithecatte/enumflags2 |
| enumflags2_derive | 0.7.12 | MIT OR Apache-2.0 | Linux | https://github.com/meithecatte/enumflags2 |
| equivalent | 1.0.3 | Apache-2.0 OR MIT | all | https://github.com/indexmap-rs/equivalent |
| errno | 0.3.15 | MIT OR Apache-2.0 | Linux, macOS | https://github.com/lambda-fairy/rust-errno |
| error-code | 3.4.0 | BSL-1.0 | Windows | https://github.com/DoumanAsh/error-code |
| event-listener | 5.4.2 | Apache-2.0 OR MIT | Linux | https://github.com/smol-rs/event-listener |
| event-listener-strategy | 0.5.4 | Apache-2.0 OR MIT | Linux | https://github.com/smol-rs/event-listener-strategy |
| fastrand | 2.5.0 | Apache-2.0 OR MIT | all | https://github.com/smol-rs/fastrand |
| fdeflate | 0.3.7 | MIT OR Apache-2.0 | macOS | https://github.com/image-rs/fdeflate |
| filetime | 0.2.30 | MIT OR Apache-2.0 | all | https://github.com/alexcrichton/filetime |
| find-msvc-tools | 0.1.15 | MIT OR Apache-2.0 | all | https://github.com/rust-lang/cc-rs |
| finl_unicode | 1.5.1 | (MIT OR Apache-2.0) AND Unicode-DFS-2016 | all | https://github.com/dahosek/finl_unicode |
| flate2 | 1.1.11 | MIT OR Apache-2.0 | all | https://github.com/rust-lang/flate2-rs |
| fluent-bundle | 0.15.3 | Apache-2.0 OR MIT | all | https://github.com/projectfluent/fluent-rs |
| fluent-langneg | 0.13.1 | Apache-2.0 OR MIT | all | https://github.com/projectfluent/fluent-langneg-rs |
| fluent-syntax | 0.11.1 | Apache-2.0 OR MIT | all | https://github.com/projectfluent/fluent-rs |
| foldhash | 0.2.0 | Zlib | all | https://github.com/orlp/foldhash |
| foreign-types | 0.5.0 | MIT OR Apache-2.0 | macOS | https://github.com/sfackler/foreign-types |
| foreign-types-macros | 0.2.4 | MIT OR Apache-2.0 | macOS | https://github.com/sfackler/foreign-types |
| foreign-types-shared | 0.3.1 | MIT OR Apache-2.0 | macOS | https://github.com/sfackler/foreign-types |
| futures-core | 0.3.34 | MIT OR Apache-2.0 | Linux | https://github.com/rust-lang/futures-rs |
| futures-io | 0.3.34 | MIT OR Apache-2.0 | Linux | https://github.com/rust-lang/futures-rs |
| futures-lite | 2.6.1 | Apache-2.0 OR MIT | Linux | https://github.com/smol-rs/futures-lite |
| futures-macro | 0.3.34 | MIT OR Apache-2.0 | Linux | https://github.com/rust-lang/futures-rs |
| futures-task | 0.3.34 | MIT OR Apache-2.0 | Linux | https://github.com/rust-lang/futures-rs |
| futures-util | 0.3.34 | MIT OR Apache-2.0 | Linux | https://github.com/rust-lang/futures-rs |
| fxhash | 0.2.1 | Apache-2.0 OR MIT | all | https://github.com/cbreeden/fxhash |
| gethostname | 1.1.0 | Apache-2.0 | Linux | https://codeberg.org/swsnr/gethostname.rs.git |
| getrandom | 0.4.3 | MIT OR Apache-2.0 | Linux, Windows | https://github.com/rust-random/getrandom |
| gl | 0.14.0 | Apache-2.0 | all | https://github.com/brendanzab/gl-rs/ |
| gl_generator | 0.14.0 | Apache-2.0 | all | https://github.com/brendanzab/gl-rs/ |
| glob | 0.3.4 | MIT OR Apache-2.0 | all | https://github.com/rust-lang/glob |
| glutin | 0.32.3 | Apache-2.0 | all | https://github.com/rust-windowing/glutin |
| glutin-winit | 0.5.0 | MIT | all | https://github.com/rust-windowing/glutin |
| glutin_egl_sys | 0.7.1 | Apache-2.0 | Linux, Windows | https://github.com/rust-windowing/glutin |
| glutin_glx_sys | 0.6.1 | Apache-2.0 | Linux | https://github.com/rust-windowing/glutin |
| glutin_wgl_sys | 0.6.1 | Apache-2.0 | Windows | https://github.com/rust-windowing/glutin |
| hashbrown | 0.16.1 | MIT OR Apache-2.0 | all | https://github.com/rust-lang/hashbrown |
| hashbrown | 0.17.2 | MIT OR Apache-2.0 | all | https://github.com/rust-lang/hashbrown |
| heck | 0.5.0 | MIT OR Apache-2.0 | all | https://github.com/withoutboats/heck |
| hex | 0.4.3 | MIT OR Apache-2.0 | Linux | https://github.com/KokaKiwi/rust-hex |
| iana-time-zone | 0.1.65 | MIT OR Apache-2.0 | Linux, macOS | https://github.com/strawlab/iana-time-zone |
| indexmap | 2.14.2 | Apache-2.0 OR MIT | all | https://github.com/indexmap-rs/indexmap |
| intl-memoizer | 0.5.3 | Apache-2.0 OR MIT | all | https://github.com/projectfluent/fluent-rs |
| intl_pluralrules | 7.0.2 | Apache-2.0 OR MIT | all | https://github.com/zbraniecki/pluralrules |
| is-docker | 0.2.0 | MIT | Linux | https://github.com/TheLarkInn/is-docker |
| is-wsl | 0.4.0 | MIT | Linux | https://github.com/TheLarkInn/is-wsl |
| itertools | 0.13.0 | MIT OR Apache-2.0 | all | https://github.com/rust-itertools/itertools |
| itoa | 1.0.19 | MIT OR Apache-2.0 | all | https://github.com/dtolnay/itoa |
| jetscii | 0.5.3 | MIT OR Apache-2.0 | all | https://github.com/shepmaster/jetscii |
| jobserver | 0.1.35 | MIT OR Apache-2.0 | all | https://github.com/rust-lang/jobserver-rs |
| keyboard-types | 0.7.0 | MIT OR Apache-2.0 | all | https://github.com/pyfisch/keyboard-types |
| keyboard-types | 0.8.3 | MIT OR Apache-2.0 | all | https://github.com/rust-windowing/keyboard-types |
| khronos_api | 3.1.0 | Apache-2.0 | all | https://github.com/brendanzab/gl-rs/ |
| libc | 0.2.191 | MIT OR Apache-2.0 | all | https://github.com/rust-lang/libc |
| libloading | 0.8.9 | ISC | all | https://github.com/nagisa/rust_libloading/ |
| linux-raw-sys | 0.12.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Linux | https://github.com/sunfishcode/linux-raw-sys |
| linux-raw-sys | 0.4.15 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Linux | https://github.com/sunfishcode/linux-raw-sys |
| lock_api | 0.4.14 | MIT OR Apache-2.0 | all | https://github.com/Amanieu/parking_lot |
| log | 0.4.35 | MIT OR Apache-2.0 | all | https://github.com/rust-lang/log |
| mach2 | 0.6.0 | BSD-2-Clause OR MIT OR Apache-2.0 | macOS | https://github.com/JohnTitor/mach2 |
| memchr | 2.8.3 | Unlicense OR MIT | all | https://github.com/BurntSushi/memchr |
| memmap2 | 0.9.12 | MIT OR Apache-2.0 | Linux | https://github.com/RazrFalcon/memmap2-rs |
| midir | 0.11.2 | MIT | all | https://github.com/Boddlnagg/midir |
| minimal-lexical | 0.2.1 | MIT OR Apache-2.0 | all | https://github.com/Alexhuszagh/minimal-lexical |
| miniz_oxide | 0.8.9 | MIT OR Zlib OR Apache-2.0 | macOS | https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 | all | https://github.com/Frommi/miniz_oxide/tree/master/miniz_oxide |
| morphorm | 0.8.0 | MIT | all | https://github.com/vizia/morphorm |
| muda | 0.22.0 | Apache-2.0 OR MIT | all | https://github.com/tauri-apps/muda |
| new_debug_unreachable | 1.0.6 | MIT | all | https://github.com/mbrubeck/rust-debug-unreachable |
| nom | 7.1.3 | MIT | all | https://github.com/Geal/nom |
| num-traits | 0.2.19 | MIT OR Apache-2.0 | all | https://github.com/rust-num/num-traits |
| objc-sys | 0.3.5 | MIT | macOS | https://github.com/madsmtm/objc2 |
| objc2 | 0.5.3 | MIT | macOS | https://github.com/madsmtm/objc2 |
| objc2 | 0.6.5 | MIT | macOS | https://github.com/madsmtm/objc2 |
| objc2-app-kit | 0.2.2 | MIT | macOS | https://github.com/madsmtm/objc2 |
| objc2-app-kit | 0.3.2 | Zlib OR Apache-2.0 OR MIT | macOS | https://github.com/madsmtm/objc2 |
| objc2-audio-toolbox | 0.3.2 | Zlib OR Apache-2.0 OR MIT | macOS | https://github.com/madsmtm/objc2 |
| objc2-core-audio | 0.3.2 | Zlib OR Apache-2.0 OR MIT | macOS | https://github.com/madsmtm/objc2 |
| objc2-core-audio-types | 0.3.2 | Zlib OR Apache-2.0 OR MIT | macOS | https://github.com/madsmtm/objc2 |
| objc2-core-data | 0.2.2 | MIT | macOS | https://github.com/madsmtm/objc2 |
| objc2-core-foundation | 0.3.2 | Zlib OR Apache-2.0 OR MIT | macOS | https://github.com/madsmtm/objc2 |
| objc2-core-image | 0.2.2 | MIT | macOS | https://github.com/madsmtm/objc2 |
| objc2-encode | 4.1.0 | MIT | macOS | https://github.com/madsmtm/objc2 |
| objc2-foundation | 0.2.2 | MIT | macOS | https://github.com/madsmtm/objc2 |
| objc2-foundation | 0.3.2 | MIT | macOS | https://github.com/madsmtm/objc2 |
| objc2-metal | 0.2.2 | MIT | macOS | https://github.com/madsmtm/objc2 |
| objc2-quartz-core | 0.2.2 | MIT | macOS | https://github.com/madsmtm/objc2 |
| objc2-uniform-type-identifiers | 0.3.2 | Zlib OR Apache-2.0 OR MIT | macOS | https://github.com/madsmtm/objc2 |
| once_cell | 1.21.4 | MIT OR Apache-2.0 | all | https://github.com/matklad/once_cell |
| open | 5.4.5 | MIT | all | https://github.com/Byron/open-rs |
| ordered-stream | 0.2.0 | MIT OR Apache-2.0 | Linux | https://github.com/danieldg/ordered-stream |
| owned_ttf_parser | 0.25.1 | Apache-2.0 | Linux | https://github.com/alexheretic/owned-ttf-parser |
| parking | 2.2.1 | Apache-2.0 OR MIT | Linux | https://github.com/smol-rs/parking |
| parking_lot | 0.12.5 | MIT OR Apache-2.0 | all | https://github.com/Amanieu/parking_lot |
| parking_lot_core | 0.9.12 | MIT OR Apache-2.0 | all | https://github.com/Amanieu/parking_lot |
| percent-encoding | 2.3.2 | MIT OR Apache-2.0 | all | https://github.com/servo/rust-url/ |
| phf | 0.11.3 | MIT | all | https://github.com/rust-phf/rust-phf |
| phf | 0.13.1 | MIT | all | https://github.com/rust-phf/rust-phf |
| phf_codegen | 0.11.3 | MIT | all | https://github.com/rust-phf/rust-phf |
| phf_codegen | 0.13.1 | MIT | all | https://github.com/rust-phf/rust-phf |
| phf_generator | 0.11.3 | MIT | all | https://github.com/rust-phf/rust-phf |
| phf_generator | 0.13.1 | MIT | all | https://github.com/rust-phf/rust-phf |
| phf_macros | 0.11.3 | MIT | all | https://github.com/rust-phf/rust-phf |
| phf_macros | 0.13.1 | MIT | all | https://github.com/rust-phf/rust-phf |
| phf_shared | 0.11.3 | MIT | all | https://github.com/rust-phf/rust-phf |
| phf_shared | 0.13.1 | MIT | all | https://github.com/rust-phf/rust-phf |
| pin-project-lite | 0.2.18 | Apache-2.0 OR MIT | all | https://github.com/taiki-e/pin-project-lite |
| piper | 0.2.5 | MIT OR Apache-2.0 | Linux | https://github.com/smol-rs/piper |
| pkg-config | 0.3.34 | MIT OR Apache-2.0 | all | https://github.com/rust-lang/pkg-config-rs |
| png | 0.18.1 | MIT OR Apache-2.0 | macOS | https://github.com/image-rs/image-png |
| polling | 3.11.0 | Apache-2.0 OR MIT | Linux | https://github.com/smol-rs/polling |
| pollster | 1.0.3 | MIT OR Apache-2.0 | Linux | https://github.com/zesterer/pollster |
| precomputed-hash | 0.1.1 | MIT | all | https://github.com/emilio/precomputed-hash |
| prettyplease | 0.2.37 | MIT OR Apache-2.0 | all | https://github.com/dtolnay/prettyplease |
| proc-macro-crate | 3.5.0 | MIT OR Apache-2.0 | Linux | https://github.com/bkchr/proc-macro-crate |
| proc-macro-hack | 0.5.20+deprecated | MIT OR Apache-2.0 | all | https://github.com/dtolnay/proc-macro-hack |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 | all | https://github.com/dtolnay/proc-macro2 |
| qfilter | 0.2.5 | MIT | all | https://github.com/arthurprs/qfilter |
| quick-xml | 0.41.0 | MIT | Linux | https://github.com/tafia/quick-xml |
| quote | 1.0.47 | MIT OR Apache-2.0 | all | https://github.com/dtolnay/quote |
| rand | 0.8.8 | MIT OR Apache-2.0 | all | https://github.com/rust-random/rand |
| rand_core | 0.6.4 | MIT OR Apache-2.0 | all | https://github.com/rust-random/rand |
| raw-window-handle | 0.6.2 | MIT OR Apache-2.0 OR Zlib | all | https://github.com/rust-windowing/raw-window-handle |
| regex | 1.13.2 | MIT OR Apache-2.0 | all | https://github.com/rust-lang/regex |
| regex-automata | 0.4.19 | MIT OR Apache-2.0 | all | https://github.com/rust-lang/regex |
| regex-syntax | 0.8.12 | MIT OR Apache-2.0 | all | https://github.com/rust-lang/regex |
| rfd | 0.18.0 | MIT | all | https://github.com/PolyMeilex/rfd |
| rtrb | 0.4.1 | MIT OR Apache-2.0 | all | https://github.com/mgeier/rtrb |
| rustc-hash | 1.1.0 | Apache-2.0 OR MIT | all | https://github.com/rust-lang-nursery/rustc-hash |
| rustc-hash | 2.1.3 | Apache-2.0 OR MIT | all | https://github.com/rust-lang/rustc-hash |
| rustc_version | 0.4.1 | MIT OR Apache-2.0 | all | https://github.com/djc/rustc-version-rs |
| rustix | 0.38.44 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Linux | https://github.com/bytecodealliance/rustix |
| rustix | 1.1.6 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | Linux, macOS | https://github.com/bytecodealliance/rustix |
| scoped-tls | 1.0.1 | MIT OR Apache-2.0 | Linux | https://github.com/alexcrichton/scoped-tls |
| scopeguard | 1.2.0 | MIT OR Apache-2.0 | all | https://github.com/bluss/scopeguard |
| sctk-adwaita | 0.10.1 | MIT | Linux | https://github.com/PolyMeilex/sctk-adwaita |
| selectors | 0.32.0 | MPL-2.0 | all | https://github.com/servo/stylo |
| self_cell | 0.10.3 | Apache-2.0 | all | https://github.com/Voultapher/self_cell |
| self_cell | 1.3.0 | Apache-2.0 OR GPL-2.0-only | all | https://github.com/Voultapher/self_cell |
| semver | 1.0.28 | MIT OR Apache-2.0 | all | https://github.com/dtolnay/semver |
| serde | 1.0.229 | MIT OR Apache-2.0 | all | https://github.com/serde-rs/serde |
| serde_core | 1.0.229 | MIT OR Apache-2.0 | all | https://github.com/serde-rs/serde |
| serde_derive | 1.0.229 | MIT OR Apache-2.0 | all | https://github.com/serde-rs/serde |
| serde_json | 1.0.154 | MIT OR Apache-2.0 | all | https://github.com/serde-rs/json |
| serde_repr | 0.1.21 | MIT OR Apache-2.0 | Linux | https://github.com/dtolnay/serde-repr |
| serde_spanned | 1.1.3 | MIT OR Apache-2.0 | all | https://github.com/toml-rs/toml |
| servo_arc | 0.4.3 | MIT OR Apache-2.0 | all | https://github.com/servo/stylo |
| shlex | 1.3.0 | MIT OR Apache-2.0 | all | https://github.com/comex/rust-shlex |
| shlex | 2.0.1 | MIT OR Apache-2.0 | all | https://github.com/comex/rust-shlex |
| signal-hook-registry | 1.4.8 | MIT OR Apache-2.0 | Linux | https://github.com/vorner/signal-hook |
| simd-adler32 | 0.3.10 | MIT | all | https://github.com/mcountryman/simd-adler32 |
| siphasher | 1.0.4 | MIT OR Apache-2.0 | all | https://github.com/jedisct1/rust-siphash |
| skia-bindings | 0.93.1 | MIT | all | https://github.com/rust-skia/rust-skia |
| skia-safe | 0.93.1 | MIT | all | https://github.com/rust-skia/rust-skia |
| skia-svg-macros | 0.1.0 | MIT | all | https://github.com/rust-skia/rust-skia |
| slab | 0.4.12 | MIT | Linux | https://github.com/tokio-rs/slab |
| smallvec | 1.16.6 | MIT OR Apache-2.0 | all | https://github.com/smallvec/smallvec |
| smithay-client-toolkit | 0.19.2 | MIT | Linux | https://github.com/smithay/client-toolkit |
| smithay-client-toolkit | 0.20.0 | MIT | Linux | https://github.com/smithay/client-toolkit |
| smithay-clipboard | 0.7.3 | MIT | Linux | https://github.com/smithay/smithay-clipboard |
| smol_str | 0.2.2 | MIT OR Apache-2.0 | all | https://github.com/rust-analyzer/smol_str |
| stable_deref_trait | 1.2.1 | MIT OR Apache-2.0 | all | https://github.com/storyyeller/stable_deref_trait |
| static_assertions | 1.1.0 | MIT OR Apache-2.0 | Linux, Windows | https://github.com/nvzqz/static-assertions-rs |
| strict-num | 0.1.1 | MIT | Linux | https://github.com/RazrFalcon/strict-num |
| syn | 2.0.119 | MIT OR Apache-2.0 | all | https://github.com/dtolnay/syn |
| syn | 3.0.10 | MIT OR Apache-2.0 | all | https://github.com/dtolnay/syn |
| sys-locale | 0.3.2 | MIT OR Apache-2.0 | all | https://github.com/1Password/sys-locale |
| tar | 0.4.46 | MIT OR Apache-2.0 | all | https://github.com/composefs/tar-rs |
| thiserror | 1.0.69 | MIT OR Apache-2.0 | all | https://github.com/dtolnay/thiserror |
| thiserror | 2.0.21 | MIT OR Apache-2.0 | all | https://github.com/dtolnay/thiserror |
| thiserror-impl | 1.0.69 | MIT OR Apache-2.0 | all | https://github.com/dtolnay/thiserror |
| thiserror-impl | 2.0.21 | MIT OR Apache-2.0 | all | https://github.com/dtolnay/thiserror |
| tiny-skia | 0.11.4 | BSD-3-Clause | Linux | https://github.com/RazrFalcon/tiny-skia |
| tiny-skia-path | 0.11.4 | BSD-3-Clause | Linux | https://github.com/RazrFalcon/tiny-skia/tree/master/path |
| tinystr | 0.8.5 | Unicode-3.0 | all | https://github.com/unicode-org/icu4x |
| tinyvec | 1.13.3 | Zlib OR Apache-2.0 OR MIT | all | https://github.com/Lokathor/tinyvec |
| toml | 1.2.2+spec-1.1.0 | MIT OR Apache-2.0 | all | https://github.com/toml-rs/toml |
| toml_datetime | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 | all | https://github.com/toml-rs/toml |
| toml_edit | 0.25.20+spec-1.1.0 | MIT OR Apache-2.0 | Linux | https://github.com/toml-rs/toml |
| toml_parser | 1.1.6+spec-1.1.0 | MIT OR Apache-2.0 | all | https://github.com/toml-rs/toml |
| toml_writer | 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 | all | https://github.com/toml-rs/toml |
| tracing | 0.1.44 | MIT | all | https://github.com/tokio-rs/tracing |
| tracing-attributes | 0.1.31 | MIT | all | https://github.com/tokio-rs/tracing |
| tracing-core | 0.1.36 | MIT | all | https://github.com/tokio-rs/tracing |
| ttf-parser | 0.25.1 | MIT OR Apache-2.0 | Linux | https://github.com/harfbuzz/ttf-parser |
| type-map | 0.5.1 | MIT OR Apache-2.0 | all | https://github.com/kardeiz/type-map |
| typed-arena | 2.0.2 | MIT | all | https://github.com/SimonSapin/rust-typed-arena |
| unic-langid | 0.9.6 | MIT OR Apache-2.0 | all | https://github.com/zbraniecki/unic-locale |
| unic-langid-impl | 0.9.6 | MIT OR Apache-2.0 | all | https://github.com/zbraniecki/unic-locale |
| unic-langid-macros | 0.9.6 | MIT OR Apache-2.0 | all | https://github.com/zbraniecki/unic-locale |
| unic-langid-macros-impl | 0.9.6 | MIT OR Apache-2.0 | all | https://github.com/zbraniecki/unic-locale |
| unicode-bidi | 0.3.18 | MIT OR Apache-2.0 | all | https://github.com/servo/unicode-bidi |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | all | https://github.com/dtolnay/unicode-ident |
| unicode-normalization | 0.1.26 | (MIT OR Apache-2.0) AND Unicode-3.0 | all | https://github.com/unicode-rs/unicode-normalization |
| unicode-segmentation | 1.13.3 | MIT OR Apache-2.0 | all | https://github.com/unicode-rs/unicode-segmentation |
| uuid | 1.29.3 | Apache-2.0 OR MIT | all | https://github.com/uuid-rs/uuid |
| version_check | 0.9.5 | MIT OR Apache-2.0 | Linux | https://github.com/SergioBenitez/version_check |
| vizia | 0.4.0 | MIT | all | https://github.com/jeffreyfrederick/vizia |
| vizia_core | 0.4.0 | MIT | all | https://github.com/jeffreyfrederick/vizia |
| vizia_id | 0.4.0 | MIT | all | https://github.com/jeffreyfrederick/vizia |
| vizia_input | 0.4.0 | MIT | all | https://github.com/jeffreyfrederick/vizia |
| vizia_reactive | 0.4.0 | MIT | all | https://github.com/jeffreyfrederick/vizia |
| vizia_storage | 0.4.0 | MIT | all | https://github.com/jeffreyfrederick/vizia |
| vizia_style | 0.4.0 | MIT | all | https://github.com/jeffreyfrederick/vizia |
| vizia_window | 0.4.0 | MIT | all | https://github.com/jeffreyfrederick/vizia |
| vizia_winit | 0.4.0 | MIT | all | https://github.com/jeffreyfrederick/vizia |
| wayland-backend | 0.3.17 | MIT | Linux | https://github.com/smithay/wayland-rs |
| wayland-client | 0.31.15 | MIT | Linux | https://github.com/smithay/wayland-rs |
| wayland-csd-frame | 0.3.0 | MIT | Linux | https://github.com/rust-windowing/wayland-csd-frame |
| wayland-cursor | 0.31.14 | MIT | Linux | https://github.com/smithay/wayland-rs |
| wayland-protocols | 0.32.13 | MIT | Linux | https://github.com/smithay/wayland-rs |
| wayland-protocols-experimental | 20250721.0.1 | MIT | Linux | https://github.com/smithay/wayland-rs |
| wayland-protocols-misc | 0.3.12 | MIT | Linux | https://github.com/smithay/wayland-rs |
| wayland-protocols-plasma | 0.3.12 | MIT | Linux | https://github.com/smithay/wayland-rs |
| wayland-protocols-wlr | 0.3.12 | MIT | Linux | https://github.com/smithay/wayland-rs |
| wayland-scanner | 0.31.11 | MIT | Linux | https://github.com/smithay/wayland-rs |
| wayland-sys | 0.31.11 | MIT | Linux | https://github.com/smithay/wayland-rs |
| web-time | 1.1.0 | MIT OR Apache-2.0 | all | https://github.com/daxpedda/web-time |
| windows | 0.62.2 | MIT OR Apache-2.0 | Windows | https://github.com/microsoft/windows-rs |
| windows-collections | 0.3.2 | MIT OR Apache-2.0 | Windows | https://github.com/microsoft/windows-rs |
| windows-core | 0.62.2 | MIT OR Apache-2.0 | Windows | https://github.com/microsoft/windows-rs |
| windows-future | 0.3.2 | MIT OR Apache-2.0 | Windows | https://github.com/microsoft/windows-rs |
| windows-implement | 0.60.2 | MIT OR Apache-2.0 | Windows | https://github.com/microsoft/windows-rs |
| windows-interface | 0.59.3 | MIT OR Apache-2.0 | Windows | https://github.com/microsoft/windows-rs |
| windows-link | 0.2.1 | MIT OR Apache-2.0 | Windows | https://github.com/microsoft/windows-rs |
| windows-numerics | 0.3.1 | MIT OR Apache-2.0 | Windows | https://github.com/microsoft/windows-rs |
| windows-result | 0.4.1 | MIT OR Apache-2.0 | Windows | https://github.com/microsoft/windows-rs |
| windows-strings | 0.5.1 | MIT OR Apache-2.0 | Windows | https://github.com/microsoft/windows-rs |
| windows-sys | 0.52.0 | MIT OR Apache-2.0 | Windows | https://github.com/microsoft/windows-rs |
| windows-sys | 0.59.0 | MIT OR Apache-2.0 | Windows | https://github.com/microsoft/windows-rs |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 | Windows | https://github.com/microsoft/windows-rs |
| windows-targets | 0.52.6 | MIT OR Apache-2.0 | Windows | https://github.com/microsoft/windows-rs |
| windows-threading | 0.2.1 | MIT OR Apache-2.0 | Windows | https://github.com/microsoft/windows-rs |
| windows_x86_64_msvc | 0.52.6 | MIT OR Apache-2.0 | Windows | https://github.com/microsoft/windows-rs |
| winit | 0.30.13 | Apache-2.0 | all | https://github.com/rust-windowing/winit |
| winnow | 1.0.5 | MIT | all | https://github.com/winnow-rs/winnow |
| x11-clipboard | 0.9.3 | MIT | Linux | https://github.com/quininer/x11-clipboard |
| x11-dl | 2.21.0 | MIT | Linux | https://github.com/AltF02/x11-rs.git |
| x11rb | 0.13.2 | MIT OR Apache-2.0 | Linux | https://github.com/psychon/x11rb |
| x11rb-protocol | 0.13.2 | MIT OR Apache-2.0 | Linux | https://github.com/psychon/x11rb |
| xattr | 1.7.0 | MIT OR Apache-2.0 | Linux, macOS | https://github.com/Stebalien/xattr |
| xcursor | 0.3.11 | MIT | Linux | https://github.com/esposm03/xcursor-rs |
| xkbcommon-dl | 0.4.2 | MIT | Linux | https://github.com/rust-windowing/xkbcommon-dl |
| xkeysym | 0.2.1 | MIT OR Apache-2.0 OR Zlib | Linux | https://github.com/notgull/xkeysym |
| xml-rs | 0.8.29 | MIT | all | https://github.com/kornelski/xml-rs |
| xxhash-rust | 0.8.21 | BSL-1.0 | all | https://github.com/DoumanAsh/xxhash-rust |
| zbus | 5.19.0 | MIT | Linux | https://github.com/z-galaxy/zbus/ |
| zbus-lockstep | 0.5.2 | MIT | Linux | https://github.com/luukvanderduim/zbus-lockstep |
| zbus-lockstep-macros | 0.5.2 | MIT | Linux | https://github.com/luukvanderduim/zbus-lockstep |
| zbus_macros | 5.19.0 | MIT | Linux | https://github.com/z-galaxy/zbus/ |
| zbus_names | 4.3.5 | MIT | Linux | https://github.com/z-galaxy/zbus/ |
| zbus_xml | 5.2.1 | MIT | Linux | https://github.com/z-galaxy/zbus/ |
| zcheapstr | 1.4.0 | MIT | Linux | https://github.com/z-galaxy/zcheapstr/ |
| zerocopy | 0.8.64 | BSD-2-Clause OR Apache-2.0 OR MIT | Linux | https://github.com/google/zerocopy |
| zerofrom | 0.1.8 | Unicode-3.0 | all | https://github.com/unicode-org/icu4x |
| zerovec | 0.11.9 | Unicode-3.0 | all | https://github.com/unicode-org/icu4x |
| zlib-rs | 0.6.8 | Zlib | all | https://github.com/trifectatechfoundation/zlib-rs |
| zmij | 1.0.23 | MIT | all | https://github.com/dtolnay/zmij |
| zvariant | 5.15.1 | MIT | Linux | https://github.com/z-galaxy/zbus/ |
| zvariant_derive | 5.15.1 | MIT | Linux | https://github.com/z-galaxy/zbus/ |
| zvariant_utils | 4.2.0 | MIT | Linux | https://github.com/z-galaxy/zbus/ |

In `Cargo.lock` but in none of the three release programs (other platforms such as Android, iOS, the web):

accesskit_ios 0.1.2, android-activity 0.6.1, android-build 0.1.4, android-properties 0.2.2, android_system_properties 0.1.6, bumpalo 3.20.4, bytes 1.12.2, combine 4.6.9, dlopen2 0.9.0, hermit-abi 0.5.3, iana-time-zone-haiku 0.1.2, java-locator 0.1.10, jni 0.22.4, jni-macros 0.22.4, jni-min-helper 0.4.7, jni-sys 0.3.1, jni-sys 0.4.1, jni-sys-macros 0.4.1, js-sys 0.3.107, libredox 0.1.25, memoffset 0.9.1, ndk 0.9.0, ndk-context 0.1.1, ndk-sys 0.6.0+11769913, num-derive 0.4.2, num_enum 0.7.6, num_enum_derive 0.7.6, objc2-avf-audio 0.3.2, objc2-cloud-kit 0.2.2, objc2-contacts 0.2.2, objc2-core-location 0.2.2, objc2-link-presentation 0.2.2, objc2-symbols 0.2.2, objc2-ui-kit 0.2.2, objc2-uniform-type-identifiers 0.2.2, objc2-user-notifications 0.2.2, orbclient 0.3.55, pin-project 1.2.0, pin-project-internal 1.2.0, plain 0.2.3, process_path 0.1.4, r-efi 6.0.0, redox_syscall 0.4.1, redox_syscall 0.5.18, redox_syscall 0.9.5, rustversion 1.0.23, same-file 1.0.6, simd_cesu8 1.2.0, simdutf8 0.1.5, tempfile 3.27.0, tokio 1.54.1, uds_windows 1.2.1, walkdir 2.5.1, wasm-bindgen 0.2.130, wasm-bindgen-futures 0.4.80, wasm-bindgen-macro 0.2.130, wasm-bindgen-macro-support 0.2.130, wasm-bindgen-shared 0.2.130, web-sys 0.3.107, winapi 0.3.9, winapi-i686-pc-windows-gnu 0.4.0, winapi-util 0.1.11, winapi-x86_64-pc-windows-gnu 0.4.0, windows_aarch64_gnullvm 0.52.6, windows_aarch64_msvc 0.52.6, windows_i686_gnu 0.52.6, windows_i686_gnullvm 0.52.6, windows_i686_msvc 0.52.6, windows_x86_64_gnu 0.52.6, windows_x86_64_gnullvm 0.52.6, zerocopy-derive 0.8.64.

<!-- cargo-deps:end -->

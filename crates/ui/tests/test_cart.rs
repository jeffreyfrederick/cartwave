//! EE3 (batch 6 spec §5.3; owner d-2026-12-10-23 item 7): the Test Cart.
//!
//! A small homebrew NES program of our own (`tests/homebrew/test-cart/`) is
//! assembled with ca65 and linked with ld65 around Export ▸ For a game's
//! files, in two layouts (A: today's places; B: everything moved), for the
//! 2A03 (NROM) and the VRC6 (mapper 24). Each ROM then runs in our console
//! (`ui::rom::Player`: the 6502 core, the PPU as far as the shell uses it,
//! the pad): Right picks the song, A on frame 2 plays it, and every APU and
//! VRC6 write is logged, frame by frame, for the song's length and two
//! seconds more (a debug build: the first 15 s of each). **Pass:** per frame, the writes (register, value, order)
//! equal the NSF export's (the editor's, as EE2 proved), with each $4012
//! taken as the sample whose bytes it points at; layout B gives the same
//! writes as layout A; in layout A the player's bytes are the engine's.
//! B stops: `cw_stop`'s silence, then nothing.
//!
//! The check's own proof: one pointer in the songs file left unrelocated
//! (its address at layout A written as a number) still passes in layout A
//! and must fail in layout B.
//!
//! Without ca65/ld65 (cc65) on PATH the tests say so and pass without
//! checking, as EE1's and EE2's do; with `TEST_CART_REQUIRE_CC65=1`
//! a missing cc65 fails them instead.
//!
//!   cargo test --release -p ui --test test_cart -- --nocapture
//!   EE3_ALL=1 cargo test --release -p ui --test test_cart every_ -- --nocapture

use std::path::{Path, PathBuf};
use std::process::Command;

use chip::engine6502::engine;
use ui::export::game_songs::{self, GameLayout, GameMusic, GAME_TODAY};
use ui::export::{game_music, write_game, GameInput};
use ui::file::{self, Project};
use ui::nsf::{self, Meta};
use ui::rom::{self, art, Player};

/// The pad as `Player::set_pad` takes it (the read order: A first).
const PAD_A: u8 = 0x01;
const PAD_B: u8 = 0x02;
const PAD_RIGHT: u8 = 0x80;

/// The frame A is pressed on (the spec: "press A on frame 2").
const PRESS_AT: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layout {
    A,
    B,
}

impl Layout {
    fn cfg(self) -> &'static str {
        match self {
            Layout::A => "layout_a.cfg",
            Layout::B => "layout_b.cfg",
        }
    }
}

/// Layout B as the exporter's own placement (`game_songs::link`) sees it:
/// layout_b.cfg's player, zero page and RAM.
const LAYOUT_B: GameLayout = GameLayout { org: 0xC000, zp: 0x80, ram: 0x0600, dmc: 0xC000 };

/// The exports the default run takes (EE2's songs where they fit): one song
/// and several, 2A03 and VRC6, with and without DMC samples, and the
/// layouts each is built in. Layout B holds everything in $C000-$FBFF, and
/// no 2A03 song in the corpus with DMC samples fits there with its samples
/// (the smallest is 14 KB before the player): that one is layout A only.
const EXPORTS: [(&str, &[&str], &[Layout]); 5] = [
    ("2a03-one", &["docs/batch4a/suites/old/batch3/at27_chopped.chipdaw"], &[Layout::A, Layout::B]),
    ("2a03-three", &["docs/batch4a/suites/old/batch3/at27_chopped.chipdaw", "docs/batch4a/suites/old/design/dp01_tapped.chipdaw", "docs/batch4a/suites/old/batch3/at22_out.chipdaw"], &[Layout::A, Layout::B]),
    ("2a03-dmc", &["docs/batch4a/suites/old/shell/at04.chipdaw"], &[Layout::A]),
    ("vrc6-one", &["docs/songs/v9/scale_test.chipdaw"], &[Layout::A, Layout::B]),
    ("vrc6-two", &["docs/songs/v9/scale_test.chipdaw", "docs/batch4a/suites/b4a/b405_locked.chipdaw"], &[Layout::A, Layout::B]),
];

/// Debug and release runs of this test run at once on a gate machine (FX7) and share CARGO_TARGET_TMPDIR (it is per target dir,
/// not per profile): each profile writes in its own folder, so one run can't delete the other's files mid-build.
const PROFILE: &str = if cfg!(debug_assertions) { "debug" } else { "release" };

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn cart_dir() -> PathBuf {
    root().join("tests/homebrew/test-cart")
}

fn load(rel: &str) -> Project {
    file::load(&root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn music(songs: &[&str]) -> GameMusic {
    let ins: Vec<GameInput> = songs.iter().map(|r| GameInput { name: Path::new(r).file_stem().unwrap().to_str().unwrap().to_string(), project: load(r) }).collect();
    game_music(&ins, false).unwrap_or_else(|e| panic!("{songs:?}: {e}"))
}

/// cc65 is on PATH. Without it: a failure under `TEST_CART_REQUIRE_CC65=1`
/// (the gate), else a line saying the check didn't run.
fn have_cc65() -> bool {
    let ok = |t: &str| Command::new(t).arg("--version").output().is_ok_and(|o| o.status.success());
    if ok("ca65") && ok("ld65") {
        return true;
    }
    assert!(std::env::var("TEST_CART_REQUIRE_CC65").map_or(true, |v| v != "1"), "TEST_CART_REQUIRE_CC65=1 and ca65/ld65 (cc65) are not on PATH: the Test Cart can't be built");
    eprintln!("SKIPPED: ca65/ld65 (cc65) not found on PATH; the Test Cart was not built. Install cc65 to run this check.");
    false
}

fn run(dir: &Path, tool: &str, args: &[&str]) -> Result<(), String> {
    let out = Command::new(tool).current_dir(dir).args(args).output().map_err(|e| format!("{tool}: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!("{tool} {args:?} failed:\n{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

/// The Test Cart around export `m`, assembled and linked in `at`: the .nes
/// file. `fault` changes the songs file's text first (the planted fault).
fn build(name: &str, m: &GameMusic, at: Layout, fault: Option<&dyn Fn(&str) -> String>) -> Result<Vec<u8>, String> {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("test_cart-{PROFILE}")).join(format!("{name}-{at:?}"));
    let _ = std::fs::remove_dir_all(&dir);
    write_game(m, &dir)?;
    for f in ["main.s", "layout_a.cfg", "layout_b.cfg"] {
        std::fs::copy(cart_dir().join(f), dir.join(f)).map_err(|e| format!("{f}: {e}"))?;
    }
    std::fs::write(dir.join("font.chr"), art::chr()).map_err(|e| e.to_string())?;
    if let Some(f) = fault {
        let p = dir.join("cartwave_songs.s");
        let src = std::fs::read_to_string(&p).map_err(|e| e.to_string())?;
        let bad = f(&src);
        assert_ne!(src, bad, "the planted fault changes the songs file");
        std::fs::write(&p, bad).map_err(|e| e.to_string())?;
    }
    for f in ["cartwave_player", "cartwave_songs", "cartwave_samples"] {
        run(&dir, "ca65", &[&format!("{f}.s"), "-o", &format!("{f}.o")])?;
    }
    let chip = if m.vrc6 { "VRC6=1" } else { "VRC6=0" };
    run(&dir, "ca65", &["-D", chip, "main.s", "-o", "main.o"])?;
    run(&dir, "ld65", &["-C", at.cfg(), "-o", "cart.nes", "-m", "cart.map", "cartwave_player.o", "cartwave_songs.o", "cartwave_samples.o", "main.o"])?;
    std::fs::read(dir.join("cart.nes")).map_err(|e| e.to_string())
}

/// A write with its $4012 value taken as the sample it points at (its
/// index in the export's samples), so carts that place samples apart
/// compare equal; a $4012 that points at no sample keeps its value + $100.
type Write = (u16, u16);

/// `rom`'s $4012 writes as the samples they point at (the cart's bytes at
/// $C000 + 64 × value).
fn by_sample_in_rom(m: &GameMusic, prg: &[u8], frames: &[Vec<(u16, u8)>]) -> Vec<Vec<Write>> {
    let find = |v: u8| -> u16 {
        let at = 0x4000 + 64 * v as usize; // $C000 in the 32 KB PRG
        m.samples.iter().position(|s| prg.get(at..at + s.len()) == Some(s.as_slice())).map_or(0x100 + v as u16, |n| n as u16)
    };
    frames.iter().map(|f| f.iter().map(|&(a, v)| if a == 0x4012 { (a, find(v)) } else { (a, v as u16) }).collect()).collect()
}

/// The NSF export of song `k` of `m` (its own project), played by the NSF
/// player: each frame's writes (frame 0 with INIT's, led by `cw_start`'s
/// silence), each $4012 taken as the export's sample its slot plays.
fn nsf_reference(m: &GameMusic, k: usize, p: &Project, frames: usize) -> Vec<Vec<Write>> {
    let b = nsf::build(p).unwrap_or_else(|e| panic!("song {k}: {e:?}"));
    let f = nsf::write_nsf(&b.image, &Meta { title: "t".into(), artist: String::new(), copyright: String::new() });
    let mut pl = nsf::Player::load(&f).unwrap();
    pl.init().unwrap();
    let samp = engine::Header::new(m.vrc6).samp as usize;
    let g = &m.songs[k];
    let slot_of: Vec<(u8, u16)> = g.samples.iter().enumerate().filter_map(|(slot, s)| s.map(|n| (g.data[samp + 3 * slot + 1], n as u16))).collect();
    let map = |&(a, v): &(u16, u8)| if a == 0x4012 { (a, slot_of.iter().find(|x| x.0 == v).map_or(0x100 + v as u16, |x| x.1)) } else { (a, v as u16) };
    let mut first: Vec<Write> = std::iter::once((0x4015, 0)).chain(game_songs::silence_regs(m.vrc6).iter().map(|&r| (r, 0))).collect();
    first.extend(pl.writes().iter().map(map));
    (0..frames)
        .map(|f| {
            pl.play().unwrap_or_else(|e| panic!("song {k}: NSF frame {f}: {e}"));
            let mut w = std::mem::take(&mut first);
            w.extend(pl.writes().iter().map(map));
            w
        })
        .collect()
}

/// Nametable text, read back from the picture: each 8 × 8 cell matched
/// against the font's tiles by its lit pixels.
fn text_at(p: &Player, chr: &[u8], row: usize, col: usize, len: usize) -> String {
    let px = p.screen();
    let bg = px[0];
    let mask = |t: usize| -> [u8; 8] { std::array::from_fn(|y| chr[t * 16 + y] | chr[t * 16 + 8 + y]) };
    (col..col + len)
        .map(|c| {
            let cell: [u8; 8] = std::array::from_fn(|y| (0..8).fold(0u8, |m, x| m | (u8::from(px[(row * 8 + y) * 256 + c * 8 + x] != bg) << (7 - x))));
            (0x20..0x60).find(|&t| mask(t) == cell).map_or('?', |t| t as u8 as char)
        })
        .collect()
}

/// What one cart run gave: the song's frames from the press of A on.
struct Played {
    frames: Vec<Vec<(u16, u8)>>,
}

/// Power on the cart, pick song `k` with Right, press A on frame
/// `PRESS_AT + 2k`, log `frames` frames; then B, and 30 frames more.
/// Checks the screen and the silence around the song on the way.
fn play(nes: &[u8], m: &GameMusic, k: usize, frames: usize) -> Result<Played, String> {
    let chr = art::chr();
    let mut p = Player::load(nes)?;
    let quiet = |what: &str, r: &rom::Run| -> Result<(), String> {
        match r.frames.iter().position(|f| !f.is_empty()) {
            Some(i) => Err(format!("{what}: frame {i} wrote {:?} before A", r.frames[i])),
            None => Ok(()),
        }
    };
    let r = p.run(PRESS_AT)?;
    quiet("power-on", &r)?;
    // The reset's APU writes: no frame IRQ, no DMC IRQ, the VRC6's frequency
    // control; then the cart's stop (`cw_start` with CW_STOP).
    let mut want_pre: Vec<(u16, u8)> = vec![(0x4017, 0x40), (0x4010, 0)];
    if m.vrc6 {
        want_pre.push((0x9003, 0));
    }
    want_pre.push((0x4015, 0));
    want_pre.extend(game_songs::silence_regs(m.vrc6).iter().map(|&r| (r, 0)));
    if r.pre != want_pre {
        return Err(format!("reset wrote {:?}, not {want_pre:?} (the cart's stop)", r.pre));
    }
    if !p.picture_on() || text_at(&p, &chr, 12, 16, 2) != "01" || text_at(&p, &chr, 5, 12, 9) != "TEST CART" {
        return Err(format!("the screen after power-on: {:?} {:?}", text_at(&p, &chr, 5, 12, 9), text_at(&p, &chr, 12, 16, 2)));
    }
    for _ in 0..k {
        p.set_pad(PAD_RIGHT);
        quiet("Right", &p.run(1)?)?;
        p.set_pad(0);
        quiet("Right released", &p.run(1)?)?;
    }
    p.set_pad(PAD_A);
    let mut out = p.run(1)?.frames;
    p.set_pad(0);
    out.extend(p.run(frames - 1)?.frames);
    let shown = (text_at(&p, &chr, 12, 16, 2), text_at(&p, &chr, 15, 16, 7));
    if shown != (format!("{:02}", k + 1), "PLAYING".to_string()) {
        return Err(format!("the screen while song {k} plays: {shown:?}"));
    }
    p.set_pad(PAD_B);
    let stop = p.run(1)?.frames;
    p.set_pad(0);
    let mut silence = vec![(0x4015, 0)];
    silence.extend(game_songs::silence_regs(m.vrc6).iter().map(|&r| (r, 0)));
    if stop != [silence.clone()] {
        return Err(format!("B wrote {stop:?}, not {silence:?}"));
    }
    let after = p.run(30)?;
    if let Some(i) = after.frames.iter().position(|f| !f.is_empty()) {
        return Err(format!("{i} frames after B: {:?}", after.frames[i]));
    }
    if text_at(&p, &chr, 15, 16, 7) != "STOPPED" {
        return Err(format!("the screen after B: {:?}", text_at(&p, &chr, 15, 16, 7)));
    }
    Ok(Played { frames: out })
}

/// The first frame where two runs differ, with both frames' writes.
fn first_difference(what: &str, got: &[Vec<Write>], want: &[Vec<Write>]) -> Result<(), String> {
    if got.len() != want.len() {
        return Err(format!("{what}: {} frames, want {}", got.len(), want.len()));
    }
    match got.iter().zip(want).position(|(g, w)| g != w) {
        Some(f) => Err(format!("{what}: frame {f} differs:\n  cart {:?}\n  want {:?}", got[f], want[f])),
        None => Ok(()),
    }
}

/// A debug build (the gates' test-debug) stops after this many frames of
/// each song (15 s); release (test-release and the test-cart gate) plays
/// every song to its end and two seconds more.
const DEBUG_FRAMES: usize = 900;

/// The frames to compare for song `k`: its compiled frames and two seconds
/// more (the loop's next pass, or the silence after the end).
fn frames_of(m: &GameMusic, k: usize) -> usize {
    let all = m.songs[k].facts.frames + 120;
    if cfg!(debug_assertions) {
        all.min(DEBUG_FRAMES)
    } else {
        all
    }
}

/// Totals for the report line.
#[derive(Default)]
struct Tally {
    roms: usize,
    frames: usize,
    writes: usize,
}

/// The whole check for one export: built in `layouts` (with `fault` if
/// given), every song played from its press of A, against the NSF and
/// against each other; the player's bytes where each layout puts them.
fn check(name: &str, songs: &[&str], m: &GameMusic, layouts: &[Layout], fault: Option<&dyn Fn(&str) -> String>) -> Result<Tally, String> {
    let mut t = Tally::default();
    let roms: Vec<(Layout, Vec<u8>)> = layouts.iter().map(|&at| build(name, m, at, fault).map(|r| (at, r))).collect::<Result<_, _>>()?;
    let code = engine::build_for(m.vrc6).code().to_vec();
    let prg = |nes: &[u8]| nes[rom::HEADER..rom::HEADER + rom::PRG].to_vec();
    for (at, nes) in &roms {
        let p = prg(nes);
        let (o, want, whose) = match at {
            // Layout A: one song, exactly the engine's bytes (the song right
            // after it, as in an NSF); several, as the exporter places them.
            Layout::A if !m.several() => (0, code.clone(), "the engine's"),
            Layout::A => (0, game_songs::link(m, GAME_TODAY)?.rom[..code.len()].to_vec(), "the exporter's"),
            // Layout B: at $C000, its zero page at $80 and RAM at $0600, as
            // the exporter places it there.
            Layout::B => (0x4000, game_songs::link(m, LAYOUT_B)?.rom[0x4000..0x4000 + code.len()].to_vec(), "the exporter's"),
        };
        if p[o..o + code.len()] != want[..] {
            let d = p[o..].iter().zip(&want).position(|(x, y)| x != y).unwrap_or(0);
            return Err(format!("{name}: layout {at:?}'s player differs from {whose} at ${:04X}", 0x8000 + o + d));
        }
    }
    for (k, rel) in songs.iter().enumerate() {
        let frames = frames_of(m, k);
        let want = nsf_reference(m, k, &load(rel), frames);
        let mut seen: Option<Vec<Vec<Write>>> = None;
        for (at, nes) in &roms {
            let got = play(nes, m, k, frames).map_err(|e| format!("{name} layout {at:?} song {k} ({rel}): {e}"))?;
            let got = by_sample_in_rom(m, &prg(nes), &got.frames);
            first_difference(&format!("{name} layout {at:?} song {k} ({rel}) against the NSF"), &got, &want)?;
            if let Some(a) = &seen {
                first_difference(&format!("{name} song {k}: layout {at:?} against layout A"), &got, a)?;
            }
            t.frames += got.len();
            t.writes += got.iter().map(Vec::len).sum::<usize>();
            seen.get_or_insert(got);
        }
    }
    t.roms += roms.len();
    Ok(t)
}

#[test]
fn the_test_cart_plays_the_editors_writes_in_both_layouts_2a03_and_vrc6() {
    if !have_cc65() {
        return;
    }
    let mut all = Tally::default();
    for (name, songs, layouts) in EXPORTS {
        let m = music(songs);
        assert_eq!(m.vrc6, name.starts_with("vrc6"), "{name}: the build");
        let t = check(name, songs, &m, layouts, None).unwrap_or_else(|e| panic!("{e}"));
        eprintln!("{name}: {} song(s), {} DMC sample(s), layouts {layouts:?}: {} frames, {} writes, all as the NSF plays them", songs.len(), m.samples.len(), t.frames, t.writes);
        all.roms += t.roms;
        all.frames += t.frames;
        all.writes += t.writes;
    }
    eprintln!("TEST CART: {} ROMs, {} frames, {} writes identical to the NSF export", all.roms, all.frames, all.writes);
}

/// The planted fault: the songs file's first pointer into song 0 written
/// as the number it has in layout A (unrelocated). Layout A can't see it;
/// layout B must.
fn unrelocated(m: &GameMusic) -> impl Fn(&str) -> String {
    let at = game_songs::link(m, GAME_TODAY).unwrap().song_at[0];
    move |src: &str| {
        let key = "        .word cw_song_0+";
        let i = src.find(key).expect("a pointer into song 0");
        let end = i + src[i..].find('\n').unwrap();
        let off: u16 = src[i + key.len()..end].trim().parse().unwrap();
        format!("{}        .word ${:04X} ; planted: left unrelocated{}", &src[..i], at + off, &src[end..])
    }
}

#[test]
fn a_pointer_left_unrelocated_is_caught_in_layout_b() {
    if !have_cc65() {
        return;
    }
    let (name, songs, layouts) = EXPORTS[1];
    assert_eq!(layouts, &[Layout::A, Layout::B][..]);
    let m = music(songs);
    let fault = unrelocated(&m);
    // In layout A the number is right: the same ROM as without the fault.
    let good = build("planted-ref", &m, Layout::A, None).unwrap();
    let bad = build("planted", &m, Layout::A, Some(&fault)).unwrap();
    assert_eq!(good, bad, "in layout A the unrelocated pointer holds the right address");
    let e = check(&format!("{name}-planted"), songs, &m, layouts, Some(&fault)).err().expect("the unrelocated pointer went unseen");
    assert!(e.contains("layout B"), "caught in layout B: {e}");
    eprintln!("planted fault caught: {}", e.lines().next().unwrap_or(""));
}

/// Every NES song of the corpus the NSF export takes, each alone, through
/// the cart in each layout it fits (`EE3_ALL=1`; the default run takes
/// EXPORTS).
#[test]
fn every_corpus_song_through_the_cart() {
    if std::env::var("EE3_ALL").map_or(true, |v| v != "1") || !have_cc65() {
        return;
    }
    let mut files = Vec::new();
    let mut stack = vec![root().join("docs")];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_some_and(|x| x == "chipdaw" || x == "cartwave") {
                files.push(p);
            }
        }
    }
    files.sort();
    let (mut n, mut all, mut left, mut one_layout, mut too_big) = (0, Tally::default(), 0, 0, 0);
    for f in &files {
        let rel = f.strip_prefix(root()).unwrap().to_str().unwrap().replace('\\', "/");
        let Ok(p) = file::load(f) else { left += 1; continue };
        if nsf::build(&p).is_err() {
            left += 1;
            continue;
        }
        let Ok(m) = game_music(&[GameInput { name: "song".into(), project: p }], false) else { left += 1; continue };
        // The layouts the song fits: A holds 16 KB of player and song at
        // $8000 (the samples from $C000), B 15 KB of all three at $C000.
        let layouts: Vec<Layout> = [Layout::A, Layout::B].into_iter().filter(|&at| build(&format!("all-{n}"), &m, at, None).is_ok()).collect();
        match layouts.len() {
            0 => {
                too_big += 1;
                continue;
            }
            1 => one_layout += 1,
            _ => {}
        }
        let t = check(&format!("all-{n}"), &[rel.as_str()], &m, &layouts, None).unwrap_or_else(|e| panic!("{e}"));
        all.roms += t.roms;
        all.frames += t.frames;
        n += 1;
    }
    eprintln!("every corpus song: {n} songs through the cart ({} ROMs, {} frames identical to the NSF; {one_layout} fit one layout only); {too_big} too big for both (layout A's 16 KB at $8000 is the export's example.cfg's); {left} files the NSF export doesn't take", all.roms, all.frames);
}

//! The scales Cartwave knows: one table for the Scale device (batch 4, DC7)
//! and the piano roll's scale (batch 5: the song's and a clip's scale, scale
//! input, Fold to Scale, Fit to Scale). Batch 5's spec
//! (`batch5-meter-and-scales`, §3.7, signed with its Q6) fixes the list:
//! the 14 below, in this order. Adding a scale later is cheap (each is saved
//! by its key); removing or renaming a key breaks saved songs, so never.
//!
//! A [`Key`] is a root (C to B) and a scale. Three questions about it, which
//! every reader asks here so the device and the piano roll always agree:
//! - [`contains`]: is this pitch in the key?
//! - [`nearest`]: the pitch in the key nearest to this one, **the lower on a
//!   tie**. Live's Fit to Scale (manual 10.5.9.2) moves a note to the nearest
//!   degree of the clip's scale, the lower when two are equally near; our
//!   Fit to Scale and the Scale device's Snap both use this one rule.
//! - [`step`]: n scale notes up or down (scale input's arrow keys).
//!
//! And one about notes: [`find`], the key that holds the most of them (the
//! chooser's "Find the scale of these notes", spec §3.7).
//!
//! Pitches are MIDI note numbers and never leave 0-127: near the ends the
//! nearest pitch is the nearest one inside that range.
//!
//! The intervals are the usual ones (Melodic Minor is its rising form, Blues
//! the six-note minor blues scale). The Live manual names no scales (its
//! 30.7 and 10.6 don't list them), so these are not checked against Live's
//! own list.

/// One scale: its key in project files (never changes once saved), the name
/// shown, and its notes as a bit set of semitones above the root (bit 0 is
/// the root, always set).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scale {
    pub key: &'static str,
    pub name: &'static str,
    pub mask: u16,
}

impl Scale {
    /// How many notes the scale has in an octave.
    pub const fn len(&self) -> u32 {
        self.mask.count_ones()
    }

    /// Never empty (the root is always in it); for clippy's `len` rule.
    pub const fn is_empty(&self) -> bool {
        self.mask == 0
    }

    /// Whether `semis` semitones above the root (any octave) is in the scale.
    pub const fn has(&self, semis: u32) -> bool {
        self.mask & (1 << (semis % 12)) != 0
    }

    /// Its notes, semitones above the root, rising (0 first).
    pub fn intervals(&self) -> impl Iterator<Item = u8> + '_ {
        (0..12u8).filter(|&s| self.has(s as u32))
    }
}

/// A bit set from intervals (semitones above the root).
const fn mask(steps: &[u8]) -> u16 {
    let mut m = 0u16;
    let mut i = 0;
    while i < steps.len() {
        m |= 1 << steps[i];
        i += 1;
    }
    m
}

const fn scale(key: &'static str, name: &'static str, steps: &[u8]) -> Scale {
    Scale { key, name, mask: mask(steps) }
}

/// How many scales there are.
pub const COUNT: usize = 14;

/// Every scale, in the order the choosers list them (batch 5 spec, Q6).
pub const ALL: [Scale; COUNT] = [
    scale("major", "Major", &[0, 2, 4, 5, 7, 9, 11]),
    scale("minor", "Minor", &[0, 2, 3, 5, 7, 8, 10]),
    scale("dorian", "Dorian", &[0, 2, 3, 5, 7, 9, 10]),
    scale("phrygian", "Phrygian", &[0, 1, 3, 5, 7, 8, 10]),
    scale("lydian", "Lydian", &[0, 2, 4, 6, 7, 9, 11]),
    scale("mixolydian", "Mixolydian", &[0, 2, 4, 5, 7, 9, 10]),
    scale("locrian", "Locrian", &[0, 1, 3, 5, 6, 8, 10]),
    scale("harmonic_minor", "Harmonic Minor", &[0, 2, 3, 5, 7, 8, 11]),
    scale("melodic_minor", "Melodic Minor", &[0, 2, 3, 5, 7, 9, 11]),
    scale("major_pentatonic", "Major Pentatonic", &[0, 2, 4, 7, 9]),
    scale("minor_pentatonic", "Minor Pentatonic", &[0, 3, 5, 7, 10]),
    scale("blues", "Blues", &[0, 3, 5, 6, 7, 10]),
    scale("whole_tone", "Whole Tone", &[0, 2, 4, 6, 8, 10]),
    scale("chromatic", "Chromatic", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
];

/// Indexes into [`ALL`] that other code names.
pub const MAJOR: usize = 0;
pub const MINOR: usize = 1;
pub const CHROMATIC: usize = 13;

/// The scale saved as `key`.
pub fn by_key(key: &str) -> Option<&'static Scale> {
    ALL.iter().find(|s| s.key == key)
}

/// One root: its key in project files and the name shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Root {
    pub key: &'static str,
    pub name: &'static str,
}

/// The 12 roots, C first; a root is its index here (semitones above C).
pub const ROOTS: [Root; 12] = [
    Root { key: "c", name: "C" },
    Root { key: "c#", name: "C#" },
    Root { key: "d", name: "D" },
    Root { key: "d#", name: "D#" },
    Root { key: "e", name: "E" },
    Root { key: "f", name: "F" },
    Root { key: "f#", name: "F#" },
    Root { key: "g", name: "G" },
    Root { key: "g#", name: "G#" },
    Root { key: "a", name: "A" },
    Root { key: "a#", name: "A#" },
    Root { key: "b", name: "B" },
];

/// The highest MIDI pitch.
pub const TOP: u8 = 127;

/// A root and a scale ("A Minor").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    /// Semitones above C, 0-11 (an index into [`ROOTS`]).
    pub root: u8,
    pub scale: &'static Scale,
}

impl Key {
    /// `root` is taken modulo 12.
    pub const fn new(root: u8, scale: &'static Scale) -> Self {
        Self { root: root % 12, scale }
    }

    /// Its name: "A Minor".
    pub fn name(&self) -> String {
        format!("{} {}", ROOTS[self.root as usize].name, self.scale.name)
    }
}

/// Whether `pitch` is in `k`.
pub fn contains(k: Key, pitch: u8) -> bool {
    k.scale.has(pitch as u32 + 12 - k.root as u32)
}

/// The pitch of `k` nearest to `pitch`, the lower one on a tie, within
/// 0-127 (Live's Fit to Scale rule; see the module notes). A pitch in `k`
/// is its own nearest. A pitch above 127 is treated as if it were 127's
/// distance away (only 0-127 can come out).
pub fn nearest(k: Key, pitch: u8) -> u8 {
    let p = pitch as i32;
    // Every scale holds its root, so a key pitch lies within 11 semitones of
    // any pitch inside 0-127 (and of 128-255, at 127's side).
    for d in 0..=(p - TOP as i32).max(0) + 12 {
        for q in [p - d, p + d] {
            if (0..=TOP as i32).contains(&q) && contains(k, q as u8) {
                return q as u8;
            }
        }
    }
    unreachable!("every key has a pitch within 12 semitones")
}

/// `n` notes of `k` above `pitch` (below for a negative `n`); `None` if that
/// leaves 0-127. From a pitch outside `k`, the first step up is the next
/// key pitch above it and the first step down the next one below; `n` 0 is
/// `pitch` itself.
pub fn step(k: Key, pitch: u8, n: i32) -> Option<u8> {
    let dir = n.signum();
    let mut p = pitch as i32;
    for _ in 0..n.unsigned_abs() {
        loop {
            p += dir;
            if !(0..=TOP as i32).contains(&p) {
                return None;
            }
            if contains(k, p as u8) {
                break;
            }
        }
    }
    Some(p as u8)
}

/// What [`find`] found: the key, how many of the notes are in it, and
/// another key that holds exactly the same of them, if one does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Found {
    pub key: Key,
    /// Notes in the key.
    pub held: usize,
    /// Notes looked at.
    pub of: usize,
    /// Another key that fits the same notes (the same ones in, the same
    /// ones out): A Minor's is C Major (d-2026-12-10-64). For a mode, the
    /// Major or Minor it was weighed against (D Dorian's is C Major,
    /// d-2026-12-10-65); else the first in the order Major, Minor, the
    /// list's; then the root with more time on it; then the lowest root.
    pub also: Option<Key>,
}

/// How many times the total note length of both the Major's and the
/// Minor's root a mode's root needs before the mode is picked over them
/// (d-2026-12-10-65).
pub const MODE_FACTOR: u64 = 2;

/// The key (of the 14 scales, Chromatic left out: it holds everything) that
/// holds the most of `notes`, given as (pitch, length) in time order. Each
/// note counts once, so a repeated note weighs more (batch 5 spec §3.7:
/// "Found A Minor: 31 of 32 notes in it"). `None` with no notes. Never runs
/// on its own: only when asked (VISION principle 5).
///
/// Of the keys that hold the most (d-2026-12-10-64, -65), Major and Minor
/// come first:
/// 1. **The Major or Minor key** whose root the notes spend the most time
///    on (the total length of the notes on that pitch). On a tie the last
///    note decides (the key whose root it is); then Major before Minor; then
///    the lowest root from C. A C-to-B run of equal notes is C Major.
/// 2. **A mode** (any other scale that fits the same notes as that key, the
///    same ones in and out) is picked instead only when its root has at
///    least [`MODE_FACTOR`] (2) times the time of both the Major's and the
///    Minor's root that share those notes: a tune sitting on D among the
///    white keys is D Dorian. Of several, the most time, then the list's
///    order, then the lowest root.
/// 3. **With no Major or Minor key among them** (A B C D E F G# is only A
///    Harmonic Minor): the most time on the root, then the last note, then
///    the list's order, then the lowest root.
pub fn find(notes: &[(u8, u32)]) -> Option<Found> {
    let (&(last, _), _) = notes.split_last()?;
    let last = last % 12;
    let mut count = [0usize; 12];
    let mut time = [0u64; 12];
    for &(p, len) in notes {
        count[p as usize % 12] += 1;
        time[p as usize % 12] += len as u64;
    }
    let held = |key: Key| -> usize { (0..12u8).filter(|&pc| contains(key, pc)).map(|pc| count[pc as usize]).sum() };
    // The same notes in and out: equal on every pitch class the notes use.
    let same = |a: Key, b: Key| (0..12u8).all(|pc| count[pc as usize] == 0 || contains(a, pc) == contains(b, pc));
    let t = |k: Key| time[k.root as usize];
    let all = ALL.iter().enumerate().filter(|&(i, _)| i != CHROMATIC).flat_map(|(si, scale)| (0..12u8).map(move |root| (Key::new(root, scale), si)));
    let most = all.clone().map(|(k, _)| held(k)).max()?;
    let tops: Vec<(Key, usize)> = all.filter(|&(k, _)| held(k) == most).collect();
    let rank = |&(k, si): &(Key, usize)| (std::cmp::Reverse(t(k)), k.root != last, si, k.root);
    let major_minor = tops.iter().filter(|&&(_, si)| si == MAJOR || si == MINOR).min_by_key(|x| rank(x)).copied();
    let (key, also) = match major_minor {
        Some((b, bsi)) => {
            // Its relative: C Major's is A Minor, A Minor's C Major.
            let rel = if bsi == MAJOR { (b.root + 9) % 12 } else { (b.root + 3) % 12 };
            let bar = MODE_FACTOR * t(b).max(time[rel as usize]);
            let mode = tops
                .iter()
                .filter(|&&(k, si)| si != MAJOR && si != MINOR && same(k, b) && t(k) > 0 && t(k) >= bar)
                .min_by_key(|&&(k, si)| (std::cmp::Reverse(t(k)), si, k.root))
                .map(|&(k, _)| k);
            match mode {
                Some(m) => (m, Some(b)),
                None => (b, None),
            }
        }
        None => (tops.iter().min_by_key(|x| rank(x)).map(|&(k, _)| k)?, None),
    };
    let also = also.or_else(|| {
        tops.iter()
            .filter(|&&(k, _)| k != key && same(k, key))
            .min_by_key(|&&(k, si)| (si, std::cmp::Reverse(t(k)), k.root))
            .map(|&(k, _)| k)
    });
    Some(Found { key, held: most, of: notes.len(), also })
}

#[cfg(test)]
#[path = "scales_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "scales_find_tests.rs"]
mod find_tests;

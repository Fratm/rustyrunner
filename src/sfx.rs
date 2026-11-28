//! Sound effects, synthesized at startup into in-memory WAV data,
//! so there are still no asset files to ship.

use macroquad::audio::{load_sound_from_bytes, play_sound, PlaySoundParams, Sound};

const RATE: f32 = 44100.0;
const VOLUME: f32 = 0.7;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sfx {
    Dig,
    Gold,
    Trapped,
    Crushed,
    Death,
    Reveal,
    Win,
    Menu,
}

const ALL: [Sfx; 8] = [Sfx::Dig, Sfx::Gold, Sfx::Trapped, Sfx::Crushed, Sfx::Death, Sfx::Reveal, Sfx::Win, Sfx::Menu];

pub struct Sounds {
    list: Vec<(Sfx, Sound)>,
    pub muted: bool,
}

impl Sounds {
    pub async fn load() -> Self {
        let mut list = Vec::new();
        for s in ALL {
            // If audio is unavailable the game simply runs silently.
            if let Ok(snd) = load_sound_from_bytes(&wav(&synth(s))).await {
                list.push((s, snd));
            }
        }
        Sounds { list, muted: false }
    }

    pub fn play(&self, s: Sfx) {
        if self.muted {
            return;
        }
        if let Some((_, snd)) = self.list.iter().find(|(k, _)| *k == s) {
            play_sound(snd, PlaySoundParams { looped: false, volume: VOLUME });
        }
    }
}

// ------------------------------------------------------------- synthesis

fn square(phase: f32) -> f32 {
    if phase.fract() < 0.5 {
        1.0
    } else {
        -1.0
    }
}

fn triangle(phase: f32) -> f32 {
    let p = phase.fract();
    4.0 * (p - 0.5).abs() - 1.0
}

/// Tiny deterministic noise generator.
struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

/// Render `dur` seconds; `f(t)` returns one sample.
fn render(dur: f32, mut f: impl FnMut(f32) -> f32) -> Vec<f32> {
    let n = (dur * RATE) as usize;
    let fade = (0.004 * RATE) as usize; // avoid clicks at the ends
    (0..n)
        .map(|i| {
            let edge = (i.min(n - 1 - i) as f32 / fade as f32).min(1.0);
            f(i as f32 / RATE) * edge
        })
        .collect()
}

/// A sequence of square/triangle notes: (frequency, length).
fn notes(seq: &[(f32, f32)], vol: f32) -> Vec<f32> {
    let mut out = Vec::new();
    for &(freq, len) in seq {
        let mut phase = 0.0;
        out.extend(render(len, |t| {
            phase += freq / RATE;
            let env = (1.0 - t / len).powf(0.6);
            (0.6 * square(phase) + 0.4 * triangle(phase)) * env * vol
        }));
    }
    out
}

fn synth(s: Sfx) -> Vec<f32> {
    match s {
        // Two-note coin chime.
        Sfx::Gold => notes(&[(1046.5, 0.07), (1568.0, 0.14)], 0.3),

        // Gritty scrape: low-passed noise with a little thunk underneath.
        Sfx::Dig => {
            let mut n = Noise(0x1234_5678);
            let mut lp = 0.0;
            let mut phase = 0.0;
            render(0.24, |t| {
                let cutoff = 0.35 * (1.0 - t / 0.24) + 0.05;
                lp += (n.next() - lp) * cutoff;
                phase += (140.0 - 300.0 * t) / RATE;
                let env = (1.0 - t / 0.24).powi(2);
                (lp * 0.9 + square(phase) * 0.15) * env * 0.6
            })
        }

        // Guard drops into a hole: falling "bwoop".
        Sfx::Trapped => {
            let mut phase = 0.0;
            render(0.3, |t| {
                let f = 700.0 * (180.0f32 / 700.0).powf(t / 0.3);
                phase += f / RATE;
                square(phase) * (1.0 - t / 0.3) * 0.22
            })
        }

        // Hole closes on a guard: low thump.
        Sfx::Crushed => {
            let mut n = Noise(0x0bad_cafe);
            let mut lp = 0.0;
            let mut phase = 0.0;
            render(0.35, |t| {
                lp += (n.next() - lp) * 0.08;
                phase += (90.0 - 120.0 * t) / RATE;
                let env = (-t * 10.0).exp();
                (lp * 1.5 + (phase * std::f32::consts::TAU).sin() * 0.8) * env * 0.5
            })
        }

        // Player caught: long wobbly descending wail.
        Sfx::Death => {
            let mut phase = 0.0;
            render(1.1, |t| {
                let f = 820.0 * (70.0f32 / 820.0).powf(t / 1.1) * (1.0 + 0.06 * (t * 75.0).sin());
                phase += f / RATE;
                (0.5 * square(phase) + 0.5 * triangle(phase)) * (1.0 - t / 1.1).powf(0.5) * 0.3
            })
        }

        // Escape ladder appears: rising arpeggio.
        Sfx::Reveal => notes(&[(523.3, 0.07), (659.3, 0.07), (784.0, 0.07), (1046.5, 0.07), (1318.5, 0.2)], 0.25),

        // Level complete: short fanfare.
        Sfx::Win => notes(
            &[(523.3, 0.1), (659.3, 0.1), (784.0, 0.1), (1046.5, 0.18), (784.0, 0.1), (1046.5, 0.45)],
            0.28,
        ),

        Sfx::Menu => notes(&[(880.0, 0.05)], 0.18),
    }
}

/// Encode mono f32 samples as a 16-bit PCM WAV file.
fn wav(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    b.extend_from_slice(&1u16.to_le_bytes()); // PCM
    b.extend_from_slice(&1u16.to_le_bytes()); // mono
    b.extend_from_slice(&(RATE as u32).to_le_bytes());
    b.extend_from_slice(&(RATE as u32 * 2).to_le_bytes()); // byte rate
    b.extend_from_slice(&2u16.to_le_bytes()); // block align
    b.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        b.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32000.0) as i16).to_le_bytes());
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_are_sane() {
        for s in ALL {
            let v = synth(s);
            assert!(!v.is_empty(), "{s:?} is empty");
            assert!(v.iter().all(|x| x.is_finite() && x.abs() <= 1.0), "{s:?} clips or is NaN");
            let w = wav(&v);
            assert_eq!(&w[0..4], b"RIFF");
            assert_eq!(w.len(), 44 + v.len() * 2);
        }
    }
}

#![allow(deprecated)] // Interaction remains the UI pointer path without the picking backend.
//! Procedural sound, as in the browser (web/src/audio.ts and soundscape.ts): no audio files. Every effect is synthesised at start-up from
//! tones and filtered noise and played through Bevy's audio. The ambient beds (wind, water, rain, the village hum and fire) loop, and their
//! volumes follow what the camera hears. Shift+F11 mutes; `[` and `]` with Alt change the volume.

use std::{f32::consts::TAU, path::PathBuf, sync::Arc};

use bevy::{
    audio::{AudioSink, AudioSinkPlayback, AudioSource, PlaybackSettings, Volume},
    prelude::*,
};
use serde::{Deserialize, Serialize};

use crate::{camera::Orbit, news::Tone, session::Session};

const RATE: u32 = 22_050;

/// A small deterministic random stream (the browser uses Math.random; here the variants are fixed at start-up).
struct Random(u64);

impl Random {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

#[derive(Clone, Copy)]
enum Wave {
    Sine,
    Triangle,
    Saw,
    Square,
}

#[derive(Clone, Copy)]
enum Filter {
    Low,
    High,
    Band,
}

/// An RBJ biquad, as the Web Audio BiquadFilterNode.
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}

impl Biquad {
    fn new(filter: Filter, freq: f32, q: f32) -> Self {
        let w = TAU * freq.min(RATE as f32 * 0.45) / RATE as f32;
        let alpha = w.sin() / (2.0 * q.max(0.05));
        let cos = w.cos();
        let (b, a0, a1, a2) = match filter {
            Filter::Low => {
                let k = (1.0 - cos) / 2.0;
                ([k, 1.0 - cos, k], 1.0 + alpha, -2.0 * cos, 1.0 - alpha)
            }
            Filter::High => {
                let k = (1.0 + cos) / 2.0;
                ([k, -(1.0 + cos), k], 1.0 + alpha, -2.0 * cos, 1.0 - alpha)
            }
            Filter::Band => ([alpha, 0.0, -alpha], 1.0 + alpha, -2.0 * cos, 1.0 - alpha),
        };
        Self {
            b: b.map(|v| v / a0),
            a: [a1 / a0, a2 / a0],
            x: [0.0; 2],
            y: [0.0; 2],
        }
    }

    fn run(&mut self, input: f32) -> f32 {
        let out = self.b[0] * input + self.b[1] * self.x[0] + self.b[2] * self.x[1]
            - self.a[0] * self.y[0]
            - self.a[1] * self.y[1];
        self.x = [input, self.x[0]];
        self.y = [out, self.y[0]];
        out
    }
}

/// A buffer the effects are mixed into.
struct Synth {
    samples: Vec<f32>,
    random: Random,
}

impl Synth {
    fn new(seconds: f32, seed: u64) -> Self {
        Self {
            samples: vec![0.0; (seconds * RATE as f32) as usize],
            random: Random(seed | 1),
        }
    }

    fn rand(&mut self) -> f32 {
        self.random.next()
    }

    /// Brown-ish noise, as the browser's noise buffer.
    fn noise(&mut self, n: usize) -> Vec<f32> {
        let mut last = 0.0;
        (0..n)
            .map(|_| {
                let white = self.rand() * 2.0 - 1.0;
                last = (last + 0.02 * white) / 1.02;
                last * 3.5
            })
            .collect()
    }

    /// The browser's `tone`: an oscillator with a fast exponential attack and decay, optionally sliding in pitch.
    fn tone(&mut self, freq: f32, dur: f32, wave: Wave, gain: f32, when: f32, slide: Option<f32>) {
        let start = (when * RATE as f32) as usize;
        let n = (dur * RATE as f32) as usize;
        let mut phase = 0.0f32;
        for i in 0..n {
            let t = i as f32 / RATE as f32;
            let f = slide.map_or(freq, |to| freq * (to / freq).powf(t / dur));
            phase = (phase + f / RATE as f32).fract();
            let v = match wave {
                Wave::Sine => (TAU * phase).sin(),
                Wave::Triangle => 1.0 - 4.0 * (phase - 0.5).abs(),
                Wave::Saw => 2.0 * phase - 1.0,
                Wave::Square => {
                    if phase < 0.5 {
                        1.0
                    } else {
                        -1.0
                    }
                }
            };
            let envelope = if t < 0.012 {
                0.0001 * (gain / 0.0001).powf(t / 0.012)
            } else {
                gain * (0.0001 / gain).powf(((t - 0.012) / (dur - 0.012).max(0.001)).min(1.0))
            };
            if let Some(sample) = self.samples.get_mut(start + i) {
                *sample += v * envelope;
            }
        }
    }

    /// The browser's `burst`: filtered noise with an exponential decay.
    fn burst(&mut self, dur: f32, freq: f32, q: f32, gain: f32, when: f32, filter: Filter) {
        let start = (when * RATE as f32) as usize;
        let n = (dur * RATE as f32) as usize;
        let noise = self.noise(n);
        let mut biquad = Biquad::new(filter, freq, q);
        for (i, v) in noise.into_iter().enumerate() {
            let t = i as f32 / RATE as f32;
            let envelope = gain * (0.0001 / gain).powf(t / dur);
            if let Some(sample) = self.samples.get_mut(start + i) {
                *sample += biquad.run(v) * envelope;
            }
        }
    }

    fn wav(&self) -> AudioSource {
        wav(&self.samples)
    }
}

/// 16-bit mono PCM in a WAV container.
fn wav(samples: &[f32]) -> AudioSource {
    let data = (samples.len() * 2) as u32;
    let mut bytes = Vec::with_capacity(44 + data as usize);
    bytes.extend(b"RIFF");
    bytes.extend((36 + data).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(RATE.to_le_bytes());
    bytes.extend((RATE * 2).to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(data.to_le_bytes());
    for sample in samples {
        bytes.extend(((sample.clamp(-1.0, 1.0) * 32_000.0) as i16).to_le_bytes());
    }
    AudioSource {
        bytes: Arc::from(bytes),
    }
}

/// A looping bed: noise through filters, with its end faded into its start so the loop has no seam.
fn bed(
    seconds: f32,
    seed: u64,
    filters: &[(Filter, f32, f32)],
    swell: Option<(f32, f32)>,
) -> AudioSource {
    let fade = (0.6 * RATE as f32) as usize;
    let n = (seconds * RATE as f32) as usize;
    let mut synth = Synth::new(0.0, seed);
    let mut samples = synth.noise(n + fade);
    for &(filter, freq, q) in filters {
        let mut biquad = Biquad::new(filter, freq, q);
        for v in &mut samples {
            *v = biquad.run(*v);
        }
    }
    if let Some((rate, depth)) = swell {
        let cycles = (rate * seconds).round().max(1.0);
        for (i, v) in samples.iter_mut().enumerate() {
            *v *= 1.0 - depth + depth * (0.5 + 0.5 * (TAU * cycles * i as f32 / n as f32).sin());
        }
    }
    for i in 0..fade {
        let t = i as f32 / fade as f32;
        samples[i] = samples[i] * t + samples[n + i] * (1.0 - t);
    }
    samples.truncate(n);
    let peak = samples.iter().fold(0.0f32, |m, v| m.max(v.abs())).max(1e-6);
    for v in &mut samples {
        *v *= 0.8 / peak;
    }
    wav(&samples)
}

/// Every effect the game plays, with a few variants of the ones that come again and again.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Sfx {
    Click,
    Error,
    Place,
    Upgrade,
    Demolish,
    Coin,
    Alert,
    Horn,
    Warhorn,
    Slam,
    Hover,
    Train,
    Bird,
    Clash,
    Voice,
    Cart,
    Forge,
    Timber,
    Stone,
    Cricket,
    Owl,
    Gurgle,
    Drip,
    Crackle,
    Thunder,
    Door,
    Bell,
    Step,
    StepSnow,
    StepWet,
    Hoof,
    Whistle,
    Snort,
    /// Trumpets before a course of a tournament, a lance that breaks, and people who cheer.
    Fanfare,
    Lance,
    Cheer,
    /// The blood and gore mode: a blade in flesh, somebody who coughs and a crow.
    Gash,
    Cough,
    Caw,
}

const VARIANTS: usize = 5;

fn render(sfx: Sfx, seed: u64) -> AudioSource {
    let mut s = Synth::new(3.2, seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ sfx as u64);
    match sfx {
        Sfx::Click => s.tone(520.0, 0.06, Wave::Triangle, 0.1, 0.0, None),
        Sfx::Error => s.tone(160.0, 0.16, Wave::Saw, 0.07, 0.0, Some(110.0)),
        Sfx::Place => {
            let w = 1.0 + seed as f32;
            s.tone(
                110.0 - w * 6.0,
                0.22 + w * 0.03,
                Wave::Sine,
                0.22 + w * 0.03,
                0.0,
                Some(45.0),
            );
            s.burst(
                0.12 + w * 0.02,
                320.0 + (6.0 - w) * 90.0,
                1.4,
                0.35 + w * 0.05,
                0.0,
                Filter::Band,
            );
            if w >= 3.0 {
                s.burst(0.32, 120.0, 0.8, 0.3, 0.04, Filter::Band);
            }
            s.tone(660.0, 0.1, Wave::Triangle, 0.05, 0.03, None);
        }
        Sfx::Upgrade => {
            for (i, f) in [523.25, 659.25, 783.99, 1046.5].into_iter().enumerate() {
                s.tone(f, 0.5, Wave::Triangle, 0.09, i as f32 * 0.07, None);
            }
            s.burst(0.25, 500.0, 1.0, 0.15, 0.0, Filter::Band);
        }
        Sfx::Demolish => {
            s.burst(0.5, 220.0, 0.7, 0.5, 0.0, Filter::Band);
            s.tone(70.0, 0.4, Wave::Sine, 0.2, 0.0, Some(35.0));
        }
        Sfx::Coin => {
            s.tone(1318.5, 0.18, Wave::Sine, 0.07, 0.0, None);
            s.tone(1760.0, 0.3, Wave::Sine, 0.06, 0.07, None);
        }
        Sfx::Alert => {
            s.tone(220.0, 0.35, Wave::Saw, 0.07, 0.0, Some(170.0));
            s.tone(220.0, 0.35, Wave::Saw, 0.07, 0.4, Some(170.0));
        }
        Sfx::Horn => {
            s.tone(120.0, 1.2, Wave::Saw, 0.12, 0.0, Some(150.0));
            s.tone(180.0, 1.2, Wave::Saw, 0.06, 0.0, Some(225.0));
        }
        // the raiders' horn: deeper and longer than our own
        Sfx::Warhorn => {
            s.tone(98.0, 1.6, Wave::Saw, 0.16, 0.0, Some(130.0));
            s.tone(147.0, 1.6, Wave::Saw, 0.08, 0.05, Some(190.0));
            s.tone(196.0, 1.2, Wave::Triangle, 0.05, 0.3, Some(240.0));
        }
        Sfx::Slam => {
            s.tone(70.0, 0.5, Wave::Sine, 0.32, 0.0, Some(32.0));
            s.burst(0.35, 160.0, 0.7, 0.45, 0.0, Filter::Band);
            s.burst(0.2, 900.0, 1.2, 0.18, 0.05, Filter::Band);
        }
        Sfx::Hover => s.tone(900.0, 0.025, Wave::Sine, 0.025, 0.0, None),
        Sfx::Train => {
            s.tone(392.0, 0.2, Wave::Triangle, 0.08, 0.0, None);
            s.tone(587.0, 0.25, Wave::Triangle, 0.08, 0.1, None);
        }
        Sfx::Bird => {
            let base = 2200.0 + s.rand() * 1600.0;
            let n = 2 + (s.rand() * 4.0) as usize;
            for i in 0..n {
                let to = base * (1.25 + s.rand() * 0.4);
                s.tone(base, 0.09, Wave::Sine, 0.025, i as f32 * 0.13, Some(to));
            }
        }
        Sfx::Clash => {
            let f = 1400.0 + s.rand() * 2600.0;
            s.burst(0.09, f, 8.0, 0.16, 0.0, Filter::Band);
            s.tone(f * 0.6, 0.14, Wave::Triangle, 0.025, 0.0, None);
            if s.rand() < 0.3 {
                let low = 80.0 + s.rand() * 40.0;
                s.tone(low, 0.2, Wave::Sine, 0.1, 0.0, Some(50.0));
            }
        }
        Sfx::Voice => {
            let pitch = if s.rand() < 0.5 {
                110.0 + s.rand() * 40.0
            } else {
                190.0 + s.rand() * 60.0
            };
            let n = 2 + (s.rand() * 4.0) as usize;
            let mut t = 0.0;
            for _ in 0..n {
                let d = 0.09 + s.rand() * 0.08;
                let mut syllable = Synth::new(d + 0.05, seed ^ (t * 1000.0) as u64);
                let from = pitch * (0.9 + s.rand() * 0.25);
                let to = pitch * (0.85 + s.rand() * 0.3);
                syllable.tone(from, d, Wave::Saw, 0.024, 0.0, Some(to));
                let mut mouth = Biquad::new(Filter::Band, 500.0 + s.rand() * 900.0, 4.0);
                let at = (t * RATE as f32) as usize;
                for (i, v) in syllable.samples.iter().enumerate() {
                    if let Some(out) = s.samples.get_mut(at + i) {
                        *out += mouth.run(*v) * 3.0;
                    }
                }
                t += 0.13 + s.rand() * 0.08;
            }
        }
        Sfx::Cart => {
            let d = 1.4 + s.rand();
            let mut rumble = Synth::new(d, seed);
            let noise = rumble.noise((d * RATE as f32) as usize);
            let mut low = Biquad::new(Filter::Low, 160.0, 0.7);
            for (i, v) in noise.into_iter().enumerate() {
                let t = i as f32 / RATE as f32 / d;
                let envelope = if t < 0.4 { t / 0.4 } else { (1.0 - t) / 0.6 };
                if let Some(out) = s.samples.get_mut(i) {
                    *out += low.run(v) * envelope * 0.12;
                }
            }
            for i in 0..2 {
                let f = 330.0 + s.rand() * 120.0;
                s.tone(
                    f,
                    0.18,
                    Wave::Triangle,
                    0.012,
                    d * (0.25 + i as f32 * 0.3),
                    Some(280.0),
                );
            }
        }
        Sfx::Forge => {
            let n = 2 + (s.rand() * 3.0) as usize;
            let base = 1500.0 + s.rand() * 300.0;
            for i in 0..n {
                let w = i as f32 * 0.42;
                s.tone(base, 0.35, Wave::Sine, 0.04, w, None);
                s.tone(base * 2.76, 0.18, Wave::Sine, 0.02, w, None);
                s.burst(0.03, 3000.0, 2.0, 0.03, w, Filter::Band);
            }
        }
        Sfx::Timber => {
            if s.rand() < 0.6 {
                for i in 0..2 {
                    let f = 450.0 + s.rand() * 150.0;
                    s.burst(0.07, f, 2.5, 0.09, i as f32 * 0.9, Filter::Band);
                    s.tone(140.0, 0.08, Wave::Sine, 0.035, i as f32 * 0.9, Some(90.0));
                }
            } else {
                for i in 0..4 {
                    let f = 1900.0 + (i % 2) as f32 * 500.0;
                    s.burst(0.28, f, 1.5, 0.03, i as f32 * 0.32, Filter::Band);
                }
            }
        }
        Sfx::Stone => {
            for i in 0..3 {
                s.burst(0.04, 2300.0, 3.0, 0.06, i as f32 * 0.3, Filter::Band);
                s.tone(900.0, 0.05, Wave::Square, 0.007, i as f32 * 0.3, None);
            }
        }
        Sfx::Cricket => {
            let f = 4200.0 + s.rand() * 600.0;
            for i in 0..4 {
                s.tone(f, 0.022, Wave::Sine, 0.01, i as f32 * 0.045, None);
            }
        }
        Sfx::Owl => {
            s.tone(390.0, 0.4, Wave::Sine, 0.022, 0.0, Some(360.0));
            s.tone(380.0, 0.55, Wave::Sine, 0.02, 0.55, Some(340.0));
        }
        Sfx::Gurgle => {
            let f = 380.0 + s.rand() * 500.0;
            let to = f * (1.3 + s.rand() * 0.5);
            s.tone(f, 0.07, Wave::Sine, 0.02, 0.0, Some(to));
        }
        Sfx::Drip => {
            let f = 2500.0 + s.rand() * 3000.0;
            s.burst(0.02, f, 4.0, 0.05, 0.0, Filter::Band);
        }
        Sfx::Bell => {
            // a struck bell: its partials are not harmonic (hum, prime, minor third, fifth, nominal...), and the upper ones die first
            for (ratio, level, ring) in [
                (0.5, 0.5, 2.7),
                (1.0, 1.0, 2.6),
                (1.19, 0.55, 2.4),
                (1.5, 0.3, 1.9),
                (2.0, 0.45, 1.6),
                (2.51, 0.2, 1.1),
                (3.0, 0.14, 0.8),
                (4.07, 0.1, 0.5),
            ] {
                s.tone(330.0 * ratio, ring, Wave::Sine, 0.2 * level, 0.0, None);
            }
            s.burst(0.04, 2400.0, 1.2, 0.1, 0.0, Filter::Band);
        }
        Sfx::Step => {
            // a boot on firm ground: a dull thump and a little grit
            let w = 1.0 + seed as f32 * 0.07;
            s.tone(78.0 * w, 0.11, Wave::Sine, 0.2, 0.0, Some(48.0));
            let grit = 900.0 + s.rand() * 500.0;
            s.burst(0.07, grit, 0.9, 0.05, 0.0, Filter::Band);
        }
        Sfx::Hoof => {
            // a hoof on firm ground: hollow, with a thud under it
            let w = 1.0 + seed as f32 * 0.06;
            s.tone(205.0 * w, 0.05, Wave::Triangle, 0.13, 0.0, Some(120.0));
            s.tone(66.0 * w, 0.12, Wave::Sine, 0.2, 0.0, Some(42.0));
            let clop = 1050.0 + s.rand() * 450.0;
            s.burst(0.045, clop, 1.6, 0.08, 0.0, Filter::Band);
        }
        Sfx::Whistle => {
            // up, and then up and down: on two fingers
            s.tone(1450.0, 0.17, Wave::Sine, 0.1, 0.0, Some(2150.0));
            s.tone(1650.0, 0.16, Wave::Sine, 0.11, 0.24, Some(2500.0));
            s.tone(2500.0, 0.24, Wave::Sine, 0.1, 0.4, Some(1550.0));
            s.burst(0.5, 2600.0, 2.0, 0.012, 0.05, Filter::Band);
        }
        Sfx::Fanfare => {
            for (f, at, long) in [(392.0, 0.0, 0.13), (392.0, 0.16, 0.10), (392.0, 0.29, 0.10), (523.25, 0.42, 0.24), (392.0, 0.70, 0.12), (523.25, 0.85, 0.12), (659.25, 1.0, 0.75)] {
                s.tone(f, long + 0.08, Wave::Saw, 0.055, at, None);
                s.tone(f * 1.004, long + 0.08, Wave::Triangle, 0.06, at, None);
                s.tone(f * 0.75, long + 0.06, Wave::Saw, 0.018, at, None);
            }
        }
        Sfx::Lance => {
            s.burst(0.05, 1700.0, 1.2, 0.5, 0.0, Filter::Band);
            s.burst(0.16, 420.0, 1.0, 0.45, 0.005, Filter::Band);
            s.tone(120.0, 0.16, Wave::Sine, 0.25, 0.0, Some(60.0));
            for _ in 0..6 {
                let (f, at) = (1500.0 + s.rand() * 1800.0, 0.05 + s.rand() * 0.3);
                s.burst(0.03, f, 3.0, 0.10, at, Filter::Band);
            }
        }
        Sfx::Cheer => {
            // many voices that swell and die down
            for _ in 0..26 {
                let low = s.rand() < 0.6;
                let pitch = if low { 150.0 + s.rand() * 90.0 } else { 270.0 + s.rand() * 150.0 };
                let (at, long) = (s.rand() * 0.5, 0.5 + s.rand() * 0.9);
                let mut voice = Synth::new(long + 0.05, seed ^ (pitch * 100.0) as u64);
                voice.tone(pitch, long, Wave::Saw, 0.030, 0.0, Some(pitch * (0.86 + s.rand() * 0.4)));
                let mut mouth = Biquad::new(Filter::Band, 650.0 + s.rand() * 700.0, 2.2);
                let from = (at * RATE as f32) as usize;
                for (i, v) in voice.samples.iter().enumerate() {
                    if let Some(out) = s.samples.get_mut(from + i) {
                        *out += mouth.run(*v) * 1.5;
                    }
                }
            }
            s.burst(1.5, 1100.0, 0.5, 0.05, 0.05, Filter::Band);
        }
        Sfx::Gash => {
            // a dull chop, and something wet after it
            let (low, high) = (95.0 + s.rand() * 30.0, 900.0 + s.rand() * 500.0);
            s.tone(low, 0.12, Wave::Sine, 0.22, 0.0, Some(45.0));
            s.burst(0.07, high, 1.2, 0.30, 0.0, Filter::Band);
            for i in 0..5 {
                let (f, at) = (380.0 + s.rand() * 520.0, 0.05 + i as f32 * 0.035 + s.rand() * 0.02);
                s.burst(0.05, f, 4.0, 0.16, at, Filter::Band);
            }
        }
        Sfx::Cough => {
            let pitch = 105.0 + s.rand() * 70.0;
            for i in 0..2 + usize::from(s.rand() < 0.5) {
                let at = i as f32 * (0.30 + s.rand() * 0.06);
                let throat = 700.0 + s.rand() * 300.0;
                s.burst(0.16, throat, 0.9, 0.26, at, Filter::Band);
                s.burst(0.10, 1900.0, 0.8, 0.08, at, Filter::Band);
                s.tone(pitch, 0.13, Wave::Saw, 0.030, at, Some(pitch * 0.7));
            }
        }
        Sfx::Caw => {
            let pitch = 430.0 + s.rand() * 120.0;
            for i in 0..2 + usize::from(s.rand() < 0.4) {
                let at = i as f32 * (0.34 + s.rand() * 0.08);
                let mut voice = Synth::new(0.3, seed ^ (pitch * 10.0) as u64 ^ i as u64);
                voice.tone(pitch, 0.24, Wave::Saw, 0.10, 0.0, Some(pitch * 0.78));
                voice.tone(pitch * 1.06, 0.22, Wave::Square, 0.05, 0.0, Some(pitch * 0.8));
                let mut beak = Biquad::new(Filter::Band, 1500.0 + s.rand() * 300.0, 1.6);
                let from = (at * RATE as f32) as usize;
                for (i, v) in voice.samples.iter().enumerate() {
                    if let Some(out) = s.samples.get_mut(from + i) {
                        *out += beak.run(*v);
                    }
                }
            }
        }
        Sfx::Snort => {
            // a horse blows through its nose: air that flutters
            for i in 0..7 {
                let at = i as f32 * 0.055;
                s.burst(0.06, 620.0 - i as f32 * 40.0, 0.8, 0.13 * (1.0 - i as f32 * 0.11), at, Filter::Band);
            }
            s.burst(0.4, 1900.0, 0.7, 0.03, 0.0, Filter::Band);
        }
        Sfx::StepSnow => {
            // snow squeaks and crunches: longer, higher, grainier
            s.tone(70.0, 0.1, Wave::Sine, 0.1, 0.0, Some(45.0));
            let squeak = 3200.0 + s.rand() * 900.0;
            s.burst(0.16, squeak, 1.4, 0.07, 0.0, Filter::Band);
            s.burst(0.09, 1700.0, 1.1, 0.05, 0.02, Filter::Band);
        }
        Sfx::StepWet => {
            // mud and puddles: a suck and a slap
            s.tone(62.0, 0.14, Wave::Sine, 0.16, 0.0, Some(40.0));
            let suck = 520.0 + s.rand() * 300.0;
            s.burst(0.19, suck, 0.7, 0.09, 0.0, Filter::Low);
            s.burst(0.05, 2400.0, 1.2, 0.03, 0.06, Filter::Band);
        }
        Sfx::Door => {
            s.burst(0.31, 220.0, 0.9, 0.12, 0.0, Filter::Band);
            s.tone(173.0, 0.23, Wave::Triangle, 0.047, 0.02, Some(93.0));
        }
        Sfx::Thunder => {
            s.burst(0.28, 220.0, 0.7, 0.48, 0.0, Filter::Low);
            s.burst(1.65, 92.0, 1.1, 0.72, 0.16, Filter::Low);
            s.burst(1.4, 51.0, 1.0, 0.38, 0.64, Filter::Low);
        }
        Sfx::Crackle => {
            let f = 2500.0 + s.rand() * 2500.0;
            s.burst(0.05, f, 3.0, 0.12, 0.0, Filter::Band);
        }
    }
    // (trim the silence after the last sound)
    let end = s
        .samples
        .iter()
        .rposition(|v| v.abs() > 1e-4)
        .map_or(1, |i| i + 1);
    s.samples.truncate(end);
    s.wav()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Bed {
    Wind,
    Water,
    Rain,
    Hum,
    Fire,
}

const BEDS: [Bed; 5] = [Bed::Wind, Bed::Water, Bed::Rain, Bed::Hum, Bed::Fire];

#[derive(Component)]
struct BedSound(Bed);

/// A button that clicks when pressed.
#[derive(Component, Clone, Copy, Default)]
pub(crate) struct ClickSound;

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct AudioSettings {
    muted: bool,
    volume: Option<f32>,
    music: Option<f32>,
}

/// What the camera hears (soundscape.ts `Ambience`).
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) struct Ambience {
    pub water: f32,
    pub village: f32,
    pub forge: f32,
    pub timber: f32,
    pub stone: f32,
    pub country: f32,
    pub height: f32,
    pub night: f32,
    pub rain: f32,
}

const FORGE: [u8; 3] = [12, 13, 14];
const TIMBER: [u8; 4] = [4, 5, 48, 20];
const STONE: [u8; 4] = [6, 8, 9, 10];

/// Listen at (x, z) (soundscape.ts `listen`): buildings_flat, the share of water round the point, the camera's height, night and rain.
pub(crate) fn listen(
    x: f32,
    z: f32,
    buildings: &[f32],
    wet: f32,
    height: f32,
    night: f32,
    rain: f32,
) -> Ambience {
    const R: f32 = 38.0;
    let (mut people, mut forge, mut timber, mut stone) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for b in buildings.chunks_exact(10) {
        let (dx, dz) = (b[2] - x, b[3] - z);
        let d2 = dx * dx + dz * dz;
        if d2 > R * R {
            continue;
        }
        let near = 1.0 - d2.sqrt() / R;
        let kind = b[0] as u8;
        people += near * (1.0 + b[9] * 0.25);
        if !(b[6] == 0.0 && b[8] > 0.0) {
            continue;
        }
        if FORGE.contains(&kind) {
            forge = forge.max(near);
        } else if TIMBER.contains(&kind) {
            timber = timber.max(near);
        } else if STONE.contains(&kind) {
            stone = stone.max(near);
        }
    }
    let h = crate::atmosphere::smooth(15.0, 160.0, height);
    let close = 1.0 - 0.85 * h;
    let village = (people / 9.0).clamp(0.0, 1.0);
    Ambience {
        water: (wet * 2.2).clamp(0.0, 1.0) * close,
        village: village * close,
        forge: forge * close,
        timber: timber * close,
        stone: stone * close,
        country: (1.0 - village * 0.8).clamp(0.0, 1.0) * (1.0 - 0.6 * h),
        height: h,
        night: night.clamp(0.0, 1.0),
        rain: rain.clamp(0.0, 1.0),
    }
}

/// The effects, the beds and their state.
#[derive(Resource)]
pub(crate) struct Sound {
    effects: Vec<(Sfx, Vec<Handle<AudioSource>>)>,
    places: Vec<Handle<AudioSource>>,
    muted: bool,
    backgrounded: bool,
    volume: f32,
    music: f32,
    path: Option<PathBuf>,
    pick: Random,
    clocks: [f32; 10],
    battle: bool,
    battle_clock: f32,
    fire_level: f32,
    ambience: Ambience,
    queue: Vec<(Sfx, Option<Vec3>)>,
    place_queue: Vec<u8>,
    last_revision: u64,
    /// The ground work done and the refusals heard so far (`Session::ground_sounds`).
    last_ground: Option<[u32; 2]>,
    last_shape: Option<(u32, u32)>,
    notice: Option<(String, f32)>,
}

impl Sound {
    pub(crate) fn play(&mut self, sfx: Sfx) {
        if self.queue.len() < 12 {
            self.queue.push((sfx, None));
        }
    }

    pub(crate) fn play_at(&mut self, sfx: Sfx, at: Vec3) {
        if self.queue.len() < 12 {
            self.queue.push((sfx, Some(at)));
        }
    }

    /// A building set down: a wooden thud whose weight grows with its size (1..6).
    pub(crate) fn place(&mut self, weight: u8) {
        self.place_queue.push(weight.clamp(1, 6));
    }

    pub(crate) fn muted(&self) -> bool {
        self.muted
    }

    pub(crate) fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        self.save();
    }

    pub(crate) fn volume(&self) -> f32 {
        self.volume
    }

    pub(crate) fn music_volume(&self) -> f32 {
        self.music
    }

    pub(crate) fn set_music_volume(&mut self, volume: f32) {
        self.music = volume.clamp(0.0, 1.0);
        self.save();
    }

    pub(crate) fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        self.save();
    }

    /// Silences the game while its window is in the background (the Sound setting asks for it).
    pub(crate) fn set_backgrounded(&mut self, backgrounded: bool) {
        self.backgrounded = backgrounded;
    }

    /// What the music needs: the overall level (zero when muted or in the background) and the state of the day and the fight.
    pub(crate) fn listening(&self) -> crate::music::Listening {
        crate::music::Listening {
            level: self.level() * self.music * 2.0,
            night: self.ambience.night,
            rain: self.ambience.rain,
            battle: self.battle,
        }
    }

    fn level(&self) -> f32 {
        if self.muted || self.backgrounded {
            0.0
        } else {
            self.volume * 0.5
        }
    }

    fn save(&self) {
        let Some(path) = &self.path else { return };
        let settings = AudioSettings {
            muted: self.muted,
            volume: Some(self.volume),
            music: Some(self.music),
        };
        if let (Some(parent), Ok(bytes)) = (path.parent(), serde_json::to_vec(&settings)) {
            let _ = std::fs::create_dir_all(parent)
                .and_then(|()| crate::storage::replace_snapshot(path, &bytes));
        }
    }
}

/// Command-line switch: `--mute` starts silent (it is not saved).
#[derive(Resource, Clone, Copy, Default)]
pub(crate) struct StartMuted(pub bool);

pub struct AudioPlugin;

impl Plugin for AudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StartMuted>()
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (receive, keys, cues, bells, footsteps, soundscape, play_queue, show_notice).chain(),
            );
    }
}

/// The effects are worked out from scratch; a thread does it, so the first picture does not wait for them.
enum Made {
    Effect(Sfx, Vec<AudioSource>),
    Places(Vec<AudioSource>),
    Bed(Bed, AudioSource),
}

#[derive(Resource)]
struct Making(std::sync::Mutex<std::sync::mpsc::Receiver<Made>>);

fn receive(
    mut commands: Commands,
    making: Option<Res<Making>>,
    sound: Option<ResMut<Sound>>,
    mut sources: ResMut<Assets<AudioSource>>,
) {
    let (Some(making), Some(mut sound)) = (making, sound) else { return };
    let Ok(receiver) = making.0.lock() else { return };
    loop {
        match receiver.try_recv() {
            Ok(Made::Effect(sfx, variants)) => {
                let variants = variants.into_iter().map(|source| sources.add(source)).collect();
                sound.effects.push((sfx, variants));
            }
            Ok(Made::Places(places)) => {
                sound.places = places.into_iter().map(|source| sources.add(source)).collect();
            }
            Ok(Made::Bed(kind, source)) => {
                commands.spawn((
                    BedSound(kind),
                    AudioPlayer(sources.add(source)),
                    PlaybackSettings::LOOP.with_volume(Volume::Linear(0.0)),
                ));
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                commands.remove_resource::<Making>();
                return;
            }
        }
    }
}

fn setup(mut commands: Commands, start: Res<StartMuted>) {
    let path = crate::construction::realm_guide::settings_directory()
        .map(|dir| dir.join("native-audio.json"));
    let settings: AudioSettings = path
        .as_ref()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let all = [
        Sfx::Click,
        Sfx::Error,
        Sfx::Upgrade,
        Sfx::Demolish,
        Sfx::Coin,
        Sfx::Alert,
        Sfx::Horn,
        Sfx::Warhorn,
        Sfx::Slam,
        Sfx::Hover,
        Sfx::Train,
        Sfx::Bird,
        Sfx::Clash,
        Sfx::Voice,
        Sfx::Cart,
        Sfx::Forge,
        Sfx::Timber,
        Sfx::Stone,
        Sfx::Cricket,
        Sfx::Owl,
        Sfx::Gurgle,
        Sfx::Drip,
        Sfx::Crackle,
        Sfx::Thunder,
        Sfx::Door,
        Sfx::Bell,
        Sfx::Step,
        Sfx::StepSnow,
        Sfx::StepWet,
        Sfx::Hoof,
        Sfx::Whistle,
        Sfx::Snort,
        Sfx::Fanfare,
        Sfx::Lance,
        Sfx::Cheer,
        Sfx::Gash,
        Sfx::Cough,
        Sfx::Caw,
    ];
    let (sender, receiver) = std::sync::mpsc::channel();
    commands.insert_resource(Making(std::sync::Mutex::new(receiver)));
    std::thread::spawn(move || {
        for sfx in all {
            let variants = if matches!(
                sfx,
                Sfx::Bird
                    | Sfx::Clash
                    | Sfx::Voice
                    | Sfx::Cart
                    | Sfx::Forge
                    | Sfx::Timber
                    | Sfx::Gurgle
                    | Sfx::Drip
                    | Sfx::Crackle
                    | Sfx::Step
                    | Sfx::StepSnow
                    | Sfx::StepWet
                    | Sfx::Hoof
                    | Sfx::Lance
                    | Sfx::Cheer
                    | Sfx::Gash
                    | Sfx::Cough
                    | Sfx::Caw
            ) {
                VARIANTS
            } else {
                1
            };
            let made = (0..variants).map(|v| render(sfx, v as u64 + 1)).collect();
            if sender.send(Made::Effect(sfx, made)).is_err() {
                return;
            }
        }
        let places = (0..6).map(|w| render(Sfx::Place, w)).collect();
        let _ = sender.send(Made::Places(places));
        for kind in BEDS {
            let source = match kind {
            Bed::Wind => bed(9.0, 11, &[(Filter::Low, 420.0, 0.7)], Some((0.07, 0.5))),
            Bed::Water => bed(
                7.0,
                12,
                &[(Filter::High, 350.0, 0.7), (Filter::Band, 1100.0, 0.6)],
                Some((0.23, 0.25)),
            ),
            Bed::Rain => bed(
                6.0,
                13,
                &[(Filter::High, 1600.0, 0.7), (Filter::Low, 7000.0, 0.7)],
                None,
            ),
            Bed::Hum => bed(8.0, 14, &[(Filter::Band, 380.0, 1.1)], Some((0.4, 0.35))),
            Bed::Fire => bed(5.0, 15, &[(Filter::High, 1400.0, 0.7)], None),
            };
            if sender.send(Made::Bed(kind, source)).is_err() {
                return;
            }
        }
    });
    commands.insert_resource(Sound {
        effects: Vec::new(),
        places: Vec::new(),
        muted: settings.muted || start.0,
        backgrounded: false,
        volume: settings.volume.unwrap_or(0.7).clamp(0.0, 1.0),
        music: settings.music.unwrap_or(0.6).clamp(0.0, 1.0),
        path,
        pick: Random(0x5EED_0F_50_u64),
        clocks: [1.0, 6.0, 1.0, 2.0, 3.0, 0.5, 20.0, 0.5, 0.2, 2.0],
        battle: false,
        battle_clock: 0.0,
        fire_level: 0.0,
        ambience: Ambience::default(),
        queue: Vec::new(),
        place_queue: Vec::new(),
        last_revision: 0,
        last_ground: None,
        last_shape: None,
        notice: None,
    });
}

fn keys(keyboard: Res<ButtonInput<KeyCode>>, sound: Option<ResMut<Sound>>) {
    let Some(mut sound) = sound else { return };
    let alt = keyboard.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    let mut changed = false;
    if keyboard.just_pressed(KeyCode::F11)
        && keyboard.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight])
    {
        sound.muted = !sound.muted;
        changed = true;
    }
    if alt && keyboard.just_pressed(KeyCode::BracketRight) {
        sound.volume = (sound.volume + 0.1).min(1.0);
        sound.muted = false;
        changed = true;
    }
    if alt && keyboard.just_pressed(KeyCode::BracketLeft) {
        sound.volume = (sound.volume - 0.1).max(0.0);
        changed = true;
    }
    if changed {
        sound.save();
        let text = if sound.muted {
            "Sound off (Shift+F11)".to_string()
        } else {
            format!(
                "Sound {:.0}% (Shift+F11 mutes, Alt+[ and Alt+] set the volume)",
                sound.volume * 100.0
            )
        };
        sound.notice = Some((text, 2.5));
    }
}

/// The chapel bell rings at dawn, noon and dusk (three strokes), heard from the chapel nearest the camera.
fn bells(
    time: Res<Time>,
    session: Option<NonSend<Session>>,
    camera: Option<Single<&Orbit>>,
    sound: Option<ResMut<Sound>>,
    mut last: Local<Option<f32>>,
    mut strokes: Local<Vec<(f32, Vec3)>>,
) {
    let (Some(mut sound), Some(session), Some(camera)) = (sound, session, camera) else { return };
    let dt = time.delta_secs().min(0.25);
    let world = session.world();
    let phase = crate::atmosphere::day_phase(world.tick(), 0.0);
    let previous = last.replace(phase);
    if let Some(previous) = previous
        && [0.25f32, 0.5, 0.75].into_iter().any(|hour| crossed(previous, phase, hour))
        && let Some(at) = nearest_bell(&world, camera.centre())
    {
        for stroke in 0..3 {
            strokes.push((stroke as f32 * 1.9, at));
        }
    }
    for (wait, _) in strokes.iter_mut() {
        *wait -= dt;
    }
    let ready: Vec<_> = strokes.iter().filter(|(wait, _)| *wait <= 0.0).map(|(_, at)| *at).collect();
    strokes.retain(|(wait, _)| *wait > 0.0);
    for at in ready {
        sound.play_at(Sfx::Bell, at);
    }
}

/// A step every 0.8 m the walker covers on foot: dull on firm ground, a crunch in snow, a squelch in rain.
fn footsteps(
    session: Option<NonSend<Session>>,
    close: Res<crate::close_camera::CloseCamera>,
    camera: Option<Single<&Transform, With<Camera3d>>>,
    sound: Option<ResMut<Sound>>,
    mut state: Local<(Option<Vec2>, f32, usize)>,
) {
    let (Some(mut sound), Some(camera)) = (sound, camera) else { return };
    let horse = close.rides();
    // (on a ship only one's own steps count, not how fast she sails)
    let here = horse.map(|horse| horse.at).or_else(|| close.on_deck()).unwrap_or(camera.translation).xz();
    let previous = state.0.replace(here);
    if !close.active() {
        state.1 = 0.0;
        return;
    }
    let Some(previous) = previous else { return };
    let moved = here.distance(previous);
    // a jump (the view was switched, a teleport) is not walking
    if moved > 3.0 {
        state.1 = 0.0;
        return;
    }
    state.1 += moved;
    let stride = stride(horse.map(|horse| horse.speed), state.2);
    if state.1 < stride {
        return;
    }
    state.1 = (state.1 - stride).min(stride);
    state.2 += 1;
    let tick = session.map_or(0, |session| session.world().tick());
    let sfx = if crate::atmosphere::snow(tick) > 0.4 {
        Sfx::StepSnow
    } else if crate::atmosphere::rain(tick) > 0.5 {
        Sfx::StepWet
    } else if horse.is_some() {
        Sfx::Hoof
    } else {
        Sfx::Step
    };
    sound.play(sfx);
}

/// Metres from one footstep to the next, or from one hoofbeat to the next on a horse at this speed.
fn stride(horse: Option<f32>, beat: usize) -> f32 {
    match horse {
        None => 0.8,
        Some(speed) if speed < 2.6 => 0.5,
        Some(speed) if speed < 8.0 => 1.25,
        // a gallop has three beats and then all four hooves are off the ground
        Some(_) => [0.95, 0.95, 2.7][beat % 3],
    }
}

/// Whether the time of day passed `hour` between two frames (it wraps at 1).
fn crossed(previous: f32, now: f32, hour: f32) -> bool {
    if now >= previous {
        previous < hour && hour <= now
    } else {
        previous < hour || hour <= now
    }
}

/// The nearest finished chapel to `centre`, in scene coordinates, raised to the height of its belfry.
/// Where the bell rings that is nearest to the camera.
fn nearest_bell(world: &game_core::World, centre: Vec3) -> Option<Vec3> {
    let origin = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
    world
        .buildings_flat()
        .chunks_exact(10)
        // kind 17 is the chapel; a finished building has no work left (b[6] is its construction state)
        // (and the belfry has a bell of its own from its third stage on)
        .filter(|b| b[0] as u8 == 17 && b[6] == 0.0 || b[0] as u8 == game_core::CLOTH_HALL && b[1] >= 2.0)
        .map(|b| Vec3::new(b[2] - origin.x, b[5] + if b[0] as u8 == 17 { 9.0 } else { 24.0 }, b[3] - origin.y))
        .min_by(|a, b| a.distance_squared(centre).total_cmp(&b.distance_squared(centre)))
}

/// What happened in the game since the last frame, as sounds: news, buildings, battles, button presses.
fn cues(
    session: Option<NonSend<Session>>,
    mut news: Option<ResMut<crate::news::News>>,
    sound: Option<ResMut<Sound>>,
    buttons: Query<(Entity, &Interaction), (Changed<Interaction>, With<ClickSound>)>,
    mut hovered: Local<Option<Entity>>,
) {
    let Some(mut sound) = sound else { return };
    for (button, interaction) in &buttons {
        match interaction {
            Interaction::Pressed => sound.play(Sfx::Click),
            // (once for each button: letting go of it is no new hover)
            Interaction::Hovered if *hovered != Some(button) => {
                *hovered = Some(button);
                sound.play(Sfx::Hover);
            }
            _ => {}
        }
    }
    if let Some(news) = news.as_mut() {
        let tones = news.take_cues();
        if tones.contains(&Tone::Bad) {
            sound.play(Sfx::Alert);
        } else if tones.contains(&Tone::Good) {
            sound.play(Sfx::Coin);
        }
    }
    let Some(session) = session else { return };
    let now = session.ground_sounds();
    if let Some([worked, refused]) = sound.last_ground.replace(now) {
        if now[0] > worked {
            sound.place(3);
        }
        if now[1] > refused {
            sound.play(Sfx::Error);
        }
    }
    if session.revision() == sound.last_revision {
        return;
    }
    sound.last_revision = session.revision();
    let world = session.world();
    let buildings = world.buildings_flat();
    let count = (buildings.len() / 10) as u32;
    let tiers = buildings.chunks_exact(10).map(|b| b[1] as u32).sum::<u32>();
    if let Some((old_count, old_tiers)) = sound.last_shape {
        if count > old_count {
            let kind = buildings[(count as usize - 1) * 10] as u8;
            sound.place(crate::placement::weight(kind) as u8);
        } else if count < old_count {
            sound.play(Sfx::Demolish);
        } else if tiers > old_tiers {
            sound.play(Sfx::Upgrade);
        }
    }
    sound.last_shape = Some((count, tiers));
}

/// The beds follow the camera, and the sounds that come and go are played on their own clocks (audio.ts `update`).
fn soundscape(
    time: Res<Time>,
    session: Option<NonSend<Session>>,
    camera: Option<Single<&Orbit>>,
    close: Res<crate::close_camera::CloseCamera>,
    sound: Option<ResMut<Sound>>,
    mut beds: Query<(&BedSound, &mut AudioSink)>,
    opening: Res<crate::opening::Opening>,
) {
    let Some(mut sound) = sound else { return };
    let dt = time.delta_secs().min(0.25);
    let (Some(session), Some(camera)) = (session, camera) else {
        // Beside the river on the title screen: a breeze, the water and now and then a bird.
        let level = if opening.covers() { sound.level() } else { 0.0 };
        for (bed, mut sink) in &mut beds {
            let goal = match bed.0 {
                Bed::Wind => 0.05,
                Bed::Water => 0.045,
                _ => 0.0,
            } * level
                * 2.5;
            let now = sink.volume().to_linear();
            sink.set_volume(Volume::Linear(now + (goal - now) * (dt * 1.2).min(1.0)));
        }
        sound.clocks[0] -= dt;
        if level > 0.0 && sound.clocks[0] <= 0.0 {
            sound.clocks[0] = 3.0 + sound.pick.next() * 7.0;
            sound.play(Sfx::Bird);
        }
        return;
    };
    let world = session.world();
    let origin = Vec2::new(world.origin_x() as f32, world.origin_y() as f32);
    let centre = camera.centre();
    let (x, z) = (centre.x + origin.x, centre.z + origin.y);
    let mut wet = 0.0;
    for (dx, dz) in [
        (0.0, 0.0),
        (25.0, 0.0),
        (-25.0, 0.0),
        (0.0, 25.0),
        (0.0, -25.0),
        (18.0, 18.0),
        (-18.0, -18.0),
        (18.0, -18.0),
        (-18.0, 18.0),
    ] {
        if world.height_at(x + dx, z + dz) < -0.3 {
            wet += 1.0 / 9.0;
        }
    }
    let tick = world.tick();
    let night = crate::atmosphere::sun_at(crate::atmosphere::day_phase(tick, 0.0)).night;
    let rain = crate::atmosphere::rain(tick);
    let height = if close.active() {
        1.7
    } else {
        camera.distance() * 0.6
    };
    let buildings = world.buildings_flat();
    let a = listen(x, z, &buildings, wet, height, night, rain);
    sound.ambience = a;
    let battle = world.battle_active();
    let fires = world
        .building_health()
        .chunks_exact(3)
        .filter(|b| b[2] > 0.0)
        .count() as f32;
    let level = sound.level();
    let target = (fires * 0.025).min(0.14);
    sound.fire_level += (target - sound.fire_level) * (dt * 2.0).min(1.0);
    let day = (1.0 - a.night) * (1.0 - a.rain * 0.8);
    let calm = if battle { 0.3 } else { 1.0 };
    for (bed, mut sink) in &mut beds {
        let goal = match bed.0 {
            Bed::Wind => 0.045 + 0.09 * a.height,
            Bed::Water => 0.11 * a.water,
            Bed::Rain => 0.16 * a.rain,
            Bed::Hum => a.village * 0.065 * (0.35 + 0.65 * day) * calm,
            Bed::Fire => sound.fire_level,
        } * level
            * 2.5;
        let now = sink.volume().to_linear();
        sink.set_volume(Volume::Linear(now + (goal - now) * (dt * 2.0).min(1.0)));
    }
    if level == 0.0 || !session.is_running() {
        return;
    }
    if fires > 0.0 && sound.pick.next() < dt * 14.0 {
        sound.play(Sfx::Crackle);
    }
    // birds, and each sound that comes and goes on its own clock, more often the more there is of it
    let rates = [
        (Sfx::Voice, 2.2 * a.village * day * calm),
        (Sfx::Cart, 0.08 * a.village * day),
        (Sfx::Forge, 0.3 * a.forge * day),
        (Sfx::Timber, 0.35 * a.timber * day),
        (Sfx::Stone, 0.3 * a.stone * day),
        (Sfx::Cricket, 3.0 * a.night * a.country * (1.0 - a.height)),
        (Sfx::Owl, 0.03 * a.night * a.country),
        (Sfx::Gurgle, 3.0 * a.water),
        (Sfx::Drip, 9.0 * a.rain),
        (
            Sfx::Bird,
            if !battle && fires == 0.0 && day > 0.5 {
                (0.4 + 1.4 * a.country * day) / 8.5
            } else {
                0.0
            },
        ),
    ];
    for (i, (sfx, rate)) in rates.into_iter().enumerate() {
        sound.clocks[i] -= dt;
        if sound.clocks[i] > 0.0 {
            continue;
        }
        let jitter = 0.6 + sound.pick.next() * 0.8;
        sound.clocks[i] = jitter / rate.max(0.02);
        if rate > 0.02 {
            let kinds: &[u8] = match sfx {
                Sfx::Forge => &FORGE,
                Sfx::Timber => &TIMBER,
                Sfx::Stone => &STONE,
                _ => &[],
            };
            let source = close
                .active()
                .then(|| {
                    buildings
                        .chunks_exact(10)
                        .filter(|b| kinds.contains(&(b[0] as u8)) && b[6] == 0.0 && b[8] > 0.0)
                        .map(|b| Vec3::new(b[2] - origin.x, b[5] + 1.05, b[3] - origin.y))
                        .min_by(|a, b| {
                            a.distance_squared(centre)
                                .total_cmp(&b.distance_squared(centre))
                        })
                })
                .flatten();
            if let Some(position) = source {
                sound.play_at(sfx, position);
            } else {
                sound.play(sfx);
            }
        }
    }
    if battle && !sound.battle {
        // (a lord among the raiders has a horn of his own)
        let units = session.world().battle_units_flat();
        let led = units.chunks_exact(14).any(|unit| unit[10] > 0.0);
        sound.play(if led { Sfx::Warhorn } else { Sfx::Horn });
    }
    sound.battle = battle;
    sound.battle_clock -= dt;
    if battle && sound.battle_clock <= 0.0 {
        sound.battle_clock = 0.12 + sound.pick.next() * 0.35;
        sound.play(Sfx::Clash);
    }
}

fn play_queue(mut commands: Commands, sound: Option<ResMut<Sound>>) {
    let Some(mut sound) = sound else { return };
    let level = sound.level();
    let queue = std::mem::take(&mut sound.queue);
    let places = std::mem::take(&mut sound.place_queue);
    if level == 0.0 {
        return;
    }
    for (sfx, at) in queue {
        let pick = sound.pick.next();
        let Some(variants) = sound
            .effects
            .iter()
            .find(|(s, _)| *s == sfx)
            .map(|(_, v)| v)
        else {
            continue;
        };
        let handle =
            variants[((pick * variants.len() as f32) as usize).min(variants.len() - 1)].clone();
        let playback = PlaybackSettings::DESPAWN.with_volume(Volume::Linear(level * 2.0));
        if let Some(at) = at {
            commands.spawn((
                AudioPlayer(handle),
                playback.with_spatial(true),
                Transform::from_translation(at),
            ));
        } else {
            commands.spawn((AudioPlayer(handle), playback));
        }
    }
    for weight in places {
        let Some(handle) = sound.places.get(usize::from(weight - 1)).cloned() else {
            continue;
        };
        commands.spawn((
            AudioPlayer(handle),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(level * 2.0)),
        ));
    }
}

#[derive(Component)]
struct SoundNotice;

fn show_notice(
    mut commands: Commands,
    time: Res<Time>,
    sound: Option<ResMut<Sound>>,
    mut shown: Query<(Entity, &mut Text), With<SoundNotice>>,
) {
    let Some(mut sound) = sound else { return };
    let Some((text, left)) = sound.notice.as_mut() else {
        for (entity, _) in &shown {
            commands.entity(entity).despawn();
        }
        return;
    };
    *left -= time.delta_secs();
    let (text, expired) = (text.clone(), *left <= 0.0);
    if expired {
        sound.notice = None;
        return;
    }
    if let Ok((_, mut shown)) = shown.single_mut() {
        shown.0 = text;
    } else {
        commands.spawn((
            SoundNotice,
            Text::new(text),
            TextFont::from_font_size(15.0),
            TextColor(Color::WHITE),
            BackgroundColor(Color::srgba(0.1, 0.08, 0.06, 0.8)),
            ZIndex(5),
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(18.0),
                bottom: Val::Px(18.0),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                ..default()
            },
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hours_are_crossed_once_even_over_midnight() {
        assert!(crossed(0.24, 0.26, 0.25));
        assert!(!crossed(0.26, 0.28, 0.25));
        assert!(crossed(0.99, 0.01, 0.0));
        assert!(!crossed(0.49, 0.49, 0.5));
        assert!(crossed(0.499, 0.5, 0.5));
    }

    #[test]
    fn effects_are_audible_and_short() {
        for sfx in [
            Sfx::Click,
            Sfx::Coin,
            Sfx::Horn,
            Sfx::Bird,
            Sfx::Voice,
            Sfx::Place,
            Sfx::Bell,
            Sfx::Step,
            Sfx::StepSnow,
            Sfx::StepWet,
            Sfx::Hoof,
            Sfx::Whistle,
            Sfx::Snort,
        ] {
            let source = render(sfx, 2);
            let bytes = &source.bytes;
            assert_eq!(&bytes[..4], b"RIFF");
            let samples = (bytes.len() - 44) / 2;
            assert!(samples > 100, "{sfx:?} is silent");
            assert!(samples < RATE as usize * 3, "{sfx:?} is too long");
            let peak = bytes[44..]
                .chunks_exact(2)
                .map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs())
                .max()
                .unwrap();
            assert!(peak > 200, "{sfx:?} peak {peak}");
        }
    }

    #[test]
    fn beds_loop_without_a_click() {
        let source = bed(2.0, 3, &[(Filter::Low, 420.0, 0.7)], Some((0.5, 0.5)));
        let samples: Vec<i16> = source.bytes[44..]
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]))
            .collect();
        let step = |a: i16, b: i16| (i32::from(a) - i32::from(b)).abs();
        let largest = samples.windows(2).map(|w| step(w[0], w[1])).max().unwrap();
        let seam = step(samples[samples.len() - 1], samples[0]);
        assert!(seam <= largest * 2, "seam {seam} vs largest step {largest}");
    }

    #[test]
    fn listening_matches_the_browser() {
        // a working smithy right by the camera, at the ground, by day
        let buildings = [13.0, 0.0, 10.0, 10.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0];
        let a = listen(10.0, 10.0, &buildings, 0.0, 0.0, 0.0, 0.0);
        assert!((a.forge - 1.0).abs() < 1e-6);
        assert!((a.village - 1.0 / 9.0).abs() < 1e-6);
        let high = listen(10.0, 10.0, &buildings, 0.5, 400.0, 1.0, 0.0);
        assert_eq!(high.height, 1.0);
        assert!(high.forge < 0.2 && high.water < 0.2);
    }
}

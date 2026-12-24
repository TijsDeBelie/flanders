//! A generative score: lute, drone, flute and frame drum, made at start-up on a background thread (no audio files, no licences) and played
//! through Bevy's audio. Three moods follow the game: a calm modal day, a slow sparse night (or rain), and a drum-driven tension while a
//! battle is on. Music is not constant: a piece plays, then the village is quiet for a while, as a real place would be.
//!
//! Every piece is composed from a seed: phrases of four bars (A, A', B, A) walking a medieval mode, a bass line, a plucked-string
//! (Karplus-Strong) lute, a breathy flute and a hall reverb. The same seed always makes the same piece.

use std::{
    f32::consts::TAU,
    sync::{Arc, Mutex, mpsc},
};

use bevy::{
    audio::{AudioSink, AudioSinkPlayback, AudioSource, PlaybackSettings, Volume},
    prelude::*,
};

const RATE: u32 = 32_000;
/// How loud music is next to the effects: it should sit under them.
const MUSIC_GAIN: f32 = 0.55;
const FADE_SECONDS: f32 = 3.5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mood {
    Day,
    Night,
    Tension,
}

const MOODS: [Mood; 3] = [Mood::Day, Mood::Night, Mood::Tension];
const PIECES_PER_MOOD: u64 = 2;

struct Random(u64);

impl Random {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }

    fn below(&mut self, n: usize) -> usize {
        ((self.next() * n as f32) as usize).min(n.saturating_sub(1))
    }
}

const DORIAN: [i32; 7] = [0, 2, 3, 5, 7, 9, 10];
const AEOLIAN: [i32; 7] = [0, 2, 3, 5, 7, 8, 10];
const PHRYGIAN: [i32; 7] = [0, 1, 3, 5, 7, 8, 10];

fn hz(midi: f32) -> f32 {
    440.0 * 2f32.powf((midi - 69.0) / 12.0)
}

/// The note `degree` steps from the root in a scale (negative steps go down an octave at a time).
fn scale_note(root: f32, scale: &[i32; 7], degree: i32) -> f32 {
    let octave = degree.div_euclid(7);
    let step = degree.rem_euclid(7) as usize;
    root + octave as f32 * 12.0 + scale[step] as f32
}

struct Mix {
    samples: Vec<f32>,
    random: Random,
}

impl Mix {
    fn new(seconds: f32, seed: u64) -> Self {
        Self {
            samples: vec![0.0; (seconds * RATE as f32) as usize],
            random: Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
        }
    }

    /// A plucked string (Karplus-Strong with a fractional delay): `bright` 0..1 is how much high end the pluck keeps.
    fn pluck(&mut self, freq: f32, when: f32, seconds: f32, gain: f32, bright: f32) {
        let start = (when * RATE as f32) as usize;
        let n = (seconds * RATE as f32) as usize;
        let loop_gain = 0.55 + 0.45 * bright;
        // the in-loop low-pass delays the string a little: shorten the loop to stay in tune
        let delay = (RATE as f32 / freq - (1.0 - loop_gain) / loop_gain).max(4.0);
        let whole = delay.floor() as usize;
        let fraction = delay - whole as f32;
        let mut history = vec![0.0f32; n + whole + 2];
        let mut previous = 0.0;
        for sample in history.iter_mut().take(whole + 2) {
            let white = self.random.next() * 2.0 - 1.0;
            previous = previous * (1.0 - bright * 0.8) + white * bright.max(0.25);
            *sample = previous;
        }
        let damping = 0.9965f32.powf(440.0 / freq.max(110.0));
        let mut low = 0.0f32;
        for i in whole + 2..history.len() {
            let tap = history[i - whole] * (1.0 - fraction) + history[i - whole - 1] * fraction;
            low = loop_gain * tap + (1.0 - loop_gain) * low;
            history[i] = low * damping;
        }
        let attack = (0.002 * RATE as f32) as usize;
        for (k, value) in history[whole + 2..].iter().enumerate() {
            let fade_in = (k as f32 / attack as f32).min(1.0);
            let fade_out = ((n - k) as f32 / (0.05 * RATE as f32)).min(1.0);
            if let Some(out) = self.samples.get_mut(start + k) {
                *out += value * gain * fade_in * fade_out;
            }
        }
    }

    /// A breathy flute note with a slow vibrato and a soft attack.
    fn flute(&mut self, freq: f32, when: f32, seconds: f32, gain: f32) {
        let start = (when * RATE as f32) as usize;
        let n = (seconds * RATE as f32) as usize;
        let mut phase = 0.0f32;
        let mut breath = 0.0f32;
        for i in 0..n {
            let t = i as f32 / RATE as f32;
            let vibrato = 1.0 + 0.004 * (TAU * 5.2 * t).sin() * (t / 0.6).min(1.0);
            phase = (phase + freq * vibrato / RATE as f32).fract();
            let tone = (TAU * phase).sin() + 0.18 * (TAU * 2.0 * phase).sin() + 0.06 * (TAU * 3.0 * phase).sin();
            breath = breath * 0.9 + (self.random.next() * 2.0 - 1.0) * 0.1;
            let envelope = (t / 0.12).min(1.0) * ((seconds - t) / 0.35).clamp(0.0, 1.0);
            if let Some(out) = self.samples.get_mut(start + i) {
                *out += (tone * 0.5 + breath * 0.35) * gain * envelope;
            }
        }
    }

    /// A drone: a few sines in tune, swelling slowly.
    fn drone(&mut self, midi: f32, gain: f32, swell_seconds: f32) {
        let tones = [(1.0, 1.0), (2.0, 0.35), (3.0, 0.12), (1.004, 0.6)];
        for (ratio, level) in tones {
            let mut phase = 0.0f32;
            let freq = hz(midi) * ratio;
            let total = self.samples.len();
            for i in 0..total {
                phase = (phase + freq / RATE as f32).fract();
                let t = i as f32 / RATE as f32;
                let swell = 0.7 + 0.3 * (TAU * t / swell_seconds).sin();
                let edge = ((i as f32 / RATE as f32) / 2.0).min(1.0) * (((total - i) as f32 / RATE as f32) / 2.0).min(1.0);
                self.samples[i] += (TAU * phase).sin() * level * gain * swell * edge;
            }
        }
    }

    /// A frame drum: a pitched thump with a slap of noise.
    fn drum(&mut self, when: f32, gain: f32, deep: bool) {
        let start = (when * RATE as f32) as usize;
        let n = (0.45 * RATE as f32) as usize;
        let base = if deep { 62.0 } else { 110.0 };
        let mut phase = 0.0f32;
        let mut low = 0.0f32;
        for i in 0..n {
            let t = i as f32 / RATE as f32;
            let freq = base * (1.0 + 1.6 * (-t * 38.0).exp());
            phase = (phase + freq / RATE as f32).fract();
            let body = (TAU * phase).sin() * (-t * 9.0).exp();
            low = low * 0.55 + (self.random.next() * 2.0 - 1.0) * 0.45;
            let slap = low * (-t * 70.0).exp() * 0.6;
            if let Some(out) = self.samples.get_mut(start + i) {
                *out += (body + slap) * gain;
            }
        }
    }

    /// A hall: four combs and two all-passes (Schroeder), mixed in under the dry sound.
    fn reverb(&mut self, wet: f32, size: f32) {
        let delays = [1557.0, 1617.0, 1491.0, 1422.0].map(|d| (d * size * RATE as f32 / 44_100.0) as usize);
        let mut combs: Vec<(Vec<f32>, usize)> = delays.iter().map(|&d| (vec![0.0; d.max(2)], 0)).collect();
        let mut passes: Vec<(Vec<f32>, usize)> = [225.0f32, 556.0]
            .iter()
            .map(|d| (vec![0.0; ((d * RATE as f32 / 44_100.0) as usize).max(2)], 0))
            .collect();
        for sample in &mut self.samples {
            let dry = *sample;
            let mut sum = 0.0;
            for (buffer, index) in &mut combs {
                let out = buffer[*index];
                buffer[*index] = dry + out * 0.82;
                *index = (*index + 1) % buffer.len();
                sum += out;
            }
            let mut value = sum * 0.25;
            for (buffer, index) in &mut passes {
                let out = buffer[*index];
                buffer[*index] = value + out * 0.5;
                value = out - value * 0.5;
                *index = (*index + 1) % buffer.len();
            }
            *sample = dry + value * wet;
        }
    }

    fn finish(mut self, peak: f32) -> Vec<f32> {
        let tail = (1.5 * RATE as f32) as usize;
        for i in 0..tail.min(self.samples.len()) {
            let k = self.samples.len() - 1 - i;
            self.samples[k] *= i as f32 / tail as f32;
        }
        let top = self.samples.iter().fold(0.0f32, |m, v| m.max(v.abs())).max(1e-4);
        self.samples.iter().map(|v| v / top * peak).collect()
    }
}

/// Rhythms for one bar, in beats (a bar is four beats): each is a list of note lengths adding up to four.
const RHYTHMS: [&[f32]; 6] = [
    &[1.0, 1.0, 1.0, 1.0],
    &[1.5, 0.5, 1.0, 1.0],
    &[0.5, 0.5, 1.0, 1.0, 1.0],
    &[2.0, 1.0, 1.0],
    &[1.0, 1.0, 2.0],
    &[0.5, 0.5, 0.5, 0.5, 1.0, 1.0],
];

struct Phrase {
    /// Per bar: (note degree, length in beats, rest?).
    bars: Vec<Vec<(i32, f32, bool)>>,
}

fn compose_phrase(random: &mut Random, start: i32, sparse: f32, bars: usize) -> Phrase {
    let mut degree = start;
    let mut out = Vec::new();
    for bar in 0..bars {
        let last = bar + 1 == bars;
        let rhythm = if last { RHYTHMS[3] } else { RHYTHMS[random.below(RHYTHMS.len())] };
        let mut notes = Vec::new();
        for (index, &length) in rhythm.iter().enumerate() {
            let step = match random.below(7) {
                0 | 1 => -1,
                2 | 3 => 1,
                4 => -2,
                5 => 2,
                _ => 0,
            };
            degree = (degree + step).clamp(-2, 8);
            // pull back towards the middle of the range, so the line does not wander off
            if degree > 6 {
                degree -= 1;
            }
            let ends = last && index + 1 == rhythm.len();
            let note = if ends { [0, 4][random.below(2)] } else { degree };
            let rest = !ends && random.next() < sparse;
            notes.push((note, length, rest));
        }
        out.push(notes);
    }
    Phrase { bars: out }
}

/// One piece: its mood and seed decide everything.
fn compose(mood: Mood, seed: u64) -> Vec<f32> {
    let mut random = Random(seed.wrapping_mul(0xD1B5_4A32_D192_ED03) | 1);
    let (scale, root, bpm, sparse, bars_total): (&[i32; 7], f32, f32, f32, usize) = match mood {
        Mood::Day => (&DORIAN, if seed % 2 == 0 { 50.0 } else { 55.0 }, 78.0 + random.next() * 10.0, 0.08, 16),
        Mood::Night => (&AEOLIAN, if seed % 2 == 0 { 45.0 } else { 52.0 }, 52.0 + random.next() * 6.0, 0.4, 12),
        Mood::Tension => (&PHRYGIAN, 38.0, 104.0 + random.next() * 10.0, 0.0, 16),
    };
    let beat = 60.0 / bpm;
    let bar = beat * 4.0;
    let seconds = bar * bars_total as f32 + 3.0;
    let mut mix = Mix::new(seconds, seed ^ mood as u64);

    // four-bar phrases: A, A with a new ending, B, A
    let a = compose_phrase(&mut random, 2, sparse, 4);
    let mut a2 = compose_phrase(&mut random, 2, sparse, 4);
    a2.bars[..3].clone_from_slice(&a.bars[..3]);
    let b = compose_phrase(&mut random, 4, sparse, 4);
    let sequence = [&a, &a2, &b, &a];
    let melody_root = root + 24.0;
    let phrases = bars_total / 4;
    for p in 0..phrases {
        let phrase = sequence[p % 4];
        for (b_index, bar_notes) in phrase.bars.iter().enumerate() {
            let bar_start = (p * 4 + b_index) as f32 * bar;
            let mut at = 0.0;
            for &(degree, length, rest) in bar_notes {
                if !rest {
                    let note = scale_note(melody_root, scale, degree);
                    let ring = (length * beat * 2.2).clamp(0.8, 3.2);
                    match mood {
                        Mood::Tension => mix.pluck(hz(note - 12.0), bar_start + at * beat, ring, 0.22, 0.85),
                        _ => mix.pluck(hz(note), bar_start + at * beat, ring, 0.3, 0.6 + random.next() * 0.2),
                    }
                }
                at += length;
            }
            // bass: the root or the seventh below it, with the fifth halfway through the bar
            let bass_degrees = [0, -1, 0, -3];
            let bass = scale_note(root, scale, bass_degrees[(p * 4 + b_index) % 4]);
            match mood {
                Mood::Day => {
                    mix.pluck(hz(bass), bar_start, bar * 0.9, 0.34, 0.45);
                    mix.pluck(hz(bass + 7.0), bar_start + beat * 2.0, bar * 0.5, 0.16, 0.5);
                    // a quiet arpeggio of the chord over the top
                    for (k, offset) in [0, 7, 12, 7].into_iter().enumerate() {
                        mix.pluck(hz(bass + 12.0 + offset as f32), bar_start + beat * (0.5 + k as f32), 1.2, 0.08, 0.5);
                    }
                }
                Mood::Night => {
                    if b_index % 2 == 0 {
                        mix.pluck(hz(bass), bar_start, bar * 1.4, 0.3, 0.35);
                    }
                }
                Mood::Tension => {
                    for k in 0..8 {
                        let accent = if k % 4 == 0 { 0.26 } else { 0.12 };
                        mix.pluck(hz(bass + if k % 2 == 1 { 12.0 } else { 0.0 }), bar_start + beat * 0.5 * k as f32, 0.5, accent, 0.9);
                    }
                }
            }
            if mood == Mood::Tension {
                let kick = [0.0, 2.0, 3.0, 3.5];
                for (k, t) in kick.into_iter().enumerate() {
                    mix.drum(bar_start + t * beat, if k == 0 { 0.9 } else { 0.6 }, true);
                }
                for t in [1.0, 2.5] {
                    mix.drum(bar_start + t * beat, 0.35, false);
                }
            }
        }
        // a held flute note over the start of each phrase, a fifth above the drone
        if mood != Mood::Tension {
            let note = scale_note(root + 12.0, scale, if p % 2 == 0 { 4 } else { 2 });
            mix.flute(hz(note), p as f32 * 4.0 * bar + beat, bar * 2.2, if mood == Mood::Night { 0.16 } else { 0.2 });
        }
    }
    match mood {
        Mood::Day => mix.drone(root - 12.0, 0.07, 9.0),
        Mood::Night => mix.drone(root - 12.0, 0.09, 14.0),
        Mood::Tension => mix.drone(root - 24.0, 0.13, 5.0),
    }
    mix.reverb(
        match mood {
            Mood::Day => 0.35,
            Mood::Night => 0.55,
            Mood::Tension => 0.22,
        },
        if mood == Mood::Night { 1.5 } else { 1.0 },
    );
    mix.finish(0.8)
}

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
    AudioSource { bytes: Arc::from(bytes) }
}

/// What the music system needs to know about the game, once a frame.
pub(crate) struct Listening {
    pub level: f32,
    pub night: f32,
    pub rain: f32,
    pub battle: bool,
}

/// The mood for the state of the game, with a little hysteresis so it does not flicker at dusk.
fn mood_for(listening: &Listening, current: Option<Mood>) -> Mood {
    if listening.battle {
        return Mood::Tension;
    }
    let dark = listening.night.max(listening.rain);
    let threshold = if current == Some(Mood::Night) { 0.4 } else { 0.6 };
    if dark > threshold { Mood::Night } else { Mood::Day }
}

#[derive(Component)]
struct Piece {
    mood: Mood,
    gain: f32,
    leaving: bool,
}

#[derive(Resource)]
struct Library {
    pieces: Vec<(Mood, Handle<AudioSource>)>,
    receiver: Mutex<mpsc::Receiver<(Mood, AudioSource)>>,
    /// Seconds of quiet before the next piece.
    quiet: f32,
    /// Seconds the wanted mood has differed from the playing one.
    disagreement: f32,
    random: Random,
    last: Option<Mood>,
}

pub struct MusicPlugin;

impl Plugin for MusicPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, start).add_systems(Update, play);
    }
}

fn start(mut commands: Commands) {
    let (sender, receiver) = mpsc::channel();
    // Compose on a thread of its own: the game does not wait for its music.
    std::thread::spawn(move || {
        for index in 0..PIECES_PER_MOOD {
            for mood in MOODS {
                let samples = compose(mood, index + 1);
                if sender.send((mood, wav(&samples))).is_err() {
                    return;
                }
            }
        }
    });
    commands.insert_resource(Library {
        pieces: Vec::new(),
        receiver: Mutex::new(receiver),
        quiet: 12.0,
        disagreement: 0.0,
        random: Random(0xC0FF_EE15_600D),
        last: None,
    });
}

fn play(
    time: Res<Time>,
    mut commands: Commands,
    mut sources: ResMut<Assets<AudioSource>>,
    library: Option<ResMut<Library>>,
    sound: Option<Res<crate::audio::Sound>>,
    session: Option<NonSend<crate::session::Session>>,
    opening: Res<crate::opening::Opening>,
    mut pieces: Query<(Entity, &mut Piece, Option<&mut AudioSink>)>,
) {
    let (Some(mut library), Some(sound)) = (library, sound) else { return };
    let dt = time.delta_secs().min(0.25);
    let arrived: Vec<_> = library.receiver.lock().map(|r| r.try_iter().collect()).unwrap_or_default();
    for (mood, source) in arrived {
        library.pieces.push((mood, sources.add(source)));
    }
    let listening = sound.listening();
    let playing = pieces.iter().find(|(_, piece, _)| !piece.leaving).map(|(_, piece, _)| piece.mood);
    let wanted = if session.is_some() { mood_for(&listening, playing.or(library.last)) } else { Mood::Day };
    let title = opening.covers();
    if title {
        // the first piece starts as soon as it is composed
        library.quiet = library.quiet.min(0.0);
    }
    if session.is_none() && !title {
        // no game: no music, only what is already playing fades out
        for (_, mut piece, _) in &mut pieces {
            piece.leaving = true;
        }
    }
    if let Some(playing) = playing {
        library.disagreement = if playing == wanted { 0.0 } else { library.disagreement + dt };
        // a battle cuts in at once; a change of light waits a few seconds
        let wait = if wanted == Mood::Tension { 0.0 } else { 4.0 };
        if library.disagreement > wait {
            for (_, mut piece, _) in &mut pieces {
                piece.leaving = true;
            }
            library.quiet = if wanted == Mood::Tension { 0.0 } else { 6.0 };
        }
    }
    let mut any = false;
    for (entity, mut piece, sink) in &mut pieces {
        let step = dt / FADE_SECONDS;
        piece.gain = if piece.leaving { (piece.gain - step).max(0.0) } else { (piece.gain + step).min(1.0) };
        let finished = sink.as_ref().is_some_and(|sink| sink.empty());
        if (piece.leaving && piece.gain <= 0.0) || finished {
            commands.entity(entity).despawn();
            if finished && !piece.leaving {
                library.quiet = 18.0 + library.random.next() * 40.0;
            }
            continue;
        }
        any = true;
        if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(listening.level * piece.gain * MUSIC_GAIN));
        }
    }
    if any || (session.is_none() && !title) {
        return;
    }
    library.quiet -= dt;
    if library.quiet > 0.0 {
        return;
    }
    let candidates: Vec<_> = library.pieces.iter().filter(|(mood, _)| *mood == wanted).map(|(_, handle)| handle.clone()).collect();
    if candidates.is_empty() {
        return;
    }
    let pick = library.random.below(candidates.len());
    library.last = Some(wanted);
    commands.spawn((
        Piece { mood: wanted, gain: 0.0, leaving: false },
        AudioPlayer(candidates[pick].clone()),
        PlaybackSettings::ONCE.with_volume(Volume::Linear(0.0)),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mood_makes_a_quiet_finite_piece_deterministically() {
        for mood in MOODS {
            let a = compose(mood, 1);
            let b = compose(mood, 1);
            assert_eq!(a, b, "{mood:?} is not deterministic");
            assert!(a.len() > RATE as usize * 20, "{mood:?} is too short");
            let peak = a.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!((0.5..=0.81).contains(&peak), "{mood:?} peak {peak}");
            assert!(a.iter().all(|v| v.is_finite()));
            // it ends in silence, so a loop-less piece never clicks off
            assert!(a[a.len() - 1].abs() < 1e-3);
        }
    }

    /// Writes every piece as a WAV file to the folder in FLANDERS_DUMP_MUSIC, to listen to: `cargo test dump_pieces -- --ignored`.
    #[test]
    #[ignore]
    fn dump_pieces() {
        let Some(folder) = std::env::var_os("FLANDERS_DUMP_MUSIC") else { return };
        for mood in MOODS {
            for seed in 1..=PIECES_PER_MOOD {
                let bytes = wav(&compose(mood, seed)).bytes;
                std::fs::write(std::path::Path::new(&folder).join(format!("{mood:?}-{seed}.wav")), &*bytes).unwrap();
            }
        }
    }

    #[test]
    fn pieces_differ_by_seed_and_mood() {
        assert_ne!(compose(Mood::Day, 1), compose(Mood::Day, 2));
        assert_ne!(compose(Mood::Day, 1).len(), compose(Mood::Night, 1).len());
    }

    #[test]
    fn plucked_strings_are_in_tune() {
        let mut mix = Mix::new(1.0, 7);
        mix.pluck(220.0, 0.0, 0.9, 1.0, 0.8);
        // the strongest autocorrelation over the steady part, searched between 110 and 880 Hz
        let part = &mix.samples[(0.2 * RATE as f32) as usize..(0.7 * RATE as f32) as usize];
        let best = (RATE as usize / 880..RATE as usize / 110)
            .max_by(|&a, &b| {
                let corr = |lag: usize| part.iter().zip(&part[lag..]).map(|(x, y)| x * y).sum::<f32>();
                corr(a).total_cmp(&corr(b))
            })
            .unwrap();
        let measured = RATE as f32 / best as f32;
        assert!((measured - 220.0).abs() < 6.0, "measured {measured} Hz");
    }

    #[test]
    fn the_mood_follows_the_game_with_hysteresis() {
        let state = |night, rain, battle| Listening { level: 1.0, night, rain, battle };
        assert_eq!(mood_for(&state(0.0, 0.0, false), None), Mood::Day);
        assert_eq!(mood_for(&state(0.9, 0.0, false), None), Mood::Night);
        assert_eq!(mood_for(&state(0.5, 0.0, false), Some(Mood::Day)), Mood::Day);
        assert_eq!(mood_for(&state(0.5, 0.0, false), Some(Mood::Night)), Mood::Night);
        assert_eq!(mood_for(&state(0.0, 0.0, true), Some(Mood::Day)), Mood::Tension);
    }
}

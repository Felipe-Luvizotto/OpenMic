//! What a studio does to a voice after the microphone: takes the rumble out,
//! evens the tone, tames the "s", and keeps it at one comfortable loudness.
//!
//! Every phone colours a voice its own way, most of them dull, so the tone is
//! not a fixed recipe: it is measured while the person talks and brought
//! towards that of an average voice recorded well.

use crate::protocol::SAMPLE_RATE;
use std::collections::VecDeque;
use std::f32::consts::{FRAC_1_SQRT_2, PI};

const RATE: f32 = SAMPLE_RATE as f32;
/// Everything but the sound itself changes this often: 10 ms.
const BLOCK: usize = 480;
const BLOCK_SECONDS: f32 = BLOCK as f32 / RATE;

/// Centres of the octaves that are measured and corrected.
const OCTAVES: [f32; 7] = [125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0];
/// How loud each is in speech, in dB (Byrne and others, 1994, for twelve
/// languages), with the last three raised for the closeness people expect of a
/// studio.
const WANTED: [f32; 7] = [-4.4, -1.7, 0.0, -6.8, -10.7, -12.4, -14.3];
/// More would bring up what isn't there, or flatten what makes a voice its own.
const MOST_TONE: f32 = 8.0;
const TONE_SHARE: f32 = 0.75;

/// Loudness of the speech that comes out, before the peaks are held.
const SPEECH_LEVEL: f32 = -18.0;
const MOST_LIFT: f32 = 24.0;
const MOST_CUT: f32 = -12.0;

const CEILING: f32 = 0.85; // -1.4 dB
/// The limiter sees this far ahead: 2 ms.
const AHEAD: usize = 96;

fn to_db(power: f32) -> f32 {
    10.0 * (power + 1e-12).log10()
}

fn from_db(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// How much of the way to go in one step, to be mostly there in `seconds`.
fn pace(seconds: f32, step: f32) -> f32 {
    1.0 - (-step / seconds).exp()
}

/// A second-order filter, by Robert Bristow-Johnson's recipes.
#[derive(Clone, Default)]
struct Filter {
    b: [f32; 3],
    a: [f32; 2],
    z: [f32; 2],
}

impl Filter {
    fn set(&mut self, b: [f32; 3], a: [f32; 3]) {
        self.b = b.map(|b| b / a[0]);
        self.a = [a[1] / a[0], a[2] / a[0]];
    }

    fn high_pass(hz: f32) -> Self {
        let (sin, cos) = (2.0 * PI * hz / RATE).sin_cos();
        let alpha = sin * FRAC_1_SQRT_2;
        let mut filter = Self::default();
        let side = (1.0 + cos) / 2.0;
        filter.set([side, -(1.0 + cos), side], [1.0 + alpha, -2.0 * cos, 1.0 - alpha]);
        filter
    }

    /// Only what is around `hz`, one octave of it.
    fn octave(hz: f32) -> Self {
        let (sin, cos) = (2.0 * PI * hz / RATE).sin_cos();
        let alpha = sin / (2.0 * std::f32::consts::SQRT_2);
        let mut filter = Self::default();
        filter.set([alpha, 0.0, -alpha], [1.0 + alpha, -2.0 * cos, 1.0 - alpha]);
        filter
    }

    fn make_bell(&mut self, hz: f32, db: f32) {
        let (sin, cos) = (2.0 * PI * hz / RATE).sin_cos();
        let (alpha, a) = (sin / 2.0, 10f32.powf(db / 40.0));
        self.set([1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a], [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a]);
    }

    /// Everything above `hz`.
    fn make_high_shelf(&mut self, hz: f32, db: f32) {
        let (sin, cos) = (2.0 * PI * hz / RATE).sin_cos();
        let a = 10f32.powf(db / 40.0);
        let slope = 2.0 * a.sqrt() * sin * FRAC_1_SQRT_2;
        let (up, down) = (a + 1.0, a - 1.0);
        self.set(
            [a * (up + down * cos + slope), -2.0 * a * (down + up * cos), a * (up + down * cos - slope)],
            [up - down * cos + slope, 2.0 * (down - up * cos), up - down * cos - slope],
        );
    }

    /// After a sound, what is left gets smaller and smaller without ever
    /// being nothing, and processors are very slow with such numbers.
    fn settle(&mut self) {
        for z in &mut self.z {
            if z.abs() < 1e-15 {
                *z = 0.0;
            }
        }
    }

    fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.z[0];
        self.z[0] = self.b[1] * x - self.a[0] * y + self.z[1];
        self.z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

/// Tells speech from pauses by loudness: what is within reach of the loudest
/// of late.
#[derive(Default)]
struct Speech {
    loudest: f32,
}

impl Speech {
    fn hears(&mut self, level: f32) -> bool {
        if self.loudest == 0.0 || level > self.loudest {
            self.loudest = level;
        } else {
            self.loudest = (self.loudest - 1.5 * BLOCK_SECONDS).max(-50.0);
        }
        level > (self.loudest - 22.0).max(-55.0)
    }
}

struct Tone {
    /// Twice over: once would let the strong low part of a voice pass for its
    /// weak high part.
    ears: [[Filter; 2]; OCTAVES.len()],
    heard: [f32; OCTAVES.len()],
    /// Seconds of speech behind `heard`.
    known: f32,
    hands: [Filter; OCTAVES.len()],
    gains: [f32; OCTAVES.len()],
}

impl Tone {
    fn new() -> Self {
        let mut tone = Self {
            ears: OCTAVES.map(|hz| [Filter::octave(hz), Filter::octave(hz)]),
            heard: [0.0; OCTAVES.len()],
            known: 0.0,
            hands: Default::default(),
            gains: [0.0; OCTAVES.len()],
        };
        tone.shape();
        tone
    }

    fn shape(&mut self) {
        let last = OCTAVES.len() - 1;
        for (i, (hand, gain)) in self.hands.iter_mut().zip(self.gains).enumerate() {
            if i == last {
                hand.make_high_shelf(5700.0, gain);
            } else {
                hand.make_bell(OCTAVES[i], gain);
            }
        }
    }

    fn process(&mut self, block: &mut [f32], speech: bool) {
        let mut power = [0f32; OCTAVES.len()];
        for sample in block.iter_mut() {
            for (ear, power) in self.ears.iter_mut().zip(&mut power) {
                *power += ear.iter_mut().fold(*sample, |x, filter| filter.run(x)).powi(2);
            }
            for hand in &mut self.hands {
                *sample = hand.run(*sample);
            }
        }
        self.ears.iter_mut().flatten().chain(&mut self.hands).for_each(Filter::settle);
        if !speech {
            return;
        }
        // An average that starts at once and settles over 12 s.
        self.known = (self.known + BLOCK_SECONDS).min(12.0);
        let share = BLOCK_SECONDS / self.known;
        for (heard, power) in self.heard.iter_mut().zip(power) {
            *heard += (power / block.len() as f32 - *heard) * share;
        }
        if self.known < 0.5 {
            return;
        }
        let away: [f32; OCTAVES.len()] = std::array::from_fn(|i| WANTED[i] - to_db(self.heard[i]));
        // By the middle of them: one odd octave must not drag the rest along.
        let mut sorted = away;
        sorted.sort_by(f32::total_cmp);
        let usual = sorted[OCTAVES.len() / 2];
        let step = 2.0 * BLOCK_SECONDS; // dB: 2 a second, too slow to notice
        for (gain, away) in self.gains.iter_mut().zip(away) {
            let wanted = ((away - usual) * TONE_SHARE).clamp(-MOST_TONE, MOST_TONE);
            *gain += (wanted - *gain).clamp(-step, step);
        }
        self.shape();
    }
}

/// Turns down the high part of the sound for as long as it is an "s".
struct DeEsser {
    high: Filter,
    low: Filter,
    hiss: f32,
    body: f32,
}

impl DeEsser {
    fn new() -> Self {
        Self { high: Filter::high_pass(5000.0), low: Filter::high_pass(200.0), hiss: 0.0, body: 0.0 }
    }

    fn process(&mut self, block: &mut [f32]) {
        let (fast, slow) = (pace(0.002, 1.0 / RATE), pace(0.03, 1.0 / RATE));
        for sample in block {
            let high = self.high.run(*sample);
            let all = self.low.run(*sample);
            for (value, power) in [(&mut self.hiss, high * high), (&mut self.body, all * all)] {
                *value += (power - *value) * if power > *value { fast } else { slow };
            }
            // In vowels it is far below the rest; in an "s" it is all there is.
            let share = self.hiss / (self.body + 1e-9);
            let loud = self.hiss > 1e-6;
            let keep = if loud && share > 0.35 { (0.35 / share).powf(0.6).max(0.45) } else { 1.0 };
            *sample -= high * (1.0 - keep);
        }
        self.high.settle();
        self.low.settle();
        self.hiss = self.hiss.max(1e-20);
        self.body = self.body.max(1e-20);
    }
}

/// Holds the loudness: slowly for sentences, fast for syllables.
struct Loudness {
    level: f32,
    lift: f32,
    known: bool,
    peak: f32,
    gain: f32,
}

/// Samples that share one decision of the compressor: a third of a ms.
const STRIDE: usize = 16;

impl Loudness {
    const THRESHOLD: f32 = -18.0;
    const KNEE: f32 = 10.0;
    const RATIO: f32 = 3.0;
    const MAKEUP: f32 = 4.0;

    fn process(&mut self, block: &mut [f32], level: f32, speech: bool) {
        if speech {
            if self.known {
                self.level += (level - self.level) * pace(1.5, BLOCK_SECONDS);
            } else {
                self.level = level;
                self.known = true;
            }
        }
        self.peak = self.peak.max(1e-20);
        let before = self.lift;
        if self.known && speech {
            let wanted = (SPEECH_LEVEL - self.level).clamp(MOST_CUT, MOST_LIFT);
            self.lift += (wanted - self.lift).clamp(-12.0 * BLOCK_SECONDS, 8.0 * BLOCK_SECONDS);
        }
        let (from, to) = (from_db(before), from_db(self.lift));
        let (attack, release) = (pace(0.006, 1.0 / RATE), pace(0.12, 1.0 / RATE));
        let count = block.len() as f32;
        for (i, few) in block.chunks_mut(STRIDE).enumerate() {
            let lift = from + (to - from) * (i * STRIDE) as f32 / count;
            for sample in few.iter() {
                let power = (*sample * lift).powi(2) * 2.0; // of a wave with that peak
                self.peak += (power - self.peak) * if power > self.peak { attack } else { release };
            }
            let over = to_db(self.peak) - Self::THRESHOLD;
            let squeezed = if over <= -Self::KNEE / 2.0 {
                0.0
            } else if over < Self::KNEE / 2.0 {
                (over + Self::KNEE / 2.0).powi(2) / (2.0 * Self::KNEE)
            } else {
                over
            };
            let gain = lift * from_db(Self::MAKEUP - squeezed * (1.0 - 1.0 / Self::RATIO));
            let step = (gain - self.gain) / few.len() as f32;
            for sample in few {
                self.gain += step;
                *sample *= self.gain;
            }
        }
    }
}

/// Turns down before a peak arrives, so nothing is ever cut.
struct Limiter {
    coming: VecDeque<f32>,
    /// What each of those needs, and what is really done, smoothed.
    needed: VecDeque<f32>,
    done: VecDeque<f32>,
    gain: f32,
    sum: f32,
    /// Samples since the last that needed anything.
    calm: usize,
}

impl Limiter {
    fn new() -> Self {
        let ones = VecDeque::from(vec![1.0; AHEAD]);
        Self { coming: VecDeque::from(vec![0.0; AHEAD]), needed: ones.clone(), done: ones, gain: 1.0, sum: 0.0, calm: AHEAD }
    }

    fn process(&mut self, block: &mut [f32]) {
        let release = pace(0.06, 1.0 / RATE);
        self.sum = self.done.iter().sum(); // or rounding would pile up
        for sample in block {
            self.coming.push_back(*sample);
            self.needed.push_back(CEILING / sample.abs().max(CEILING));
            self.needed.pop_front();
            // Only worth looking for while something in there needs it.
            self.calm = if self.needed[AHEAD - 1] < 1.0 { 0 } else { self.calm + 1 };
            let lowest = if self.calm >= AHEAD { 1.0 } else { self.needed.iter().copied().fold(1.0, f32::min) };
            self.gain = lowest.min(self.gain + (1.0 - self.gain) * release);
            // The average reaches the lowest just as the peak comes out.
            self.done.push_back(self.gain);
            self.sum += self.gain - self.done.pop_front().unwrap_or(1.0);
            let gain = (self.sum / AHEAD as f32).min(1.0);
            let out = self.coming.pop_front().unwrap_or(0.0);
            *sample = (out * gain).clamp(-CEILING, CEILING);
        }
    }
}

pub struct Studio {
    rumble: Filter,
    speech: Speech,
    tone: Tone,
    de_esser: DeEsser,
    loudness: Loudness,
    limiter: Limiter,
    volume: f32,
}

impl Default for Studio {
    fn default() -> Self {
        Self {
            rumble: Filter::high_pass(75.0),
            speech: Speech::default(),
            tone: Tone::new(),
            de_esser: DeEsser::new(),
            loudness: Loudness { level: SPEECH_LEVEL, lift: 0.0, known: false, peak: 0.0, gain: 1.0 },
            limiter: Limiter::new(),
            volume: 1.0,
        }
    }
}

impl Studio {
    /// `volume` is what the phone multiplied the voice by: taken out first and
    /// put back last, or evening the loudness would undo it.
    pub fn process(&mut self, pcm: &mut [i16], volume: f32) {
        let mut block = [0f32; BLOCK];
        for piece in pcm.chunks_mut(BLOCK) {
            let block = &mut block[..piece.len()];
            for (value, sample) in block.iter_mut().zip(piece.iter()) {
                *value = self.rumble.run(f32::from(*sample) / 32768.0 / volume);
            }
            self.rumble.settle();
            let power = |block: &[f32]| to_db(block.iter().map(|x| x * x).sum::<f32>() / block.len() as f32);
            let speech = self.speech.hears(power(block));
            self.tone.process(block, speech);
            self.de_esser.process(block);
            let level = power(block);
            self.loudness.process(block, level, speech);
            // Over the block, as a jump would click.
            let step = (volume - self.volume) / block.len() as f32;
            for value in block.iter_mut() {
                self.volume += step;
                *value *= self.volume;
            }
            self.limiter.process(block);
            for (sample, value) in piece.iter_mut().zip(block.iter()) {
                *sample = (value * 32767.0) as i16;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Something like speech: a buzz with the given tilt, in dB an octave,
    /// coming in syllables with pauses between the words.
    fn voice(seconds: usize, peak: f32, tilt: f32) -> Vec<i16> {
        let wave = |n: usize| {
            let t = n as f32 / RATE;
            let syllable = (2.0 * PI * 4.0 * t).sin().max(0.0) * if t % 2.0 < 1.6 { 1.0 } else { 0.0 };
            let buzz: f32 = (1..80)
                .map(|k| {
                    let hz = 150.0 * k as f32;
                    from_db(tilt * (hz / 500.0).max(1.0).log2()) * (2.0 * PI * hz * t + (k * k) as f32).sin()
                })
                .sum();
            buzz * syllable
        };
        let wave: Vec<f32> = (0..seconds * SAMPLE_RATE as usize).map(wave).collect();
        let most = wave.iter().fold(0f32, |most, x| most.max(x.abs()));
        wave.iter().map(|x| (x / most * peak * 32767.0) as i16).collect()
    }

    fn treated(pcm: Vec<i16>) -> Vec<i16> {
        treated_at(pcm, 1.0)
    }

    fn treated_at(mut pcm: Vec<i16>, volume: f32) -> Vec<i16> {
        let mut studio = Studio::default();
        pcm.chunks_mut(960).for_each(|frame| studio.process(frame, volume));
        pcm
    }

    fn level(pcm: &[i16]) -> f32 {
        to_db(pcm.iter().map(|x| (f32::from(*x) / 32768.0).powi(2)).sum::<f32>() / pcm.len() as f32)
    }

    fn brightness(pcm: &[i16]) -> f32 {
        let part = |hz: f32| {
            let mut ear = [Filter::octave(hz), Filter::octave(hz)];
            pcm.iter().map(|x| ear.iter_mut().fold(f32::from(*x), |x, filter| filter.run(x)).powi(2)).sum::<f32>()
        };
        to_db(part(4000.0) / part(500.0))
    }

    const SECOND: usize = SAMPLE_RATE as usize;

    #[test]
    fn whispers_and_shouts_end_up_alike() {
        let levels = [0.03, 0.2, 1.0].map(|peak| level(&treated(voice(14, peak, -6.0))[SECOND * 10..]));
        let (least, most) = (levels.iter().copied().fold(0.0, f32::min), levels.iter().copied().fold(-99.0, f32::max));
        assert!(most - least < 3.0, "{levels:?}");
        assert!((-26.0..-16.0).contains(&most), "{levels:?}");
    }

    #[test]
    fn the_volume_chosen_on_the_phone_is_kept() {
        // The phone has already multiplied what it sends.
        let at = |volume: f32| level(&treated_at(voice(10, 0.2 * volume, -6.0), volume)[SECOND * 6..]);
        let usual = at(1.0);
        assert!((at(0.2) - usual + 14.0).abs() < 1.0, "{} and {usual}", at(0.2));
        assert!(at(2.0) - usual > 3.0, "{} and {usual}", at(2.0));
    }

    #[test]
    fn a_dull_voice_gets_clearer_and_a_good_one_stays() {
        let change = |tilt| {
            let before = voice(24, 0.4, tilt);
            brightness(&treated(before.clone())[SECOND * 20..]) - brightness(&before[SECOND * 20..])
        };
        let (dull, good) = (change(-14.0), change(-7.0));
        assert!(dull > 4.0, "{dull}");
        assert!(good.abs() < 3.0 && dull > good + 3.0, "{dull}, {good}");
    }

    #[test]
    fn nothing_goes_past_the_ceiling_nor_jumps() {
        let mut pcm = voice(6, 0.1, -6.0);
        for n in 0..SECOND / 2 {
            pcm[SECOND * 4 + n] = if n / 120 % 2 == 0 { i16::MAX } else { i16::MIN }; // a scream
        }
        let out = treated(pcm);
        assert!(out.iter().all(|x| f32::from(x.unsigned_abs()) <= CEILING * 32768.0));
    }

    #[test]
    fn pauses_are_not_brought_up() {
        // Speech with a faint hiss, then only the hiss.
        let mut pcm = voice(16, 0.1, -6.0);
        let mut seed = 1u32;
        for (n, sample) in pcm.iter_mut().enumerate() {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *sample = if n > SECOND * 8 { 0 } else { *sample } + (seed >> 28) as i16 - 8;
        }
        let out = treated(pcm);
        let (early, late) = (level(&out[SECOND * 9..SECOND * 10]), level(&out[SECOND * 15..]));
        assert!(late < early + 1.0, "{early} then {late}");
        assert!(treated(vec![0; SECOND]).iter().all(|x| *x == 0));
    }

    #[test]
    fn a_pure_tone_stays_pure() {
        for hz in [150.0, 1000.0] {
            let tone: Vec<i16> =
                (0..SECOND * 6).map(|n| ((2.0 * PI * hz * (n % SECOND) as f32 / RATE).sin() * 8000.0) as i16).collect();
            let out = &treated(tone)[SECOND * 5..];
            let (mut sin, mut cos, mut power) = (0f64, 0f64, 0f64);
            for (n, x) in out.iter().enumerate() {
                let angle = 2.0 * std::f64::consts::PI * f64::from(hz) * n as f64 / f64::from(RATE);
                sin += f64::from(*x) * angle.sin();
                cos += f64::from(*x) * angle.cos();
                power += f64::from(*x).powi(2);
            }
            let purity = 2.0 * (sin * sin + cos * cos) / (power * out.len() as f64);
            assert!(purity > 0.999, "{hz} Hz: {purity}"); // under 3% of distortion
        }
    }
}

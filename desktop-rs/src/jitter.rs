//! Adaptive playout buffer. Every frame it holds back is 20 ms of delay, so
//! the reserve (the *cushion*) follows the network: it grows when playback
//! runs dry and shrinks after a clean stretch. Frames that sat unused for a
//! whole second are squeezed out, so a stall doesn't leave the voice late for
//! the rest of the call.

use std::collections::BTreeMap;

const MIN_CUSHION: usize = 1;
const MAX_CUSHION: usize = 5;
/// Past this many spare frames, old audio is dropped rather than squeezed.
const MAX_BACKLOG: usize = 10;
const TRIM_WINDOW: u32 = 50; // 1 s
const RELAX_AFTER: u32 = 500; // 10 s
const IDLE_AFTER: u32 = 25; // 0.5 s
/// A bigger jump is a phone that reconnected and started counting again.
const MAX_GAP: i64 = 100;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counters {
    pub emitted: u64,
    pub lost: u64,
    pub late: u64,
    pub duplicates: u64,
    pub trimmed: u64,
    pub resyncs: u64,
}

impl Counters {
    pub fn loss_percent(&self) -> f64 {
        let total = self.emitted + self.lost;
        if total == 0 { 0.0 } else { self.lost as f64 * 100.0 / total as f64 }
    }
}

#[derive(Debug, PartialEq)]
pub enum Playout<T> {
    /// The second frame is set when playback runs late: play both in the
    /// time of one.
    Frame(T, Option<T>),
    /// Never arrived, or not yet: hide the gap.
    Missing,
    /// No stream.
    Idle,
}

pub struct JitterBuffer<T> {
    /// Keyed by position in the stream, which unlike the 32-bit sequence
    /// number never wraps around.
    frames: BTreeMap<i64, T>,
    next: Option<i64>,
    playing: bool,
    cushion: usize,
    empty_run: u32,
    clean_pops: u32,
    to_trim: usize,
    window_pops: u32,
    window_min: usize,
    pub counters: Counters,
}

impl<T> Default for JitterBuffer<T> {
    fn default() -> Self {
        Self {
            frames: BTreeMap::new(),
            next: None,
            playing: false,
            cushion: MIN_CUSHION,
            empty_run: 0,
            clean_pops: 0,
            to_trim: 0,
            window_pops: 0,
            window_min: usize::MAX,
            counters: Counters::default(),
        }
    }
}

impl<T> JitterBuffer<T> {
    /// Forget the stream; the counters describe the whole session and stay.
    pub fn reset(&mut self) {
        *self = Self { counters: self.counters, ..Self::default() };
    }

    pub fn pending(&self) -> usize {
        self.frames.len()
    }

    pub fn push(&mut self, sequence: u32, payload: T) {
        let place = |next: i64| next + i64::from(sequence.wrapping_sub(next as u32) as i32);
        if self.next.is_some_and(|next| (place(next) - next).abs() > MAX_GAP) {
            self.reset();
            self.counters.resyncs += 1;
        }
        let next = *self.next.get_or_insert(i64::from(sequence));
        let position = place(next);
        if position < next {
            if self.playing {
                self.counters.late += 1;
                return;
            }
            self.next = Some(position); // nothing played yet: it starts earlier
        }
        if self.frames.contains_key(&position) {
            self.counters.duplicates += 1;
            return;
        }
        self.frames.insert(position, payload);
        if self.playing {
            self.drop_stale();
        }
    }

    /// The next 20 ms. Called once per frame of playback.
    pub fn pop(&mut self) -> Playout<T> {
        if !self.playing {
            if self.frames.len() <= self.cushion {
                return Playout::Idle;
            }
            self.playing = true;
            self.drop_stale();
        }
        if self.frames.is_empty() {
            return self.run_dry();
        }
        self.empty_run = 0;
        let frame = self.take_next();
        if frame.is_some() {
            self.counters.emitted += 1;
        } else {
            self.counters.lost += 1;
        }
        let mut merge = None;
        if frame.is_some() && self.to_trim > 0 && self.next.is_some_and(|n| self.frames.contains_key(&n)) {
            merge = self.take_next();
            self.to_trim -= 1;
            self.counters.emitted += 1;
            self.counters.trimmed += 1;
        }
        self.adapt();
        frame.map_or(Playout::Missing, |frame| Playout::Frame(frame, merge))
    }

    fn take_next(&mut self) -> Option<T> {
        let next = self.next?;
        self.next = Some(next + 1);
        self.frames.remove(&next)
    }

    fn run_dry(&mut self) -> Playout<T> {
        self.empty_run += 1;
        if self.empty_run == 1 {
            self.cushion = MAX_CUSHION.min(self.cushion + 1);
            self.clean_pops = 0;
            self.to_trim = 0;
            self.restart_window();
        }
        if self.empty_run >= IDLE_AFTER {
            self.playing = false;
            self.empty_run = 0;
            return Playout::Idle;
        }
        Playout::Missing
    }

    fn restart_window(&mut self) {
        self.window_pops = 0;
        self.window_min = usize::MAX;
    }

    fn adapt(&mut self) {
        self.window_min = self.window_min.min(self.frames.len());
        self.window_pops += 1;
        if self.window_pops >= TRIM_WINDOW {
            self.to_trim = self.window_min.saturating_sub(self.cushion);
            self.restart_window();
        }
        self.clean_pops += 1;
        if self.clean_pops >= RELAX_AFTER {
            self.cushion = MIN_CUSHION.max(self.cushion - 1);
            self.clean_pops = 0;
        }
    }

    fn drop_stale(&mut self) {
        if self.frames.len() <= self.cushion + MAX_BACKLOG {
            return;
        }
        while self.frames.len() > self.cushion + 1 {
            let Some((oldest, _)) = self.frames.pop_first() else { break };
            self.next = Some(oldest + 1);
            self.counters.trimmed += 1;
        }
        self.to_trim = 0;
        self.restart_window();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started(from: u32) -> JitterBuffer<u32> {
        let mut buffer = JitterBuffer::default();
        buffer.push(from, from);
        assert_eq!(buffer.pop(), Playout::Idle); // still filling
        buffer.push(from.wrapping_add(1), from.wrapping_add(1));
        assert_eq!(buffer.pop(), Playout::Frame(from, None));
        buffer
    }

    #[test]
    fn swapped_packets_play_in_order() {
        let mut buffer = started(0);
        buffer.push(3, 3);
        buffer.push(2, 2);
        for expected in 1..=3 {
            assert_eq!(buffer.pop(), Playout::Frame(expected, None));
        }
    }

    #[test]
    fn counts_across_the_wraparound() {
        let mut buffer = started(u32::MAX - 1);
        buffer.push(0, 0);
        assert_eq!(buffer.pop(), Playout::Frame(u32::MAX, None));
        assert_eq!(buffer.pop(), Playout::Frame(0, None));
        assert_eq!(buffer.counters.lost, 0);
    }

    #[test]
    fn a_lost_packet_leaves_a_gap_and_late_ones_are_dropped() {
        let mut buffer = started(0);
        buffer.push(3, 3);
        assert_eq!(buffer.pop(), Playout::Frame(1, None));
        assert_eq!(buffer.pop(), Playout::Missing);
        buffer.push(2, 2);
        assert_eq!(buffer.pop(), Playout::Frame(3, None));
        assert_eq!((buffer.counters.lost, buffer.counters.late), (1, 1));
    }

    #[test]
    fn a_restarted_phone_is_heard_again() {
        let mut buffer = started(50_000);
        buffer.push(0, 0);
        buffer.push(1, 1);
        assert_eq!(buffer.pop(), Playout::Frame(0, None));
        assert_eq!(buffer.counters.resyncs, 1);
    }

    #[test]
    fn goes_idle_when_the_phone_stops() {
        let mut buffer = started(0);
        buffer.pop();
        let gaps = (0..100).take_while(|_| buffer.pop() == Playout::Missing).count();
        assert_eq!(gaps as u32, IDLE_AFTER - 1);
    }

    #[test]
    fn wins_back_the_delay_left_by_a_stall() {
        let mut buffer = started(0);
        for n in 2..9 {
            buffer.push(n, n);
        }
        assert_eq!(buffer.pending(), 8);
        for n in 9..400 {
            buffer.push(n, n);
            assert!(matches!(buffer.pop(), Playout::Frame(..)));
        }
        assert!(buffer.pending() <= 2, "{} frames still waiting", buffer.pending());
        assert_eq!(buffer.counters.lost, 0);
    }

    #[test]
    fn a_long_stall_is_skipped() {
        let mut buffer = started(0);
        for n in 2..60 {
            buffer.push(n, n);
        }
        assert!(buffer.pending() <= MAX_CUSHION + MAX_BACKLOG);
    }
}

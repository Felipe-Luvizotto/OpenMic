//! Receives the phone's packets, and pairs new phones.

use crate::bridge::{Bridge, Frame, Mute};
use crate::protocol::{self as proto, Id, Packet};
use crate::store::Pairings;
use std::collections::{HashMap, HashSet};
use std::io::ErrorKind;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Long enough for a WiFi stall, short enough that whoever gets this address
/// next can't speak in the phone's place.
const SOURCE_TTL: Duration = Duration::from_secs(60);
/// The phone asks again every 2 s for as long as it listens. Without this, a
/// phone that went away would take this computer's sound with it.
const LISTEN_TTL: Duration = Duration::from_secs(10);
const PIN_TTL: Duration = Duration::from_secs(60);
/// UDP doesn't tell the phone whether anyone is listening, so tell it.
const KEEPALIVE_EVERY: Duration = Duration::from_secs(2);
/// Bounds the memory that strangers asking to pair can use.
const MAX_PENDING: usize = 32;

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    PairingRequest { address: SocketAddr, pin: String },
    Connected { address: SocketAddr, name: String },
    Disconnected { address: SocketAddr },
    /// The microphone was muted, or unmuted, on the phone.
    Muted,
    /// The phone wants to play this computer's sound, or no longer does.
    Listening(bool),
}

struct Source {
    address: SocketAddr,
    id: Id,
    heard: Instant,
}

struct Pending {
    pin: String,
    name: String,
    since: Instant,
}

/// The rules, apart from the socket: takes packets, returns replies.
struct Session<F: FnMut(Event)> {
    bridge: Arc<Bridge>,
    pairings: Arc<Mutex<Pairings>>,
    on_event: F,
    /// One microphone, one phone: the last to connect takes over.
    source: Option<Source>,
    /// When that phone last asked for this computer's sound.
    listening: Option<Instant>,
    replaced: HashSet<SocketAddr>,
    pending: HashMap<SocketAddr, Pending>,
    refused: u32,
    replies: Vec<(SocketAddr, Vec<u8>)>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<F: FnMut(Event)> Session<F> {
    fn new(bridge: Arc<Bridge>, pairings: Arc<Mutex<Pairings>>, on_event: F) -> Self {
        Self {
            bridge,
            pairings,
            on_event,
            source: None,
            listening: None,
            replaced: HashSet::new(),
            pending: HashMap::new(),
            refused: 0,
            replies: Vec::new(),
        }
    }

    fn receive(&mut self, packet: &[u8], from: SocketAddr, now: Instant) {
        match proto::parse(packet) {
            Some(Packet::Opus { sequence, data }) if self.accepts(from, now) => {
                self.bridge.push(sequence, Frame::Opus(data.into()));
            }
            Some(Packet::Pcm { sequence, data }) if self.accepts(from, now) => {
                self.bridge.push(sequence, Frame::Pcm(data.into()));
            }
            Some(Packet::Hello { credentials, name }) => self.hello(from, credentials, name, now),
            Some(Packet::PairResponse(pin)) => self.pair(from, pin, now),
            // Only the phone being listened to can end the session.
            Some(Packet::Bye) if self.source.as_ref().is_some_and(|s| s.address == from) => {
                self.source = None;
                self.stop_listening();
                self.bridge.forget_phone();
                (self.on_event)(Event::Disconnected { address: from });
            }
            Some(Packet::Mute { version, on }) if self.accepts(from, now) => {
                if self.bridge.adopt_mute(Mute { version, on }) {
                    (self.on_event)(Event::Muted);
                }
            }
            Some(Packet::Volume(percent)) if self.accepts(from, now) => self.bridge.set_phone_volume(percent),
            Some(Packet::Listen(true)) if self.accepts(from, now) => {
                if self.listening.replace(now).is_none() {
                    (self.on_event)(Event::Listening(true));
                }
                let state = self.bridge.sharing.load(Relaxed);
                if state != proto::SHARE_STARTING {
                    self.replies.push((from, vec![proto::LISTENING, state]));
                }
            }
            Some(Packet::Listen(false)) if self.source.as_ref().is_some_and(|s| s.address == from) => {
                self.stop_listening();
            }
            _ => {}
        }
    }

    fn stop_listening(&mut self) {
        if self.listening.take().is_some() {
            (self.on_event)(Event::Listening(false));
        }
    }

    /// Where this computer's sound goes.
    fn listener(&self) -> Option<SocketAddr> {
        self.listening.and(self.source.as_ref()).map(|source| source.address)
    }

    fn forget_silent_listener(&mut self, now: Instant) {
        if self.listening.is_some_and(|asked| now - asked > LISTEN_TTL) {
            self.stop_listening();
        }
    }

    fn accepts(&mut self, from: SocketAddr, now: Instant) -> bool {
        if let Some(source) = self.source.as_mut().filter(|s| s.address == from) {
            // It may have been unpaired while streaming.
            if now - source.heard <= SOURCE_TTL && lock(&self.pairings).knows(&source.id) {
                source.heard = now;
                return true;
            }
            self.source = None;
            self.stop_listening();
        }
        // A phone that still thinks it is on air has to be told to connect
        // again. About once a second, at 50 packets a second.
        if self.refused.is_multiple_of(50) {
            let mut bye = vec![proto::BYE];
            if self.replaced.contains(&from) {
                bye.push(proto::BYE_REPLACED);
            }
            self.replies.push((from, bye));
        }
        self.refused = self.refused.wrapping_add(1);
        false
    }

    fn authorize(&mut self, address: SocketAddr, id: Id, name: String, now: Instant) {
        if let Some(old) = self.source.take().filter(|s| s.id != id) {
            self.replaced = HashSet::from([old.address]);
            self.replies.push((old.address, vec![proto::BYE, proto::BYE_REPLACED]));
            self.stop_listening();
            self.bridge.forget_phone();
        }
        self.replaced.remove(&address);
        self.source = Some(Source { address, id, heard: now });
        self.refused = 0;
        self.bridge.begin_stream();
        (self.on_event)(Event::Connected { address, name });
    }

    fn hello(&mut self, from: SocketAddr, credentials: Option<(Id, Id)>, name: String, now: Instant) {
        if let Some((id, token)) = credentials {
            let known = lock(&self.pairings).verify(&id, &token).map(str::to_owned);
            if let Some(known) = known {
                self.replies.push((from, proto::hello(&known)));
                self.authorize(from, id, known, now);
                return;
            }
        }
        self.pending.retain(|_, pending| now - pending.since <= PIN_TTL);
        if self.pending.len() >= MAX_PENDING && !self.pending.contains_key(&from) {
            return;
        }
        let pin = proto::random_pin();
        self.replies.push((from, proto::pair_challenge(&pin)));
        self.pending.insert(from, Pending { pin: pin.clone(), name, since: now });
        (self.on_event)(Event::PairingRequest { address: from, pin });
    }

    /// One attempt per PIN: a wrong answer spends it.
    fn pair(&mut self, from: SocketAddr, answer: &[u8], now: Instant) {
        let Some(pending) = self.pending.remove(&from) else { return };
        if now - pending.since > PIN_TTL || answer != pending.pin.as_bytes() {
            return;
        }
        let (id, token) = (proto::random_id(), proto::random_id());
        lock(&self.pairings).add(&id, &token, &pending.name);
        self.replies.push((from, proto::pair_ack(&id, &token)));
        self.authorize(from, id, pending.name, now);
    }
}

/// The way to the phone for this computer's sound.
pub struct Feed {
    socket: UdpSocket,
    to: Mutex<Option<SocketAddr>>,
}

impl Feed {
    /// Dropped when nobody is listening.
    pub fn send(&self, packet: &[u8]) {
        if let Some(to) = *lock(&self.to) {
            let _ = self.socket.send_to(packet, to);
        }
    }
}

pub struct Server {
    feed: Arc<Feed>,
    stopping: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Server {
    pub fn start(
        port: u16,
        bridge: Arc<Bridge>,
        pairings: Arc<Mutex<Pairings>>,
        on_event: impl FnMut(Event) + Send + 'static,
    ) -> std::io::Result<Self> {
        let socket = UdpSocket::bind(("0.0.0.0", port))?;
        socket.set_read_timeout(Some(Duration::from_millis(200)))?;
        let feed = Arc::new(Feed { socket: socket.try_clone()?, to: Mutex::default() });
        let stopping = Arc::new(AtomicBool::new(false));
        let (stop, sound) = (stopping.clone(), feed.clone());
        let session = Session::new(bridge, pairings, on_event);
        let thread = std::thread::Builder::new()
            .name("openmic-network".into())
            .spawn(move || run(&socket, session, &sound, &stop))?;
        Ok(Self { feed, stopping, thread: Some(thread) })
    }

    pub fn feed(&self) -> Arc<Feed> {
        self.feed.clone()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stopping.store(true, Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run<F: FnMut(Event)>(socket: &UdpSocket, mut session: Session<F>, feed: &Feed, stop: &AtomicBool) {
    let mut buffer = [0u8; 4096];
    let mut last_keepalive = Instant::now();
    let mut told = None;
    while !stop.load(Relaxed) {
        match socket.recv_from(&mut buffer) {
            Ok((size, from)) => session.receive(&buffer[..size], from, Instant::now()),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            // Windows reports here that a phone we wrote to has gone away.
            Err(e) if matches!(e.kind(), ErrorKind::ConnectionReset | ErrorKind::Interrupted) => {}
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
        session.forget_silent_listener(Instant::now());
        *lock(&feed.to) = session.listener();
        for (to, reply) in session.replies.drain(..) {
            let _ = socket.send_to(&reply, to);
        }
        if last_keepalive.elapsed() >= KEEPALIVE_EVERY {
            last_keepalive = Instant::now();
            told = None; // it may have got lost
            if let Some(source) = &session.source {
                let _ = socket.send_to(&[proto::KEEPALIVE], source.address);
            }
        }
        let mute = session.bridge.mute();
        if told != Some(mute) {
            told = Some(mute);
            if let Some(source) = &session.source {
                let _ = socket.send_to(&proto::mute(mute.version, mute.on), source.address);
            }
        }
    }
    // So the phone starts looking for this computer again.
    if let Some(source) = &session.source {
        let _ = socket.send_to(&[proto::BYE], source.address);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Desk {
        session: Session<Box<dyn FnMut(Event)>>,
        events: Arc<Mutex<Vec<Event>>>,
        now: Instant,
    }

    fn phone(n: u8) -> SocketAddr {
        SocketAddr::from(([192, 168, 0, n], 40000))
    }

    impl Desk {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("openmic-srv-{}-{name}.json", std::process::id()));
            let _ = std::fs::remove_file(&path);
            let events = Arc::new(Mutex::new(Vec::new()));
            let log = events.clone();
            let session = Session::new(
                Arc::new(Bridge::default()),
                Arc::new(Mutex::new(Pairings::open(path))),
                Box::new(move |e| lock(&log).push(e)) as Box<dyn FnMut(Event)>,
            );
            Self { session, events, now: Instant::now() }
        }

        fn send(&mut self, from: SocketAddr, packet: &[u8]) -> Vec<(SocketAddr, Vec<u8>)> {
            self.session.receive(packet, from, self.now);
            std::mem::take(&mut self.session.replies)
        }

        /// Pairs and returns the credentials.
        fn pair(&mut self, from: SocketAddr) -> Vec<u8> {
            let challenge = self.send(from, b"\x01\x01Pixel").remove(0).1;
            assert_eq!(challenge[0], proto::PAIR_CHAL);
            let ack = self.send(from, &[&[proto::PAIR_RESP], &challenge[1..]].concat()).remove(0).1;
            assert_eq!((ack[0], ack.len()), (proto::PAIR_ACK, 33));
            ack[1..].to_vec()
        }

        fn audio(&mut self, from: SocketAddr) -> bool {
            let before = self.session.bridge.stats().bitrate_kbps;
            self.send(from, &[proto::AUDIO, 0, 0, 0, 1, 1, 1]);
            self.session.bridge.stats().bitrate_kbps > before
        }
    }

    #[test]
    fn a_new_phone_pairs_with_the_pin_and_is_heard() {
        let mut desk = Desk::new("pin");
        assert!(!desk.audio(phone(1)));
        desk.pair(phone(1));
        assert!(desk.audio(phone(1)));
        assert!(!desk.audio(phone(2)));
        assert!(matches!(lock(&desk.events)[1], Event::Connected { .. }));
    }

    #[test]
    fn a_wrong_or_old_pin_does_not_pair() {
        let mut desk = Desk::new("wrong");
        let challenge = desk.send(phone(1), b"\x01\x01Pixel").remove(0).1;
        let right = [&[proto::PAIR_RESP], &challenge[1..]].concat();
        assert!(desk.send(phone(1), &[proto::PAIR_RESP]).is_empty());
        assert!(desk.send(phone(1), &right).is_empty(), "the PIN was already spent");

        let challenge = desk.send(phone(1), b"\x01\x01Pixel").remove(0).1;
        desk.now += PIN_TTL + Duration::from_secs(1);
        assert!(desk.send(phone(1), &[&[proto::PAIR_RESP], &challenge[1..]].concat()).is_empty());
    }

    #[test]
    fn a_paired_phone_reconnects_without_a_pin() {
        let mut desk = Desk::new("again");
        let credentials = desk.pair(phone(1));
        let hello = [&[proto::HELLO, proto::VERSION], &credentials[..], b"Pixel"].concat();
        let replies = desk.send(phone(3), &hello);
        assert_eq!(replies, vec![(phone(3), proto::hello("Pixel"))]);
        assert!(desk.audio(phone(3)));
        assert!(!desk.audio(phone(1)), "its old address must stop counting");
    }

    #[test]
    fn a_second_phone_takes_over_and_the_first_is_told() {
        let mut desk = Desk::new("two");
        desk.pair(phone(1));
        let challenge = desk.send(phone(2), b"\x01\x01Galaxy").remove(0).1;
        let replies = desk.send(phone(2), &[&[proto::PAIR_RESP], &challenge[1..]].concat());
        assert!(replies.contains(&(phone(1), vec![proto::BYE, proto::BYE_REPLACED])));
        let refusal = desk.send(phone(1), &[proto::AUDIO, 0, 0, 0, 1, 1, 1]);
        assert_eq!(refusal, vec![(phone(1), vec![proto::BYE, proto::BYE_REPLACED])]);
    }

    #[test]
    fn unpairing_or_a_long_silence_ends_the_stream() {
        let mut desk = Desk::new("unpair");
        let credentials = desk.pair(phone(1));
        desk.now += SOURCE_TTL + Duration::from_secs(1);
        assert!(!desk.audio(phone(1)));

        let hello = [&[proto::HELLO, proto::VERSION], &credentials[..], b"Pixel"].concat();
        desk.send(phone(1), &hello);
        assert!(desk.audio(phone(1)));
        let id: String = credentials[..16].iter().map(|b| format!("{b:02x}")).collect();
        lock(&desk.session.pairings).remove(&id);
        assert!(!desk.audio(phone(1)));
    }

    #[test]
    fn only_the_connected_phone_gets_the_computer_sound() {
        let mut desk = Desk::new("listen");
        let ask = [proto::LISTEN, 1];
        desk.send(phone(1), &ask);
        assert_eq!(desk.session.listener(), None, "a stranger must not hear anything");

        let credentials = desk.pair(phone(1));
        desk.send(phone(2), &ask);
        assert_eq!(desk.session.listener(), None);
        assert!(desk.send(phone(1), &ask).is_empty(), "nothing to tell yet");
        assert_eq!(desk.session.listener(), Some(phone(1)));
        desk.session.bridge.sharing.store(proto::SHARE_ON, Relaxed);
        assert_eq!(desk.send(phone(1), &ask), vec![(phone(1), vec![proto::LISTENING, proto::SHARE_ON])]);

        // The same phone back from a WiFi drop goes on listening.
        let hello = [&[proto::HELLO, proto::VERSION], &credentials[..], b"Pixel"].concat();
        desk.send(phone(3), &hello);
        assert_eq!(desk.session.listener(), Some(phone(3)));
        desk.send(phone(3), &[proto::LISTEN, 0]);
        assert_eq!(desk.session.listener(), None);
        let heard: Vec<Event> = lock(&desk.events).iter().filter(|e| matches!(e, Event::Listening(_))).cloned().collect();
        assert_eq!(heard, [Event::Listening(true), Event::Listening(false)]);
    }

    #[test]
    fn only_the_connected_phone_can_mute_and_leaving_forgets_it() {
        let mut desk = Desk::new("mute");
        desk.send(phone(1), &proto::mute(9, true));
        assert!(!desk.session.bridge.mute().on, "a stranger");
        desk.pair(phone(1));
        desk.send(phone(1), &proto::mute(1, true));
        desk.send(phone(1), &proto::mute(1, true));
        assert!(desk.session.bridge.mute().on);
        assert_eq!(lock(&desk.events).iter().filter(|e| **e == Event::Muted).count(), 1);
        desk.send(phone(1), &[proto::BYE]);
        assert_eq!(desk.session.bridge.mute(), Mute::default());
    }

    #[test]
    fn the_sound_comes_back_when_the_phone_goes_away() {
        let mut desk = Desk::new("gone");
        desk.pair(phone(1));
        let listening = |desk: &Desk| matches!(lock(&desk.events).last(), Some(Event::Listening(true)));
        desk.send(phone(1), &[proto::LISTEN, 1]);
        assert!(listening(&desk));
        desk.session.forget_silent_listener(desk.now + LISTEN_TTL);
        assert!(listening(&desk));
        desk.session.forget_silent_listener(desk.now + LISTEN_TTL + Duration::from_secs(1));
        assert!(!listening(&desk));

        desk.send(phone(1), &[proto::LISTEN, 1]);
        desk.pair(phone(2)); // takes over
        assert_eq!(desk.session.listener(), None);
        desk.send(phone(2), &[proto::LISTEN, 1]);
        desk.send(phone(2), &[proto::BYE]);
        assert_eq!(desk.session.listener(), None);
    }

    #[test]
    fn only_the_connected_phone_sets_its_volume_and_leaving_forgets_it() {
        let mut desk = Desk::new("volume");
        let volume = |desk: &Desk| desk.session.bridge.phone_volume();
        desk.send(phone(1), &[proto::VOLUME, 50]);
        assert_eq!(volume(&desk), 1.0, "a stranger");
        desk.pair(phone(1));
        desk.send(phone(1), &[proto::VOLUME, 50]);
        assert_eq!(volume(&desk), 0.5);
        desk.send(phone(1), &[proto::VOLUME, 0]);
        assert_eq!(volume(&desk), 0.2, "nonsense must not divide by nothing");
        desk.send(phone(1), &[proto::BYE]);
        assert_eq!(volume(&desk), 1.0);
    }

    #[test]
    fn only_the_connected_phone_can_say_goodbye() {
        let mut desk = Desk::new("bye");
        desk.pair(phone(1));
        desk.send(phone(2), &[proto::BYE]);
        assert!(desk.audio(phone(1)));
        desk.send(phone(1), &[proto::BYE]);
        assert!(!desk.audio(phone(1)));
    }
}

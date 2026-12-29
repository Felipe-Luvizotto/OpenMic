//! Wire format shared with the phone app. See docs/protocol.md.

pub const HELLO: u8 = 0x01;
pub const AUDIO: u8 = 0x02;
pub const BYE: u8 = 0x03;
pub const PAIR_CHAL: u8 = 0x04;
pub const PAIR_RESP: u8 = 0x05;
pub const PAIR_ACK: u8 = 0x06;
pub const AUDIO_OPUS: u8 = 0x07;
pub const KEEPALIVE: u8 = 0x08;
/// The phone wants this computer's sound, or no longer does.
pub const LISTEN: u8 = 0x09;
/// The answer: one of the `SHARE_` values.
pub const LISTENING: u8 = 0x0A;
/// This computer's sound: like `AUDIO_OPUS`, in stereo, towards the phone.
pub const SPEAKER: u8 = 0x0B;

/// Both ways: a counter of changes, and whether the microphone is muted. The
/// highest counter wins, so either side can mute and both agree.
pub const MUTE: u8 = 0x0C;

/// The phone's own volume, in percent. It is already in the sound; whoever
/// evens the loudness needs it to leave that choice alone.
pub const VOLUME: u8 = 0x0D;

pub const SHARE_STARTING: u8 = 0;
pub const SHARE_ON: u8 = 1;
pub const SHARE_FAILED: u8 = 2;
pub const SHARE_UNSUPPORTED: u8 = 3;

/// Another phone took over, so connecting again would only steal it back.
pub const BYE_REPLACED: u8 = 0x01;
pub const VERSION: u8 = 0x01;

pub const SAMPLE_RATE: u32 = 48_000;
pub const FRAME_MS: u32 = 20;
pub const FRAME: usize = (SAMPLE_RATE * FRAME_MS / 1000) as usize;

pub type Id = [u8; 16];

#[derive(Debug, PartialEq)]
pub enum Packet<'a> {
    Hello { credentials: Option<(Id, Id)>, name: String },
    Pcm { sequence: u32, data: &'a [u8] },
    Opus { sequence: u32, data: &'a [u8] },
    Bye,
    PairResponse(&'a [u8]),
    Listen(bool),
    Mute { version: u32, on: bool },
    Volume(u8),
}

/// `None` for anything malformed or not meant for the desktop.
pub fn parse(packet: &[u8]) -> Option<Packet<'_>> {
    let (&kind, rest) = packet.split_first()?;
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    match kind {
        HELLO => {
            if rest.len() < 2 {
                return None;
            }
            if rest[0] != VERSION {
                return Some(Packet::Hello { credentials: None, name: text(rest) });
            }
            let rest = &rest[1..];
            if rest.len() < 32 {
                return Some(Packet::Hello { credentials: None, name: text(rest) });
            }
            let id = rest[..16].try_into().ok()?;
            let token = rest[16..32].try_into().ok()?;
            Some(Packet::Hello { credentials: Some((id, token)), name: text(&rest[32..]) })
        }
        AUDIO | AUDIO_OPUS => {
            let sequence = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?);
            let data = &rest[4..];
            Some(if kind == AUDIO {
                Packet::Pcm { sequence, data }
            } else {
                Packet::Opus { sequence, data }
            })
        }
        BYE => Some(Packet::Bye),
        PAIR_RESP => Some(Packet::PairResponse(rest)),
        MUTE => {
            let version = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?);
            Some(Packet::Mute { version, on: *rest.get(4)? != 0 })
        }
        VOLUME => Some(Packet::Volume(*rest.first()?)),
        LISTEN => Some(Packet::Listen(*rest.first()? != 0)),
        _ => None,
    }
}

pub fn hello(name: &str) -> Vec<u8> {
    [&[HELLO, VERSION], name.as_bytes()].concat()
}

pub fn pair_challenge(pin: &str) -> Vec<u8> {
    [&[PAIR_CHAL], pin.as_bytes()].concat()
}

pub fn pair_ack(id: &Id, token: &Id) -> Vec<u8> {
    [&[PAIR_ACK], &id[..], &token[..]].concat()
}

pub fn mute(version: u32, on: bool) -> Vec<u8> {
    [&[MUTE], &version.to_be_bytes()[..], &[u8::from(on)]].concat()
}

pub fn speaker(sequence: u32, frame: &[u8]) -> Vec<u8> {
    [&[SPEAKER], &sequence.to_be_bytes()[..], frame].concat()
}

pub fn random_id() -> Id {
    let mut id = [0; 16];
    getrandom::fill(&mut id).expect("the system has no random numbers");
    id
}

pub fn random_pin() -> String {
    let mut pin = String::new();
    while pin.len() < 6 {
        // 250 is the largest multiple of 10 that fits: above it, some digits
        // would come up more often than others.
        pin.extend(random_id().iter().filter(|b| **b < 250).map(|b| char::from(b'0' + b % 10)));
    }
    pin.truncate(6);
    pin
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hello_with_and_without_credentials() {
        assert_eq!(parse(b"\x01\x01Pixel"), Some(Packet::Hello { credentials: None, name: "Pixel".into() }));
        let packet = [&[HELLO, VERSION], &[7; 16][..], &[9; 16][..], b"Pixel"].concat();
        assert_eq!(
            parse(&packet),
            Some(Packet::Hello { credentials: Some(([7; 16], [9; 16])), name: "Pixel".into() })
        );
    }

    #[test]
    fn audio_carries_a_sequence_number() {
        assert_eq!(parse(&[AUDIO_OPUS, 0, 0, 1, 2, 5]), Some(Packet::Opus { sequence: 258, data: &[5] }));
        assert_eq!(parse(&[AUDIO, 0, 0, 1]), None);
    }

    #[test]
    fn garbage_is_ignored() {
        for packet in [&[][..], &[HELLO], &[HELLO, 1], &[99, 1, 2], &[AUDIO], &[PAIR_CHAL, 1], &[LISTEN], &[VOLUME], &[MUTE, 0, 0, 0, 1]] {
            assert_eq!(parse(packet), None);
        }
    }

    #[test]
    fn pins_have_six_digits() {
        for _ in 0..100 {
            let pin = random_pin();
            assert!(pin.len() == 6 && pin.bytes().all(|b| b.is_ascii_digit()), "{pin}");
        }
    }
}

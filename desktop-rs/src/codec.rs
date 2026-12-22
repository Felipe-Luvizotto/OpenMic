//! Opus decoding, with libopus compiled into the program.

use crate::protocol::{FRAME, SAMPLE_RATE};
use opusic_sys as sys;

/// The longest frame Opus allows, 120 ms.
const MAX_FRAME: usize = FRAME * 6;

pub struct Decoder(*mut sys::OpusDecoder);

// Only ever used by whoever owns it; libopus keeps no thread-local state.
unsafe impl Send for Decoder {}

impl Decoder {
    pub fn new() -> Result<Self, String> {
        let mut error = 0;
        let decoder = unsafe { sys::opus_decoder_create(SAMPLE_RATE as i32, 1, &mut error) };
        if decoder.is_null() || error != 0 {
            return Err(format!("Opus error {error}"));
        }
        Ok(Self(decoder))
    }

    pub fn decode(&mut self, data: &[u8]) -> Option<Vec<i16>> {
        if data.is_empty() {
            return None;
        }
        self.run(data.as_ptr(), data.len() as i32, MAX_FRAME, false)
    }

    /// A guess at a frame that never arrived.
    pub fn conceal(&mut self) -> Option<Vec<i16>> {
        self.run(std::ptr::null(), 0, FRAME, false)
    }

    /// The previous frame, from the copy the phone may have put in this one.
    pub fn recover(&mut self, following: &[u8]) -> Option<Vec<i16>> {
        self.run(following.as_ptr(), following.len() as i32, FRAME, true)
    }

    fn run(&mut self, data: *const u8, len: i32, room: usize, fec: bool) -> Option<Vec<i16>> {
        let mut pcm = vec![0i16; room];
        // Safety: libopus reads `len` bytes and writes at most `room` samples.
        let count = unsafe {
            sys::opus_decode(self.0, data, len, pcm.as_mut_ptr(), room as i32, i32::from(fec))
        };
        if count <= 0 {
            return None; // corrupt
        }
        pcm.truncate(count as usize);
        Some(pcm)
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        unsafe { sys::opus_decoder_destroy(self.0) }
    }
}

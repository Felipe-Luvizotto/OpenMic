//! Raw 48 kHz mono PCM16 from stdin, cleaned, to stdout. For measuring.
use std::io::{Read, Write};

fn main() -> std::io::Result<()> {
    let mut raw = Vec::new();
    std::io::stdin().read_to_end(&mut raw)?;
    let pcm: Vec<i16> = raw.as_chunks().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
    let mut denoiser = openmic::denoise::Denoiser::new(true);
    let mut out = Vec::with_capacity(raw.len());
    for frame in pcm.chunks(960) {
        out.extend(denoiser.process(frame).iter().flat_map(|s| s.to_le_bytes()));
    }
    std::io::stdout().write_all(&out)
}

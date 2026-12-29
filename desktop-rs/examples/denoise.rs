//! Raw 48 kHz mono PCM16 from stdin, treated as the app does, to stdout. For
//! measuring. Arguments: any of `denoise` and `studio`; `denoise` if none.
use std::io::{Read, Write};

fn main() -> std::io::Result<()> {
    let wanted: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| wanted.iter().any(|argument| argument == name);
    let mut raw = Vec::new();
    std::io::stdin().read_to_end(&mut raw)?;
    let pcm: Vec<i16> = raw.as_chunks().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
    let mut denoiser = (has("denoise") || wanted.is_empty()).then(|| openmic::denoise::Denoiser::new(true));
    let mut studio = has("studio").then(openmic::studio::Studio::default);
    let mut out = Vec::with_capacity(raw.len());
    for frame in pcm.chunks(960) {
        let mut frame = denoiser.as_mut().map_or_else(|| frame.to_vec(), |denoiser| denoiser.process(frame));
        if let Some(studio) = &mut studio {
            studio.process(&mut frame, 1.0);
        }
        out.extend(frame.iter().flat_map(|s| s.to_le_bytes()));
    }
    std::io::stdout().write_all(&out)
}

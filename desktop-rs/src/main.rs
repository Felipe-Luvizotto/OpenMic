//! OpenMic without a window: `openmic --headless`. The window comes next.
use openmic::{audio::Output, bridge::Bridge, server::Server, store};
use std::sync::{mpsc, atomic::Ordering::Relaxed, Arc, Mutex};

fn main() -> Result<(), String> {
    let settings = store::Settings::load();
    let bridge = Arc::new(Bridge::default());
    bridge.set_gain(settings.gain_percent);
    bridge.denoise.store(settings.noise_suppression, Relaxed);
    let pairings = Arc::new(Mutex::new(store::Pairings::open(store::config_dir().join("phones.json"))));
    let (lost, wait) = mpsc::channel();
    let _output = Output::start(bridge.clone(), move |error| {
        let _ = lost.send(error);
    })?;
    let _server = Server::start(settings.port, bridge, pairings, |event| println!("{event:?}"))
        .map_err(|error| error.to_string())?;
    println!("Listening on port {}", settings.port);
    Err(wait.recv().unwrap_or_default())
}

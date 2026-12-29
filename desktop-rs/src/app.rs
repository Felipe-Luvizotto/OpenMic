//! What the window shows and what its buttons do.
//!
//! The window exists only while it is open: closed to the tray, the app is
//! just the sound and the icon, which keeps it light.

use openmic::audio::{self, Failure, Listener, Monitor, Output, Speaker};
use openmic::bridge::{Bridge, Stats};
use openmic::discovery::Advertiser;
use openmic::hotkey::{self, Shortcut};
use openmic::protocol::{SHARE_FAILED, SHARE_ON, SHARE_STARTING, SHARE_UNSUPPORTED};
use openmic::server::{Event, Server};
use openmic::store::{config_dir, Pairings, Settings};
use openmic::{system, updater};
use slint::{
    CloseRequestResponse, ComponentHandle, Global, Image, Model, Rgb8Pixel, SharedPixelBuffer, SharedString, Timer,
    TimerMode, VecModel,
};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::net::Ipv4Addr;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

slint::include_modules!();

const BARS: usize = 48;
const LOG_LINES: usize = 6;

/// Open again after closing, to use a new version.
static RESTART: AtomicBool = AtomicBool::new(false);

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

/// Runs `action` on the app, from the thread the window lives in.
fn with(action: impl FnOnce(&mut App)) {
    APP.with_borrow_mut(|app| app.as_mut().map(action));
}

/// The same, from any thread, or once the current callback is over.
pub fn later(action: impl FnOnce(&mut App) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || with(action));
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, PartialEq)]
enum State {
    Off,
    Waiting,
    Pairing(String),
    Connected(String),
}

#[derive(Clone, Copy, PartialEq)]
enum Update {
    Idle,
    Checking,
    /// Installed; used from the next start.
    Installed,
}

/// Everything that exists only while the microphone is on.
struct Running {
    server: Server,
    output: Output,
    _advertiser: Option<Advertiser>,
}

pub struct App {
    pt: bool,
    settings: Settings,
    bridge: Arc<Bridge>,
    pairings: Arc<Mutex<Pairings>>,
    running: Option<Running>,
    /// Set while the person listens to themselves.
    test: Option<Monitor>,
    /// Set while the phone plays this computer's sound.
    speaker: Option<Speaker>,
    /// Whether it should.
    phone_listens: bool,
    /// Set while a key mutes the microphone.
    mute_key: Option<hotkey::Listener>,
    /// Why it doesn't, if it should.
    mute_key_problem: String,
    state: State,
    error: String,
    cable_missing: bool,
    update: Update,
    log: VecDeque<String>,
    addresses: Vec<Ipv4Addr>,
    levels: Rc<VecModel<f32>>,
    /// The programs recording just now, if this system tells.
    listeners: Vec<Listener>,
    looking: bool,
    window: Option<AppWindow>,
    backdrop_size: (u32, u32),
    tray: Option<Tray>,
    meter_timer: Timer,
    stats_timer: Timer,
    listeners_timer: Timer,
    slow_timer: Timer,
    save_timer: Timer,
    update_timer: Timer,
}

pub fn run(hidden: bool) -> Result<(), slint::PlatformError> {
    slint::BackendSelector::new().renderer_name("software".into()).select()?;
    let _ = slint::set_xdg_app_id("openmic");
    let _ = ctrlc::set_handler(|| {
        let _ = slint::quit_event_loop();
    });
    updater::clean_up();
    audio::clean_up();
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(10));
        updater::remove_old_version();
    });
    if let Err(error) = system::integrate() {
        eprintln!("Could not add OpenMic to the menu: {error}");
    }
    APP.set(Some(App::new()));
    with(|app| {
        app.watch_tray();
        if !hidden || app.tray.is_none() {
            app.show();
        }
        app.listen_for_mute_key();
        if app.settings.active {
            app.turn_on();
        }
        // Not at once: the network may still be waking up with the computer.
        app.update_timer.start(TimerMode::SingleShot, Duration::from_secs(30), || with(App::update_quietly));
        app.slow_timer.start(TimerMode::Repeated, Duration::from_secs(10), || with(App::every_ten_seconds));
    });
    slint::run_event_loop_until_quit()?;
    // Outside the cell: ending the server waits for its last events.
    if let Some(mut app) = APP.take() {
        app.settings.save();
        app.test = None;
        app.speaker = None;
        app.mute_key = None;
        app.running = None;
        app.window = None;
        app.tray = None;
    }
    if RESTART.load(Relaxed) {
        updater::restart();
    }
    Ok(())
}

impl App {
    fn new() -> Self {
        let settings = Settings::load();
        let bridge = Arc::new(Bridge::default());
        bridge.set_gain(settings.gain_percent);
        bridge.denoise.store(settings.noise_suppression, Relaxed);
        bridge.voice_only.store(settings.voice_only, Relaxed);
        bridge.studio.store(settings.studio, Relaxed);
        Self {
            pt: system::speaks_portuguese(),
            settings,
            bridge,
            pairings: Arc::new(Mutex::new(Pairings::open(config_dir().join("phones.json")))),
            running: None,
            test: None,
            speaker: None,
            phone_listens: false,
            mute_key: None,
            mute_key_problem: String::new(),
            state: State::Off,
            error: String::new(),
            cable_missing: false,
            update: Update::Idle,
            log: VecDeque::new(),
            addresses: system::addresses(),
            levels: Rc::new(VecModel::from(vec![0.0; BARS])),
            listeners: Vec::new(),
            looking: false,
            window: None,
            backdrop_size: (0, 0),
            tray: None,
            meter_timer: Timer::default(),
            stats_timer: Timer::default(),
            listeners_timer: Timer::default(),
            slow_timer: Timer::default(),
            save_timer: Timer::default(),
            update_timer: Timer::default(),
        }
    }

    fn say(&self, english: &str, portuguese: &str) -> String {
        if self.pt { portuguese } else { english }.into()
    }

    // ------------------------------------------------------ window and tray

    pub fn show(&mut self) {
        if let Some(window) = &self.window {
            window.window().set_minimized(false);
            let _ = window.show();
            return;
        }
        let window = match AppWindow::new() {
            Ok(window) => window,
            Err(error) => return eprintln!("Could not open the window: {error}"),
        };
        Lang::get(&window).set_pt(self.pt);
        window.set_version(env!("CARGO_PKG_VERSION").into());
        window.set_volume(self.settings.gain_percent as i32);
        window.set_denoise(self.settings.noise_suppression);
        window.set_voice_only(self.settings.voice_only);
        window.set_studio(self.settings.studio);
        window.set_can_share(audio::can_share());
        window.set_on_mac(cfg!(target_os = "macos"));
        window.set_speakers_too(self.settings.speakers_too);
        window.set_autostart(system::is_enabled());
        window.set_port(self.settings.port.into());
        window.set_levels(self.levels.clone().into());

        window.on_toggle_mic(|| with(App::toggle));
        window.on_volume_changed(|percent| with(|app| app.set_volume(percent)));
        window.on_denoise_toggled(|on| with(|app| app.set_denoise(on)));
        window.on_studio_toggled(|on| with(|app| app.set_studio(on)));
        window.on_voice_only_toggled(|on| with(|app| app.set_voice_only(on)));
        window.on_mute_key_typed(|kind, text, ctrl, alt, shift, meta| {
            // Slint calls Command "control" on a Mac, and Control "meta".
            let (ctrl, meta) = if cfg!(target_os = "macos") { (meta, ctrl) } else { (ctrl, meta) };
            let modifiers = hotkey::Modifiers { ctrl, alt, shift, meta };
            let shortcut = match kind {
                Press::Key => Shortcut::from_typed(&text, modifiers),
                Press::Modifier => Shortcut::from_modifier(&text),
                Press::Mouse => Shortcut::from_mouse(&text, modifiers),
            };
            if let Some(shortcut) = shortcut {
                later(move |app| app.set_mute_key(shortcut.to_string()));
            }
            shortcut.is_some()
        });
        window.on_mute_key_cleared(|| with(|app| app.set_mute_key(String::new())));
        window.on_speakers_too_toggled(|on| with(|app| app.set_speakers_too(on)));
        window.on_autostart_toggled(|on| with(|app| app.set_autostart(on)));
        window.on_port_edited(|text| {
            let port = text.parse().ok().filter(|port| *port >= 1024);
            if let Some(port) = port {
                with(|app| app.set_port(port));
            }
            port.is_some()
        });
        window.on_unpair(|id| {
            with(|app| {
                lock(&app.pairings).remove(&id);
                app.show_phones();
            })
        });
        window.on_unpair_all(|| {
            with(|app| {
                let ids: Vec<String> = lock(&app.pairings).list().map(|(id, _)| id.to_owned()).collect();
                ids.iter().for_each(|id| lock(&app.pairings).remove(id));
                app.show_phones();
            })
        });
        window.on_toggle_mute(|| with(App::toggle_mute));
        window.on_toggle_test(|| with(App::toggle_test));
        window.on_get_cable(|| system::open_link(audio::CABLE_URL));
        window.on_update(|| with(App::update));
        window.on_resized(|| with(App::paint_backdrop));
        window.window().on_close_requested(|| {
            later(App::close);
            CloseRequestResponse::KeepWindowShown
        });

        self.window = Some(window);
        self.show_state();
        self.show_phones();
        if let Some(Err(error)) = self.window.as_ref().map(AppWindow::show) {
            eprintln!("Could not show the window: {error}");
        }
        self.paint_backdrop();
        self.keep_time();
    }

    fn close(&mut self) {
        if self.tray.is_none() || !system::has_tray() {
            let _ = slint::quit_event_loop();
            return;
        }
        self.settings.save();
        self.test = None; // out of sight, it would be a mystery
        if let Some(window) = self.window.take() {
            let _ = window.hide(); // it stays alive for as long as it is shown
        }
        self.backdrop_size = (0, 0);
        self.keep_time();
        // After the window's own cleanup, give its memory back.
        Timer::single_shot(Duration::from_millis(300), give_memory_back);
    }

    /// The icon needs a tray to be in, which after logging in may only appear
    /// once this app is already running.
    fn watch_tray(&mut self) {
        if self.tray.is_some() || !system::has_tray() {
            return;
        }
        let Ok(tray) = Tray::new() else { return };
        tray.set_pt(self.pt);
        tray.on_open(|| later(App::show));
        tray.on_quit(|| {
            let _ = slint::quit_event_loop();
        });
        let _ = tray.show();
        self.tray = Some(tray);
    }

    fn paint_backdrop(&mut self) {
        let Some(window) = &self.window else { return };
        let size = window.window().size();
        let size = (size.width, size.height);
        if size == self.backdrop_size || size.0 == 0 || size.1 == 0 {
            return;
        }
        if let Some(image) = backdrop(size.0, size.1) {
            window.set_backdrop(image);
            self.backdrop_size = size;
        }
    }

    // --------------------------------------------------------- microphone

    fn toggle(&mut self) {
        if self.running.is_some() {
            self.turn_off();
        } else {
            self.turn_on();
        }
        self.settings.active = self.running.is_some();
        self.settings.save();
    }

    fn turn_on(&mut self) {
        self.error.clear();
        self.cable_missing = false;
        let output = match Output::start(self.bridge.clone(), |error| later(move |app| app.sound_lost(&error))) {
            Ok(output) => output,
            Err(Failure::CableMissing) => {
                self.cable_missing = true;
                return self.fail(self.say(
                    "This system needs a free virtual audio cable, installed once. Get it, restart the computer if \
                     asked, and turn the microphone on.",
                    "Este sistema precisa de um cabo de áudio virtual, grátis, instalado uma vez só. Baixe, reinicie o \
                     computador se ele pedir e ligue o microfone.",
                ));
            }
            Err(Failure::Other(error)) => {
                let what = self.say("Failed to create the virtual microphone", "Falha ao criar o microfone virtual");
                return self.fail(format!("{what}: {error}"));
            }
        };
        let port = self.settings.port;
        let on_event = |event| later(move |app| app.on_event(event));
        let server = match Server::start(port, self.bridge.clone(), self.pairings.clone(), on_event) {
            Ok(server) => server,
            Err(error) => {
                let what = self.say("Failed to start on port", "Erro ao iniciar na porta");
                return self.fail(format!("{what} {port}: {error}"));
            }
        };
        self.running = Some(Running { server, output, _advertiser: None });
        self.addresses = system::addresses();
        self.advertise();
        self.set_state(State::Waiting);
        self.keep_time();
    }

    fn turn_off(&mut self) {
        self.test = None;
        self.phone_listens = false;
        self.share_sound();
        if let Some(Running { server, output, _advertiser }) = self.running.take() {
            drop(server); // first, so the phone hears about it
            drop(output);
        }
        self.bridge.clear();
        self.clear_meter();
        self.set_state(State::Off);
        self.keep_time();
    }

    fn fail(&mut self, message: String) {
        self.turn_off();
        self.note(message.clone());
        self.error = message;
        self.show_state();
    }

    fn sound_lost(&mut self, error: &str) {
        if self.running.is_some() {
            let what = self.say("The system audio stopped", "O áudio do sistema parou");
            self.fail(format!("{what}: {error}"));
        }
    }

    /// From the button, the shortcut or the `openmic mute` command.
    pub fn toggle_mute(&mut self) {
        if matches!(self.state, State::Connected(_)) {
            audio::play_chime(self.bridge.toggle_mute());
            self.show_state();
        }
    }

    fn set_mute_key(&mut self, key: String) {
        self.settings.mute_key = key;
        self.save_soon();
        self.listen_for_mute_key();
        self.show_state();
    }

    fn listen_for_mute_key(&mut self) {
        self.mute_key = None; // the old one first, or they could clash
        self.mute_key_problem.clear();
        let Some(shortcut) = Shortcut::parse(&self.settings.mute_key) else { return };
        let on_problem = |problem| later(move |app| app.mute_key_failed(problem));
        match hotkey::Listener::start(shortcut, || later(App::toggle_mute), on_problem) {
            Ok(listener) => self.mute_key = Some(listener),
            Err(problem) => self.mute_key_failed(problem),
        }
    }

    fn mute_key_failed(&mut self, problem: hotkey::Problem) {
        self.mute_key = None;
        self.mute_key_problem = match problem {
            hotkey::Problem::Unsupported => self.say(
                "This desktop doesn't let programs hear keys. Make a shortcut in its settings that runs: openmic mute",
                "Este sistema não deixa os programas ouvirem teclas. Crie um atalho nos ajustes dele que rode: openmic mute",
            ),
            hotkey::Problem::OnlyKeys => self.say(
                "This desktop doesn't offer the mouse, nor Ctrl, Shift or Alt alone. Choose another key.",
                "Este sistema não aceita o mouse, nem Ctrl, Shift ou Alt sozinhos. Escolha outra tecla.",
            ),
            hotkey::Problem::Other(error) => {
                self.say(&format!("It is not working: {error}"), &format!("Não está funcionando: {error}"))
            }
        };
        self.show_state();
    }

    /// Starts or stops sending this computer's sound, as the phone asked.
    fn share_sound(&mut self) {
        self.speaker = None; // first, as it gives the usual speakers back
        let mut state = SHARE_STARTING;
        if let (true, Some(running)) = (self.phone_listens, &self.running) {
            let feed = running.server.feed();
            let on_lost = |error: String| later(move |app| app.sharing_failed(&error));
            state = SHARE_UNSUPPORTED;
            if audio::can_share() {
                match Speaker::start(self.settings.speakers_too, move |packet| feed.send(packet), on_lost) {
                    Ok(speaker) => {
                        self.speaker = Some(speaker);
                        state = SHARE_ON;
                    }
                    Err(error) => return self.sharing_failed(&error),
                }
            }
        }
        self.bridge.sharing.store(state, Relaxed);
        self.show_state();
    }

    /// Tried again before long, for as long as the phone asks.
    fn sharing_failed(&mut self, error: &str) {
        self.speaker = None;
        self.bridge.sharing.store(SHARE_FAILED, Relaxed);
        let what = self.say("Could not send the sound to the phone", "Não foi possível mandar o som para o celular");
        self.note(format!("{what}: {error}"));
    }

    /// Plays the person's own voice back, as others would hear it.
    fn toggle_test(&mut self) {
        self.error.clear();
        if self.test.take().is_none() {
            match Monitor::start(self.bridge.clone(), |error| later(move |app| app.test_failed(&error))) {
                Ok(test) => self.test = Some(test),
                Err(error) => return self.test_failed(&error),
            }
        }
        self.show_state();
    }

    fn test_failed(&mut self, error: &str) {
        self.test = None;
        self.error = self.say(
            &format!("Could not play on this computer: {error}"),
            &format!("Não foi possível tocar neste computador: {error}"),
        );
        self.show_state();
    }

    fn advertise(&mut self) {
        let Some(running) = &mut self.running else { return };
        running._advertiser = None;
        if let Some(address) = self.addresses.first() {
            match Advertiser::start(self.settings.port, *address) {
                Ok(advertiser) => running._advertiser = Some(advertiser),
                // Typing the address still works.
                Err(error) => eprintln!("Could not announce this computer: {error}"),
            }
        }
    }

    fn on_event(&mut self, event: Event) {
        if self.running.is_none() {
            return; // from a server that was just turned off
        }
        match event {
            Event::PairingRequest { address, pin } => {
                let what = self.say("Pairing request from", "Pedido de emparelhamento de");
                self.note(format!("{what} {}", address.ip()));
                self.set_state(State::Pairing(pin));
            }
            Event::Connected { address, name } => {
                let what = self.say("Connected", "Conectado");
                self.note(format!("{what}: {name} ({})", address.ip()));
                self.set_state(State::Connected(name));
                self.show_phones();
            }
            Event::Muted => self.show_state(),
            Event::Listening(on) => {
                self.phone_listens = on;
                self.share_sound();
            }
            Event::Disconnected { address } => {
                let what = self.say("Disconnected", "Desconectado");
                self.note(format!("{what}: {}", address.ip()));
                self.test = None;
                self.clear_meter();
                self.set_state(State::Waiting);
            }
        }
    }

    // ------------------------------------------------------------- timers

    /// Only what is on screen needs refreshing.
    fn keep_time(&mut self) {
        if self.window.is_some() && self.running.is_some() {
            self.meter_timer.start(TimerMode::Repeated, Duration::from_millis(40), || with(App::move_meter));
            self.stats_timer.start(TimerMode::Repeated, Duration::from_secs(1), || with(App::show_state));
            self.listeners_timer.start(TimerMode::Repeated, Duration::from_secs(3), || with(App::look_for_listeners));
        } else {
            self.meter_timer.stop();
            self.stats_timer.stop();
            self.listeners_timer.stop();
        }
    }

    fn move_meter(&mut self) {
        if matches!(self.state, State::Connected(_)) {
            for i in 1..BARS {
                self.levels.set_row_data(i - 1, self.levels.row_data(i).unwrap_or(0.0));
            }
            self.levels.set_row_data(BARS - 1, self.bridge.level());
        }
    }

    /// On its own thread, as asking the system can take a moment.
    fn look_for_listeners(&mut self) {
        let Some(running) = &self.running else { return };
        if self.looking || !matches!(self.state, State::Connected(_)) {
            return;
        }
        self.looking = true;
        let microphone = running.output.microphone;
        std::thread::spawn(move || {
            let found = audio::listeners(microphone).unwrap_or_default();
            later(|app| {
                app.looking = false;
                app.listeners = found;
                app.show_state();
            });
        });
    }

    fn clear_meter(&mut self) {
        self.levels.set_vec(vec![0.0; BARS]);
    }

    fn every_ten_seconds(&mut self) {
        if let Some(mute_key) = &self.mute_key {
            mute_key.refresh();
        }
        self.watch_tray();
        // The system's audio may start after this app does, or restart.
        if self.settings.active && self.running.is_none() && !self.cable_missing {
            self.turn_on();
        }
        if audio::can_share() && self.phone_listens && self.speaker.as_ref().is_none_or(Speaker::is_outdated) {
            self.share_sound();
        }
        // WiFi often comes up after this app does, or changes address later.
        let addresses = system::addresses();
        if self.running.is_some() && addresses != self.addresses {
            self.addresses = addresses;
            self.advertise();
            self.show_state();
        }
    }

    // ----------------------------------------------------------- settings

    /// Soon, as a slider being dragged changes many times a second. The
    /// computer may be turned off without this app ever being closed.
    fn save_soon(&self) {
        self.save_timer.start(TimerMode::SingleShot, Duration::from_millis(500), || with(|app| app.settings.save()));
    }

    fn set_volume(&mut self, percent: i32) {
        self.settings.gain_percent = percent.clamp(0, 500) as u32;
        self.bridge.set_gain(self.settings.gain_percent);
        self.save_soon();
        if let Some(window) = &self.window {
            window.set_volume(percent);
        }
    }

    fn set_denoise(&mut self, on: bool) {
        self.settings.noise_suppression = on;
        self.bridge.denoise.store(on, Relaxed);
        self.save_soon();
        if let Some(window) = &self.window {
            window.set_denoise(on);
        }
    }

    fn set_voice_only(&mut self, on: bool) {
        self.settings.voice_only = on;
        self.bridge.voice_only.store(on, Relaxed);
        self.save_soon();
        if let Some(window) = &self.window {
            window.set_voice_only(on);
        }
    }

    fn set_studio(&mut self, on: bool) {
        self.settings.studio = on;
        self.bridge.studio.store(on, Relaxed);
        self.save_soon();
        if let Some(window) = &self.window {
            window.set_studio(on);
        }
    }

    fn set_speakers_too(&mut self, on: bool) {
        self.settings.speakers_too = on;
        self.save_soon();
        if let Some(window) = &self.window {
            window.set_speakers_too(on);
        }
        if self.speaker.is_some() {
            self.share_sound();
        }
    }

    fn set_autostart(&mut self, on: bool) {
        if let Err(error) = system::set_enabled(on) {
            let what = self.say("Failed to configure autostart", "Falha ao configurar o início automático");
            self.note(format!("{what}: {error}"));
        }
        if let Some(window) = &self.window {
            window.set_autostart(system::is_enabled());
        }
    }

    fn set_port(&mut self, port: u16) {
        self.settings.port = port;
        self.save_soon();
        if let Some(window) = &self.window {
            window.set_port(port.into());
        }
    }

    fn update(&mut self) {
        match self.update {
            Update::Checking => {}
            Update::Installed => {
                RESTART.store(true, Relaxed);
                let _ = slint::quit_event_loop();
            }
            Update::Idle => {
                self.update = Update::Checking;
                self.show_state();
                std::thread::spawn(|| {
                    let result = updater::update();
                    later(|app| app.updated(result));
                });
            }
        }
    }

    /// Gets a new version ready by itself, now and every few hours. It takes
    /// over the next time the app starts, so a call is never interrupted.
    fn update_quietly(&mut self) {
        if !updater::is_managed() || self.update == Update::Installed {
            return;
        }
        self.update_timer.start(TimerMode::SingleShot, Duration::from_secs(6 * 3600), || with(App::update_quietly));
        if self.update == Update::Idle {
            self.update = Update::Checking;
            self.show_state();
            std::thread::spawn(|| {
                let result = updater::update();
                later(|app| match result {
                    Ok(true) => app.updated(result),
                    _ => {
                        app.update = Update::Idle; // nobody asked, so nobody is told
                        app.show_state();
                    }
                });
            });
        }
    }

    fn updated(&mut self, result: Result<bool, String>) {
        self.update = if result == Ok(true) { Update::Installed } else { Update::Idle };
        self.note(match result {
            Ok(true) => self.say(
                "Updated. Restart OpenMic to use the new version.",
                "Atualizado. Reinicie o OpenMic para usar a versão nova.",
            ),
            Ok(false) => self.say("OpenMic is already up to date.", "O OpenMic já está atualizado."),
            Err(error) => {
                self.say(&format!("Could not update: {error}"), &format!("Não foi possível atualizar: {error}"))
            }
        });
    }

    // ------------------------------------------------------------ showing

    fn set_state(&mut self, state: State) {
        if !matches!(state, State::Connected(_)) {
            self.listeners.clear();
        }
        self.state = state;
        self.show_state();
    }

    fn note(&mut self, line: String) {
        if self.log.back() == Some(&line) {
            return self.show_state();
        }
        self.log.push_back(line);
        while self.log.len() > LOG_LINES {
            self.log.pop_front();
        }
        self.show_state();
    }

    fn show_phones(&self) {
        let Some(window) = &self.window else { return };
        let phones: Vec<Phone> = lock(&self.pairings)
            .list()
            .map(|(id, name)| Phone { id: id.into(), name: name.into() })
            .collect();
        window.set_phones(Rc::new(VecModel::from(phones)).into());
    }

    fn show_state(&mut self) {
        let Some(window) = &self.window else { return };
        let stats = self.bridge.stats();
        let muted = self.bridge.mute().on;
        let microphone = self.running.as_ref().map_or("", |running| running.output.microphone);
        let first = self.addresses.first().map_or("?".to_owned(), Ipv4Addr::to_string);
        let (status, hint) = match &self.state {
            State::Off => (
                self.say("Microphone off", "Microfone desligado"),
                self.say("Click the microphone to turn it on", "Clique no microfone para ligar"),
            ),
            State::Waiting => (
                self.say("Waiting for the phone", "Aguardando o celular"),
                self.say(
                    &format!("Open OpenMic on the phone and pick this computer, or type {first}"),
                    &format!("Abra o OpenMic no celular e escolha este computador, ou digite {first}"),
                ),
            ),
            State::Pairing(_) => (self.say("Confirm this PIN on the phone", "Confirme este PIN no celular"), String::new()),
            State::Connected(name) if !stats.receiving && window.get_connected() => (
                self.say(&format!("No audio from {name}"), &format!("Sem áudio de {name}")),
                self.say(
                    "The phone stopped sending. Check its WiFi and the app.",
                    "O celular parou de enviar. Confira o WiFi e o app.",
                ),
            ),
            State::Connected(name) if muted => (
                self.say(&format!("Muted: {name}"), &format!("Mudo: {name}")),
                self.say("Nobody hears you", "Ninguém está te ouvindo"),
            ),
            State::Connected(name) => (
                self.say(&format!("On air: {name}"), &format!("No ar: {name}")),
                self.who_is_listening(microphone),
            ),
        };
        let text = SharedString::from;
        window.set_status(text(status));
        window.set_hint(text(hint));
        window.set_pin(match &self.state {
            State::Pairing(pin) => text(pin.clone()),
            _ => SharedString::new(),
        });
        window.set_error(text(self.error.clone()));
        window.set_sharing(self.speaker.is_some());
        window.set_muted(muted);
        let mute_key = Shortcut::parse(&self.settings.mute_key).map(|key| key.describe(self.pt));
        window.set_mute_key(text(mute_key.unwrap_or_default()));
        window.set_mute_key_problem(text(self.mute_key_problem.clone()));
        window.set_testing(self.test.is_some());
        window.set_need_cable(self.cable_missing);
        window.set_can_update(updater::is_managed());
        window.set_update_ready(self.update == Update::Installed);
        window.set_update_enabled(self.update != Update::Checking);
        window.set_update_label(text(match self.update {
            Update::Idle => self.say("Check for updates", "Buscar atualização"),
            Update::Checking => self.say("Checking...", "Buscando..."),
            Update::Installed => self.say("Restart to finish updating", "Reiniciar para concluir"),
        }));
        window.set_on(self.running.is_some());
        window.set_connected(matches!(self.state, State::Connected(_)));
        window.set_quality(if stats.receiving { text(self.describe(&stats)) } else { SharedString::new() });
        let addresses: Vec<String> = self.addresses.iter().map(Ipv4Addr::to_string).collect();
        window.set_addresses(text(addresses.join(", ")));
        window.set_log(text(self.log.iter().cloned().collect::<Vec<_>>().join("\n")));
    }

    fn who_is_listening(&self, microphone: &str) -> String {
        let mut apps: Vec<&str> = self.listeners.iter().filter(|l| l.ours).map(|l| l.app.as_str()).collect();
        apps.sort_unstable();
        apps.dedup();
        if let [first, rest @ ..] = apps.as_slice() {
            let more = if rest.is_empty() { String::new() } else { format!(" +{}", rest.len()) };
            return self.say(
                &format!("{first}{more} is using this microphone"),
                &format!("{first}{more} está usando este microfone"),
            );
        }
        match self.listeners.first() {
            Some(Listener { app, device, .. }) => self.say(
                &format!("{app} is using another microphone ({device}). Change it to “{microphone}” there."),
                &format!("{app} está usando outro microfone ({device}). Troque para “{microphone}” nele."),
            ),
            None => self.say(
                &format!("Choose “{microphone}” as the microphone in your call app"),
                &format!("Escolha “{microphone}” como microfone no app da chamada"),
            ),
        }
    }

    fn describe(&self, stats: &Stats) -> String {
        let quality = if stats.loss_percent < 1.0 && stats.buffer_ms <= 80 {
            self.say("Good connection", "Conexão boa")
        } else if stats.loss_percent < 5.0 {
            self.say("Unstable connection", "Conexão instável")
        } else {
            self.say("Poor connection", "Conexão ruim")
        };
        let lost = self.say("lost", "perdido");
        format!("{quality} · {:.0} kbps · {:.1}% {lost}", stats.bitrate_kbps, stats.loss_percent)
    }
}

/// The artwork filling the given size, keeping its right side in view.
/// Stretched here because the window's own stretching shows square pixels.
fn backdrop(width: u32, height: u32) -> Option<Image> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(include_bytes!("../assets/backdrop.png"))).read_info().ok()?;
    let mut art = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut art).ok()?;
    let (from_w, from_h) = (info.width as usize, info.height as usize);
    let scale = (width as f32 / from_w as f32).max(height as f32 / from_h as f32);
    let skipped = from_w as f32 * scale - width as f32;
    // For each pixel: the two neighbours in the artwork, and how far between.
    let place = |at: f32, count: usize| {
        let at = ((at + 0.5) / scale - 0.5).clamp(0.0, count as f32 - 1.0);
        let low = at as usize;
        (low, (low + 1).min(count - 1), ((at - low as f32) * 256.0) as u32)
    };
    let columns: Vec<_> = (0..width).map(|x| place(x as f32 + skipped, from_w)).collect();
    let mut buffer = SharedPixelBuffer::<Rgb8Pixel>::new(width, height);
    for (y, row) in buffer.make_mut_slice().chunks_exact_mut(width as usize).enumerate() {
        let (top, bottom, down) = place(y as f32, from_h);
        for (pixel, &(left, right, across)) in row.iter_mut().zip(&columns) {
            let channel = |c: usize| {
                let at = |line: usize, column: usize| u32::from(art[(line * from_w + column) * 3 + c]);
                let mix = |a: u32, b: u32, part: u32| a * (256 - part) + b * part;
                let above = mix(at(top, left), at(top, right), across);
                let below = mix(at(bottom, left), at(bottom, right), across);
                (mix(above, below, down) >> 16) as u8
            };
            *pixel = Rgb8Pixel { r: channel(0), g: channel(1), b: channel(2) };
        }
    }
    Some(Image::from_rgb8(buffer))
}

/// Most of what the window leaves behind is its code, which the system would
/// keep in memory for a next time that may never come.
fn give_memory_back() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        extern "C" {
            fn malloc_trim(keep: usize) -> i32;
            fn madvise(address: *mut std::ffi::c_void, length: usize, advice: i32) -> i32;
        }
        const DONTNEED: i32 = 4;
        // Safety: part of glibc, callable at any time.
        unsafe { malloc_trim(0) };
        let (Ok(maps), Ok(program)) = (std::fs::read_to_string("/proc/self/maps"), std::fs::read_link("/proc/self/exe"))
        else {
            return;
        };
        let program = program.to_string_lossy();
        for line in maps.lines().filter(|line| line.contains(" r-xp ") && line.ends_with(&*program)) {
            let range = line.split(' ').next().and_then(|range| range.split_once('-'));
            let Some((Ok(start), Ok(end))) =
                range.map(|(a, b)| (usize::from_str_radix(a, 16), usize::from_str_radix(b, 16)))
            else {
                continue;
            };
            // Safety: code is never written to, so whatever is needed again is
            // simply read back from the program's file.
            unsafe { madvise(start as *mut _, end - start, DONTNEED) };
        }
    }
}

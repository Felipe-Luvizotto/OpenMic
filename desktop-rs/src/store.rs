//! Paired phones and preferences, in `~/.config/openmic`.

use crate::protocol::Id;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn config_dir() -> PathBuf {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    PathBuf::from(home.unwrap_or_default()).join(".config").join("openmic")
}

fn load<T: DeserializeOwned + Default>(path: &Path) -> T {
    std::fs::read(path).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default()
}

/// Written aside and renamed, so a crash can't leave half a file. Readable by
/// this user only: the pairings let a phone speak through this computer.
fn save<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let draft = path.with_extension("new");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&draft)?;
    file.write_all(&serde_json::to_vec_pretty(value)?)?;
    file.sync_all()?;
    std::fs::rename(draft, path)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Phone {
    pub name: String,
    token: String,
}

#[derive(Default)]
pub struct Pairings {
    path: PathBuf,
    phones: BTreeMap<String, Phone>,
}

fn hex(id: &Id) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}

impl Pairings {
    pub fn open(path: PathBuf) -> Self {
        Self { phones: load(&path), path }
    }

    fn save(&self) {
        if let Err(error) = save(&self.path, &self.phones) {
            eprintln!("Could not save the paired phones: {error}");
        }
    }

    pub fn add(&mut self, id: &Id, token: &Id, name: &str) {
        self.phones.insert(hex(id), Phone { name: name.into(), token: hex(token) });
        self.save();
    }

    pub fn knows(&self, id: &Id) -> bool {
        self.phones.contains_key(&hex(id))
    }

    /// The phone's name, if the token is the one it was given.
    pub fn verify(&self, id: &Id, token: &Id) -> Option<&str> {
        let phone = self.phones.get(&hex(id))?;
        // Compared in full, so the time taken tells nothing.
        let wrong = phone.token.bytes().zip(hex(token).bytes()).fold(0, |sum, (a, b)| sum | (a ^ b));
        (wrong == 0 && phone.token.len() == 32).then_some(phone.name.as_str())
    }

    pub fn remove(&mut self, id: &str) {
        self.phones.remove(id);
        self.save();
    }

    pub fn list(&self) -> impl Iterator<Item = (&str, &str)> {
        self.phones.iter().map(|(id, phone)| (id.as_str(), phone.name.as_str()))
    }
}

/// The same file the previous version of the app used.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub port: u16,
    pub gain_percent: u32,
    pub noise_suppression: bool,
    pub voice_only: bool,
    pub studio: bool,
    /// While the phone plays this computer's sound, play it here as well.
    pub speakers_too: bool,
    /// Mutes and unmutes from anywhere. Empty for none.
    pub mute_key: String,
    /// Whether the microphone was on when the app was last closed.
    pub active: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            port: 45820,
            gain_percent: 100,
            noise_suppression: true,
            voice_only: true,
            studio: true,
            speakers_too: false,
            mute_key: String::new(),
            active: false,
        }
    }
}

impl Settings {
    fn path() -> PathBuf {
        config_dir().join("settings.json")
    }

    pub fn load() -> Self {
        load(&Self::path())
    }

    pub fn save(&self) {
        if let Err(error) = save(&Self::path(), self) {
            eprintln!("Could not save the settings: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temporary(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("openmic-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder.join("phones.json")
    }

    #[test]
    fn pairings_survive_a_restart_and_check_the_token() {
        let path = temporary("pair");
        let (id, token) = ([1; 16], [2; 16]);
        Pairings::open(path.clone()).add(&id, &token, "Pixel");
        let mut store = Pairings::open(path.clone());
        assert_eq!(store.verify(&id, &token), Some("Pixel"));
        assert_eq!(store.verify(&id, &[3; 16]), None);
        assert_eq!(store.verify(&[9; 16], &token), None);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        store.remove(&hex(&id));
        assert!(!Pairings::open(path).knows(&id));
    }

    #[test]
    fn a_damaged_file_means_no_pairings() {
        let path = temporary("damaged");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"{nope").unwrap();
        assert_eq!(Pairings::open(path).list().count(), 0);
    }

    #[test]
    fn reads_the_settings_of_the_python_version() {
        let old = r#"{"port": 5000, "gain_percent": 150, "noise_suppression": false, "voice_only": true, "active": true}"#;
        let settings: Settings = serde_json::from_str(old).unwrap();
        assert_eq!((settings.port, settings.gain_percent, settings.active), (5000, 150, true));
    }
}

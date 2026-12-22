//! Replaces this program with the latest one published.
//!
//! GitHub builds every change to `main` and publishes it under one fixed
//! address, with a list of what it holds: the number of the build on the
//! first line, then `<sha256>  <file>` for each file. The system's own `curl`
//! and `tar` do the work, so the app carries neither.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

const PUBLISHED: &str = "https://github.com/Felipe-Luvizotto/OpenMic/releases/download/desktop-latest";

/// Which build this is. Missing when built by hand, which never updates.
pub const BUILD: Option<&str> = option_env!("OPENMIC_BUILD");

/// Left by the installer. A copy without it belongs to someone else, such as
/// the system's package manager.
const MARK: &str = "installed-by-openmic";

fn archive() -> String {
    format!("openmic-{}-{}.tar.gz", std::env::consts::OS, std::env::consts::ARCH)
}

fn folder() -> Option<PathBuf> {
    // Not the link in ~/.local/bin.
    Some(std::env::current_exe().ok()?.canonicalize().ok()?.parent()?.to_owned())
}

pub fn is_managed() -> bool {
    BUILD.is_some() && folder().is_some_and(|folder| folder.join(MARK).exists())
}

fn run(program: &str, args: &[&str]) -> Result<Vec<u8>, String> {
    // Windows has its own; others that may be installed read paths differently.
    let system = std::env::var_os("SystemRoot").map(|root| PathBuf::from(root).join("System32").join(program));
    let mut command = Command::new(system.filter(|_| cfg!(windows)).unwrap_or_else(|| program.into()));
    command.args(args);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // no console flash
    let output = command.output().map_err(|error| format!("{program}: {error}"))?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    let error = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    Err(if error.is_empty() { format!("{program} failed") } else { error })
}

fn download(url: &str, more: &[&str]) -> Result<Vec<u8>, String> {
    let common = ["--fail", "--silent", "--show-error", "--location", "--connect-timeout", "20", "--max-time", "600"];
    run("curl", &[&common, more, &[url]].concat())
}

/// The build published in `list`, and the checksum of `file`.
fn read_list<'a>(list: &'a str, file: &str) -> Option<(u64, &'a str)> {
    let mut lines = list.lines();
    let build = lines.next()?.trim().parse().ok()?;
    let sum = lines.find_map(|line| line.split_once("  ").filter(|(_, name)| *name == file))?.0;
    Some((build, sum))
}

/// Installs a newer version if there is one; it is used from the next start.
pub fn update() -> Result<bool, String> {
    let folder = folder().ok_or("where is this program?")?;
    let mine = BUILD.and_then(|build| build.parse().ok()).unwrap_or(0);
    update_from(&std::env::var("OPENMIC_UPDATES").unwrap_or_else(|_| PUBLISHED.into()), &folder, mine)
}

fn update_from(address: &str, folder: &Path, mine: u64) -> Result<bool, String> {
    let list = download(&format!("{address}/builds.txt"), &[])?;
    let list = String::from_utf8_lossy(&list);
    let archive = archive();
    let (build, sum) = read_list(&list, &archive).ok_or("no version for this computer was published")?;
    if build <= mine {
        return Ok(false);
    }
    // On the same disk as the program, so moving into place can't stop halfway.
    let fresh = folder.join("update");
    let _ = std::fs::remove_dir_all(&fresh);
    std::fs::create_dir_all(&fresh).map_err(|e| e.to_string())?;
    let result = fetch(address, &archive, sum, &fresh).and_then(|()| replace(folder, &fresh));
    let _ = std::fs::remove_dir_all(&fresh);
    result.map(|()| true)
}

fn fetch(address: &str, archive: &str, sum: &str, fresh: &Path) -> Result<(), String> {
    let file = fresh.with_file_name(archive);
    let path = file.to_string_lossy();
    let result = download(&format!("{address}/{archive}"), &["--output", &path]).and_then(|_| {
        let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
        let found: String = Sha256::digest(&bytes).iter().map(|byte| format!("{byte:02x}")).collect();
        if found != sum {
            return Err("the download was damaged; try again".into());
        }
        run("tar", &["-xzf", &path, "-C", &fresh.to_string_lossy()])
    });
    let _ = std::fs::remove_file(&file);
    result.map(drop)
}

/// Windows can't overwrite a program while it runs, but can rename it.
fn replace(folder: &Path, fresh: &Path) -> Result<(), String> {
    let files: Vec<_> = std::fs::read_dir(fresh).and_then(Iterator::collect).map_err(|e| e.to_string())?;
    let mut done: Vec<(PathBuf, PathBuf)> = Vec::new();
    for file in files {
        let target = folder.join(file.file_name());
        let old = folder.join(format!("{}.old", file.file_name().to_string_lossy()));
        let _ = std::fs::remove_file(&old);
        let had = target.exists();
        let moved = if had { std::fs::rename(&target, &old) } else { Ok(()) };
        if had && moved.is_ok() {
            done.push((target.clone(), old));
        }
        if let Err(error) = moved.and_then(|()| std::fs::rename(file.path(), &target)) {
            // Half an update may not even start: go back to the old version.
            for (target, old) in done.iter().rev() {
                let _ = std::fs::rename(old, target);
            }
            return Err(error.to_string());
        }
    }
    Ok(())
}

/// Removes what the last update replaced.
pub fn clean_up() {
    let Some(files) = folder().filter(|_| is_managed()).and_then(|folder| std::fs::read_dir(folder).ok()) else {
        return;
    };
    for path in files.flatten().map(|file| file.path()) {
        if path.extension().is_some_and(|extension| extension == "old") {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Removes everything the installer made. The settings stay.
#[cfg(unix)]
pub fn uninstall() -> Result<(), String> {
    let folder = folder().filter(|folder| folder.join(MARK).exists());
    let folder = folder.ok_or("this copy was not installed by OpenMic's installer; remove it the way you installed it")?;
    let home = PathBuf::from(std::env::var_os("HOME").ok_or("where is your home folder?")?);
    for file in [
        ".local/bin/openmic",
        ".local/share/applications/openmic.desktop",
        ".local/share/icons/openmic.png",
        ".config/autostart/openmic.desktop",
        "Library/LaunchAgents/dev.openmic.desktop.plist",
    ] {
        let _ = std::fs::remove_file(home.join(file));
    }
    let _ = std::fs::remove_dir_all(home.join("Applications/OpenMic.app"));
    std::fs::remove_dir_all(folder).map_err(|error| error.to_string())?;
    println!("OpenMic removed. Settings and paired phones are still in ~/.config/openmic.");
    Ok(())
}

#[cfg(windows)]
pub fn uninstall() -> Result<(), String> {
    Err("run uninstall.ps1 in the program's folder".into()) // a running program can't delete itself
}

/// Windows can't delete the Python version while it is handing over to this
/// one, so that is left for here.
pub fn remove_old_version() {
    #[cfg(windows)]
    if let Some(old) = std::env::var_os("LOCALAPPDATA").map(|folder| PathBuf::from(folder).join("OpenMic")) {
        // Only ever delete a folder the previous installer made.
        let ours = std::fs::read_to_string(old.join(".git/config")).is_ok_and(|text| text.contains("managed = true"));
        if is_managed() && ours {
            let _ = run("cmd", &["/c", "rmdir", "/s", "/q", &old.to_string_lossy()]);
        }
    }
}

/// Opens the program again, which waits for this copy to be gone.
pub fn restart() {
    if let Some(error) = folder()
        .map(|folder| folder.join(format!("openmic{}", std::env::consts::EXE_SUFFIX)))
        .and_then(|program| Command::new(program).arg("--restarted").spawn().err())
    {
        eprintln!("Could not restart: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn published(dir: &Path, build: u64, contents: &str, damaged: bool) -> String {
        let site = dir.join("site");
        std::fs::create_dir_all(site.join("in")).unwrap();
        std::fs::write(site.join("in/openmic"), contents).unwrap();
        std::fs::write(site.join("in/library"), "new library").unwrap();
        let file = site.join(archive());
        let inside = site.join("in");
        run("tar", &["-czf", &file.to_string_lossy(), "-C", &inside.to_string_lossy(), "openmic", "library"]).unwrap();
        let sum: String = Sha256::digest(std::fs::read(&file).unwrap()).iter().map(|b| format!("{b:02x}")).collect();
        let sum = if damaged { "0".repeat(64) } else { sum };
        std::fs::write(site.join("builds.txt"), format!("{build}\n{sum}  {}\n", archive())).unwrap();
        format!("file://{}{}", if cfg!(windows) { "/" } else { "" }, site.display().to_string().replace('\\', "/"))
    }

    fn installed(name: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("openmic-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let app = dir.join("app");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join("openmic"), "old").unwrap();
        (dir, app)
    }

    #[test]
    fn a_newer_version_replaces_this_one() {
        let (dir, app) = installed("newer");
        let address = published(&dir, 8, "new", false);
        assert_eq!(update_from(&address, &app, 7), Ok(true));
        assert_eq!(std::fs::read_to_string(app.join("openmic")).unwrap(), "new");
        assert_eq!(std::fs::read_to_string(app.join("library")).unwrap(), "new library");
        assert!(!app.join("update").exists() && !app.join(archive()).exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_same_version_is_left_alone() {
        let (dir, app) = installed("same");
        let address = published(&dir, 7, "new", false);
        assert_eq!(update_from(&address, &app, 7), Ok(false));
        assert_eq!(std::fs::read_to_string(app.join("openmic")).unwrap(), "old");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_damaged_download_changes_nothing() {
        let (dir, app) = installed("damaged");
        let address = published(&dir, 8, "new", true);
        assert!(update_from(&address, &app, 7).is_err());
        assert_eq!(std::fs::read_to_string(app.join("openmic")).unwrap(), "old");
        assert_eq!(std::fs::read_dir(&app).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

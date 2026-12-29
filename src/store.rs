//! One folder of text files. The app, the command line and any text editor all work on the same ones.
//!
//! ```text
//! home.profile
//! grooves/campfire.groove
//! themes/miami.theme
//! rooms/bedroom.room
//! templates/flicker.groove
//! ```

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Folder {
    Profiles,
    Grooves,
    Themes,
    Rooms,
    Templates,
}

impl Folder {
    pub const ALL: [Folder; 5] = [Folder::Profiles, Folder::Grooves, Folder::Themes, Folder::Rooms, Folder::Templates];

    /// Its name in web addresses, and on disk for all but profiles, which sit at the top.
    pub fn name(self) -> &'static str {
        match self {
            Folder::Profiles => "profiles",
            Folder::Grooves => "grooves",
            Folder::Themes => "themes",
            Folder::Rooms => "rooms",
            Folder::Templates => "templates",
        }
    }

    pub fn ending(self) -> &'static str {
        match self {
            Folder::Profiles => "profile",
            Folder::Grooves | Folder::Templates => "groove",
            Folder::Themes => "theme",
            Folder::Rooms => "room",
        }
    }

    pub fn find(name: &str) -> Option<Folder> {
        Folder::ALL.into_iter().find(|folder| folder.name() == name)
    }
}

struct File {
    text: String,
    /// When it was last changed and how long it is, to notice when someone edits it.
    stamp: Stamp,
}

type Stamp = (Option<SystemTime>, u64);

pub struct Store {
    root: PathBuf,
    files: BTreeMap<(Folder, String), File>,
}

macro_rules! starters {
    ($($path:literal),* $(,)?) => { &[$(($path, include_str!(concat!("../starter/", $path)))),*] };
}

/// What a new home begins with.
const STARTERS: &[(&str, &str)] = starters![
    "home.profile", "guest.profile", "rooms/bedroom.room",
    "grooves/campfire.groove", "grooves/tide.groove", "grooves/aurora.groove", "grooves/storm.groove",
    "grooves/fireflies.groove", "grooves/friday-night.groove", "grooves/sunrise.groove",
    "templates/breathe.groove", "templates/flicker.groove", "templates/wave.groove", "templates/trade-places.groove",
    "themes/miami.theme", "themes/ember.theme", "themes/ocean.theme", "themes/candy.theme", "themes/forest.theme", "themes/moonlight.theme",
];

impl Store {
    /// Open the folder, and fill it with a few things to play if it's new.
    pub fn open(root: &Path) -> io::Result<Store> {
        if !root.join("home.profile").exists() {
            for (path, text) in STARTERS {
                let path = root.join(path);
                make_folder(path.parent().unwrap_or(root))?;
                if !path.exists() {
                    write_whole(&path, text)?;
                }
            }
        }
        let mut store = Store { root: root.into(), files: BTreeMap::new() };
        store.refresh();
        Ok(store)
    }

    fn folder(&self, folder: Folder) -> PathBuf {
        if folder == Folder::Profiles { self.root.clone() } else { self.root.join(folder.name()) }
    }

    fn path(&self, folder: Folder, id: &str) -> PathBuf {
        self.folder(folder).join(format!("{id}.{}", folder.ending()))
    }

    pub fn state(&self) -> PathBuf {
        self.root.join("state.json")
    }

    /// Pick up anything that was changed, added or removed by hand. Says whether there was any.
    pub fn refresh(&mut self) -> bool {
        let mut changed = false;
        let mut found = vec![];
        for folder in Folder::ALL {
            for entry in fs::read_dir(self.folder(folder)).into_iter().flatten().flatten() {
                let path = entry.path();
                let Some(id) = path.file_stem().and_then(|name| name.to_str()).filter(|name| is_name(name)) else { continue };
                if path.extension().is_none_or(|ending| ending != folder.ending()) {
                    continue;
                }
                let key = (folder, id.to_string());
                let stamp = stamp(&path);
                if self.files.get(&key).is_none_or(|file| file.stamp != stamp) && let Ok(text) = fs::read_to_string(&path) {
                    changed |= self.files.get(&key).is_none_or(|file| file.text != text);
                    self.files.insert(key.clone(), File { text, stamp });
                }
                found.push(key);
            }
        }
        let before = self.files.len();
        self.files.retain(|key, _| found.contains(key));
        changed || self.files.len() != before
    }

    pub fn text(&self, folder: Folder, id: &str) -> Option<&str> {
        self.files.get(&(folder, id.to_string())).map(|file| file.text.as_str())
    }

    pub fn list(&self, folder: Folder) -> impl Iterator<Item = (&str, &str)> {
        self.files.iter().filter(move |((one, _), _)| *one == folder).map(|((_, id), file)| (id.as_str(), file.text.as_str()))
    }

    pub fn put(&mut self, folder: Folder, id: &str, text: &str) -> io::Result<()> {
        if !is_name(id) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a file name"));
        }
        let path = self.path(folder, id);
        make_folder(&self.folder(folder))?;
        write_whole(&path, text)?;
        self.files.insert((folder, id.to_string()), File { text: text.into(), stamp: stamp(&path) });
        Ok(())
    }

    /// Take a file away. It waits in `.removed`, in case that was a mistake.
    pub fn remove(&mut self, folder: Folder, id: &str) -> io::Result<()> {
        if self.files.remove(&(folder, id.to_string())).is_some() {
            let bin = self.root.join(".removed");
            make_folder(&bin)?;
            fs::rename(self.path(folder, id), bin.join(format!("{id}.{}", folder.ending())))?;
        }
        Ok(())
    }

    /// Take a file away for good. Only for files that live on under another name.
    pub fn erase(&mut self, folder: Folder, id: &str) -> io::Result<()> {
        self.files.remove(&(folder, id.to_string()));
        fs::remove_file(self.path(folder, id))
    }

    /// A file name for a title that isn't taken yet: `rain`, `rain-2`, `rain-3`.
    pub fn free_name(&self, folder: Folder, title: &str) -> String {
        let base = Some(crate::lang::slug(title)).filter(|name| !name.is_empty()).unwrap_or("untitled".into());
        let free = |id: &String| !self.files.contains_key(&(folder, id.clone()));
        std::iter::once(base.clone()).chain((2..).map(|n| format!("{base}-{n}"))).find(free).unwrap_or(base)
    }
}

fn stamp(path: &Path) -> Stamp {
    fs::metadata(path).map_or((None, 0), |about| (about.modified().ok(), about.len()))
}

/// Letters, numbers and dashes only, so a name can never point outside the folder.
pub fn is_name(id: &str) -> bool {
    !id.is_empty() && id.len() <= 80 && !id.starts_with('-') && id.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_')
}

/// Write beside the file, then swap it in, so a power cut never leaves half a file.
pub fn write_whole(path: &Path, text: &str) -> io::Result<()> {
    let beside = path.with_extension("writing");
    fs::write(&beside, text)?;
    give(&beside);
    fs::rename(&beside, path)
}

/// In Docker, Groove runs as root. What it makes should still belong to whoever owns the folder,
/// so you can edit your own files.
fn give(path: &Path) {
    use std::os::unix::fs::{MetadataExt, chown};
    if let Some(folder) = path.parent().and_then(|folder| fs::metadata(folder).ok()) && folder.uid() != 0 {
        let _ = chown(path, Some(folder.uid()), Some(folder.gid()));
    }
}

fn make_folder(path: &Path) -> io::Result<()> {
    if !path.is_dir() {
        fs::create_dir_all(path)?;
        give(path);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_up_with_files_changed_by_hand() {
        let root = std::env::temp_dir().join(format!("groove-store-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let mut store = Store::open(&root).unwrap();
        assert_eq!(store.list(Folder::Grooves).count(), 7);
        assert!(store.text(Folder::Profiles, "home").unwrap().starts_with("profile Home"));
        assert!(!store.refresh());

        fs::write(root.join("grooves/rain.groove"), "groove Rain\n").unwrap();
        assert!(store.refresh());
        assert_eq!(store.text(Folder::Grooves, "rain"), Some("groove Rain\n"));
        assert_eq!(store.free_name(Folder::Grooves, "Rain"), "rain-2");

        store.put(Folder::Grooves, "rain", "groove Rain\ntempo 40\n").unwrap();
        assert!(!store.refresh(), "its own changes aren't news");
        store.remove(Folder::Grooves, "rain").unwrap();
        assert!(!root.join("grooves/rain.groove").exists() && root.join(".removed/rain.groove").exists());
        assert!(store.put(Folder::Grooves, "../home", "oops").is_err());

        fs::remove_file(root.join("grooves/tide.groove")).unwrap();
        assert!(store.refresh());
        assert_eq!(Store::open(&root).unwrap().list(Folder::Grooves).count(), 6, "removed starters stay away");
        fs::remove_dir_all(&root).unwrap();
    }
}

//! The launcher's save section: the saves kept in `<game>\Saves` (zips and folders, the same
//! place the fork's F1 menu lists for IMPORT SAVE), and putting one in place of the game's.
//!
//! The game's saves are save containers in
//! `<data>\7952987A\saves\0009000000000001\00000000-0000-0000-0000-00007952987a`, one folder
//! per container (`<name>~<FNV-1a of the name>`) holding committed versions `v<N>` (blobs `0`,
//! `1`, `manifest`), as VIctory's `xgamesave.rs` writes them. Story saves are the `SARC<slot>`
//! containers; `Player~` and `SettingsProfileSettings~` are the profile and the settings.
//!
//! Two kinds of saves: the fun saves, added by hand (`<game>\Saves\*.zip` and folders), and the
//! real-progress saves (`<game>\Saves\Progression\<name>`), each started with "Nouvelle partie".
//! A file in the game's data folder ([`ACTIVE_FILE`]) says which one is in the game now; the game's
//! containers are copied back into a real-progress save before anything replaces them (and when the
//! launcher opens), so its progress is never lost.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::os::windows::process::CommandExt;

const TITLE: &str = "7952987A";
const USER: &str = "0009000000000001";
const SCID: &str = "00000000-0000-0000-0000-00007952987a";
/// The settings container: never taken from another player's save (the fork's rule).
const SETTINGS: &str = "SettingsProfileSettings";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// The profile container: dropped for a new game, so the game makes a fresh one.
const PLAYER: &str = "Player";
/// The real-progress saves' folder in `<game>\Saves`.
pub const PROGRESS_DIR: &str = "Progression";
/// In the game's data folder: which save is in the game now (`progress<TAB><name>` or `fun<TAB><name>`).
const ACTIVE_FILE: &str = "vta-launcher-active.txt";

/// `%LOCALAPPDATA%\victory\data\7952987A` (or under `VICTORY_HOME`).
pub fn title_data() -> Option<PathBuf> {
    let home = std::env::var_os("VICTORY_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("victory")))?;
    Some(home.join("data").join(TITLE))
}

/// The folder the game's containers are in.
pub fn containers_root(data: &Path) -> PathBuf {
    data.join("saves").join(USER).join(SCID)
}

/// `<name>~<16 hex digits>`: a container folder.
pub fn is_container(file: &str) -> bool {
    file.split_once('~').is_some_and(|(kind, id)| {
        !kind.is_empty() && id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit())
    })
}

fn kind(file: &str) -> &str {
    file.split_once('~').map_or(file, |(k, _)| k)
}

/// A story save slot (`SARC0001`, ...).
pub fn is_story(file: &str) -> bool {
    kind(file).starts_with("SARC")
}

/// The newest committed version folder of a container (`v<N>` with a manifest).
fn newest_version(container: &Path) -> Option<PathBuf> {
    std::fs::read_dir(container)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let n: u64 = name.strip_prefix('v')?.parse().ok()?;
            e.path().join("manifest").is_file().then(|| (n, e.path()))
        })
        .max_by_key(|(n, _)| *n)
        .map(|(_, p)| p)
}

/// The save's own title as the game shows it, from the header blob (`1`): a UTF-16 string at
/// byte 36. Seen in this build's headers ("Gone Fishing", "(Auto) Prologue"); an unexpected
/// layout gives `None`, and the slot name is shown instead.
pub fn header_title(header: &[u8]) -> Option<String> {
    let units: Vec<u16> = header
        .get(36..)?
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&u| u != 0)
        .take(80)
        .collect();
    let s = String::from_utf16(&units).ok()?;
    (!s.is_empty() && s.chars().all(|c| !c.is_control())).then_some(s)
}

/// A container found in a save (a zip unpacked, or a folder).
#[derive(Clone, Debug)]
pub struct Found {
    pub dir: PathBuf,
    pub folder: String,
    pub title: Option<String>,
    /// When its newest version was committed (its manifest written).
    pub written: Option<std::time::SystemTime>,
}

/// Every container folder under `root` (any depth up to 6), the settings left out.
pub fn find_containers(root: &Path) -> Vec<Found> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let path = e.path();
            if !path.is_dir() {
                continue;
            }
            let folder = e.file_name().to_string_lossy().into_owned();
            if is_container(&folder) {
                if kind(&folder) != SETTINGS
                    && let Some(v) = newest_version(&path)
                {
                    let title = std::fs::read(v.join("1")).ok().and_then(|h| header_title(&h));
                    let written = std::fs::metadata(v.join("manifest")).and_then(|m| m.modified()).ok();
                    out.push(Found { dir: path, folder, title, written });
                }
            } else if depth < 6 {
                stack.push((path, depth + 1));
            }
        }
    }
    out.sort_by(|a, b| a.folder.cmp(&b.folder));
    out
}

/// What a list line says for a save: the title of its latest story save (the one written last,
/// the folder name breaking a tie), without the "(Auto) " the game puts before an autosave's.
pub fn describe(found: &[Found]) -> String {
    let latest = found
        .iter()
        .filter(|f| is_story(&f.folder))
        .max_by(|a, b| a.written.cmp(&b.written).then_with(|| a.folder.cmp(&b.folder)));
    match latest {
        Some(f) => f.title.as_deref().map_or_else(|| kind(&f.folder).to_owned(), |t| without_auto(t).to_owned()),
        None => "aucune partie dedans".into(),
    }
}

/// "(Auto) Hé, Arnold !" gives "Hé, Arnold !"; a title without that mark is kept whole.
fn without_auto(title: &str) -> &str {
    title
        .strip_prefix('(')
        .and_then(|t| t.split_once(") "))
        .filter(|(mark, rest)| mark.to_ascii_lowercase().starts_with("auto") && !rest.is_empty())
        .map_or(title, |(_, rest)| rest)
}

/// Windows' own `tar.exe` (bsdtar: reads and writes zip).
fn tar() -> PathBuf {
    let root = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
    root.join("System32").join("tar.exe")
}

fn run(cmd: &mut Command) -> io::Result<()> {
    let out = cmd.creation_flags(CREATE_NO_WINDOW).output()?;
    if out.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(String::from_utf8_lossy(&out.stderr).trim().to_owned()))
    }
}

/// Unpacks `zip` into the empty folder `to`.
pub fn unzip(zip: &Path, to: &Path) -> io::Result<()> {
    std::fs::create_dir_all(to)?;
    run(Command::new(tar()).arg("-x").arg("-f").arg(zip).arg("-C").arg(to))
}

/// Zips `parts` of the folder `from` into `zip`.
fn zip_dir(from: &Path, parts: &[&str], zip: &Path) -> io::Result<()> {
    let mut cmd = Command::new(tar());
    cmd.arg("-a").arg("-c").arg("-f").arg(zip).arg("-C").arg(from);
    let mut any = false;
    for p in parts {
        if from.join(p).exists() {
            cmd.arg(p);
            any = true;
        }
    }
    if !any {
        return Err(io::Error::other("rien à sauvegarder"));
    }
    run(&mut cmd)
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        let target = to.join(e.file_name());
        if e.path().is_dir() {
            copy_dir(&e.path(), &target)?;
        } else {
            std::fs::copy(e.path(), &target)?;
        }
    }
    Ok(())
}

/// A save in `<game>\Saves`: a zip, or a folder with containers in it.
#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub description: String,
}

/// Where zips are unpacked to be looked at or installed.
fn scratch(tag: &str) -> PathBuf {
    std::env::temp_dir().join("vta-vi").join(tag)
}

/// The saves in `share` (`<game>\Saves`), each zip unpacked once to read its titles.
pub fn list(share: &Path) -> Vec<Entry> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(share) else { return out };
    let mut items: Vec<_> = rd.flatten().map(|e| e.path()).collect();
    items.sort();
    for (i, path) in items.into_iter().enumerate() {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if path.is_dir() && name.eq_ignore_ascii_case(PROGRESS_DIR) {
            continue;
        }
        let found = if path.is_dir() {
            find_containers(&path)
        } else if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("zip")) {
            let tmp = scratch(&format!("list-{i}"));
            let _ = std::fs::remove_dir_all(&tmp);
            match unzip(&path, &tmp) {
                Ok(()) => find_containers(&tmp),
                Err(_) => continue,
            }
        } else {
            continue;
        };
        if found.is_empty() {
            continue;
        }
        out.push(Entry { path, name, description: describe(&found) });
    }
    out
}

/// The game's own save now: its story saves' titles.
pub fn current(data: &Path) -> String {
    describe(&find_containers(&containers_root(data)))
}

/// Copies a save file the player picked into `share`; an existing file of that name is kept and
/// the copy numbered.
pub fn add(share: &Path, file: &Path) -> io::Result<PathBuf> {
    std::fs::create_dir_all(share)?;
    let stem = file.file_stem().map_or_else(|| "save".into(), |s| s.to_string_lossy().into_owned());
    let ext = file.extension().map_or_else(String::new, |e| format!(".{}", e.to_string_lossy()));
    let mut to = share.join(format!("{stem}{ext}"));
    let mut n = 2;
    while to.exists() {
        to = share.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    std::fs::copy(file, &to)?;
    Ok(to)
}

/// Which kind of save a list entry is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Added by hand: playing it never changes the file.
    Fun,
    /// Started with "Nouvelle partie": its progress is kept.
    Progress,
}

/// `<game>\Saves\Progression`.
pub fn progress_dir(share: &Path) -> PathBuf {
    share.join(PROGRESS_DIR)
}

/// A name's place in the list: "Partie 10" comes after "Partie 9", not after "Partie 1".
fn by_number(name: &str) -> (String, u64, String) {
    let text = name.trim_end_matches(|c: char| c.is_ascii_digit());
    (text.to_lowercase(), name[text.len()..].parse().unwrap_or(0), name.to_owned())
}

/// The real-progress saves: every folder in `<game>\Saves\Progression` (an empty one is a new
/// game not saved yet).
pub fn list_progress(share: &Path) -> Vec<Entry> {
    let Ok(rd) = std::fs::read_dir(progress_dir(share)) else { return Vec::new() };
    let mut items: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')))
        .collect();
    items.sort_by_cached_key(|p| by_number(&p.file_name().unwrap_or_default().to_string_lossy()));
    items
        .into_iter()
        .map(|path| {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let found = find_containers(&path);
            let description = if found.iter().any(|f| is_story(&f.folder)) {
                describe(&found)
            } else {
                "pas encore sauvegardée".into()
            };
            Entry { path, name, description }
        })
        .collect()
}

/// Which save is in the game now, as the launcher last put it there.
pub fn active(data: &Path) -> Option<(Kind, String)> {
    let text = std::fs::read_to_string(data.join(ACTIVE_FILE)).ok()?;
    let (kind, name) = text.trim_end_matches(['\r', '\n']).split_once('\t')?;
    let kind = match kind {
        "progress" => Kind::Progress,
        "fun" => Kind::Fun,
        _ => return None,
    };
    (!name.is_empty()).then(|| (kind, name.to_owned()))
}

fn set_active(data: &Path, kind: Kind, name: &str) -> io::Result<()> {
    let tag = if kind == Kind::Progress { "progress" } else { "fun" };
    std::fs::write(data.join(ACTIVE_FILE), format!("{tag}\t{name}\r\n"))
}

/// Copies the game's containers (the settings left out) into the real-progress save `dir`, in
/// place of what it held. Nothing is done when the game has no story save (a new game not saved
/// yet). Returns whether it copied.
pub fn sync_progress(data: &Path, dir: &Path) -> io::Result<bool> {
    let live = find_containers(&containers_root(data));
    if !live.iter().any(|f| is_story(&f.folder)) {
        return Ok(false);
    }
    let bad = || io::Error::other("dossier de progression invalide");
    let parent = dir.parent().ok_or_else(bad)?;
    let name = dir.file_name().ok_or_else(bad)?.to_string_lossy().into_owned();
    let tmp = parent.join(format!(".copie-{name}"));
    let old = parent.join(format!(".ancienne-{name}"));
    let _ = std::fs::remove_dir_all(&tmp);
    let _ = std::fs::remove_dir_all(&old);
    // Only each container's newest committed version: one the game is still writing has no
    // manifest yet, and an older one may be going away.
    for f in &live {
        let v = newest_version(&f.dir).ok_or_else(|| io::Error::other("conteneur sans version"))?;
        let version = v.file_name().ok_or_else(bad)?;
        copy_dir(&v, &tmp.join(&f.folder).join(version))?;
    }
    if dir.exists() {
        std::fs::rename(dir, &old)?;
    }
    if let Err(e) = std::fs::rename(&tmp, dir) {
        let _ = std::fs::rename(&old, dir);
        return Err(e);
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(true)
}

/// Where the game's save went before it was replaced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Parked {
    /// Copied back into its real-progress save (that name).
    Progress(String),
    /// Zipped into `<game>\Saves` (that file name).
    Backup(String),
    /// The game had no save.
    Nothing,
}

/// Keeps the game's save before it is replaced: back into its real-progress save when it is one,
/// else zipped into `share` (`backup <stamp>.zip`, the game's whole `saves` and `storage`).
pub fn park(data: &Path, share: &Path, stamp: &str) -> io::Result<Parked> {
    if let Some((Kind::Progress, name)) = active(data) {
        let dir = progress_dir(share).join(&name);
        if dir.is_dir() {
            sync_progress(data, &dir)?;
            return Ok(Parked::Progress(name));
        }
    }
    let root = containers_root(data);
    if !root.is_dir() || root.read_dir()?.next().is_none() {
        return Ok(Parked::Nothing);
    }
    std::fs::create_dir_all(share)?;
    let backup = format!("backup {stamp}.zip");
    let backup_path = share.join(&backup);
    zip_dir(data, &["saves", "storage"], &backup_path)?;
    if std::fs::metadata(&backup_path).map_or(0, |m| m.len()) == 0 {
        return Err(io::Error::other("la sauvegarde de la partie actuelle a échoué: rien n'a été changé"));
    }
    Ok(Parked::Backup(backup))
}

/// Removes the game's story saves, and its profile too when `profile`.
fn clear_live(root: &Path, profile: bool) -> io::Result<()> {
    for e in std::fs::read_dir(root)?.flatten() {
        let folder = e.file_name().to_string_lossy().into_owned();
        if is_container(&folder) && (is_story(&folder) || (profile && kind(&folder) == PLAYER)) {
            std::fs::remove_dir_all(e.path())?;
        }
    }
    Ok(())
}

/// Puts the save `entry` (of kind `kind`) in place of the game's: the game's save is kept first
/// ([`park`]); then its story saves are removed (its profile too for a real-progress save) and the
/// containers of `entry` copied in (the settings never). The game must not be running.
pub fn install(entry: &Entry, kind: Kind, data: &Path, share: &Path, stamp: &str) -> io::Result<Parked> {
    let src = if entry.path.is_dir() {
        entry.path.clone()
    } else {
        let tmp = scratch("install");
        let _ = std::fs::remove_dir_all(&tmp);
        unzip(&entry.path, &tmp)?;
        tmp
    };
    let found = find_containers(&src);
    if kind == Kind::Fun && !found.iter().any(|f| is_story(&f.folder)) {
        return Err(io::Error::other("ce fichier n'a pas de partie (aucun conteneur SARC)"));
    }
    let root = containers_root(data);
    std::fs::create_dir_all(&root)?;
    let parked = park(data, share, stamp)?;
    // The real-progress save's own containers are copied before the game's are removed: a save
    // being parked into itself is read from its fresh copy.
    let found = if kind == Kind::Progress { find_containers(&src) } else { found };
    clear_live(&root, kind == Kind::Progress)?;
    for f in &found {
        let to = root.join(&f.folder);
        if to.exists() {
            std::fs::remove_dir_all(&to)?;
        }
        copy_dir(&f.dir, &to)?;
    }
    set_active(data, kind, &entry.name)?;
    Ok(parked)
}

/// `Partie <n>` after the highest one in `<game>\Saves\Progression` (a deleted one's number is not
/// given again, so the numbers stay in the order the saves were made).
pub fn next_progress_name(share: &Path) -> String {
    let top = std::fs::read_dir(progress_dir(share))
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| e.file_name().to_string_lossy().strip_prefix("Partie ")?.parse::<u32>().ok())
                .max()
                .unwrap_or(0)
        })
        .unwrap_or(0);
    format!("Partie {}", top + 1)
}

/// Starts a new real-progress save: the game's save is kept first ([`park`]), then its story saves
/// and profile are removed, so the game has no game left to load, and the new (empty)
/// `Saves\Progression\Partie <n>` is the one in the game. Returns its name.
pub fn new_game(data: &Path, share: &Path, stamp: &str) -> io::Result<(String, Parked)> {
    let name = next_progress_name(share);
    let root = containers_root(data);
    std::fs::create_dir_all(&root)?;
    let parked = park(data, share, stamp)?;
    std::fs::create_dir_all(progress_dir(share).join(&name))?;
    clear_live(&root, true)?;
    set_active(data, Kind::Progress, &name)?;
    Ok((name, parked))
}

/// When the launcher opens: the progress of the last run goes into its real-progress save.
/// Returns the save it copied into ([`save_progress`]).
pub fn sync_active(data: &Path, share: &Path) -> io::Result<Option<String>> {
    let Some((Kind::Progress, name)) = active(data) else { return Ok(None) };
    if !progress_dir(share).join(&name).is_dir() {
        return Ok(None);
    }
    save_progress(data, share, &name)
}

/// The mission a save is at: its latest story save's title, without the "(Auto) ".
fn mission(found: &[Found]) -> Option<String> {
    found
        .iter()
        .filter(|f| is_story(&f.folder))
        .max_by(|a, b| a.written.cmp(&b.written).then_with(|| a.folder.cmp(&b.folder)))
        .and_then(|f| f.title.as_deref())
        .map(|t| without_auto(t).to_owned())
}

/// In `Saves\Progression`: each real-progress save's mission (`<name><TAB><mission>` lines). Kept
/// beside the folders, as a folder is replaced whole at each copy.
const MISSIONS_FILE: &str = ".missions.txt";

/// The mission a real-progress save was last copied at.
pub fn progress_mission(share: &Path, name: &str) -> Option<String> {
    let text = std::fs::read_to_string(progress_dir(share).join(MISSIONS_FILE)).ok()?;
    text.lines().find_map(|l| l.split_once('\t').filter(|(n, _)| *n == name).map(|(_, m)| m.to_owned()))
}

pub fn set_progress_mission(share: &Path, name: &str, mission: &str) -> io::Result<()> {
    let path = progress_dir(share).join(MISSIONS_FILE);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let mut lines: Vec<&str> =
        text.lines().filter(|l| !l.is_empty() && l.split_once('\t').is_none_or(|(n, _)| n != name)).collect();
    let line = format!("{name}\t{mission}");
    lines.push(&line);
    std::fs::write(path, lines.join("\r\n") + "\r\n")
}

/// Copies the game's progress into the real-progress save `name`, or, when the game is at another
/// mission than that save, into a new one (`Partie <n>`, then the one in the game): each mission
/// gets its own save, the last one's left as it was. A save with no mission yet (a new game, or one
/// from before missions were kept) takes the game's. Returns the save it copied into.
pub fn save_progress(data: &Path, share: &Path, name: &str) -> io::Result<Option<String>> {
    let live = mission(&find_containers(&containers_root(data)));
    let had = progress_mission(share, name).or_else(|| mission(&find_containers(&progress_dir(share).join(name))));
    let target = match (&live, &had) {
        (Some(now), Some(was)) if now != was => next_progress_name(share),
        _ => name.to_owned(),
    };
    if !sync_progress(data, &progress_dir(share).join(&target))? {
        return Ok(None);
    }
    if target != name {
        set_active(data, Kind::Progress, &target)?;
    }
    if let Some(now) = &live {
        set_progress_mission(share, &target, now)?;
    }
    Ok(Some(target))
}

/// What the game's save holds now: each container's newest committed version (the settings left
/// out) and that version's files, with their sizes and write times. `None` without a story save.
/// It changes each time the game commits a save.
pub fn live_stamp(data: &Path) -> Option<String> {
    let live = find_containers(&containers_root(data));
    if !live.iter().any(|f| is_story(&f.folder)) {
        return None;
    }
    let mut out = String::new();
    for f in &live {
        let v = newest_version(&f.dir)?;
        out.push_str(&format!("{}/{}", f.folder, v.file_name()?.to_string_lossy()));
        let mut files: Vec<_> = std::fs::read_dir(&v).ok()?.flatten().collect();
        files.sort_by_key(|e| e.file_name());
        for e in files {
            let m = e.metadata().ok()?;
            let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
            out.push_str(&format!(" {}:{}:{t}", e.file_name().to_string_lossy(), m.len()));
        }
        out.push('\n');
    }
    Some(out)
}

/// While the game runs: each save it commits is copied into the real-progress save in the game,
/// once its files have stayed the same for one look (`running` waits a few seconds between looks
/// and says whether the game still runs); a copy the game wrote over meanwhile is made again.
/// Stops when the game ends (a last copy then) or when no real-progress save is in the game.
pub fn keep_progress(data: &Path, share: &Path, mut running: impl FnMut() -> bool, log: impl Fn(&str)) {
    let mut copied = live_stamp(data);
    let mut seen = copied.clone();
    loop {
        let alive = running();
        let now = live_stamp(data);
        let settled = now.is_some() && now != copied && (now == seen || !alive);
        seen = now.clone();
        if settled {
            let Some((Kind::Progress, name)) = active(data) else { return };
            if !progress_dir(share).join(&name).is_dir() {
                return;
            }
            match save_progress(data, share, &name) {
                Ok(Some(into)) if live_stamp(data) == now => {
                    let what = describe(&find_containers(&progress_dir(share).join(&into)));
                    if into == name {
                        log(&format!("partie sauvegardée dans Progression\\{into} : {what}"));
                    } else {
                        log(&format!("nouvelle mission : nouvelle partie Progression\\{into} : {what}"));
                    }
                    copied = now;
                }
                Ok(_) => log("la partie a changé pendant la copie : elle sera refaite"),
                Err(e) => log(&format!("copie dans Progression\\{name} ratée ({e}) : elle sera refaite")),
            }
        }
        if !alive {
            return;
        }
    }
}

/// Whether `victory.exe` (or Darner's `darner.exe`, or `larp.exe`, or `vodka.exe`) is running (the game holds its saves and
/// would write over an install).
pub fn game_running() -> bool {
    ["victory.exe", "darner.exe", "larp.exe", "vodka.exe"].iter().any(|exe| {
        Command::new("tasklist")
            .args(["/FI", &format!("IMAGENAME eq {exe}"), "/NH", "/FO", "CSV"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).to_ascii_lowercase().contains(&format!("\"{exe}\"")))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbered_saves_are_in_the_order_of_their_numbers() {
        let mut names = ["Partie 10", "Partie 2", "Partie 1", "Partie", "Autre", "Partie 9"];
        names.sort_by_cached_key(|n| by_number(n));
        assert_eq!(names, ["Autre", "Partie", "Partie 1", "Partie 2", "Partie 9", "Partie 10"]);
    }

    #[test]
    fn container_names() {
        assert!(is_container("SARC0001~f3a9b5e1a0576e49"));
        assert!(is_container("Player~333dc56ddffd8ea0"));
        assert!(!is_container("v1"));
        assert!(!is_container("SARC0001~f3a9"));
        assert!(is_story("SARC0015~f3ad35e1a05a7da0"));
        assert!(!is_story("Player~333dc56ddffd8ea0"));
    }

    #[test]
    fn header_titles() {
        let mut h = vec![0u8; 36];
        h.extend("Gone Fishing".encode_utf16().flat_map(u16::to_le_bytes));
        h.extend([0, 0, 0, 0]);
        assert_eq!(header_title(&h).as_deref(), Some("Gone Fishing"));
        assert_eq!(header_title(&[0u8; 40]), None);
        assert_eq!(header_title(&[1u8; 10]), None);
    }

    #[test]
    fn latest_save_names_the_list_line() {
        assert_eq!(without_auto("(Auto) Hé, Arnold !"), "Hé, Arnold !");
        assert_eq!(without_auto("(Autosave) Prologue"), "Prologue");
        assert_eq!(without_auto("Aux armes"), "Aux armes");
        assert_eq!(without_auto("(Note) Mandy"), "(Note) Mandy");
        let at = |s| Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(s));
        let f = |folder: &str, title: &str, written| Found {
            dir: PathBuf::new(),
            folder: folder.into(),
            title: Some(title.into()),
            written,
        };
        let found = [
            f("Player~0000000000000009", "profile", at(9)),
            f("SARC0001~0000000000000001", "Aux armes", at(1)),
            f("SARC0002~0000000000000002", "(Auto) Hé, Arnold !", at(5)),
            f("SARC0003~0000000000000003", "Attention indésirable", at(3)),
        ];
        assert_eq!(describe(&found), "Hé, Arnold !");
        assert_eq!(describe(&found[..1]), "aucune partie dedans");
    }

    #[test]
    fn install_replaces_story_saves_and_keeps_settings() {
        let base = std::env::temp_dir().join(format!("vta-vi-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let clock = std::cell::Cell::new(0u64);
        let mk = |dir: &Path, title: &str| {
            let v = dir.join("v1");
            std::fs::create_dir_all(&v).unwrap();
            std::fs::write(v.join("manifest"), b"m").unwrap();
            clock.set(clock.get() + 1);
            let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + clock.get());
            std::fs::File::options().write(true).open(v.join("manifest")).unwrap().set_modified(at).unwrap();
            std::fs::write(v.join("0"), b"data").unwrap();
            let mut h = vec![0u8; 36];
            h.extend(title.encode_utf16().flat_map(u16::to_le_bytes));
            h.extend([0, 0]);
            std::fs::write(v.join("1"), h).unwrap();
        };
        let data = base.join("data");
        let root = containers_root(&data);
        mk(&root.join("SARC0015~f3ad35e1a05a7da0"), "(Auto) Prologue");
        mk(&root.join("SettingsProfileSettings~0b4e25fca06268d0"), "mine");
        let share = base.join("Saves");
        let save = share.join("jason");
        mk(&save.join("SARC0001~f3a9b5e1a0576e49"), "Gone Fishing");
        mk(&save.join("SettingsProfileSettings~0b4e25fca06268d0"), "theirs");

        let entries = list(&share);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].description, "Gone Fishing");
        assert_eq!(current(&data), "Prologue");

        let Parked::Backup(backup) = install(&entries[0], Kind::Fun, &data, &share, "test").unwrap() else { panic!("no backup") };
        assert!(share.join(&backup).is_file());
        assert_eq!(active(&data), Some((Kind::Fun, "jason".into())));
        assert_eq!(current(&data), "Gone Fishing");
        assert!(!root.join("SARC0015~f3ad35e1a05a7da0").exists());
        let settings = std::fs::read(root.join("SettingsProfileSettings~0b4e25fca06268d0/v1/1")).unwrap();
        assert_eq!(header_title(&settings).as_deref(), Some("mine"));
        // The backup is listed and holds the prologue.
        let again = list(&share);
        assert!(again.iter().any(|e| e.name == backup && e.description == "Prologue"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn real_progress_is_kept_across_fun_saves() {
        let base = std::env::temp_dir().join(format!("vta-vi-progress-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let clock = std::cell::Cell::new(0u64);
        let mk = |dir: &Path, title: &str| {
            let v = dir.join("v1");
            std::fs::create_dir_all(&v).unwrap();
            std::fs::write(v.join("manifest"), b"m").unwrap();
            clock.set(clock.get() + 1);
            let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + clock.get());
            std::fs::File::options().write(true).open(v.join("manifest")).unwrap().set_modified(at).unwrap();
            let mut h = vec![0u8; 36];
            h.extend(title.encode_utf16().flat_map(u16::to_le_bytes));
            h.extend([0, 0]);
            std::fs::write(v.join("1"), h).unwrap();
        };
        let data = base.join("data");
        let root = containers_root(&data);
        mk(&root.join("SARC0001~f3a9b5e1a0576e49"), "Company Cars");
        mk(&root.join("Player~333dc56ddffd8ea0"), "old profile");
        mk(&root.join("SettingsProfileSettings~0b4e25fca06268d0"), "mine");
        let share = base.join("Saves");
        mk(&share.join("fun").join("SARC0002~0000000000000002"), "Mandy");

        // New game: the fun save is zipped; the game has no story save nor profile left.
        let (name, parked) = new_game(&data, &share, "t1").unwrap();
        assert_eq!(name, "Partie 1");
        assert!(matches!(parked, Parked::Backup(_)));
        assert_eq!(current(&data), "aucune partie dedans");
        assert!(!root.join("Player~333dc56ddffd8ea0").exists());
        assert!(root.join("SettingsProfileSettings~0b4e25fca06268d0").exists());
        assert_eq!(list_progress(&share)[0].description, "pas encore sauvegardée");
        assert!(list(&share).iter().all(|e| e.name != PROGRESS_DIR));
        assert_eq!(next_progress_name(&share), "Partie 2");

        // The game saves; the launcher opens again: the progress is copied.
        mk(&root.join("SARC0015~f3ad35e1a05a7da0"), "(Autosave) Prologue");
        mk(&root.join("Player~333dc56ddffd8ea0"), "new profile");
        assert_eq!(sync_active(&data, &share).unwrap().as_deref(), Some("Partie 1"));
        assert_eq!(list_progress(&share)[0].description, "Prologue");

        // More progress, then a fun save: the progress goes back into Partie 1 first, no zip.
        mk(&root.join("SARC0001~f3a9b5e1a0576e49"), "Gone Fishing");
        let fun = list(&share).into_iter().find(|e| e.name == "fun").unwrap();
        assert_eq!(install(&fun, Kind::Fun, &data, &share, "t2").unwrap(), Parked::Progress("Partie 1".into()));
        assert_eq!(current(&data), "Mandy");
        assert_eq!(list_progress(&share)[0].description, "Gone Fishing");

        // Back to Partie 1: its saves and its profile are in the game again.
        let progress = list_progress(&share).remove(0);
        assert!(matches!(install(&progress, Kind::Progress, &data, &share, "t3").unwrap(), Parked::Backup(_)));
        assert_eq!(current(&data), "Gone Fishing");
        let player = std::fs::read(root.join("Player~333dc56ddffd8ea0/v1/1")).unwrap();
        assert_eq!(header_title(&player).as_deref(), Some("new profile"));
        assert_eq!(active(&data), Some((Kind::Progress, "Partie 1".into())));

        // Loading the real-progress save that is already in the game keeps its latest progress.
        mk(&root.join("SARC0003~0000000000000003"), "Later");
        let progress = list_progress(&share).remove(0);
        assert_eq!(install(&progress, Kind::Progress, &data, &share, "t4").unwrap(), Parked::Progress("Partie 1".into()));
        assert_eq!(current(&data), "Later");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn each_mission_gets_its_own_progress_save() {
        let base = std::env::temp_dir().join(format!("vta-vi-missions-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let clock = std::cell::Cell::new(0u64);
        let mk = |dir: &Path, title: &str| {
            let v = dir.join("v1");
            std::fs::create_dir_all(&v).unwrap();
            std::fs::write(v.join("manifest"), b"m").unwrap();
            clock.set(clock.get() + 1);
            let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + clock.get());
            std::fs::File::options().write(true).open(v.join("manifest")).unwrap().set_modified(at).unwrap();
            let mut h = vec![0u8; 36];
            h.extend(title.encode_utf16().flat_map(u16::to_le_bytes));
            h.extend([0, 0]);
            std::fs::write(v.join("1"), h).unwrap();
        };
        let data = base.join("data");
        let root = containers_root(&data);
        let share = base.join("Saves");
        // Partie 1 from before missions were kept, at Hé, Arnold ! (its own saves say so).
        mk(&progress_dir(&share).join("Partie 1").join("SARC0004~0000000000000004"), "Hé, Arnold !");
        mk(&root.join("SARC0004~0000000000000004"), "Hé, Arnold !");
        set_active(&data, Kind::Progress, "Partie 1").unwrap();

        // Same mission, autosaved: still Partie 1, and its mission is kept.
        mk(&root.join("SARC0015~f3ad35e1a05a7da0"), "(Auto) Hé, Arnold !");
        assert_eq!(sync_active(&data, &share).unwrap().as_deref(), Some("Partie 1"));
        assert_eq!(progress_mission(&share, "Partie 1").as_deref(), Some("Hé, Arnold !"));

        // The next mission: a new Partie 2 takes it, Partie 1 stays at Hé, Arnold !.
        mk(&root.join("SARC0015~f3ad35e1a05a7da0"), "(Auto) Island Dreams");
        assert_eq!(sync_active(&data, &share).unwrap().as_deref(), Some("Partie 2"));
        assert_eq!(active(&data), Some((Kind::Progress, "Partie 2".into())));
        let parts = list_progress(&share);
        assert_eq!(parts.iter().map(|e| (e.name.as_str(), e.description.as_str())).collect::<Vec<_>>(), [
            ("Partie 1", "Hé, Arnold !"),
            ("Partie 2", "Island Dreams")
        ]);
        assert_eq!(progress_mission(&share, "Partie 2").as_deref(), Some("Island Dreams"));
        assert_eq!(progress_mission(&share, "Partie 1").as_deref(), Some("Hé, Arnold !"));

        // More of the same mission stays in Partie 2.
        mk(&root.join("SARC0005~0000000000000005"), "Island Dreams");
        assert_eq!(sync_active(&data, &share).unwrap().as_deref(), Some("Partie 2"));
        assert_eq!(list_progress(&share).len(), 2);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn each_save_goes_into_progress_while_the_game_runs() {
        let base = std::env::temp_dir().join(format!("vta-vi-keep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let mk = |dir: &Path, v: u32, title: &str, manifest: bool| {
            let v = dir.join(format!("v{v}"));
            std::fs::create_dir_all(&v).unwrap();
            let mut h = vec![0u8; 36];
            h.extend(title.encode_utf16().flat_map(u16::to_le_bytes));
            h.extend([0, 0]);
            std::fs::write(v.join("1"), h).unwrap();
            if manifest {
                std::fs::write(v.join("manifest"), b"m").unwrap();
            }
        };
        let data = base.join("data");
        let root = containers_root(&data);
        let share = base.join("Saves");
        let sarc = root.join("SARC0015~f3ad35e1a05a7da0");
        mk(&sarc, 1, "(Auto) Prologue", true);
        std::fs::create_dir_all(progress_dir(&share).join("Partie 2")).unwrap();
        set_active(&data, Kind::Progress, "Partie 2").unwrap();

        // Each look: what the game did just before it.
        let mut step = 0;
        let running = || {
            step += 1;
            match step {
                // A save being written (no manifest yet): nothing copied.
                1 => mk(&sarc, 2, "Prologue", false),
                // Committed, the old version gone: copied once it stayed the same for one look.
                2 => {
                    std::fs::write(sarc.join("v2").join("manifest"), b"m").unwrap();
                    std::fs::remove_dir_all(sarc.join("v1")).unwrap();
                }
                // Another save, and the game ends at once: still copied.
                4 => mk(&sarc, 3, "(Auto) Prologue", true),
                _ => {}
            }
            step < 4
        };
        let lines = std::cell::RefCell::new(Vec::new());
        keep_progress(&data, &share, running, |l: &str| lines.borrow_mut().push(l.to_owned()));
        let lines = lines.into_inner();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].ends_with("Prologue"), "{lines:?}");
        let kept = progress_dir(&share).join("Partie 2").join("SARC0015~f3ad35e1a05a7da0");
        assert!(kept.join("v3").join("manifest").is_file());
        assert!(!kept.join("v2").exists() && !kept.join("v1").exists());
        assert_eq!(list_progress(&share)[0].description, "Prologue");
        assert_eq!(list_progress(&share).len(), 1);
        let _ = std::fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod live_check {
    /// The missions of this PC's real-progress saves, read only: run by hand with
    /// `VTA_SHARE=<game>\Saves` (and `VTA_SNAPSHOT=<a copied Partie>` to compare its mission).
    #[test]
    #[ignore]
    fn missions_of_this_pc() {
        use super::*;
        let share = PathBuf::from(std::env::var("VTA_SHARE").unwrap());
        for e in list_progress(&share) {
            println!("{} | kept: {:?} | its saves: {:?}", e.name, progress_mission(&share, &e.name), mission(&find_containers(&e.path)));
        }
        if let Ok(snap) = std::env::var("VTA_SNAPSHOT") {
            println!("snapshot: {:?}", mission(&find_containers(Path::new(&snap))));
        }
    }

    /// Reads the save of the game on this PC (larp's data folder): run by hand.
    #[test]
    #[ignore]
    fn live_stamp_of_this_pc() {
        let data = std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap()).join("larp-vta-test/data/7952987A");
        let stamp = super::live_stamp(&data).expect("no story save");
        println!("{stamp}");
        assert!(stamp.contains("SARC0015"));
    }
}

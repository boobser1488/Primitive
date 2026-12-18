//! **Everything a world is besides its generator, in one list, written one
//! way.**
//!
//! A world on disk is some twenty files: the block overlay, the players, the
//! chests, the fires, the pits, the racks, the herd, the clock and the rest.
//! Each used to have a function of its own and each of the three callers --
//! the autosave, `/save`, and a clean stop -- kept its own list of which to
//! call. They drifted, every time, and each drift was a thing a player lost:
//!
//! * `/save` wrote the blocks and not the chests or the packs;
//! * the pits were in the autosave and not in `/save` or the stop, so the
//!   pots fired in a kiln the hour before a quit were gone;
//! * the herd and the rafts were only written by a clean stop, so a crash
//!   after the saddlebags came off a horse came back with the load in the
//!   pack *and* on the horse;
//! * and some stores were only written because another store's function
//!   wrote them as well -- the peat, the walls drying and the caches rode in
//!   `save_racks`, what is growing rode in `save_parched` -- so whoever kept
//!   a list kept a list that did not say what it wrote.
//!
//! Now there is one list (`STORES`) and one walk over it (`save_stores`),
//! and all three callers walk it. A store is one file and one function; a
//! failure is reported the same way for every one of them; and the test
//! beside this (`stores_tests`) names every field of the server's `Context`,
//! so a new store cannot be added to the server without being put in this
//! list or written down as not saved, with the reason.
//!
//! Rejected: **a trait on every store type** (`fn is_dirty`, `fn save`).
//! It would put the persistence of the server into fifteen modules that
//! today only know how to write themselves, and the list would still have to
//! exist somewhere -- the trait says how, not which. Rejected too: **each
//! caller keeping its own list, carefully.** That is what there was.

use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::Context;

/// Which of the three writes this is. Only the block overlay cares: it is
/// the one store whose writing costs anything (a world's every edit), so
/// the autosave leaves it alone while nothing has changed, and `/save` and a
/// stop write it whatever -- an operator who typed `/save` is told the
/// world's edits were written because they were.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Occasion {
    Autosave,
    /// `/save`, typed or from a mod.
    Command,
    /// A clean stop.
    Stop,
}

/// What a store's write came to: how many records went (`None` for nothing
/// to write -- a store that has not changed), or why it could not.
pub(crate) type Written = std::io::Result<Option<usize>>;

/// One file beside the world, and how it is written.
pub(crate) struct Store {
    /// The file, in the world's directory.
    pub file: &'static str,
    /// What one record is called, for the line that says what was saved.
    pub records: &'static str,
    pub write: fn(&Arc<Context>, &Path, Occasion) -> Written,
}

/// **Every store, in the order it is written.** The players first: they are
/// the cheapest to write and the most annoying to lose, and writing them
/// copies every connected player into their profile -- their pack among it --
/// before the containers that pack was filled from are written. The block
/// overlay next, then everything that changes without a block changing.
pub(crate) const STORES: &[Store] = &[
    Store { file: "players.bin", records: "profile(s)", write: profiles },
    Store { file: "edits.bin", records: "block edit(s)", write: edits },
    Store { file: "chests.bin", records: "chest(s)", write: chests },
    Store { file: "fires.bin", records: "fire(s)", write: fires },
    Store { file: "wildfire.bin", records: "thing(s) alight", write: wildfire },
    Store { file: "upheaval.txt", records: "warning(s) of the ground", write: upheaval },
    Store { file: "parched.txt", records: "thirsty field(s)", write: parched },
    Store { file: "ripening.txt", records: "growing thing(s)", write: ripening },
    Store { file: "pits.bin", records: "pit kiln(s) and log pile(s)", write: pits },
    Store { file: "racks.bin", records: "rack(s)", write: racks },
    Store { file: "peat.bin", records: "sod(s) of peat", write: peat },
    Store { file: "walls.bin", records: "wall(s) drying", write: walls },
    Store { file: "caches.bin", records: "cache(s)", write: caches },
    Store { file: "carrion.bin", records: "carcass(es)", write: carrion },
    Store { file: "herd.bin", records: "kept animal(s)", write: herd },
    Store { file: "traps.bin", records: "fish trap(s)", write: traps },
    Store { file: "haunts.bin", records: "haunt(s)", write: haunts },
    Store { file: "rafts.bin", records: "raft(s)", write: rafts },
    Store { file: "items.bin", records: "thing(s) on the ground", write: litter },
    Store { file: "arrows.bin", records: "arrow(s) stuck", write: arrows },
    #[cfg(feature = "mods")]
    Store { file: "mods.bin", records: "mod(s)' state", write: mods },
    Store { file: "clock.txt", records: "clock", write: clock },
];

/// What one walk wrote, store by store, in `STORES` order.
pub(crate) struct Saved(pub Vec<(&'static Store, Written)>);

impl Saved {
    /// How many records of the store writing `file` went, nought for none.
    pub fn count(&self, file: &str) -> usize {
        self.0
            .iter()
            .find(|(store, _)| store.file == file)
            .and_then(|(_, written)| written.as_ref().ok().copied().flatten())
            .unwrap_or(0)
    }

    /// Every store that could not be written, as a line saying so.
    pub fn failures(&self) -> Vec<String> {
        self.0
            .iter()
            .filter_map(|(store, written)| written.as_ref().err().map(|e| format!("{} save failed: {e}", store.file)))
            .collect()
    }
}

/// Held for the whole of a walk over `STORES` (`save_stores`). One for the
/// process rather than one a world: two worlds open in one process are a
/// test's affair, and making one of them wait a save's length costs nothing.
static WALKING: Mutex<()> = Mutex::new(());

/// **The still moment a save is taken in**: every message a player sends is
/// handled inside [`Still::enter`], and so is every tick, and a save takes
/// its picture of every store under [`Still::freeze`], when none of them is
/// half done.
///
/// Why: the stores used to be written one after the other while the game
/// went on, `players.bin` first and the chests a moment later. A stack moved
/// out of a pack into a chest between the two was in both files -- and a
/// server that died before the next save came back with it twice. On a
/// server anybody can join, a crash is something a player can cause, so that
/// was a way to copy anything.
///
/// A read-write lock: the game's many readers go side by side as they always
/// did, and only a save waits for them to be between messages.
#[derive(Default)]
pub struct Still {
    gate: std::sync::RwLock<()>,
}

thread_local! {
    /// How deep this thread is inside [`Still::enter`]. A handler that runs a
    /// command that saves -- a plugin's `/save` on the tick -- is on a thread
    /// already inside: it must neither take the read side twice (a writer
    /// waiting between the two would hang it) nor wait for the write side it
    /// is itself holding up.
    static INSIDE: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// One message's or one tick's hold on [`Still`]. Not `Send`: it is let go on
/// the thread that took it, before anything is awaited.
pub struct Inside<'a> {
    _read: Option<std::sync::RwLockReadGuard<'a, ()>>,
}

impl Drop for Inside<'_> {
    fn drop(&mut self) {
        INSIDE.with(|depth| depth.set(depth.get().saturating_sub(1)));
    }
}

impl Still {
    /// Inside the game: a save's picture waits until this is let go.
    pub fn enter(&self) -> Inside<'_> {
        let depth = INSIDE.with(|depth| {
            let was = depth.get();
            depth.set(was + 1);
            was
        });
        let read = (depth == 0).then(|| self.gate.read().unwrap_or_else(|e| e.into_inner()));
        Inside { _read: read }
    }

    /// Everything between messages, until the answer is let go -- or `None`
    /// on a thread that is itself inside (see `INSIDE`), which takes its
    /// picture as the game stands: rare, and a hang would be worse.
    fn freeze(&self) -> Option<std::sync::RwLockWriteGuard<'_, ()>> {
        if INSIDE.with(|depth| depth.get()) > 0 {
            return None;
        }
        Some(self.gate.write().unwrap_or_else(|e| e.into_inner()))
    }
}

/// One file of a save's picture.
enum Picture {
    Bytes(Vec<u8>),
    /// Copied while the game was held still, made into bytes after: see
    /// [`put_later`].
    Later(Box<dyn FnOnce() -> std::io::Result<Vec<u8>> + Send>),
    /// The file is to go.
    Gone,
}

thread_local! {
    /// The files a save is taking its picture of, by path. Set only on the
    /// thread walking `STORES` under [`Still::freeze`], so every store's own
    /// `save` goes on writing through [`put`] as it always did, and the bytes
    /// come here instead of the disk.
    static PICTURE: std::cell::RefCell<Option<Vec<(std::path::PathBuf, Picture)>>> =
        const { std::cell::RefCell::new(None) };
}

/// Into the picture, if one is being taken on this thread; handed back if not.
fn into_picture(path: &Path, picture: Picture) -> Option<Picture> {
    PICTURE.with(|files| match files.borrow_mut().as_mut() {
        Some(files) => {
            files.push((path.to_path_buf(), picture));
            None
        }
        None => Some(picture),
    })
}

/// **Every store's file is written through here**: into the picture when a
/// save is taking one, or straight to the disk (by a `.tmp` and a rename,
/// so a file is never half written) when not -- a store saved on its own by
/// a test, or by a mod.
pub(crate) fn put(path: &Path, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    if PICTURE.with(|files| files.borrow().is_none()) {
        return put_now(path, bytes.as_ref());
    }
    into_picture(path, Picture::Bytes(bytes.as_ref().to_vec()));
    Ok(())
}

/// [`put`], for a store big enough that making its bytes is most of what a
/// save would hold the game still for -- the block overlay. The store copies
/// what it holds before calling this, which is the picture; `make` sorts and
/// serialises the copy once the game is moving again.
pub(crate) fn put_later(
    path: &Path,
    make: impl FnOnce() -> std::io::Result<Vec<u8>> + Send + 'static,
) -> std::io::Result<()> {
    match into_picture(path, Picture::Later(Box::new(make))) {
        Some(Picture::Later(make)) => put_now(path, &make()?),
        _ => Ok(()),
    }
}

fn put_now(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    replace_synced(path, bytes)
}

/// **Bytes on the disk, not in the system's cache of it.** A write returns
/// when the bytes are in memory; the disk gets them when the system gets
/// round to it, and a rename is often on the disk before the data it names.
/// So a save cut off by the power -- not by a crash of the server, which the
/// system outlives -- could come back as files of the right names and no
/// contents: every `.tmp` renamed into place, empty (the audit's note on
/// `fsync`). Everything a save writes goes through here or
/// [`replace_synced`], and nothing is renamed over a file before the bytes
/// under the new name are known to be down.
///
/// Rejected: **syncing once at the end of a save.** One `sync_all` is per
/// file; there is no "the whole folder" call that is not the whole disk,
/// and a whole-disk flush on a shared machine waits for everybody's writes.
pub(crate) fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = std::fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// A folder's own list of names on the disk: what a rename or a removal
/// changed. **Unix only**: there a folder is opened and synced like a file,
/// and without it a renamed file can reappear under its old name after a
/// power cut. NTFS journals its own names and Windows will not open a folder
/// as a file at all.
pub(crate) fn sync_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    std::fs::File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

/// `path` replaced by `bytes` in one step that is on the disk when it
/// returns: written beside it as `.tmp` and synced, renamed over it, and
/// the folder synced.
pub(crate) fn replace_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    write_synced(&tmp, bytes)?;
    std::fs::rename(&tmp, path)?;
    sync_dir(path.parent().unwrap_or(Path::new(".")))
}

/// A store's file taken away, through the picture as [`put`] writes one.
/// Not there already is not an error.
pub(crate) fn unput(path: &Path) -> std::io::Result<()> {
    if into_picture(path, Picture::Gone).is_none() {
        return Ok(());
    }
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// The file that says a save's picture is wholly on the disk and is to be
/// put in place: written last, by a rename, which is the one step of a save
/// that cannot be half done.
const COMMIT: &str = "save.commit";

/// What a file of the picture is called while it waits for [`COMMIT`].
fn waiting(path: &Path) -> std::path::PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".next");
    std::path::PathBuf::from(name)
}

/// **A save that a crash cut short is finished or forgotten, before
/// anything reads the world.** Called by the server before any store is
/// loaded.
///
/// With [`COMMIT`] on the disk every file of that picture was written
/// whole, so the save is finished: each waiting file is put in place, as
/// the save would have. Without it, the picture never got that far, and the
/// waiting files are thrown away -- the files in place are all of the save
/// before, which was itself one moment. Either way the world opens on one
/// moment, never on two.
pub(crate) fn recover(dir: &Path) {
    let commit = dir.join(COMMIT);
    if let Ok(text) = std::fs::read_to_string(&commit) {
        for line in text.lines() {
            if let Some(gone) = line.strip_prefix("- ") {
                let _ = std::fs::remove_file(dir.join(gone));
            } else if !line.is_empty() {
                let path = dir.join(line);
                let next = waiting(&path);
                if next.exists() {
                    if let Err(e) = std::fs::rename(&next, &path) {
                        eprintln!("[world] could not finish the last save's {line}: {e}");
                    }
                }
            }
        }
        let _ = std::fs::remove_file(&commit);
    }
    let _ = std::fs::remove_file(dir.join(format!("{COMMIT}.tmp")));
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().ends_with(".next") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

/// **Writes every store**, each on its own: one that fails is said on
/// stderr and the rest are written all the same -- half a save is bad, and a
/// save abandoned at the first error is worse.
///
/// **One moment, written whole.** Two things a save has to be, and the
/// stores written one by one while the game ran were neither:
///
/// * *One moment*: every store's picture is taken under [`Still::freeze`],
///   when no message and no tick is half done -- a stack is in the pack or in
///   the chest, never in both pictures and never in neither. Only the
///   pictures are taken there; serialising is all the game waits for, and
///   the disk is written after it has been let go.
/// * *Written whole*: each file goes down beside its old one as `.next`;
///   then [`COMMIT`] names them, by a rename; then each is put in place. A
///   crash before the rename opens on the last save, a crash after it on
///   this one ([`recover`]) -- never on the new players and the old chests.
///
/// Rejected: **a generation of files, each save in a folder of its own and a
/// marker naming the newest whole one.** It makes a save atomic and not
/// consistent: the files of one generation would still be written one after
/// the other while the game went on, and a crash after a whole, valid
/// generation would still open on the pack from one instant and the chest
/// from the next. A save has to be one moment before it is worth making
/// atomic, and once it is, the marker over a folder is this marker over
/// `.next` files with every loader taught a new path. Rejected too: **taking
/// each store's lock in turn and holding them all.** Twenty locks taken in
/// one order by the save and in other orders by the handlers is a deadlock
/// waiting for the day somebody adds the twenty-first.
pub(crate) fn save_stores(ctx: &Arc<Context>, dir: &Path, occasion: Occasion) -> Saved {
    // **One walk at a time.** The autosave walks on a blocking worker and is
    // not waited for: a stop that came while it was writing, or a `/save`
    // typed then, walked the same list beside it -- two writers of the one
    // `edits.bin.tmp`, the second truncating it under the first, which went
    // on writing at its own offset into the file that was then renamed into
    // place. A world could come back with a store that would not read, and
    // an unreadable store is read as an empty one. Whoever comes second
    // waits, and then writes what is true by then.
    let _one_at_a_time = WALKING.lock().unwrap_or_else(|e| e.into_inner());
    walk(ctx, dir, occasion)
}

/// **A save, and then a copy of the world folder, with no save between
/// them** (`/backup`): the copy is of exactly the moment just written, and
/// the autosave -- which waits on the same lock -- cannot put its next
/// picture into the folder while it is being read.
///
/// Copied into `<into>.partial` and renamed to `into` when whole, so a
/// backup cut short by a crash or a full disk is never listed as one
/// (`admin::backups` passes over `.partial`).
///
/// The game goes on while the folder is copied: only saves wait. Rejected:
/// copying under `Still::freeze`, with the game held -- the copy is of
/// files the save has finished writing, so holding the game for it would
/// buy nothing and cost a stall the length of a disk copy.
pub(crate) fn backup(
    ctx: &Arc<Context>,
    dir: &Path,
    into: &Path,
    occasion: Occasion,
) -> (Saved, std::io::Result<usize>) {
    let _one_at_a_time = WALKING.lock().unwrap_or_else(|e| e.into_inner());
    let saved = walk(ctx, dir, occasion);
    let mut partial = into.as_os_str().to_owned();
    partial.push(".partial");
    let partial = std::path::PathBuf::from(partial);
    let copied = (|| {
        if partial.exists() {
            std::fs::remove_dir_all(&partial)?;
        }
        let files = crate::admin::copy_world(dir, &partial)?;
        std::fs::rename(&partial, into)?;
        Ok(files)
    })();
    (saved, copied)
}

/// One walk over `STORES`, the caller holding `WALKING`.
fn walk(ctx: &Arc<Context>, dir: &Path, occasion: Occasion) -> Saved {
    // A world nobody has edited yet may have no directory: the overlay's own
    // write used to be what made it, and it is skipped while clean.
    let _ = std::fs::create_dir_all(dir);

    let frozen = ctx.still.freeze();
    let paused = std::time::Instant::now();
    PICTURE.with(|picture| *picture.borrow_mut() = Some(Vec::new()));
    let saved = Saved(
        STORES
            .iter()
            .map(|store| {
                #[cfg(test)]
                walked::note(dir, occasion, store.file);
                let written = (store.write)(ctx, dir, occasion);
                if let Err(e) = &written {
                    eprintln!("[world] {} save failed: {e}", store.file);
                }
                (store, written)
            })
            .collect(),
    );
    let files = PICTURE.with(|picture| picture.borrow_mut().take()).unwrap_or_default();
    drop(frozen);
    ctx.metrics.save_pause_us.store(paused.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed);

    if let Err(e) = write_whole(dir, files) {
        eprintln!("[world] save failed: {e}");
    }
    saved
}

/// The picture onto the disk: every file as `.next`, then [`COMMIT`], then
/// every file into its place, then [`COMMIT`] gone. See `save_stores`.
fn write_whole(dir: &Path, files: Vec<(std::path::PathBuf, Picture)>) -> std::io::Result<()> {
    if files.is_empty() {
        return Ok(());
    }
    let mut made = Vec::with_capacity(files.len());
    for (path, picture) in files {
        let bytes = match picture {
            Picture::Bytes(bytes) => Some(bytes),
            Picture::Later(make) => Some(make()?),
            Picture::Gone => None,
        };
        made.push((path, bytes));
    }
    let files = made;
    let mut names = String::new();
    for (path, bytes) in &files {
        let name = path.strip_prefix(dir).unwrap_or(path).to_string_lossy().into_owned();
        match bytes {
            Some(bytes) => {
                write_synced(&waiting(path), bytes)?;
                names.push_str(&name);
            }
            None => {
                names.push_str("- ");
                names.push_str(&name);
            }
        }
        names.push('\n');
        #[cfg(test)]
        crash_points::reached(dir);
    }
    // The folders the picture's files are in, for syncing their names:
    // the waiting files' before the commit names them, the commit's before
    // anything is moved on its say-so, the moves' before it is taken away.
    let mut folders: Vec<&Path> = files.iter().filter_map(|(path, _)| path.parent()).collect();
    folders.push(dir);
    folders.sort();
    folders.dedup();
    let sync_folders = || folders.iter().try_for_each(|folder| sync_dir(folder));
    sync_folders()?;
    let commit = dir.join(COMMIT);
    let tmp = dir.join(format!("{COMMIT}.tmp"));
    write_synced(&tmp, names.as_bytes())?;
    std::fs::rename(&tmp, &commit)?;
    sync_dir(dir)?;
    #[cfg(test)]
    crash_points::reached(dir);
    for (path, bytes) in &files {
        match bytes {
            Some(_) => std::fs::rename(waiting(path), path)?,
            None => match std::fs::remove_file(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
                _ => {}
            },
        }
        #[cfg(test)]
        crash_points::reached(dir);
    }
    sync_folders()?;
    std::fs::remove_file(&commit)?;
    #[cfg(test)]
    crash_points::reached(dir);
    Ok(())
}

/// **Where a test stands in for a crash**: a hook run at every step of a
/// save's writing, by directory, so a test can photograph the folder as a
/// process dying right there would leave it.
#[cfg(test)]
pub(crate) mod crash_points {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    type Hook = Box<dyn Fn(&Path) + Send>;
    static HOOKS: Mutex<Option<HashMap<PathBuf, Hook>>> = Mutex::new(None);

    pub fn watch(dir: &Path, hook: impl Fn(&Path) + Send + 'static) {
        HOOKS.lock().unwrap().get_or_insert_with(HashMap::new).insert(dir.to_path_buf(), Box::new(hook));
    }

    pub fn forget(dir: &Path) {
        if let Some(hooks) = HOOKS.lock().unwrap().as_mut() {
            hooks.remove(dir);
        }
    }

    pub fn reached(dir: &Path) {
        if let Some(hook) = HOOKS.lock().unwrap().as_ref().and_then(|hooks| hooks.get(dir)) {
            hook(dir);
        }
    }
}

/// **Which stores each walk visited, by directory** -- for the test that
/// every store is written by every one of the three callers. By directory
/// because tests run side by side and each writes its own.
#[cfg(test)]
pub(crate) mod walked {
    use super::Occasion;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;

    static WALKED: Mutex<Vec<(PathBuf, Occasion, &'static str)>> = Mutex::new(Vec::new());

    pub fn note(dir: &Path, occasion: Occasion, file: &'static str) {
        WALKED.lock().unwrap_or_else(|e| e.into_inner()).push((dir.to_path_buf(), occasion, file));
    }

    /// The files written into `dir` on `occasion`, in the order they were.
    pub fn files(dir: &Path, occasion: Occasion) -> Vec<&'static str> {
        WALKED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|(d, o, _)| d == dir && *o == occasion)
            .map(|&(_, _, file)| file)
            .collect()
    }

    /// Which walk wrote each file into `dir`, in the order they were written.
    pub fn occasions(dir: &Path) -> Vec<Occasion> {
        WALKED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|(d, _, _)| d == dir)
            .map(|&(_, occasion, _)| occasion)
            .collect()
    }
}

/// A store with a dirty flag of its own: nothing when nothing changed.
fn when_dirty<T>(lock: &Mutex<T>, dirty: impl Fn(&T) -> bool, save: impl FnOnce(&mut T) -> std::io::Result<usize>) -> Written {
    let mut store = lock.lock().unwrap_or_else(|e| e.into_inner());
    if !dirty(&store) {
        return Ok(None);
    }
    save(&mut store).map(Some)
}

/// The players: everyone still connected written into their profile as
/// they stand, so a crash or a stop does not roll them back to wherever
/// they last logged out -- for a long session a lot of walking.
pub(crate) fn profiles(ctx: &Arc<Context>, dir: &Path, _: Occasion) -> Written {
    for handle in ctx.registry.handles() {
        crate::store_profile(ctx, &handle);
    }
    ctx.profiles.lock().unwrap_or_else(|e| e.into_inner()).save(dir)
}

/// The block overlay. See `Occasion` for why the autosave alone asks
/// whether it changed.
fn edits(ctx: &Arc<Context>, dir: &Path, occasion: Occasion) -> Written {
    if occasion == Occasion::Autosave && !ctx.world.has_unsaved_changes() {
        return Ok(None);
    }
    ctx.world.save(dir).map(Some)
}

fn chests(ctx: &Arc<Context>, dir: &Path, _: Occasion) -> Written {
    when_dirty(&ctx.chests, |c| c.is_dirty(), |c| c.save(dir))
}

fn fires(ctx: &Arc<Context>, dir: &Path, _: Occasion) -> Written {
    when_dirty(&ctx.fires, |f| f.is_dirty(), |f| f.save(dir))
}

fn wildfire(ctx: &Arc<Context>, dir: &Path, _: Occasion) -> Written {
    when_dirty(&ctx.wildfire, |w| w.is_dirty(), |w| w.save(dir))
}

fn upheaval(ctx: &Arc<Context>, dir: &Path, _: Occasion) -> Written {
    when_dirty(&ctx.upheaval, |u| u.is_dirty(), |u| u.save(dir))
}

/// The fields' thirst in a drought. **Every save**: it grows every second a
/// dry field stands, and the file is a line a thirsty crop.
fn parched(ctx: &Arc<Context>, dir: &Path, _: Occasion) -> Written {
    ctx.growth.lock().unwrap_or_else(|e| e.into_inner()).save_parched(dir).map(Some)
}

/// How far through its stage everything growing is (`Growth::left_carry`),
/// on the thirst's terms.
fn ripening(ctx: &Arc<Context>, dir: &Path, _: Occasion) -> Written {
    ctx.growth.lock().unwrap_or_else(|e| e.into_inner()).save_ripening(dir).map(Some)
}

fn pits(ctx: &Arc<Context>, dir: &Path, _: Occasion) -> Written {
    when_dirty(&ctx.pits, |p| p.is_dirty(), |p| p.save(dir))
}

fn racks(ctx: &Arc<Context>, dir: &Path, _: Occasion) -> Written {
    when_dirty(&ctx.drying, |r| r.is_dirty(), |r| r.save(dir))
}

fn peat(ctx: &Arc<Context>, dir: &Path, _: Occasion) -> Written {
    when_dirty(&ctx.peat, |p| p.is_dirty(), |p| p.save(dir))
}

fn walls(ctx: &Arc<Context>, dir: &Path, _: Occasion) -> Written {
    when_dirty(&ctx.walls, |w| w.is_dirty(), |w| w.save(dir))
}

fn caches(ctx: &Arc<Context>, dir: &Path, _: Occasion) -> Written {
    when_dirty(&ctx.caches, |c| c.is_dirty(), |c| c.save(dir))
}

fn carrion(ctx: &Arc<Context>, dir: &Path, _: Occasion) -> Written {
    when_dirty(&ctx.carrion, |c| c.is_dirty(), |c| c.save(dir))
}

/// The kept animals. **Every save, with no dirty flag**: a flock moves every
/// tick, so "nothing changed" is never true of it, and the file is a few
/// dozen records.
fn herd(ctx: &Arc<Context>, dir: &Path, _: Occasion) -> Written {
    ctx.animals.lock().unwrap_or_else(|e| e.into_inner()).save_herd(dir).map(Some)
}

fn traps(ctx: &Arc<Context>, dir: &Path, _: Occasion) -> Written {
    when_dirty(&ctx.fishing, |f| f.is_dirty(), |f| f.save(dir))
}

/// Where the players live, for the rats. Every save: it changes whenever
/// anybody stands anywhere.
fn haunts(ctx: &Arc<Context>, dir: &Path, _: Occasion) -> Written {
    ctx.vermin.lock().unwrap_or_else(|e| e.into_inner()).save(dir).map(Some)
}

fn rafts(ctx: &Arc<Context>, dir: &Path, _: Occasion) -> Written {
    when_dirty(&ctx.rafts, |r| r.is_dirty(), |r| r.save(dir))
}

/// What is lying on the ground. **Every save, with no dirty flag**, for the
/// herd's reason: a tumbleweed rolls every tick and every drop ages, and the
/// file is at most `items::MAX_ITEMS` records. It used to be no save at all
/// -- "a restart is a tidy-up" -- and what that tidied was the skin dropped
/// to make room in the pack, the stone left by the firepit and the whole of
/// a broken chest, every time the game was closed.
fn litter(ctx: &Arc<Context>, dir: &Path, _: Occasion) -> Written {
    ctx.items.lock().unwrap_or_else(|e| e.into_inner()).save(dir, std::time::Instant::now()).map(Some)
}

/// The arrows stuck in blocks, for the same reason and on the same terms:
/// a volley into a hillside is a quiver's worth of work, and the quit after
/// it used to take every one of them.
fn arrows(ctx: &Arc<Context>, dir: &Path, _: Occasion) -> Written {
    ctx.arrows.lock().unwrap_or_else(|e| e.into_inner()).save(dir).map(Some)
}

/// What each mod handed the host to keep (`crate::ModSaveFile`). Opaque
/// bytes keyed by mod name, written atomically like everything else here.
#[cfg(feature = "mods")]
fn mods(ctx: &Arc<Context>, dir: &Path, _: Occasion) -> Written {
    let blobs = ctx.mods.lock().unwrap_or_else(|e| e.into_inner()).take_dirty_blobs();
    if blobs.is_empty() {
        return Ok(None);
    }
    let count = blobs.len();
    let payload = crate::ModSaveFile { version: crate::MOD_SAVE_VERSION, blobs };
    let bytes = bincode::serialize(&payload).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    put(&dir.join("mods.bin"), &bytes)?;
    Ok(Some(count))
}

/// The world's age in days, hour in the fraction (`crate::clock_path`).
/// Every save: it is one line of text, and a crash that lost it wound the
/// season and the hour back under a world that had moved on.
fn clock(ctx: &Arc<Context>, dir: &Path, _: Occasion) -> Written {
    put(&crate::clock_path(dir), format!("{}\n", ctx.clock.world_days()))?;
    Ok(Some(1))
}

#[cfg(test)]
#[path = "stores_tests.rs"]
mod tests;

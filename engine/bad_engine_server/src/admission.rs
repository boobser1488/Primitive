//! Who may knock, and who has which chunk.
//!
//! Two counts a server keeps beside its players, both about surviving a lot
//! of them, both the game's `Registry`'s until Bad Engine step 10b-ii:
//!
//! * **[`Admission`]**: a connection is counted *before* its handshake,
//!   against its address and against everybody else still at the door, so
//!   a flood of half-open connections cannot fill the server.
//! * **[`Subscriptions`]**: a chunk -> subscribers index. Broadcasting a
//!   block edit used to walk every connected player and test whether they
//!   had that chunk loaded: O(players) per edit. With the reverse index it
//!   is O(players who can actually see it), which at 500 players spread
//!   over a map is a completely different number.
//!
//! The players themselves -- their handles, their queues, who they are --
//! stay the game's; both of these hold ids and counts and nothing else.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, RwLock};

use bad_engine_core::ChunkPos;

/// Why a connection was not let in to knock.
#[derive(Debug)]
pub enum AdmissionError {
    ServerFull,
    TooManyConnectionsFromIp,
    /// Too many connections, from everywhere together, that have knocked and
    /// are not yet players.
    TooManyAtTheDoor,
}

/// What a connection is counted against: its address, or for IPv6 the /64
/// it is in -- one subscriber's worth of addresses, all of them theirs to
/// connect from, so a count per address was no count there. An IPv4 address
/// in IPv6 dress (`::ffff:a.b.c.d`) is its IPv4 self.
pub fn admission_key(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) => IpAddr::V6(std::net::Ipv6Addr::from(u128::from(v6) & !((1u128 << 64) - 1))),
        v4 => v4,
    }
}

/// Connections let in to knock, counted per address and as a whole.
pub struct Admission {
    ip_counts: Mutex<HashMap<IpAddr, u32>>,
    /// Every connection admitted and not yet released. Changed only under
    /// `ip_counts`' lock, so the two always agree.
    admitted: AtomicUsize,
    max_players: usize,
    max_per_ip: u32,
    /// The most connections admitted and not players at once.
    max_pending: usize,
}

impl Admission {
    pub fn new(max_players: usize, max_per_ip: u32) -> Self {
        Self {
            ip_counts: Mutex::new(HashMap::new()),
            admitted: AtomicUsize::new(0),
            max_players,
            max_per_ip,
            max_pending: usize::MAX,
        }
    }

    /// The same, with a cap on connections waiting to become players.
    pub fn with_max_pending(self, max_pending: usize) -> Self {
        Self { max_pending, ..self }
    }

    /// Reserves a connection slot *before* the handshake, so a flood of
    /// half-open connections from one address cannot fill the server.
    /// `players` is how many are in the world now; asked as the server fills
    /// and again under the count's lock, which is when it was always asked.
    pub fn admit(&self, addr: SocketAddr, players: impl Fn() -> usize) -> Result<(), AdmissionError> {
        if players() >= self.max_players {
            return Err(AdmissionError::ServerFull);
        }
        let mut counts = self.ip_counts.lock().unwrap_or_else(|e| e.into_inner());
        // **The door as a whole, and not only each address at it.** The
        // per-address count stopped one machine holding every handshake
        // open; a few hundred machines, each politely inside it, still
        // could, and every one of those is a socket, a task and a handshake
        // timer. Players already in are not counted here.
        let admitted = self.admitted.load(Ordering::Relaxed);
        if admitted.saturating_sub(players()) >= self.max_pending {
            return Err(AdmissionError::TooManyAtTheDoor);
        }
        let entry = counts.entry(admission_key(addr.ip())).or_insert(0);
        if *entry >= self.max_per_ip {
            return Err(AdmissionError::TooManyConnectionsFromIp);
        }
        *entry += 1;
        self.admitted.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    /// Gives an admitted connection's slot back.
    pub fn release(&self, addr: SocketAddr) {
        let mut counts = self.ip_counts.lock().unwrap_or_else(|e| e.into_inner());
        let key = admission_key(addr.ip());
        if let Some(entry) = counts.get_mut(&key) {
            *entry = entry.saturating_sub(1);
            self.admitted.fetch_sub(1, Ordering::Relaxed);
            if *entry == 0 {
                counts.remove(&key);
            }
        }
    }
}

/// Chunk -> everyone who currently has it loaded.
pub struct Subscriptions<Id> {
    map: RwLock<HashMap<ChunkPos, HashSet<Id>>>,
}

impl<Id> Default for Subscriptions<Id> {
    fn default() -> Self {
        Self { map: RwLock::new(HashMap::new()) }
    }
}

impl<Id: Copy + Eq + Hash> Subscriptions<Id> {
    pub fn subscribe(&self, id: Id, pos: ChunkPos) {
        self.map.write().unwrap_or_else(|e| e.into_inner()).entry(pos).or_default().insert(id);
    }

    pub fn unsubscribe(&self, id: Id, pos: ChunkPos) {
        self.unsubscribe_all(id, [pos]);
    }

    /// Takes `id` off every chunk in `loaded`, under one hold of the lock:
    /// what a player leaving does.
    pub fn unsubscribe_all(&self, id: Id, loaded: impl IntoIterator<Item = ChunkPos>) {
        let mut map = self.map.write().unwrap_or_else(|e| e.into_inner());
        for pos in loaded {
            if let Some(set) = map.get_mut(&pos) {
                set.remove(&id);
                if set.is_empty() {
                    map.remove(&pos);
                }
            }
        }
    }

    /// Everyone subscribed to this chunk, copied out so the lock is let go
    /// before the caller looks anybody up.
    pub fn ids(&self, pos: ChunkPos) -> Vec<Id> {
        self.map.read().unwrap_or_else(|e| e.into_inner()).get(&pos).map(|set| set.iter().copied().collect()).unwrap_or_default()
    }

    /// How many chunks somebody has loaded.
    pub fn count(&self) -> usize {
        self.map.read().unwrap_or_else(|e| e.into_inner()).len()
    }
}

#[cfg(test)]
#[path = "admission_tests.rs"]
mod tests;

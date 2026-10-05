//! Настройки сервера. Loaded from `server_settings.toml` next to wherever
//! the server binary runs; if the file doesn't exist we write out the
//! defaults, each key with a line saying what it is, so there's always
//! something to edit next time instead of a startup failure.
//!
//! **`server_settings.toml`, and it was `settings.toml`.** The client's file
//! is `client_settings.toml` for the same reason (`primitive_client`'s
//! `SETTINGS_PATH`): two programs started from one folder used to fight
//! over one name, and a bare `settings.toml` beside a server says nothing
//! about whose it is. An old server's `settings.toml` is renamed on the
//! first start -- see `migrate_legacy` -- and a client's is left alone.
//!
//! Every knob that matters for running this at scale is here rather than
//! hard-coded: tick rate, interest radius, per-client queue depth, chunk
//! streaming budget, cache size, connection caps, and the whole
//! anti-cheat section.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerSettings {
    pub bind_addr: String,
    /// Shown to clients in `Welcome`, and in the console banner.
    pub server_name: String,
    pub world_seed: u32,
    /// Which generator makes the terrain. See `worldgen::Preset`.
    ///
    /// A seed says *which* world of a kind; this says of what kind. It
    /// lives beside the seed here for the same reason it lives beside
    /// the seed in a singleplayer world's `world.toml`: the pair is what
    /// the saved edits were written against, and changing either one
    /// puts a player's buildings on ground that never existed.
    pub world_preset: primitive_shared::worldgen::Preset,
    /// Where on the planet the world is laid. See `worldgen::Zone`.
    ///
    /// Beside the seed and the preset for their reason, and like them not
    /// something to change under a world with edits in it: the same
    /// buildings laid at another latitude stand in another country.
    pub world_zone: primitive_shared::worldgen::Zone,
    /// Which scale the country is drawn at. See `worldgen::Scale`.
    ///
    /// **A file without it is an old world's**, and reads as
    /// `Scale::Regional` -- the field's own default, not the struct's: a
    /// server upgraded under an existing world keeps the ground its players
    /// built on, and a server writing its first settings file writes the
    /// newest generator's (`Scale::Planet`; see `load`). Not something to change under a world with edits in it, for
    /// the seed's reason.
    #[serde(default = "primitive_shared::worldgen::Scale::unrecorded")]
    pub world_scale: primitive_shared::worldgen::Scale,
    /// How big the planet is, for a world at `Scale::Planet`; read by no
    /// other scale. See `worldgen::PlanetSize`.
    ///
    /// Beside the scale for the scale's reason, and like it not something
    /// to change under a world with edits in it: the same buildings on a
    /// lap of another length stand in another country. A file without it
    /// is the Earth's, which is also the default size of a new planet.
    #[serde(default)]
    pub world_planet: primitive_shared::worldgen::PlanetSize,
    /// Where the world was landed from orbit, `[degrees north, degrees
    /// east]`, or nothing for the zone's own landing. Chosen once, when the
    /// world is made (the client's view from orbit writes it into the
    /// world's `world.toml`; a dedicated server's owner can write it here
    /// by hand), and never changed after: it is where the world is cut from
    /// the planet (`WorldGen::landed_at`), so moving it moves every chunk.
    #[serde(default)]
    pub world_landing: Option<(f64, f64)>,
    /// How often the ground moves on its own -- slides, sagging roofs,
    /// quakes (`upheaval::Frequency`). Unlike the four above, a thing that
    /// may be changed under a world with edits in it: it decides what
    /// happens next, not what ground the edits stand on. A file without it
    /// is `rare`, the owner's default.
    #[serde(default)]
    pub ground_events: primitive_shared::upheaval::Frequency,
    /// Hard cap on simultaneous players. Beyond this, new connections are
    /// answered with `Rejected(ServerFull)` instead of being silently
    /// dropped, so the client can say something useful.
    pub max_players: usize,

    // ---- simulation ----
    /// Simulation/broadcast rate. Player snapshots are assembled once per
    /// tick, not once per received movement message.
    pub tick_rate_hz: f32,
    /// How far (in blocks) another player has to be before we stop
    /// including them in someone's snapshot. This is the single most
    /// important number for player-count scaling: cost per tick is
    /// O(players × players-in-radius), not O(players²).
    pub interest_radius_blocks: f32,
    /// How far the server is willing to stream chunks. A client asking
    /// for more than this gets ignored (and flagged, see anti-cheat).
    pub view_distance_chunks: i32,
    /// Full in-game day length in real seconds. Drives the sun position,
    /// sky colour and skylight level on every client.
    ///
    /// Thirty minutes by default. It was fifteen, then twenty after "ночь
    /// быстро наступает", and thirty is the number the player asked for
    /// outright ("сделай сутки 30 минут"). A day is the clock every other slow thing in the world is
    /// measured against -- rot, growth, a fire burning down -- so lengthening
    /// it slows all of them together, which is the point. Dusk is the other
    /// half of the same complaint and is the sky's: see `TWILIGHT_FALL` in
    /// the client's `engine::sky`.
    pub day_length_seconds: f32,
    /// Time of day the world starts at (0.0 = midnight, 0.5 = noon).
    pub start_time_of_day: f32,

    // ---- streaming / memory ----
    /// Chunks kept in RAM. Beyond this the least-recently-used ones are
    /// dropped; because generation is deterministic and player edits live
    /// in a separate overlay, an evicted chunk can be rebuilt byte-identical
    /// later. Memory is therefore bounded by this number, not by how much
    /// of the world players have explored.
    pub max_cached_chunks: usize,
    /// Chunks sent to a single client per tick. Caps how much one player
    /// joining can starve everyone else's traffic.
    ///
    /// This is a *sending* budget and no longer a generation one: since
    /// terrain moved onto its own pool (`logic::chunkgen`) a chunk that
    /// is not ready yet costs the pump nothing, so this number can be
    /// what it was always meant to be -- how much of one player's world
    /// may go down the wire in a fiftieth of a second.
    pub chunk_send_budget_per_tick: usize,
    /// Threads the terrain generator runs on. Zero means "one per core
    /// less two", leaving a core for the async runtime driving the
    /// sockets and one for the machine.
    ///
    /// Worth setting by hand in exactly two cases: a shared host, where
    /// the server should not take every core it can see; and a
    /// single-core box, where a value of 1 is what the default already
    /// clamps to.
    #[serde(default)]
    pub generator_threads: usize,
    /// Chunks generated around the spawn point at startup, as a radius
    /// in chunks. Zero disables it.
    ///
    /// The first player to join asks for this exact area and waits for
    /// it; making it while nobody is connected costs nothing and is the
    /// difference between walking into a world and watching one appear.
    #[serde(default = "default_pregenerate_radius")]
    pub pregenerate_radius_chunks: i32,
    /// Depth of a client's outgoing queue. A client that can't keep up
    /// fills this; see `slow_client_drop_threshold`.
    pub outgoing_queue_capacity: usize,
    /// Pending chunk requests queued per client before new ones are
    /// dropped (the client re-requests anything still missing).
    pub chunk_queue_capacity: usize,
    /// How many messages we're willing to drop for one client before
    /// deciding the connection is hopeless and closing it. Without this a
    /// single slow client would either stall the server (unbounded
    /// blocking send) or grow its queue forever (unbounded channel).
    pub slow_client_drop_threshold: u64,

    // ---- connection hygiene ----
    pub keepalive_interval_secs: f32,
    /// No traffic at all from a client for this long -> disconnect.
    pub client_timeout_secs: f32,
    /// Time a connection gets to complete its handshake before it's cut.
    pub handshake_timeout_secs: f32,
    /// Crude anti-DoS: simultaneous connections allowed from one IP.
    pub max_connections_per_ip: u32,

    // ---- who may come in ----
    /// The server's own password, **as the operator types it**: written
    /// here in plain, and at the next start hashed into
    /// `server_password_hash` and taken back out of this file
    /// (`ServerSettings::load_or_default`). Rejected: asking the operator to
    /// paste an argon2 line they would have to make with some other tool.
    /// The plain text is in the file for exactly as long as it takes the
    /// server to start once.
    #[serde(default)]
    pub server_password: String,
    /// The server's password, hashed (argon2id). Empty is no password.
    #[serde(default)]
    pub server_password_hash: String,
    /// Nobody plays until something has said who they are -- a plugin
    /// calling `mark_verified`, or a device key from a password login.
    ///
    /// Off by default, which keeps a server with no login plugin working
    /// as it always has. **A plugin that answers `on_join_unverified`
    /// turns the door on by itself** (see `net::gate`): a plugin that asks
    /// for a password and a server that lets people in before the answer
    /// would be a password nobody needs.
    #[serde(default)]
    pub require_verification: bool,
    /// How long somebody may stand at the door before they are shown out.
    #[serde(default = "default_verification_timeout")]
    pub verification_timeout_secs: f32,

    // ---- persistence ----
    /// Directory for the block-edit overlay. Empty = don't persist.
    pub world_dir: String,
    /// Folder scanned for plugins at startup. Each subfolder with a
    /// `plugin.toml` is one plugin.
    pub plugin_dir: String,
    /// Where native mods live. See `logic::mods`.
    ///
    /// Its own directory rather than sharing the plugins' one, because
    /// they are different things with different manifests and different
    /// risks -- and because "drop this folder in and it runs native code
    /// in my server" deserves to be a deliberate act rather than a file
    /// that happened to land beside a script.
    #[serde(default = "default_mod_dir")]
    pub mod_dir: String,
    pub autosave_interval_secs: f32,

    // ---- observability ----
    /// How often to print the stats line (0 = never).
    pub stats_interval_secs: f32,

    pub anticheat: AntiCheatSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AntiCheatSettings {
    pub enabled: bool,
    /// Blocks per second a player may move horizontally. The client
    /// walks at 5.5 and *sprints at 8.8*, which is the number this has
    /// to leave room for; the rest of the headroom absorbs lag spikes
    /// and the occasional bunched-up update.
    ///
    /// The sprint is the half that gets forgotten, and forgetting it
    /// rubber-bands every running player on the server. The client-side
    /// test `the_fastest_an_honest_client_can_move_fits_inside_the_servers_limits`
    /// measures what the collider actually produces and holds it against
    /// this.
    pub max_horizontal_speed: f32,
    /// Downward speed is bounded by terminal velocity in the client's
    /// physics; upward is bounded by the jump impulse.
    pub max_vertical_speed: f32,
    /// A single position delta larger than this is a teleport, whatever
    /// the timing says.
    pub max_teleport_distance: f32,
    /// Total climb allowed while the client claims to be airborne before
    /// we call it flight. A legal jump gains about 1.5 blocks.
    pub max_airborne_ascent: f32,
    /// Seconds a client may claim to be airborne without losing height.
    pub max_hover_seconds: f32,
    /// Interaction range for breaking/placing, in blocks, measured from
    /// the player's eyes.
    ///
    /// The client reaches 4.0 (`INTERACT_RANGE`), and the gap is not
    /// slack for its own sake: this is measured to the *centre* of the
    /// cell, which is up to 0.87 further than the face the player
    /// clicked, from the last position the server accepted, which is up
    /// to a network update stale. The comment here used to say the
    /// client used 6.0, which it has not for some time -- and a wrong
    /// number in a comment beside a limit is an invitation to lower the
    /// limit onto honest players.
    pub max_reach: f32,
    /// Reject a claimed `on_ground` when the block underneath is air *and*
    /// we already have that chunk cached (we never generate a chunk just
    /// to run this check).
    pub verify_ground: bool,
    /// Horizontal limit of the playable world, in blocks.
    pub world_border: f32,

    // ---- rate limits (token buckets, per client) ----
    pub max_messages_per_sec: f32,
    /// **Sixty, and it was fifteen when a block was one edit.** A rock or
    /// a soil comes away a quarter at a time now (`primitive_shared::dig`),
    /// so a dig that used to send one message sends four -- and the fastest
    /// ground in the game with the right tool is well under half a second,
    /// which put an honest player with a shovel inside a bucket sized for
    /// one edit a block. Four times the number is the same number of
    /// *blocks* a second it always allowed.
    pub max_block_edits_per_sec: f32,
    pub max_chunk_requests_per_sec: f32,
    pub max_transform_updates_per_sec: f32,
    pub max_chat_per_sec: f32,

    /// Violation score at which the player is kicked. Each violation adds
    /// weight (a teleport is worth more than a slightly-too-fast step),
    /// and the score decays over time so one bad lag spike never
    /// accumulates into a ban.
    pub violation_kick_threshold: f32,
    pub violation_decay_per_sec: f32,
}

/// Two minutes at the door: long enough to read a window and type a
/// password on a phone, short enough that a connection that walked away
/// does not hold a slot.
fn default_verification_timeout() -> f32 {
    120.0
}

/// The spawn area, pre-made. Four chunks is a 9x9 block of terrain --
/// enough that a player is standing in finished world the instant they
/// arrive, small enough that it is a few dozen milliseconds of a pool
/// that has nothing else to do yet.
fn default_mod_dir() -> String {
    "mods".to_string()
}

fn default_pregenerate_radius() -> i32 {
    4
}

/// What a server is called when nobody has named it: the game's own name,
/// which an unbranded build (`--features unbranded`) does not carry. The
/// client's `brand::NAME` is the same word and a test there says so -- the
/// feature is forwarded from the client, so they are built together.
pub const DEFAULT_SERVER_NAME: &str = if cfg!(feature = "unbranded") { "Voxel Game" } else { "Primitive" };

impl Default for ServerSettings {
    fn default() -> Self {
        Self {
            bind_addr: "0.0.0.0:7878".to_string(),
            server_name: DEFAULT_SERVER_NAME.to_string(),
            world_seed: 1337,
            world_preset: primitive_shared::worldgen::Preset::Normal,
            world_zone: primitive_shared::worldgen::Zone::Temperate,
            world_scale: primitive_shared::worldgen::Scale::Landforms,
            world_planet: primitive_shared::worldgen::PlanetSize::default(),
            world_landing: None,
            ground_events: primitive_shared::upheaval::Frequency::Rare,
            max_players: 256,

            tick_rate_hz: 20.0,
            interest_radius_blocks: 160.0,
            view_distance_chunks: 8,
            day_length_seconds: 1800.0,
            start_time_of_day: 0.3,

            max_cached_chunks: 8192,
            chunk_send_budget_per_tick: 8,
            generator_threads: 0,
            pregenerate_radius_chunks: default_pregenerate_radius(),
            outgoing_queue_capacity: 512,
            chunk_queue_capacity: 1024,
            slow_client_drop_threshold: 256,

            keepalive_interval_secs: 5.0,
            client_timeout_secs: 30.0,
            handshake_timeout_secs: 10.0,
            max_connections_per_ip: 8,

            server_password: String::new(),
            server_password_hash: String::new(),
            require_verification: false,
            verification_timeout_secs: default_verification_timeout(),

            world_dir: "world".to_string(),
            plugin_dir: "plugins".to_string(),
            mod_dir: default_mod_dir(),
            autosave_interval_secs: 120.0,

            stats_interval_secs: 30.0,

            anticheat: AntiCheatSettings::default(),
        }
    }
}

impl Default for AntiCheatSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            max_horizontal_speed: 12.0,
            max_vertical_speed: 60.0,
            max_teleport_distance: 24.0,
            max_airborne_ascent: 4.0,
            max_hover_seconds: 3.0,
            max_reach: 5.5,
            verify_ground: true,
            world_border: 2_000_000.0,

            max_messages_per_sec: 200.0,
            max_block_edits_per_sec: 60.0,
            max_chunk_requests_per_sec: 400.0,
            max_transform_updates_per_sec: 40.0,
            max_chat_per_sec: 2.0,

            violation_kick_threshold: 12.0,
            violation_decay_per_sec: 0.5,
        }
    }
}

const SETTINGS_PATH: &str = "server_settings.toml";
/// What the file was called until it had the server's name in it.
const LEGACY_SETTINGS_PATH: &str = "settings.toml";

/// Whether a `settings.toml` is a server's rather than an old client's.
///
/// Both programs wrote that name once, and the client still reads its old
/// one to carry it over (`client_settings.toml`'s migration). A server that
/// took a client's file for its own would rename it out from under the
/// client and start on defaults with a thousand keys it does not know, so
/// the file has to carry a key only a server writes.
fn is_server_file(text: &str) -> bool {
    text.parse::<toml::Table>()
        .is_ok_and(|table| ["bind_addr", "tick_rate_hz", "anticheat"].iter().any(|key| table.contains_key(*key)))
}

/// Renames an old server's `settings.toml` to `server_settings.toml`, once,
/// and says so. Nothing happens when the new file is already there -- it
/// is the operator's and wins -- or when the old one is not a server's.
fn migrate_legacy() {
    if std::path::Path::new(SETTINGS_PATH).exists() {
        return;
    }
    let Ok(text) = std::fs::read_to_string(LEGACY_SETTINGS_PATH) else {
        return;
    };
    if !is_server_file(&text) {
        return;
    }
    match std::fs::rename(LEGACY_SETTINGS_PATH, SETTINGS_PATH) {
        Ok(()) => println!(
            "[settings] {LEGACY_SETTINGS_PATH} is now {SETTINGS_PATH}: the server's settings carry its name, as the client's do"
        ),
        Err(e) => eprintln!(
            "[settings] could not rename {LEGACY_SETTINGS_PATH} to {SETTINGS_PATH} ({e}); \
             starting from defaults -- rename it by hand to keep what is in it"
        ),
    }
}

/// One line about each key, written above it in a new file.
///
/// **In the file rather than only in the guide**, because the file is what
/// an operator has open when they wonder what `chunk_send_budget_per_tick`
/// is, on a machine with no browser. Written once, when the file is made:
/// the file is the operator's from then on, comments and all (see
/// `hide_plain_password` for why nothing re-serialises it).
const KEY_NOTES: &[(&str, &str)] = &[
    ("bind_addr", "Адрес и порт, на которых сервер ждёт игроков. 0.0.0.0 -- все сетевые карты."),
    ("server_name", "Имя сервера в списке серверов и в приветствии."),
    ("world_seed", "Зерно мира. Вместе с world_preset решает, каким будет рельеф; после первых построек не менять."),
    ("world_preset", "Какой генератор строит рельеф (Normal и другие из worldgen::Preset)."),
    ("world_zone", "В каком климатическом поясе планеты лежит мир."),
    ("world_scale", "Planet -- мир-планета с линией перемены дат; Landforms -- бесконечная плоскость."),
    ("world_planet", "Размер планеты, если world_scale = Planet."),
    ("world_landing", "Где на планете появляются новые игроки, [x, z]; без строки -- выбирается само."),
    ("ground_events", "Как часто случаются оползни и провалы (Never, Rare, ...)."),
    ("max_players", "Сколько игроков может быть на сервере одновременно."),
    ("tick_rate_hz", "Тактов мира в секунду. 20 -- как задумано; больше -- дороже, меньше -- рывками."),
    ("interest_radius_blocks", "Дальше этого (в блоках) другие игроки и звери не присылаются."),
    ("view_distance_chunks", "Сколько чанков вокруг игрока сервер готов отдать."),
    ("day_length_seconds", "Длина суток в реальных секундах."),
    ("start_time_of_day", "Время суток нового мира: 0 -- полночь, 0.5 -- полдень."),
    ("max_cached_chunks", "Сколько чанков держать в памяти; лишние выгружаются, самые давние первыми."),
    ("chunk_send_budget_per_tick", "Сколько чанков одному игроку за такт."),
    ("generator_threads", "Потоков генерации мира; 0 -- по числу ядер."),
    ("pregenerate_radius_chunks", "Сколько чанков вокруг места появления построить заранее, до первого игрока."),
    ("outgoing_queue_capacity", "Длина очереди сообщений к одному игроку."),
    ("chunk_queue_capacity", "Сколько запросов чанков одного игрока ждут в очереди."),
    ("slow_client_drop_threshold", "Сколько сообщений можно потерять для медленного игрока, прежде чем отключить его."),
    ("keepalive_interval_secs", "Как часто проверять, что соединение живо, в секундах."),
    ("client_timeout_secs", "Тишина от игрока дольше этого -- отключение."),
    ("handshake_timeout_secs", "Сколько секунд даётся на вход, прежде чем соединение закрыть."),
    ("max_connections_per_ip", "Сколько соединений одновременно с одного адреса."),
    ("server_password", "Пароль сервера. Впишите сюда: при запуске он будет заменён хешем ниже и из файла исчезнет."),
    ("server_password_hash", "Хеш пароля. Пишется сервером; пустая строка -- сервер без пароля."),
    ("require_verification", "Пускать только игроков, подтвердивших свой ключ."),
    ("verification_timeout_secs", "Сколько секунд ждать подтверждения ключа."),
    ("world_dir", "Папка с сохранениями мира. Пусто -- ничего не сохранять."),
    ("plugin_dir", "Папка плагинов: каждая подпапка с plugin.toml -- плагин."),
    ("mod_dir", "Папка модов (библиотеки .dll / .so)."),
    ("autosave_interval_secs", "Как часто сохранять мир, в секундах."),
    ("stats_interval_secs", "Как часто печатать строку статистики; 0 -- никогда."),
    ("anticheat", "Античит: что сервер считает невозможным и что за это бывает."),
    ("anticheat.enabled", "Включён ли античит вообще."),
    ("anticheat.max_horizontal_speed", "Блоков в секунду по горизонтали, быстрее которых нельзя."),
    ("anticheat.max_vertical_speed", "Блоков в секунду вверх, быстрее которых нельзя."),
    ("anticheat.max_teleport_distance", "Сдвиг больше этого за раз -- телепорт, и игрока возвращают."),
    ("anticheat.max_airborne_ascent", "Сколько блоков можно набрать в воздухе, не стоя ни на чём."),
    ("anticheat.max_hover_seconds", "Сколько секунд можно висеть в воздухе, не теряя высоты."),
    ("anticheat.max_reach", "Как далеко рука достаёт до блока, в блоках от глаз."),
    ("anticheat.verify_ground", "Не верить «стою на земле», если под ногами воздух."),
    ("anticheat.world_border", "Граница мира по горизонтали, в блоках."),
    ("anticheat.max_messages_per_sec", "Сообщений от игрока в секунду, всего."),
    ("anticheat.max_block_edits_per_sec", "Правок блоков в секунду."),
    ("anticheat.max_chunk_requests_per_sec", "Запросов чанков в секунду."),
    ("anticheat.max_transform_updates_per_sec", "Сообщений о движении в секунду."),
    ("anticheat.max_chat_per_sec", "Строк чата в секунду."),
    ("anticheat.violation_kick_threshold", "Сколько нарушений набрать, чтобы вылететь с сервера."),
    ("anticheat.violation_decay_per_sec", "Как быстро нарушения забываются, в единицах в секунду."),
];

/// A new settings file: the defaults as `toml` writes them, with the line
/// from `KEY_NOTES` above each key and a word at the top about the file.
fn annotated(text: &str) -> String {
    let mut out = String::from(
        "# Настройки сервера Primitive. Правьте и перезапускайте сервер.\n\
         # Строку можно удалить -- тогда действует значение по умолчанию.\n\n",
    );
    let mut section = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        let key = if let Some(name) = trimmed.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
            section = name.to_string();
            Some(name.to_string())
        } else {
            trimmed.split_once('=').map(|(key, _)| {
                let key = key.trim();
                if section.is_empty() { key.to_string() } else { format!("{section}.{key}") }
            })
        };
        if let Some(note) = key.and_then(|key| KEY_NOTES.iter().find(|(name, _)| *name == key)) {
            out.push_str("# ");
            out.push_str(note.1);
            out.push('\n');
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// The settings file with its plain `server_password` line replaced by the
/// hash, **line by line rather than re-serialised**.
///
/// Rejected: writing the whole struct back out. The file is one an
/// operator edits by hand and comments; `toml` would hand it back in its
/// own order with every comment gone, and an operator who wrote a password
/// into it would find their notes erased by the act of starting the server.
fn hide_plain_password(text: &str, hash: &str) -> String {
    let is_key = |line: &str, key: &str| {
        line.trim_start()
            .strip_prefix(key)
            .is_some_and(|rest| rest.trim_start().starts_with('='))
    };
    let mut out = Vec::new();
    let mut placed = false;
    for line in text.lines() {
        if is_key(line, "server_password_hash") {
            continue;
        }
        if is_key(line, "server_password") {
            out.push("server_password = \"\"".to_string());
            out.push(format!("server_password_hash = \"{hash}\""));
            placed = true;
            continue;
        }
        out.push(line.to_string());
    }
    if !placed {
        // The password came from somewhere other than a line of its own;
        // the hash still has to be kept, or the next start has no password.
        out.insert(0, format!("server_password_hash = \"{hash}\""));
    }
    let mut joined = out.join("\n");
    joined.push('\n');
    joined
}

impl ServerSettings {
    pub fn load_or_default() -> Self {
        migrate_legacy();
        let mut settings = match std::fs::read_to_string(SETTINGS_PATH) {
            Ok(text) => match toml::from_str::<Self>(&text) {
                Ok(settings) => {
                    println!("loaded {SETTINGS_PATH}");
                    settings
                }
                Err(e) => {
                    eprintln!("{SETTINGS_PATH} is invalid ({e}), using defaults");
                    Self::default()
                }
            },
            Err(_) => {
                // **A server writing its first settings file makes a
                // planet**, the scale of every new world (`Scale::Planet`).
                // Not `Default`, which is the world every server test was
                // written against and stays the landforms' plane: a test of
                // a raft or a chest is not a test of the date line.
                let settings = Self { world_scale: primitive_shared::worldgen::Scale::Planet, ..Self::default() };

                if let Ok(text) = toml::to_string_pretty(&settings) {
                    if std::fs::write(SETTINGS_PATH, annotated(&text)).is_ok() {
                        println!("wrote default {SETTINGS_PATH}");
                    }
                }
                settings
            }
        };
        settings.clamp();
        // **A password typed into the file leaves the file at the first
        // start.** Hashed, the hash written where the plain text was, and
        // the plain text gone -- so the file can be shown to whoever is
        // helping with the server without giving the server away.
        if !settings.server_password.is_empty() {
            let hash = crate::logic::credentials::hash_password(&settings.server_password);
            settings.server_password.clear();
            settings.server_password_hash = hash.clone();
            match std::fs::read_to_string(SETTINGS_PATH)
                .map(|text| hide_plain_password(&text, &hash))
                .and_then(|text| std::fs::write(SETTINGS_PATH, text))
            {
                Ok(()) => println!(
                    "[auth] the server password was hashed and taken out of {SETTINGS_PATH}"
                ),
                Err(e) => eprintln!(
                    "[auth] could not take the plain server password out of {SETTINGS_PATH} ({e}); \
                     it is still readable there"
                ),
            }
        }
        settings
    }

    /// A settings file is user input too. Nonsense values here would show
    /// up as division by zero or a runaway allocation, so clamp rather
    /// than trust.
    fn clamp(&mut self) {
        self.tick_rate_hz = self.tick_rate_hz.clamp(1.0, 120.0);
        self.view_distance_chunks = self.view_distance_chunks.clamp(1, 32);
        self.interest_radius_blocks = self.interest_radius_blocks.clamp(16.0, 4096.0);
        self.day_length_seconds = self.day_length_seconds.max(10.0);
        self.start_time_of_day = self.start_time_of_day.rem_euclid(1.0);
        self.max_players = self.max_players.clamp(1, 100_000);
        self.max_cached_chunks = self.max_cached_chunks.max(64);
        self.chunk_send_budget_per_tick = self.chunk_send_budget_per_tick.clamp(1, 256);
        self.generator_threads = self.generator_threads.min(64);
        self.pregenerate_radius_chunks = self.pregenerate_radius_chunks.clamp(0, 32);
        self.outgoing_queue_capacity = self.outgoing_queue_capacity.clamp(16, 65_536);
        self.chunk_queue_capacity = self.chunk_queue_capacity.clamp(16, 65_536);
        self.keepalive_interval_secs = self.keepalive_interval_secs.clamp(1.0, 300.0);
        self.client_timeout_secs = self
            .client_timeout_secs
            .clamp(self.keepalive_interval_secs * 2.0, 600.0);
        self.handshake_timeout_secs = self.handshake_timeout_secs.clamp(1.0, 120.0);
        self.max_connections_per_ip = self.max_connections_per_ip.max(1);
        self.verification_timeout_secs = self.verification_timeout_secs.clamp(10.0, 900.0);
    }

    pub fn tick_duration(&self) -> std::time::Duration {
        std::time::Duration::from_secs_f32(1.0 / self.tick_rate_hz)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_roundtrip_through_toml() {
        let text = toml::to_string_pretty(&ServerSettings::default()).unwrap();
        let parsed: ServerSettings = toml::from_str(&text).unwrap();
        assert_eq!(parsed.bind_addr, ServerSettings::default().bind_addr);
        assert!(parsed.anticheat.enabled);
    }

    #[test]
    fn clamping_rejects_nonsense() {
        let mut s = ServerSettings {
            tick_rate_hz: 0.0,
            view_distance_chunks: 9999,
            max_players: 0,
            ..Default::default()
        };
        s.clamp();
        assert!(s.tick_rate_hz >= 1.0);
        assert!(s.view_distance_chunks <= 32);
        assert!(s.max_players >= 1);
    }

    #[test]
    fn a_plain_password_in_the_file_is_replaced_by_its_hash_and_the_comments_stay() {
        let typed = "test-pw-made-in-this-test";
        let text = format!(
            "# my server\nserver_name = \"Ours\"\nserver_password = \"{typed}\"\n# keep me\nmax_players = 4\n"
        );
        let hash = crate::logic::credentials::hash_password(typed);
        let out = hide_plain_password(&text, &hash);
        assert!(!out.contains(typed), "{out}");
        assert!(out.contains("# my server") && out.contains("# keep me"), "{out}");
        let parsed: ServerSettings = toml::from_str(&out).unwrap();
        assert!(parsed.server_password.is_empty());
        assert!(crate::logic::credentials::verify_password(&parsed.server_password_hash, typed));
        assert_eq!(parsed.max_players, 4);
        // Twice is the same as once: a second start finds nothing to hide
        // and the hash is not duplicated.
        let again = hide_plain_password(&out, &hash);
        assert_eq!(again.matches("server_password_hash").count(), 1, "{again}");
    }

    #[test]
    fn every_key_of_a_new_settings_file_says_what_it_is_and_the_file_still_reads_back() {
        let settings = ServerSettings { server_password_hash: "x".into(), ..ServerSettings::default() };
        let text = annotated(&toml::to_string_pretty(&settings).unwrap());
        let mut section = String::new();
        let mut previous = "";
        for line in text.lines() {
            let trimmed = line.trim();
            if let Some(name) = trimmed.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
                section = name.to_string();
            } else if let Some((key, _)) = trimmed.split_once('=').filter(|_| !trimmed.starts_with('#')) {
                let key = key.trim();
                let full = if section.is_empty() { key.to_string() } else { format!("{section}.{key}") };
                assert!(previous.starts_with("# "), "{full} has no line saying what it is");
            }
            previous = line;
        }
        let back: ServerSettings = toml::from_str(&text).expect("the commented file does not read back");
        assert_eq!(back.bind_addr, settings.bind_addr);
        assert_eq!(back.anticheat.max_reach, settings.anticheat.max_reach);
    }

    #[test]
    fn an_old_client_s_settings_file_is_not_taken_for_the_server_s() {
        assert!(is_server_file("bind_addr = \"0.0.0.0:7878\"\ntick_rate_hz = 20.0\n"));
        assert!(!is_server_file("username = \"pat\"\nrender_distance_chunks = 8\n"));
        assert!(!is_server_file("this is not toml ["));
    }

    #[test]
    fn partial_config_keeps_defaults_for_the_rest() {
        // `#[serde(default)]` means an operator can write a two-line
        // settings.toml without losing every other knob.
        let parsed: ServerSettings = toml::from_str("bind_addr = \"0.0.0.0:25565\"").unwrap();
        assert_eq!(parsed.bind_addr, "0.0.0.0:25565");
        assert_eq!(parsed.tick_rate_hz, ServerSettings::default().tick_rate_hz);
    }
}

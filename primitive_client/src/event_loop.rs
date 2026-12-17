//! `run`: the window's event loop, and the one function in the client
//! that holds the window, the swapchain and the tokio runtime at once.
//!
//! It opens a session, hosts a frame -- waiting for the swapchain at the
//! top, calling the phases in `frame/` in their order, presenting at the
//! bottom -- and tears a session down. It is long because the event
//! match is: every arm is a thing the platform can tell a game, and the
//! comments in it say which ones a phone tells differently.

use crate::*;

/// Sync entry point for the platform's event loop. Runs on the main thread;
/// the network reader/writer tasks spawned inside `network::connect` keep
/// running concurrently on the tokio runtime's worker threads.
pub(crate) fn run(
    settings: ClientSettings,
    servers: menu::ServerList,
    worlds: worlds::Worlds,
    runtime: tokio::runtime::Runtime,
) -> anyhow::Result<()> {
    // No connection yet: the player is on the main menu. Everything
    // session-specific below starts empty and is replaced wholesale when
    // a server answers.
    // Both are edited from the menus, so neither can be a plain `let`
    // any more. `settings_dirty` tracks whether the file needs
    // rewriting, so leaving the settings screen without touching
    // anything doesn't rewrite it.
    let mut settings = settings;
    #[cfg(windows)]
    { settings.fullscreen = true; }
    let mut worlds = worlds;
    let mut settings_dirty = false;

    let mut net: Option<network::NetworkHandle> = None;
    let mut local_server: Option<primitive_server::Server> = None;
    let mut menu = Menu::new(servers);
    let mut pending_connect: Option<tokio::sync::oneshot::Receiver<Result<Session, ConnectFailure>>> = None;
    // **A local world abandoned on its way up, still being put away.**
    // `abandon_pending!` stops it on a task of its own so the menu does
    // not wait; the next local world waits for that task instead
    // (`spawn_singleplayer`), because two servers in one process share
    // every mod library -- one copy of each, one set of its statics --
    // and the one stopping closed them out from under the one starting.
    // A crash dump of the owner's showed exactly that: two generator
    // pools alive at once and a worker faulting inside `flight.dll`.
    let mut stopping: Option<tokio::task::JoinHandle<()>> = None;
    // ---- the door ----
    // The interface's end of a server's lobby, while a connection to it is
    // being made: the windows a server opens before `Welcome` come in here,
    // and the answers go out. See `network::Lobby`.
    let mut lobby: Option<network::LobbyUi> = None;
    // What this device remembers about servers: keys, kept passwords,
    // device keys. See `net::trust` for where and why.
    let mut keyring = net::trust::Keyring::load();
    // The server password typed on the screen that asks for it, for this
    // attempt, and whether the player asked for it to be kept.
    let mut typed_password: Option<(String, bool)> = None;
    // The key a server showed that was not the one remembered, kept until
    // the player says whether to trust it.
    let mut offered_key: Option<(String, [u8; 32])> = None;

    let assets_dir = texture::resolve_assets_dir(&settings.assets_dir);
    // Before anything can mesh an animal or a bed: the first to ask would
    // otherwise fix the built-in models for the whole run, and a player's
    // edited file beside the game would be read and then never drawn.

    // Built before the window so the icon is there from the first frame
    // rather than appearing a moment later.
    let icon = texture::load_window_icon(&assets_dir);

    // The one place the game names a backend. Everything below holds
    // the window through `platform::Window` and reads `platform::Event`,
    // so swapping this line is what porting to something that is not
    // winit costs.
    use platform::Window as _;
    let (mut app, window) = platform::backend::App::new(&platform::WindowConfig {
        title: window_title(),
        width: settings.window_width,
        height: settings.window_height,
        fullscreen: settings.fullscreen,
        icon,
        // A desktop holding a field's text the way a phone's input
        // method does (the backend's `StandInEditor`), for checking the
        // Android text path where it can be run twice.
        // `PRIMITIVE_IME_TYPE` implies it, because a scripted run of the
        // text path with no editor to commit into is a run that proves
        // nothing; `PRIMITIVE_IME_EDITOR=1` turns it on by itself, for
        // driving the forms by hand on a desktop. Read here rather than
        // in the backend because the switches are the game's.
        stand_in_editor: std::env::var_os("PRIMITIVE_IME_TYPE").is_some()
            || std::env::var("PRIMITIVE_IME_EDITOR").is_ok_and(|v| v != "0"),
    })?;

    app.pump_idle();
    #[cfg(windows)]
    let startup_label = if settings.language == ui::lang::Language::Russian {
        "Primitive: Stone to Iron   ·   Загрузка…"
    } else {
        "Primitive: Stone to Iron   ·   Loading…"
    };
    #[cfg(windows)]
    window.startup_card(startup_label, 5);
    logic::models::load(&assets_dir);
    println!("assets dir: {}", assets_dir.display());
    // **The Rust mods, before the renderer**: a mod's blocks have pictures,
    // and the atlas is built once, in `GraphicsState::new`. See `rustmod`.
    rustmod::load_for_process(&settings::resolve_mods_dir());
    #[cfg(windows)]
    window.startup_card(startup_label, 20);
    // The likeliest failure a player will ever hit, and the one worth
    // naming: no usable GPU, or drivers too old for the backend.
    let mut graphics = pollster::block_on(GraphicsState::new(
        window.raw(),
        window.size(),
        &assets_dir,
        settings.vsync,
        settings.anisotropy,
        settings.msaa,
        // A constructor argument rather than a setter, unlike the sky
        // and the interface below: it decides how big the swapchain is
        // made, and setting it afterwards would build one swapchain and
        // every size-derived target twice on the slowest few seconds
        // the game has.
        settings.resolution_scale,
        settings.lighting,
    ))
    .map_err(|e| anyhow::anyhow!("graphics could not start: {e}"))?;
    // ...and their passes over the frame, compiled once (`engine::mod_pass`).
    for line in graphics.set_mod_passes(&rustmod::process_hooks().passes) {
        println!("[rust mods] {line}");
    }
    // Not a constructor argument: the sky target has to be built from
    // the surface size, which the state only knows about itself.
    graphics.set_sky_scale(settings.sky_scale);
    graphics.set_ui_scale(settings.ui_scale);
    // What a dp is on this glass, before anything is laid out: a phone's
    // interface is sized in dp from here on (`widgets::Layout::physical`),
    // and a layout made before it would be the old fraction-of-a-screen
    // one. Again on every `Resized`, since the height is half of it.
    ui::widgets::publish_display(window.scale_factor(), graphics.size.height);
    // Off by default, in which case this builds nothing at all.
    graphics.set_shadow_resolution(settings.shadow_resolution);
    graphics.set_shadows(settings.shadows);
    graphics.set_shadow_distance(settings.shadow_distance);
    graphics.set_plant_shadows(settings.plant_shadows);
    graphics.set_fire_shadows(settings.fire_shadows);
    // The haze's texture and pipeline, made now if the row is on, so the
    // first hot frame is not also a pipeline compile (`set_heat_haze`).
    graphics.set_heat_haze(engine::opt::heat_haze().map_or(settings.heat_haze, |strength| strength > 0.0));
    graphics.set_sun_effects(engine::opt::sun_effects(settings.sun_effects));
    // **Android is waiting for an answer while this runs.**
    //
    // Starting up takes a second or two -- a GPU device, a texture
    // atlas, a sound bank, a pool of worker threads -- and none of it
    // touches the event loop. On a desktop that is merely a pause
    // before the window appears. On Android the system is asking the
    // process questions the whole time (`onPause`, `onStop`, a
    // configuration change), the Java thread blocks until they are
    // answered, and a watchdog kills anything that has not answered in
    // five seconds. It killed this game seven times in one evening.
    //
    // So the loop is serviced between the phases rather than only
    // after them. `pump_idle` buffers what it drains and replays it
    // into the frame loop when that starts, because a `Resized`
    // dropped here is a swapchain built at the wrong size and a
    // `Suspended` dropped here is a renderer drawing into a window
    // that has gone. Costs one syscall that finds nothing when nothing
    // is waiting.
    app.pump_idle();
    println!("loaded {} block texture(s)", graphics.textures.layer_count);
    #[cfg(windows)]
    window.startup_card(startup_label, 65);
    // What every fill-rate figure in the F3 panel is *per*.
    //
    // On a desktop it is the window and the player chose it. On a phone
    // it is whatever the display is, which is not a number anybody
    // picked and is routinely larger than the desktop it was developed
    // on -- this device is 2712x1220, which is more pixels than 1080p.
    // A frame time without it beside it cannot be compared with
    // anything.
    //
    // Both sizes, because on a phone they differ and the difference is
    // the first question a frame time raises: the window is what the
    // screen has, the frame is what was drawn, and the scale between
    // them may have been chosen by the game rather than by the player
    // (see `ClientSettings::resolution_scale`). A phone cannot be
    // driven and cannot be asked, so the line in `adb logcat` is the
    // only place the choice is visible at all.
    let size = graphics.size;
    let drawn = graphics.render_size();
    println!(
        "surface: window {}x{}, drawn {}x{} ({:.1} Mpx) at {:.0}% resolution",
        size.width,
        size.height,
        drawn.width,
        drawn.height,
        (drawn.width as f32 * drawn.height as f32) / 1.0e6,
        graphics.resolution_scale() * 100.0,
    );

    // Sound. After the graphics rather than before, so the two startup
    // lines appear in the order the two subsystems matter in -- and
    // because a machine with no audio device should still have got as
    // far as a window by the time it says so.
    //
    // Never fails: see `audio::Audio::start`. A player with no sound
    // card gets their game.
    let audio = Audio::start(&assets_dir);
    audio.set_volumes(settings.master_volume, settings.music_volume);
    app.pump_idle();
    #[cfg(windows)]
    window.startup_card(startup_label, 85);
    // The timers behind footsteps, weather and the choice of music.
    let mut soundscape = Soundscape::new();

    // Session state. These are replaced wholesale when a connection is
    // established; the values here just let the browser screen run
    // before there is a session at all.
    let mut render_distance = settings.render_distance_chunks;
    // What the server said it would stream. Until one says otherwise,
    // the player's own setting is the only limit.
    let mut server_view_distance = i32::MAX;

    let mut chunks = ChunkManager::new(render_distance);
    // World-space light, computed once per chunk and updated
    // incrementally afterwards (see primitive_shared::lighting).
    let mut light = LightMap::new();
    // Meshing runs on worker threads; this owns them and the pooled
    // buffers that travel back and forth.
    let mut mesher = mesher::Mesher::new(
        graphics.textures.face_layers(),
        settings.worker_threads,
    );
    // The last phase long enough to matter: spawning workers is where
    // the remaining hundreds of milliseconds go.
    app.pump_idle();
    #[cfg(windows)]
    window.startup_card(startup_label, 100);
    // Positions whose mesh needs (re)building, deduplicated: several edits
    // in one chunk in the same frame should cost one re-mesh, not one per
    // edit.
    // Two queues. `urgent` holds chunks the player just changed -- those
    // must be rebuilt now, not behind a hundred chunks of terrain
    // streaming, or breaking a block leaves a visible hole until the
    // queue drains.
    let mut urgent: VecDeque<ChunkPos> = VecDeque::new();
    let mut dirty: VecDeque<ChunkPos> = VecDeque::new();
    let mut dirty_set: MeshQueueSet = MeshQueueSet::new();
    // Per-chunk edit counter.
    //
    // Meshing happens on several threads, so two jobs for the same chunk
    // can be in flight at once and finish in either order. Without this,
    // a mesh built *before* a block was broken could land *after* the
    // one built from the edited chunk and overwrite it -- the block
    // reappears, or its neighbours' newly exposed faces are missing and
    // you see a hole. The counter lets a stale result be dropped and the
    // chunk re-queued.
    let mut chunk_versions: HashMap<ChunkPos, u64> = HashMap::new();
    // What detail level each loaded chunk's mesh was built at. See
    // `engine::lod`, and `restripe_detail_levels` for who changes it.
    //
    // Kept here rather than beside the chunk, because it is not a fact
    // about the chunk at all -- it is a fact about where the player is
    // standing, and the same chunk is fine one minute and coarse the
    // next without a single block in it changing.
    let mut chunk_lod: HashMap<ChunkPos, Detail> = HashMap::new();
    // The chunk the player was standing in when the levels were last
    // worked out. The scan is a walk over every loaded chunk -- eighteen
    // hundred of them at render distance 24 -- and nothing about it can
    // change until the player crosses into another chunk, so it runs
    // once per crossing rather than once per frame.
    let mut lod_scanned_from: Option<LodKey> = None;
    // Chunks that have arrived but aren't integrated yet. Receiving is
    // cheap; integrating (lighting a chunk) is not, so the two are
    // separated and only integration is budgeted -- see `integrate_chunks`.
    let mut arrivals = Arrivals::default();

    let mut remote_players = RemotePlayers::default();
    let mut entities = entities::Entities::default();
    // What a reaching hand aims at is what a drop is drawn as.
    entities.know_item_shapes(graphics.textures.item_models_shared());
    let face_layers = graphics.textures.face_layers();
    let mut my_id: PlayerId = 0;
    let mut world_seed: u32 = 0;
    // The same generator the server runs, for the things the client can
    // work out for itself rather than being told: the biome readout, and
    // the climate that colours grass and leaves. A message per column
    // would be a lot of protocol for something both sides can derive
    // from the seed they already share.
    let mut worldgen = primitive_shared::worldgen::WorldGen::new(world_seed);

    // **The menu's sky, and it is the menu's for as long as there is
    // no world.** It used to start at 0.3 -- mid-morning, for no reason
    // anybody wrote down -- while the backdrop behind the menu is
    // authored, and its veil *measured*, at dusk (see
    // `menu_scene::TIME_OF_DAY`, where the reason is that small text has
    // to stay readable over it). So the menu was lit one way on the
    // first run, another way after leaving a world, and a third way
    // again when a world opened: from the player's seat the menu's time
    // of day simply kept changing.
    //
    // One time, set here and set back on leaving a world, so the only
    // clock a player ever sees move is a world's own.
    let mut sky = Sky::new(menu_scene::TIME_OF_DAY, 900.0);

    // The world standing behind the menus, and what it was asked for.
    //
    // Outside the session state above on purpose: this is the one piece
    // of world the client makes for itself, it exists only while there
    // is *no* session, and it is thrown away the moment there is one.
    // See `logic::menu_scene`.
    let mut menu_scene: Option<menu_scene::MenuScene> = None;
    let mut menu_scene_asked_for: Option<menu_scene::Place> = None;
    // When the current backdrop was asked for. `PRIMITIVE_SHOT` waits
    // on it the way the world's shot waits on the terrain arriving.
    let mut menu_scene_started: Option<Instant> = None;
    // How many frames the menu has drawn, and since when. The world has
    // the F3 line for this; the menu had nothing at all, because until
    // there was a world behind it there was nothing on it worth timing.
    let mut menu_frames: u32 = 0;
    let mut menu_bench_started: Option<Instant> = None;

    let mut player = Player::new((Vec3::new(0.5, 40.0, 0.5)).as_dvec3(), settings.move_speed);
    let mut camera = Camera::new(player.eye_position(), graphics.aspect());
    camera.fov_y_radians = settings.fov_degrees.to_radians();

    // Rebuilt every frame because they move every frame; the storage
    // for them is not.
    // Where the frame is drawn from. Starts at the world's origin and
    // follows the player from the first frame -- see `render_origin_for`.
    let mut render_origin = Vec3::ZERO;
    // What was burning within reach when the crafting column last
    // looked, and whether it was looking. See the scan below.
    let mut last_heat = primitive_shared::crafting::Heat::NONE;
    let mut heat_was_open = false;
    // Every buffer the moving geometry is rebuilt into, on the CPU and
    // on the card. One type rather than nineteen locals -- see
    // `frame::scene::Dynamic`, which also says why the rebuild is on a
    // clock rather than on every frame.
    let mut dynamic = frame::scene::Dynamic::new(&graphics);
    // The player's own arm. Its vertices are in view space rather than
    // in the world -- see `logic::hand`.
    let mut hand = hand::Hand::new();
    // ...and the rest of them, under the eye: see `logic::own_body`.
    let mut own_body = logic::own_body::OwnBody::new();
    // ...and the head turned on its own while a key is held: see
    // `logic::free_look`.
    let mut free_look = logic::free_look::FreeLook::default();
    // A mouthful under way, and when the last one went to the server. See
    // `Meal`.
    let mut meal: Option<Meal> = None;
    // A cut into a carcass under way, sent when the knife has done it. See
    // `Cut`.
    let mut cut: Option<Cut> = None;
    let mut meal_sent: Option<Instant> = None;
    // Where the other players are, for the collision pass. See the
    // note where it is filled.
    let mut other_positions: Vec<glam::DVec3> = Vec::new();
    // When the moving geometry was last rebuilt. See
    // `DYNAMIC_REBUILD_HZ`.
    let mut last_rebuild: Option<Instant> = None;
    // The interface's vertices, and the inputs they were built from.
    // Both persist across frames: the vertices so an unchanged frame
    // re-uses them (and their allocation), the key so "unchanged" is
    // something a frame can actually establish. See `UiKey`.
    let mut ui_vertices: Vec<hotbar::HotbarVertex> = Vec::new();
    let mut ui_key: Option<UiKey> = None;
    // Whether the constant menu title is already on the window, so the
    // menu path doesn't pay a format! and a window-manager call per
    // frame for a string that never changes. Reset when a session
    // starts, because the in-game path overwrites the title.
    let mut menu_title_set = false;

    let mut input = input::InputState::default();
    // The on-screen controls. Empty and free on a desktop -- no finger
    // ever touches it, so it holds nothing and does nothing -- and the
    // whole of the control scheme on a phone. See `platform::touch`.
    // **Fixed, and no longer a setting.** There used to be a screen for
    // arranging these and a saved copy in `client_settings.toml`, and
    // between them they were how half the controls came to be missing:
    // four of the eight shipped switched off, the only way to switch
    // one on was that screen, and a saved arrangement kept the old
    // four even after the default changed. Worked out once here rather
    // than read every frame, because nothing can change it any more.
    // **The player's arrangement, not the shipped one.** This asked for
    // the default outright, which meant the whole of `TouchLayout` --
    // its corners, its RESET, its exact `same_as` comparison -- was a
    // type nothing could ever put a value into.
    let mut touch_layout = settings.touch_layout;
    // Whether the arrangement has been moved since it was last written
    // down. See where it is applied, in the menu branch of the frame.
    let mut arrangement_unsaved = false;
    // Whether the controls have been measured in dp yet. Once a run,
    // on the first real window -- see the `Resized` arm.
    let mut touch_sizes_reported = false;
    let mut touch = platform::touch::Touch::default();
    // The bar reads its own finger; see `hotbar::Gestures`.
    let mut bar_gestures = ui::hotbar::Gestures::default();
    // ...and the same glass while a screen is up, where a finger means
    // something else entirely: a drag scrolls the list rather than
    // steering, and a press is not a click until the finger comes up
    // without having travelled. See `platform::touch::Pointer`.
    let mut pointer = platform::touch::Pointer::default();
    // How long the gauges have had nothing to say. See
    // `hud::Attention`: the stack fades out when the player is well,
    // fed, watered and rested, and comes back the moment any of that
    // stops being true.
    let mut hud_attention = hud::Attention::default();
    // Whether the click being delivered *right now* is carrying the
    // modifier a second finger stands for -- shift, as far as the
    // screens are concerned. See `platform::touch::Chord`.
    //
    // **It lives exactly as long as the click does.** The obvious
    // alternative was to hold the sprint key down in `InputState` for
    // as long as the modifier finger is on the glass, so that
    // everything reading `action_down(Sprint)` would see it without
    // being told. That leaks: the finger's lift is delivered to
    // whatever owns the glass *then*, and a screen closing in between
    // leaves the key held and the player sprinting across a field they
    // never asked to cross. A flag written by the touch that produced
    // the click and read by the two screens that act on it cannot
    // outlive either.
    let mut thumb_quick = false;
    // Whether to draw them at all. A property of the platform rather
    // than a setting: a phone has no W key to walk forward with.
    let touch_controls = window.is_touch_primary();
    // Whether the on-screen keyboard is up.
    //
    // **Which field the on-screen keyboard is for, and what it and the
    // game last agreed that field said.** See `ui::ime`, which is
    // where the whole of the reconciliation lives and where the reason
    // it is keyed to a *field* rather than to a screen is written
    // down: keying it to a screen is what made the seed box on the
    // create-world form take no text.
    //
    // Derived once a frame rather than set at each place a field is
    // entered and left, because there are a dozen of those -- clicking
    // the row, tabbing off it, pressing escape, pressing DONE, opening
    // the chat, dying with the chat open -- and every one that was
    // forgotten is a phone left with half its screen under a keyboard
    // for a field that is no longer there.
    let mut ime = ime::Mirror::default();
    // **`PRIMITIVE_IME_TYPE=<text>` types that text into a new world's
    // name and creates it, and `PRIMITIVE_IME_TYPE=seed:<digits>` does
    // the same for the box beside it.** See `ui::ime::Probe` for what
    // the second spelling is for -- the seed box was the one the player
    // reported, and the name box was the only one anything ever tried.
    //
    // ## Why the game has to be able to do this to itself
    //
    // A phone cannot be driven. This one answers
    // `adb shell input keyevent` with
    // `Injecting input events requires the caller to have the
    // INJECT_EVENTS permission` -- MIUI refuses the shell that
    // permission outright, so there is no tap, no swipe and no
    // keystroke a script can deliver. Everything that has to be checked
    // on a device therefore has to be reachable from the environment,
    // or it cannot be checked twice by the same method.
    //
    // What this checks is the whole text path and nothing else: a
    // string is handed to the platform's editor exactly as an input
    // method commits one (`set_ime_text`), and then the frame loop's
    // own mirror has to notice it, filter it, put it in the field and
    // let the form be submitted. If Cyrillic can survive that, the only
    // thing left between it and a player is the keyboard's own keys.
    //
    // ## Why it is staged over seconds rather than done at once
    //
    // Because each step is a different frame's work. Opening the form
    // is what makes `AboutToWait` ask for a keyboard and seed the
    // editor; the commit has to come after that or it is overwritten by
    // the seeding; and reading the field back has to come after the
    // mirror has run at least once. Sleeping between them is how a
    // sequence of frames is expressed from outside the frame loop.
    let ime_probe = std::env::var("PRIMITIVE_IME_TYPE").ok().map(|v| ime::Probe::parse(&v));
    let mut ime_probe_step = 0u8;
    let ime_probe_started = Instant::now();
    // **`PRIMITIVE_IME_TRACE=1` narrates *both* halves of the mirror.**
    //
    // The probe above prints what the editor said. Nothing ever printed
    // what the game said *back*, and that is the half a duplicated
    // character can come from: the game filters what it was offered,
    // pushes its own text into the editor to say so, and an input
    // method handed a fresh buffer is entitled to restart its
    // composition against it -- which some do by re-committing the
    // character just typed. From the outside that is indistinguishable
    // from a keyboard that simply sent the key twice, and the two have
    // opposite fixes. One direction of trace cannot tell them apart.
    //
    // Its own variable rather than a verbose flag, and off unless
    // asked for: it is a line per keystroke. On a device it goes in
    // `primitive.env` beside the app, because `adb shell run-as` is
    // refused on this phone and an activity the system started has an
    // environment nobody chose.
    let ime_trace = std::env::var("PRIMITIVE_IME_TRACE").is_ok_and(|v| v != "0");
    // A scripted run is a diagnostic run, so it traces without being
    // asked twice: the probe's own lines say what was *offered* to the
    // field and these say what the two copies did about it, and reading
    // one without the other is how the doubled-character bug survived a
    // year. See `ui::ime`.
    let traced = ime_probe.is_some() || ime_trace;
    // Survival state. All of it is the server's to decide; the client
    // only draws what it is told, and resets to full on a fresh session
    // so a previous world's health never shows in a new one.
    let mut inventory = Inventory::new();
    let mut mining = mining::Mining::new();
    // Everything small and moving: rain, the chips off a broken block,
    // sparks over a fire. See `engine::particles`.
    let mut particles = engine::particles::Particles::new();
    // Whether the server has been told this player is swinging at a block.
    let mut dig_signal = DigSignal::default();
    // ...and the small life round the player, which has a mind where a
    // particle has none. See `engine::critters`.
    let mut critters = engine::critters::Critters::new();
    // ...and the wind made visible: streaks and dust in a gale, leaves off
    // the broadleaf crowns. See `engine::breeze` for why it is neither.
    let mut breeze = engine::breeze::Breeze::new();
    // Seconds until the next self-inflicted wound, for
    // `PRIMITIVE_BLEED`. Zero means "now", so a photograph taken six
    // seconds in already has blood on the ground under it.
    let mut bleed_in = 0.0f32;
    let mut health = survival_defaults::MAX;
    let mut max_health = survival_defaults::MAX;
    // Lags `health` downward so a hit leaves a draining strip on the
    // bar. Purely a display value.
    let mut recent_health = survival_defaults::MAX;
    // When the last blow was started and when the one under way lands, so
    // holding the button is a rhythm rather than a packet a frame and a
    // thrust leaves when its point is out. The server has its own copy of
    // the rate -- see `primitive_shared::combat` and `hand::Strikes`.
    let mut strikes = hand::Strikes::default();
    // The shield and the bow in the player's hands, and what the last blow
    // did to them -- ahead of the server. See `logic::arms`.
    let mut arms = logic::arms::Arms::default();
    // What is in the chest the player has open, if any. The screen owns
    // "is a chest open" as well as its contents -- see `ui::chest_screen`.
    // The map, the recipe book, and what both are drawn from -- the land
    // seen, the kinds held, the way back to a bag. See `ui::journal`.
    let mut journal = ui::journal::Journal::new();
    let mut chest_screen = chest_screen::ChestScreen::new();
    // A finger's stack comes with a row of buttons; see `set_touch`.
    chest_screen.set_touch(touch_controls);
    // The anvil's and the wheel's screen. On the chest's footing everywhere
    // below: it owns the cursor while it is up, it opens when the server
    // answers rather than when the player clicks, and it is shut by the same
    // two keys. See `ui::station_screen`.
    let mut station_screen = station_screen::StationScreen::new();
    // Dying, and the screen it puts up. The screen owns the fact of
    // being dead as well as the drawing of it -- see `ui::death`.
    let mut death = death::DeathScreen::new();
    // What the cursor was doing before, so the grab is only changed on
    // the frame the answer changes.
    let mut was_dead = false;
    // The same, for the chest screen -- which is opened by the server's
    // answer rather than by a keypress, so nothing else can do it.
    let mut chest_was_open = false;
    let mut station_was_open = false;
    // Whether the screen now open belongs to something with a lid. The same
    // screen shows a hearth, a kiln and a pit, and every one of them used to
    // creak open like the chest; asked on opening, since by the close the
    // screen has already forgotten where it was.
    let mut chest_lid = false;
    // The last thing the server refused, and when. Errors used to go to
    // stderr only, so on a released build the game silently did nothing
    // and never said why.
    let mut notice: Option<(String, Instant)> = None;
    // What a tool in the hand is for, said once a session for the one tool
    // whose use nothing names (`ui::hints::HandHint`).
    let mut told_hands = ui::hints::Told::default();
    // The float of a line this client cast, while it thinks the line is in
    // the water. See `logic::fishing`.
    let mut fishing_float: Option<logic::fishing::Float> = None;
    // The rod being wound back, and what the hand did last frame. See
    // `logic::fishing` and `step_rod`.
    let mut rod_hold = logic::fishing::Hold::default();
    let mut shake = shake::Shake::new(settings.view_bob);
    let mut stamina = stamina::Stamina::new();
    // Air, as the server last reported it. One while anybody's head is
    // above water, which is almost always.
    let mut breath: f32 = 1.0;
    // How thick the smoke is where the eyes are, as the server last said,
    // and what the fog is showing of it -- eased, because the server steps
    // it by twentieths and a fog that thickens in jumps reads as flicker.
    // See `ServerMessage::Smoke` and `Fog::fill_with_smoke`.
    let mut smoke: f32 = 0.0;
    let mut smoke_shown: f32 = 0.0;
    // How much of the sun and of the moon the blocks leave, eased between
    // frames so a flare dims behind a trunk rather than blinking off. See
    // `engine::sun_fx::Sight`.
    let mut sun_sight = engine::sun_fx::Sight::default();
    // How full the player is, 0..1, as the server last reported it.
    // Server-owned exactly the way health is: the client draws the bar
    // and never decides what it says.
    let mut nourishment: f32 = 1.0;
    // How warm and how watered, as the server last reported. Both
    // server-owned exactly the way health and hunger are: the client
    // draws the gauges and never decides what they say -- a client that
    // decided its own temperature would be a client that is never cold.
    let mut body = ui::hud::BodyGauges::default();
    // Whether the player is asleep, as the server last said, and how dark
    // that has made the screen. While they are, the body is not simulated
    // and the keys do nothing but get them up -- see
    // `ServerMessage::Asleep` and `logic::posture::Sleep`.
    let mut sleep = logic::posture::Sleep::default();
    // Sitting, lying or on their feet, as the server last said, and where
    // the eye goes for each -- see `logic::posture`. `rising` is what
    // stops a held key sending "get up" sixty times a second while the
    // server's answer is on its way, and a key held from walking to the
    // bed sending it at all; `looked_along_bed` turns the
    // camera to face the foot once per lying down, and never again while
    // the sleeper looks round.
    let mut resting = logic::posture::Resting::Standing;
    // Which raft's deck the feet are on, carried from frame to frame; see
    // `logic::riding`. The raft being rowed lives in `entities`.
    let mut riding = logic::riding::Riding::default();
    let mut rising = logic::posture::Rising::default();
    let mut looked_along_bed = false;
    // ...and `faced_the_chair` does the same for sitting down in a chair:
    // the view is turned to the way the chair faces once, and the sitter
    // looks round freely after that.
    let mut faced_the_chair = false;
    // What the player has on. Drawn in the inventory screen and read
    // for the speed a full set of plate costs; the server owns it.
    let mut equipment = primitive_shared::inventory::Equipment::new();
    // What the sky is doing. Sent on join and whenever it changes, so
    // this is right from the first frame rather than clear until the
    // first roll.
    let mut weather = primitive_shared::weather::Weather::Clear;
    let mut inventory_screen = inventory_screen::InventoryScreen::new();
    // A finger reads a recipe before it makes it; see `set_touch`.
    inventory_screen.set_touch(touch_controls);
    // The phone's way to give up while down; see `ui::downed::GiveUpButton`.
    let mut give_up_button = ui::downed::GiveUpButton::default();
    // What people have said, and the line being typed. Opened with
    // Enter; see the `chat` module.
    let mut chat = chat::Chat::new();
    // The developer console, its scripts and its copy of what the process
    // prints: see the `console` module. The copy is started here, after the
    // system's text window has been decided (`platform::console::show`), so
    // the two agree about where the output goes on.
    let mut console = console::Console::new();
    console::start_copy();
    // Whether `cfg/autoexec.cfg` has run: once, the first frame the console
    // is switched on -- at start, or the moment its row is.
    let mut autoexec_done = false;
    let mut console_step_at = Instant::now();
    // `fps_cap`: the shortest a frame may be, or no floor.
    let mut frame_floor: Option<Duration> = None;
    let mut floor_at = Instant::now();
    // The last hotbar slot the server was told about. Resent only on a
    // change: the server needs it to know what a placement spends.
    let mut reported_slot = usize::MAX;
    let mut last_frame = Instant::now();
    // When the window title was last rewritten. See `TITLE_INTERVAL`.
    let mut last_title_update = Instant::now() - Duration::from_secs(1);
    // What the chunks and the light hold, as last counted. See where
    // `FrameInfo` is built for why it is not counted every frame.
    let mut counted_bytes = (0usize, 0usize);
    let mut debug_stats = DebugStats::default();
    // Tab's hidden interface. Not saved: a player who comes back to a world
    // should see their bars, not wonder where they went.
    //
    // Started hidden when the run is a photograph rather than a game:
    // `PRIMITIVE_NO_HUD=1` is the shop page's switch, and the same flag
    // takes the crosshair out down in `renderer::overlay_into`. Tab still
    // works from there, which is what makes "hide it, then show it again"
    // reachable in a photographed run.
    let mut hud_hidden = engine::capture::hud_hidden_by_env(engine::opt::ENV);
    debug_stats.console_enabled = settings.debug_overlay_on_start;

    // How shut in the eye is, carried between frames because it settles
    // over about two seconds rather than switching -- see
    // `engine::fog::Underground`.
    let mut underground = fog::Underground::default();
    let mut sequence: u32 = 0;
    // Physics stays frozen until the ground under the player exists.
    // Without this the player spawns into empty space, falls through the
    // world while the first chunks are still in flight, and the server's
    // anti-cheat sees a 60 m/s descent.
    let mut world_ready = false;

    let player_update_interval = Duration::from_secs_f32(1.0 / settings.player_update_hz.max(1.0));
    let mut last_player_update_sent = Instant::now() - player_update_interval;
    let mut last_sent_transform: Option<(glam::DVec3, f32, f32)> = None;
    // True while the pause screen is up. The world keeps rendering and
    // the network keeps draining -- pausing a client of an authoritative
    // server does not pause the world, and pretending otherwise would
    // just mean a backlog to catch up on.
    let mut paused = false;
    // Shift and control, held. **Not read off `InputState`**, which is
    // emptied whenever a screen takes the keyboard -- so in the one
    // place these two decide anything, which is editing text in a form,
    // it would always answer "no". See the `Keyboard` arm.
    let mut held_shift = false;
    let mut held_ctrl = false;
    // Where the pointer last was, in interface space.
    //
    // **Kept here because a button event carries no position.** Every
    // screen that wants one is handed it on `CursorMoved` and remembers
    // it (`Menu::cursor`, and the same in the pack and the chest); the
    // chat box is the one widget that is clicked *while the world has
    // the screen*, so there was nobody holding it for that case. Only
    // ever read while the chat box is open, which is also the only time
    // the cursor is loose during play.
    let mut last_cursor: Option<(f32, f32)> = None;
    let mut last_menu_frame = Instant::now();
    // What "retry" should retry. Without it the retry button on a failed
    // singleplayer start would try to reconnect to whatever server
    // happened to be selected in the list.
    let mut last_attempt = Attempt::None;

    // **`PRIMITIVE_BENCH=<seconds>` quits once it has run that long.**
    //
    // The other half of `PRIMITIVE_AUTOSTART` below, and useless without
    // it: that one opens a world and turns the dump on, this one closes
    // the client again so a measurement can be taken by a script rather
    // than by a person deciding when to stop.
    //
    // The pair is what makes "is this change faster" answerable without
    // anybody looking at anything: the world save holds the player's
    // position *and* their view direction, so a run that opens it and
    // touches nothing starts from exactly where the last one did. The
    // viewpoint is fixed by not being controlled.
    // **`PRIMITIVE_SHOT=<file>` keeps one frame.**
    //
    // The world's half of `ui::snapshot`, and it exists for the same
    // reason: what can only be looked at by launching the game and
    // taking a photograph gets looked at once. See `engine::capture`.
    let mut pending_shot = engine::capture::Pending::from_env(engine::opt::ENV);
    let mut world_ready_since: Option<Instant> = None;
    // Whether `PRIMITIVE_CHAT_SEND`'s line has already gone. See the
    // send site: the world becoming ready is not a once-per-run event.
    // The lines of `PRIMITIVE_CHAT_SEND` still to say, and when the last
    // one went. See where they are sent.
    let mut chat_lines: Option<std::collections::VecDeque<String>> = None;
    let mut chat_line_at = std::time::Instant::now();

    // **`PRIMITIVE_LOOK=<yaw> <pitch>` aims the camera.**
    //
    // A screenshot of a world is a screenshot of whatever direction the
    // save happened to be left facing, and the faults worth
    // photographing are not all in that direction. With
    // `PRIMITIVE_LOOK_SWEEP` it is also the only way to get two frames
    // that differ by a fraction of a degree, which is what a flicker
    // *is* -- see `engine::capture::Look`.
    let forced_look = engine::capture::Look::from_env(engine::opt::ENV);
    let forced_eye = engine::capture::forced_eye(engine::opt::ENV);
    let eye_drift = engine::capture::eye_drift(engine::opt::ENV);
    let look_frames = forced_look.as_ref().map_or(1, |look| look.frames);
    let mut shots_taken: u32 = 0;
    // See the menu's shot: a turning globe photographed a frame at a time.
    let orbit_turn: Option<(u32, f32)> = std::env::var("PRIMITIVE_ORBIT_TURN").ok().and_then(|v| {
        let (frames, step) = v.split_once(['x', 'X'])?;
        Some((frames.trim().parse::<u32>().ok()?.clamp(1, 720), step.trim().parse::<f32>().ok()?))
    });
    let launched = Instant::now();

    let bench_seconds: Option<f32> = std::env::var("PRIMITIVE_BENCH")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|seconds| *seconds > 0.0);
    let mut bench_started: Option<Instant> = None;
    // **`PRIMITIVE_LEAVE_AFTER=<seconds>` leaves the world by itself**,
    // through the pause menu's LEAVE WORLD, once the world has been up
    // that long; with `PRIMITIVE_BENCH` the run then ends on the menu.
    // It exists because leaving a world froze the game and then took it
    // down, and the only other way to leave is a person pressing a
    // button -- so the one path every session ends on was the path no
    // run ever took.
    let leave_after: Option<f32> = std::env::var("PRIMITIVE_LEAVE_AFTER")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|seconds: &f32| *seconds >= 0.0);
    // See the use site: `PRIMITIVE_MSAA_SWEEP=<seconds>` is how the
    // anti-aliasing row's rebuild is checked on a real device without
    // anybody tapping the row. Only alongside `PRIMITIVE_BENCH`,
    // because it is measured from the same clock.
    let msaa_sweep: Option<f32> = std::env::var("PRIMITIVE_MSAA_SWEEP")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|seconds: &f32| *seconds > 0.0);
    let sweep_stops: Vec<u32> = msaa_sweep_stops(std::env::var("PRIMITIVE_MSAA_SWEEP_STOPS").ok().as_deref());

    // **`PRIMITIVE_DEBUG_PANEL=0` keeps the numbers off the screen.**
    // `PRIMITIVE_AUTOSTART` turns the per-second stats on, because a
    // benchmark that prints nothing answered nothing -- and the on-screen
    // panel rides the same flag, so every photograph of the world taken
    // with `PRIMITIVE_SHOT` came out with a third of it covered in
    // diagnostics. The console line still prints; only the panel goes.
    let debug_panel_allowed =
        std::env::var("PRIMITIVE_DEBUG_PANEL").map_or(true, |value| value.trim() != "0");

    // Set when the server ends the session under us -- a kick, a
    // shutdown, a dropped connection. Handled after the frame's
    // borrows have ended.
    let mut end_session: Option<String> = None;
    // When the world frame last got as far as drawing, and when it last
    // woke from not running at all. See `hold_the_world` and
    // `WOKE_RECONNECT_WINDOW`.
    let mut last_world_frame = Instant::now();
    let mut woke_at: Option<Instant> = None;

    // Dev affordance: `PRIMITIVE_AUTOSTART=<world name>` opens straight
    // into a singleplayer world, and turns the F3 dump on so frame
    // timings land in the terminal.
    //
    // It exists because the alternative way to measure the frame rate is
    // to drive the menu by hand every time, which makes "is this change
    // faster or slower" a question nobody bothers to answer.
    //
    // **Pressed as PLAY, on the first frame, not started from here.** It
    // used to call `spawn_singleplayer` directly, which is not what PLAY
    // does: a planet's PLAY also starts the planet forming behind the bar
    // (`ui::orbit`), a thread reading the overview on every core while the
    // server generates the first chunks. A load measured through this
    // hook therefore measured a load no player ever had -- and "it loads
    // much slower than it did" was a complaint about exactly the part it
    // left out.
    let mut autostart_play: Option<usize> = None;
    // `PRIMITIVE_PACK=<body|pack|rucksack|make|learn>` opens the pack on
    // that page once the world has stood two seconds -- with
    // `PRIMITIVE_SHOT`, a picture of the real renderer drawing it. **For
    // the reason every hook here has one**: the interface's layout is
    // checked by `ui::snapshot` without a GPU, and what the player
    // actually sees -- the world behind the panel, the real font atlas,
    // the window's own size -- could only be seen by somebody pressing
    // Tab. Read here and spent once, at the use site.
    let mut open_pack: Option<inventory_screen::Tab> = std::env::var("PRIMITIVE_PACK").ok().and_then(|page| {
        use inventory_screen::Tab;
        let tab = match page.trim() {
            "body" | "health" => Tab::Health,
            "pack" => Tab::Pack,
            "rucksack" | "backpack" => Tab::Backpack,
            // The making page (`ui::craft_menu`).
            "make" | "crafting" => Tab::Make,
            "learn" | "path" => Tab::Learn,
            other => {
                eprintln!("[pack] no page called \"{other}\"");
                return None;
            }
        };
        Some(tab)
    });
    // `PRIMITIVE_MAP=<open|drag>` opens the map once the world has stood
    // two seconds, and with `drag` holds the mouse down on it and sweeps it
    // to and fro across the page for as long as the run lasts -- through
    // `Journal::set_cursor` and `Journal::press`, the calls the mouse
    // makes. **What the map costs is only a question while it moves**: a
    // still map is laid out once and then not again (`Journal::ui_key`), so
    // a frame measured over an open map that nobody touches measures the
    // world behind it. Opened whether or not this player has a map in the
    // pack, because what is being measured is the page, not the rule.
    //
    // `zoom` turns the wheel instead: a notch in every 0.6 s, four of them,
    // then four out, for as long as the run lasts -- every notch a new
    // page to draw (`map_sketch`, "A page is shown whole"), which is the
    // other thing the map costs and the one a drag never asks for.
    let map_hook: Option<MapHook> = std::env::var("PRIMITIVE_MAP").ok().and_then(|how| match how.trim() {
        "open" | "1" => Some(MapHook::Open),
        "drag" => Some(MapHook::Drag),
        "zoom" => Some(MapHook::Zoom),
        "book" | "recipes" => Some(MapHook::Book),
        other => {
            eprintln!("[map] no way of opening it called \"{other}\"");
            None
        }
    });
    let mut map_drag_from: Option<Instant> = None;
    let mut map_zoom_notches: u64 = 0;
    if let Ok(wanted) = std::env::var("PRIMITIVE_AUTOSTART") {
        // By its folder as well as its name: see `Worlds::find_for_autostart`.
        let index = worlds.find_for_autostart(&wanted);
        match index.and_then(|i| worlds.get(i).cloned().map(|w| (i, w))) {
            Some((i, world)) => {
                println!("[autostart] opening \"{}\"", world.name);
                autostart_play = Some(i);
                // Set rather than toggled. It was a toggle, which is
                // the same thing only when the dump starts off -- and
                // `debug_overlay_on_start` is a setting, so it does not
                // always. Autostarting with that setting already on
                // turned the dump *off* and the run produced nothing,
                // which is a silent failure in the one tool whose whole
                // job is to produce a number.
                debug_stats.console_enabled = true;
            }
            None => eprintln!("[autostart] no world called \"{wanted}\""),
        }
    }

    // Dev affordance: `PRIMITIVE_ORBIT=<seed>[,<size>[,<lat>,<lon>]]` opens
    // straight onto the view from orbit of that planet (`small`, `medium`,
    // `large` or `earth`; medium if left out), with the mark at the place
    // if one is given. **For the reason every hook here has one: a phone
    // cannot be driven**, and this screen is otherwise three taps and a
    // typed name deep. With `PRIMITIVE_SHOT` it is a picture of the real
    // renderer drawing the globe, unattended. Its LAND and ANYWHERE belong
    // to no world in the list and do nothing.
    if let Ok(raw) = std::env::var("PRIMITIVE_ORBIT") {
        let parts: Vec<&str> = raw.split(',').map(str::trim).collect();
        let seed = parts.first().and_then(|s| s.parse::<u32>().ok()).unwrap_or(1337);
        let size = parts
            .get(1)
            .and_then(|s| primitive_shared::worldgen::PlanetSize::parse(s))
            .unwrap_or(primitive_shared::worldgen::PlanetSize::Medium);
        let mut orbit = ui::orbit::Orbit::new(
            usize::MAX,
            seed,
            primitive_shared::worldgen::Preset::Normal,
            primitive_shared::worldgen::Zone::Temperate,
            size,
            primitive_shared::worldgen::Edition::for_new_worlds(),
        );
        if let (Some(lat), Some(lon)) =
            (parts.get(2).and_then(|s| s.parse::<f32>().ok()), parts.get(3).and_then(|s| s.parse::<f32>().ok()))
        {
            orbit.picked = Some((lat, lon));
            orbit.view.longitude = lon;
            orbit.view.latitude = lat.clamp(-60.0, 60.0);
            orbit.hold_still();
        }
        // `PRIMITIVE_ORBIT_SUN=<degrees>` stands the picking sun that far
        // off the eye (a day near nought, dusk past ninety), and
        // `PRIMITIVE_ORBIT_HOVER=<lat>,<lon>` holds the pointer's hexagon
        // over a place: the two things about the styles (`orbit::PlanetStyle`)
        // that otherwise only a clock and a mouse decide, and the owner
        // asked for a picture of each.
        orbit.sun = std::env::var("PRIMITIVE_ORBIT_SUN").ok().and_then(|v| v.trim().parse::<f32>().ok());
        orbit.hover_place = std::env::var("PRIMITIVE_ORBIT_HOVER").ok().and_then(|v| {
            let (lat, lon) = v.split_once(',')?;
            Some((lat.trim().parse::<f32>().ok()?, lon.trim().parse::<f32>().ok()?))
        });
        println!("[orbit] seed {seed}, {size:?}");
        menu.orbit = Some(orbit);
        menu.open(Screen::Orbit);
    }

    // Dev affordance: `PRIMITIVE_MENU=<worlds|new_world|servers|settings|credits>`
    // opens the menu on that screen instead of the main one -- with
    // `PRIMITIVE_SHOT`, the screen as the real renderer draws it over the
    // real backdrop, at the window's own size. Each is a click or two
    // deep, and a click is what an unattended run does not have.
    if let Ok(raw) = std::env::var("PRIMITIVE_MENU") {
        let screen = match raw.trim() {
            "worlds" => Some(Screen::Worlds),
            "new_world" => Some(Screen::CreatingWorld),
            "servers" => Some(Screen::Servers),
            "settings" => Some(Screen::Settings),
            "credits" => Some(Screen::Credits),
            other => {
                eprintln!("[menu] no screen called \"{other}\"");
                None
            }
        };
        if let Some(screen) = screen {
            menu.open(screen);
        }
    }

    // Dev affordance: `PRIMITIVE_AUTOCONNECT=<host:port>` joins a server
    // straight away, the way `PRIMITIVE_AUTOSTART` opens a world.
    //
    // **It exists because a phone cannot be driven.** Every other way
    // into a multiplayer session is a tap on a menu, and a tap is
    // exactly what an Android device under test does not offer: MIUI
    // refuses synthetic input outright, so "connect, place a block,
    // pull the network out, suspend the activity, come back" is a
    // sequence nobody can run more than once by hand and nobody can run
    // at all unattended. With this it is a script, and cross-play
    // becomes something that can be *measured* rather than demonstrated.
    //
    // An address rather than an index into the server list: a test
    // should say where it is going, and a list is a thing that changes
    // under it. The address is added to the list on the way past so the
    // session has a name to show and a row to come back to.
    if let Ok(address) = std::env::var("PRIMITIVE_AUTOCONNECT") {
        let address = address.trim().to_string();
        if address.is_empty() {
            eprintln!("[autoconnect] no address given");
        } else {
            let index = match menu
                .servers
                .servers
                .iter()
                .position(|entry| entry.address == address)
            {
                Some(index) => index,
                None => {
                    menu.servers.servers.push(ui::menu::ServerEntry {
                        name: format!("auto {address}"),
                        address: address.clone(),
                    });
                    menu.servers.servers.len() - 1
                }
            };
            println!("[autoconnect] joining {address}");
            menu.begin_connecting(format!("auto {address}"));
            last_attempt = Attempt::Server(index);
            let (attempt, lobby_ui) =
                spawn_connect(&runtime, address, settings.username.clone(), &keyring, None);
            pending_connect = Some(attempt);
            lobby = Some(lobby_ui);
            // For the same reason autostart does it: a run that produces
            // no numbers is a run that answered nothing.
            debug_stats.console_enabled = true;
        }
    }

    // **The name, asked once, before the main menu** (`Screen::ChoosingName`).
    // Only when the menu is where this launch is opening: a run started by
    // `PRIMITIVE_AUTOSTART`, `PRIMITIVE_AUTOCONNECT` or the IME probe is a
    // run nobody is sitting at, and a question in front of it would stop
    // every unattended measurement on a device with a fresh install.
    if settings.needs_a_name() && matches!(menu.screen, Screen::Main) && autostart_play.is_none() && ime_probe.is_none() {
        menu.begin_choosing_name();
    }

    // What the player has to work with, which is not the same list on
    // every machine. Printing the keyboard one on a phone is printing
    // instructions for hardware that is not there.
    if touch_controls {
        println!(
            "controls: left thumb to walk (push to the rim to run) |              right side: drag to look, tap to place, hold to mine |              the bar: tap to choose, slide to step, hold to eat, flick up to drop |              five buttons: JUMP, PACK, MENU, CHAT, F3"
        );
    } else {
        println!(
            "controls: WASD move | Shift sprint | Space jump | mouse look (click to grab) |              I inventory | Esc pause | hold LMB to mine | RMB place | 1-9 or wheel pick slot |              R respawn | F fog | F3 stats"
        );
    }

    app.run(move |event, elwt| {
        // Everything that has to happen exactly once on the way out,
        // whichever way the player leaves: a clean disconnect, and a
        // saved singleplayer world. `Runtime::block_on` is safe here
        // because this thread is not inside the runtime -- see `main`.
        macro_rules! quit {
            () => {{
                // **A window closed on the settings screen keeps what was
                // set on it.** Leaving the screen is the save, and closing
                // the window from it never left it: the volume or the
                // interface size just changed came back as it was.
                if settings_dirty {
                    if let Err(e) = settings.save() {
                        eprintln!("{e}");
                    }
                }
                if let Some(net) = net.as_ref() {
                    net.send(ClientMessage::Disconnect);
                }
                journal.end_session();
                if let Some(server) = local_server.take() {
                    println!("saving the world...");
                    runtime.block_on(server.stop());
                }
                // ...and one abandoned on its way up, which would
                // otherwise be cut off mid-save by the runtime going away.
                if let Some(abandoned) = stopping.take() {
                    let _ = runtime.block_on(abandoned);
                }
                elwt.exit();
                return;
            }};
        }

        /// Cancels an in-flight connection attempt.
        ///
        /// Dropping the receiver is not enough: the task behind it may
        /// still be *starting a server*, and a server nobody holds a
        /// handle to keeps running and never saves. So the receiver is
        /// handed to a task that waits for whatever comes out and shuts
        /// it down properly.
        macro_rules! abandon_pending {
            () => {{
                // A login window open for that attempt goes with it, and
                // letting go of the lobby is what tells the attempt to stop
                // waiting for an answer.
                lobby = None;
                menu.drop_server_form();
                if let Some(receiver) = pending_connect.take() {
                    let before = stopping.take();
                    stopping = Some(runtime.spawn(async move {
                        // In order: a world abandoned twice in a row is
                        // put away after the first one, not beside it.
                        if let Some(before) = before {
                            let _ = before.await;
                        }
                        if let Ok(Ok(session)) = receiver.await {
                            if let Some(server) = session.local_server {
                                server.stop().await;
                            }
                        }
                    }));
                }
            }};
        }

        macro_rules! handle_action {
            ($action:expr) => {{
                // "Retry" is not an action of its own -- it is whichever
                // attempt failed. Resolved here, before the match, so it
                // doesn't have to re-enter this macro.
                let action = match $action {
                    Action::Retry => match last_attempt {
                        Attempt::Singleplayer(index) => Action::PlayWorld(index),
                        Attempt::Server(index) => Action::Connect(index),
                        Attempt::None => Action::Back,
                    },
                    // ...and the two answers from the door are the same
                    // attempt again, with something added, resolved here
                    // for the same reason.
                    //
                    // The server asked for its own password and the player
                    // typed it: kept for this attempt, and in the keyring
                    // too if they asked.
                    Action::ConnectWithPassword { index, remember } => {
                        typed_password = Some((menu.password_input.text().to_string(), remember));
                        menu.password_input.clear();
                        Action::Connect(index)
                    }
                    // The player read both fingerprints and pressed the one
                    // button that says yes: remembered from now on.
                    Action::TrustNewKey(index) => {
                        if let Some((address, key)) = offered_key.take() {
                            keyring.trust(&address, key);
                        }
                        Action::Connect(index)
                    }
                    other => other,
                };
                match action {
                    Action::PlayWorld(index) => {
                        if pending_connect.is_none() {
                            if let Some(world) = worlds.get(index).cloned() {
                                // **A planet forms over its own load**: its
                                // overview read on a thread while the server
                                // starts and the first chunks arrive, drawn
                                // turning behind the bar (`orbit::paint_loading`),
                                // with the landing marked if it was chosen.
                                if world.scale == primitive_shared::worldgen::Scale::Planet
                                    && world.preset != primitive_shared::worldgen::Preset::Test
                                {
                                    // Read back from the world's folder, not
                                    // from the planet, after the first time
                                    // (`Orbit::kept_in`) -- and on one core
                                    // while it is not (`yield_to_load`).
                                    let mut orbit = ui::orbit::Orbit::kept_in(
                                        index,
                                        world.seed.unwrap_or(settings.singleplayer_seed),
                                        world.preset,
                                        world.zone,
                                        world.planet,
                                        crate::logic::worlds::edition_of(&world.directory),
                                        Some(world.directory.clone()),
                                    );
                                    orbit.yield_to_load();
                                    orbit.picked = world.landing.map(|(lat, lon)| (lat as f32, lon as f32));
                                    menu.orbit = Some(orbit);
                                }
                                menu.begin_connecting(world.name.clone());
                                last_attempt = Attempt::Singleplayer(index);
                                worlds.mark_played(index);
                                pending_connect =
                                    Some(spawn_singleplayer(&runtime, &settings, world, stopping.take()));
                            }
                        }
                    }

                    // **The landing, chosen from orbit, written before the
                    // world is first played** -- it is where the world is
                    // cut from the planet, so it can never change after
                    // (`WorldGen::landed_at`) -- and then the world played,
                    // as PLAY would. ANYWHERE writes nothing, and the zone's
                    // own search lands it.
                    Action::Land(index) | Action::LandAnywhere(index) => {
                        if let (Action::Land(_), Some((latitude, longitude))) =
                            (&action, menu.orbit.as_ref().and_then(|orbit| orbit.picked))
                        {
                            if let Err(e) = worlds.set_landing(index, (f64::from(latitude), f64::from(longitude))) {
                                eprintln!("could not write the world's landing: {e}");
                            }
                        }
                        if pending_connect.is_none() {
                            if let Some(world) = worlds.get(index).cloned() {
                                // The globe still forming gives the server
                                // the cores it is about to lay the world on.
                                if let Some(orbit) = &menu.orbit {
                                    orbit.yield_to_load();
                                }
                                menu.begin_connecting(world.name.clone());
                                last_attempt = Attempt::Singleplayer(index);
                                worlds.mark_played(index);
                                pending_connect = Some(spawn_singleplayer(&runtime, &settings, world, stopping.take()));
                            }
                        }
                    }

                    Action::OpenWorlds => {
                        // **The calendar and the size, re-read.** Both
                        // change while a world is being played and the
                        // list is loaded once, at launch -- so a player
                        // who came back from a world saw the day they
                        // started it on. In place, so no row moves under
                        // the selection: see `Worlds::refresh_facts`.
                        worlds.refresh_facts();
                    }

                    // **The form opens on a name, and the die rolls
                    // another**, in the player's own alphabet: see
                    // `placenames::world_name` and the name row in
                    // `Menu::build_into`. Here because the menu does not
                    // know the language until it draws.
                    Action::NewWorld | Action::RollName => {
                        let roll = u64::from(ui::menu::random_seed()) << 32 | u64::from(ui::menu::random_seed());
                        menu.name_input.set_text(primitive_shared::placenames::world_name(roll, settings.language.tongue()));
                    }

                    Action::CreateWorld => {
                        let name = menu.name_input.text().trim().to_string();
                        // A blank box rolls a seed: see `ui::menu::random_seed`.
                        let seed = if menu.seed_input.is_empty() {
                            ui::menu::random_seed()
                        } else {
                            ui::menu::seed_from_text(menu.seed_input.text()).unwrap_or(settings.singleplayer_seed)
                        };
                        match worlds.create_at(&name, seed, menu.world_preset, menu.world_zone, menu.world_scale, menu.world_planet) {
                            Ok(index) => {
                                // ...and how often its ground moves, which
                                // is a setting of the world rather than a
                                // part of its ground (`Worlds::set_ground_events`).
                                if let Err(e) = worlds.set_grass(index, menu.world_grass) {
                                    eprintln!("could not record the new world's meadow: {e}");
                                }
                                if let Err(e) = worlds.set_ground_events(index, menu.world_events) {
                                    eprintln!("could not write the world's ground setting: {e}");
                                }
                                // ...and whether its commands work (`World::commands`).
                                if let Err(e) = worlds.set_commands(index, menu.world_commands) {
                                    eprintln!("could not write the world's commands setting: {e}");
                                }
                                menu.world_selected = index;
                                menu.screen = Screen::Worlds;
                                menu.notice = Some((format!("created {name}").into(), true));
                                // **A planet is looked at before it is
                                // landed on**: the view from orbit, its
                                // overview read on a thread of its own
                                // while the globe forms (`ui::orbit`). Any
                                // other kind of world has no globe to show
                                // and goes back to the list as it always
                                // did.
                                if menu.world_scale == primitive_shared::worldgen::Scale::Planet
                                    && menu.world_preset != primitive_shared::worldgen::Preset::Test
                                {
                                    menu.orbit = Some(ui::orbit::Orbit::kept_in(
                                        index,
                                        seed,
                                        menu.world_preset,
                                        menu.world_zone,
                                        menu.world_planet,
                                        menu.new_world_edition,
                                        worlds.get(index).map(|world| world.directory.clone()),
                                    ));
                                    menu.open(Screen::Orbit);
                                }
                            }
                            Err(reason) => {
                                // Stay on the form: the player has just
                                // typed something and needs to see why
                                // it was refused, next to what they
                                // typed.
                                menu.notice = Some((reason.into(), false));
                            }
                        }
                    }

                    Action::AskDeleteWorld(index) => {
                        // The question names the world, so it can't be
                        // read as being about a different row.
                        if let Some(world) = worlds.get(index) {
                            menu.set_confirm_detail(world.name.clone());
                        }
                    }

                    Action::ConfirmedDeleteWorld(index) => match worlds.delete(index) {
                        Ok(name) => menu.notice = Some((format!("deleted {name}").into(), true)),
                        Err(reason) => menu.notice = Some((reason.into(), false)),
                    },

                    Action::RenameWorld(index) => {
                        // The box opens on the name the world has, the
                        // way the edit-server form opens on the entry:
                        // a rename that started from an empty field
                        // would be a retype.
                        if let Some(world) = worlds.get(index) {
                            menu.set_focused_text(&world.name.clone());
                            // ...and the switches on what the world has.
                            menu.world_commands = world.commands;
                            menu.world_pages = world.pages;
                        }
                    }

                    Action::CommitRename(index) => {
                        let name = menu.name_input.text().trim().to_string();
                        // The switch is written first and on its own: a name
                        // the rename refuses must not take the switch with it.
                        if let Err(e) = worlds.set_commands(index, menu.world_commands) {
                            eprintln!("could not write the world's commands setting: {e}");
                        }
                        if let Err(e) = worlds.set_pages(index, menu.world_pages) {
                            eprintln!("could not write the world's pages setting: {e}");
                        }
                        match worlds.rename(index, &name) {
                            Ok(name) => {
                                menu.world_selected = index;
                                menu.notice = Some((format!("renamed to {name}").into(), true));
                            }
                            Err(reason) => {
                                // Back onto the form: the player has
                                // just typed something and needs to see
                                // why it was refused, beside what they
                                // typed.
                                menu.open(Screen::RenamingWorld(index));
                                menu.notice = Some((reason.into(), false));
                            }
                        }
                    }

                    Action::CopyWorld(index) => {
                        // The copy's name is the original's with a word
                        // after it, in the player's own language --
                        // `Worlds::copy` then finds it a folder that
                        // does not collide.
                        let name = worlds.get(index).map(|world| {
                            format!(
                                "{}{}",
                                world.name,
                                settings.language.text(ui::lang::Msg::CopySuffix)
                            )
                        });
                        if let Some(name) = name {
                            match worlds.copy(index, &name) {
                                Ok(at) => {
                                    menu.world_selected = at;
                                    menu.notice = Some((format!("copied to {name}").into(), true));
                                }
                                Err(reason) => menu.notice = Some((reason.into(), false)),
                            }
                        }
                    }

                    Action::EditUsername => menu.begin_username_edit(settings.username.clone()),

                    Action::CommitUsername => {
                        let typed = menu.name_input.text().trim();
                        if !typed.is_empty() {
                            settings.username = typed.to_string();
                            settings.username_chosen = true;
                            settings.sanitize();
                            settings_dirty = true;
                        }
                    }

                    Action::CommitName => {
                        let typed = menu.name_input.text().trim();
                        if !typed.is_empty() {
                            settings.username = typed.to_string();
                        }
                        settings.username_chosen = true;
                        settings.sanitize();
                        // Written now rather than on leaving a settings
                        // screen, which is when the rest are: this screen
                        // is not one, and a player who names themselves
                        // and quits from the main menu has to be asked
                        // nothing the next time.
                        if let Err(e) = settings.save() {
                            eprintln!("{e}");
                            menu.notice = Some((e.into(), false));
                        }
                    }

                    Action::Tweak(setting, delta) => {
                        setting.step(&mut settings, delta);
                        settings_dirty = true;
                        apply_settings(
                            &settings,
                            &mut graphics,
                            &mut camera,
                            &mut chunks,
                            &mut render_distance,
                            server_view_distance,
                        );
                    }
                    Action::ResetKeys => {
                        settings.keybinds.reset();
                        settings_dirty = true;
                    }
                    // Handled entirely inside the menu: it only sets the
                    // "listening" state, and the keypress that follows is
                    // caught above.
                    Action::OpenControls | Action::RebindKey(_) => {}
                    Action::Connect(index) => {
                        if pending_connect.is_none() {
                            if let Some(entry) = menu.servers.servers.get(index).cloned() {
                                menu.begin_connecting(entry.name.clone());
                                last_attempt = Attempt::Server(index);
                                // A password typed on the asking screen is
                                // for that one attempt; a plain CONNECT
                                // uses whatever the keyring holds.
                                let typed = typed_password.as_ref().map(|(password, _)| password.clone());
                                let (attempt, lobby_ui) = spawn_connect(
                                    &runtime,
                                    entry.address,
                                    settings.username.clone(),
                                    &keyring,
                                    typed,
                                );
                                pending_connect = Some(attempt);
                                lobby = Some(lobby_ui);
                            }
                        }
                    }
                    // The add/edit form was saved: the password box goes to
                    // the keyring under the entry's address, never into
                    // `servers.toml`. Empty forgets it.
                    Action::Save => {
                        if let Some(entry) = menu.servers.servers.get(menu.selected) {
                            keyring.set_password(&entry.address, menu.password_input.text());
                        }
                        menu.password_input.clear();
                    }
                    Action::Edit(index) => {
                        if let Some(entry) = menu.servers.servers.get(index) {
                            menu.password_input.set_text(keyring.password(&entry.address));
                        }
                    }
                    Action::Cancel => {
                        typed_password = None;
                        menu.password_input.clear();
                        abandon_pending!()
                    }
                    Action::Back => {
                        // A name typed into the settings and not
                        // committed with a key. See
                        // `Menu::take_typed_username`: pressing Enter
                        // used to be the only way a username was ever
                        // stored, which on a phone meant it never was.
                        if let Some(typed) = menu.take_typed_username() {
                            let typed = typed.trim();
                            if !typed.is_empty() && typed != settings.username {
                                settings.username = typed.to_string();
                                settings.sanitize();
                                settings_dirty = true;
                            }
                        }
                        // Leaving the settings screen is the save. There
                        // is no separate button to forget to press.
                        if settings_dirty {
                            settings_dirty = false;
                            // The CONSOLE row takes effect as the screen
                            // is left, as every other row is stored then.
                            platform::console::show(settings.console);
                            match settings.save() {
                                Ok(()) => println!("settings saved"),
                                Err(e) => {
                                    eprintln!("{e}");
                                    menu.notice = Some((e.into(), false));
                                }
                            }
                        }
                        abandon_pending!()
                    }
                    Action::OpenExtensions => {
                        // The menu has already set itself to "waiting";
                        // the socket is here. Nothing is sent when the
                        // answer is already in hand, so re-opening the
                        // screen costs no traffic -- see
                        // `Menu::extensions_awaited`.
                        if menu.extensions_awaited() {
                            if let Some(handle) = net.as_ref() {
                                handle.send(ClientMessage::RequestExtensions);
                            }
                        }
                    }
                    // **The world opened to the network**, at the port a
                    // server listens on by default, and any free one if that
                    // is taken (a second game on the same machine). Bound
                    // here on the runtime, which is a moment: the answer is
                    // on the screen before the next frame.
                    Action::OpenToNetwork => {
                        if let Some(server) = local_server.as_mut() {
                            let opened = runtime.block_on(async {
                                match server.open_to_network(HOSTING_PORT).await {
                                    Ok(address) => Ok(address),
                                    Err(_) => server.open_to_network(0).await,
                                }
                            });
                            let language = settings.language;
                            match opened {
                                Ok(address) => {
                                    let at = hosting_address(address.port());
                                    menu.notice =
                                        Some((format!("{} {at}", language.text(ui::lang::Msg::OpenNotice)).into(), true));
                                    menu.hosting = ui::menu::Hosting::Open(at);
                                }
                                Err(e) => {
                                    menu.notice =
                                        Some((format!("{} {e}", language.text(ui::lang::Msg::OpenFailed)).into(), false));
                                }
                            }
                        }
                    }
                    Action::Resume => {
                        paused = false;
                        // Not while the death screen is up: it has its
                        // own buttons, and they need the pointer.
                        if !death.is_open() {
                            grab_cursor(&window, &mut input);
                        }
                    }
                    Action::LeaveWorld => {
                        // The list described *that* server. Kept across
                        // the leave it would be shown again on the next
                        // one, correct-looking and wrong, until an
                        // answer happened to arrive.
                        menu.forget_extensions();
                        if let Some(handle) = net.take() {
                            handle.send(ClientMessage::Disconnect);
                        }
                        if let Some(server) = local_server.take() {
                            println!("saving the world...");
                            runtime.block_on(server.stop());
                        }
                        // The map goes to disk with the world, and
                        // everything the journal knew about it is
                        // forgotten before another one opens.
                        journal.end_session();
                        paused = false;
                        release_cursor(&window, &mut input);
                        menu.open(Screen::Main);
                    }
                    Action::Quit => quit!(),
                    // **A tap on a text box is a request for a
                    // keyboard, even when it is the box that already
                    // had the focus.** The player's way out of a soft
                    // keyboard is the back gesture, which the game
                    // never hears about -- and it is the gesture they
                    // have to make to reach the buttons under it. So
                    // "the focus did not move" is not the same as
                    // "nothing to ask for", and treating it as such was
                    // a form that could be typed into exactly once.
                    //
                    // Forgetting rather than raising it here, so that
                    // the one place that decides what the keyboard is
                    // doing stays the one place: `ui::ime` re-reads the
                    // field on the next frame and seeds the editor with
                    // it as well, which is the other half of a tap.
                    Action::Focus(_) => ime.forget(),
                    // Everything else is pure menu navigation, already
                    // carried out by `Menu::apply`.
                    _ => {}
                }
            }};
        }

        // A finger, turned into whatever a hand would have done, so that
        // the match below has one path for placing a block and not two.
        // See `frame::events::touch_to_event`, which is where the whole
        // of that translation lives and why it is a translation rather
        // than a second set of controls.
        let event = match event {
            platform::Event::Touch { id, phase, x, y } => {
                match frame::events::touch_to_event(
                    id,
                    phase,
                    x,
                    y,
                    net.as_ref(),
                    paused,
                    &graphics,
                    &window,
                    &audio,
                    &settings.keybinds,
                    touch_controls,
                    touch_layout,
                    &player,
                    &camera,
                    &body,
                    &mut input,
                    &mut menu,
                    &mut chat,
                    &mut journal,
                    &mut death,
                    &mut chest_screen,
                    &mut station_screen,
                    &mut inventory_screen,
                    &mut pointer,
                    &mut touch,
                    &mut bar_gestures,
                    &mut give_up_button,
                    &mut thumb_quick,
                    &mut debug_stats,
                ) {
                    Some(event) => event,
                    // The finger was spoken for -- by the journal, the
                    // chat box, the bar or a control on the glass --
                    // and there is nothing left of it to fall through
                    // the match below.
                    None => return,
                }
            }
            other => other,
        };

        // Written in the game's own events, never the backend's --
        // the translation happened at the door, in `App::run`.
        match event {
            platform::Event::CloseRequested => quit!(),

            platform::Event::Resized(new_size) => {
                graphics.resize(new_size);
                camera.aspect = graphics.aspect();
                ui::widgets::publish_display(window.scale_factor(), graphics.size.height);
                // **What the controls come to in millimetres, once, on
                // the platform where a thumb is the only pointer.**
                //
                // Here rather than at startup because on Android there
                // is no window when the game starts: the activity hands
                // a surface over later, and the size before that is a
                // placeholder. The first real `Resized` is the first
                // moment this can be true.
                //
                // Printed rather than enforced -- see
                // `touch::dp_report` for why a fraction of a screen is
                // not a size, and why turning the layout onto dp is a
                // decision rather than a fix.
                if window.is_touch_primary() && !touch_sizes_reported {
                    touch_sizes_reported = true;
                    let placed = platform::touch::Layout::for_size(
                        graphics.size,
                        settings.touch_layout,
                        graphics.ui_scale(),
                        false,
                    );
                    for line in platform::touch::dp_report(&placed, window.scale_factor()) {
                        println!("{line}");
                    }
                    println!("{}", ui::hud::phone_sizes_line(graphics.aspect(), graphics.ui_scale()));
                }
            }

            platform::Event::CursorMoved { x, y } => {
                    // Only meaningful when something is up that wants a
                    // pointer: during play the cursor is grabbed and
                    // motion arrives as raw deltas instead.
                    let size = graphics.size;
                    // Undivided -- see the touch path above.
                    let at = widgets::cursor_to_ui(
                        (x as f64, y as f64),
                        (size.width, size.height),
                        1.0,
                    );
                    last_cursor = Some(at);
                    if console.is_open() && console.selecting {
                        let layout = widgets::Layout::for_screen(graphics.aspect(), graphics.ui_scale());
                        if let Some(pos) = console::draw::caret_at(&console, layout, at, true) { console.point(pos, true); }
                    } else if chat.is_typing() {
                        chat.drag_selection(at, graphics.aspect(), graphics.ui_scale(), touch_controls);
                    }
                    place_cursor(
                        Some(at),
                        net.is_none() || paused,
                        widgets::Layout::for_screen(graphics.aspect(), graphics.ui_scale()),
                        &mut menu,
                        &mut chest_screen,
                        &mut station_screen,
                        &mut inventory_screen,
                    );
                    if journal.is_open() {
                        journal.set_cursor(Some(at), graphics.aspect(), player_mark(player.position.as_vec3(), camera.yaw));
                    }
                }

            platform::Event::CursorLeft => menu.set_cursor(None),

            // Every rule about what a key is allowed to mean lives in
            // `frame::events::on_key`; what is left here is the one
            // thing it cannot do, which is carry out a menu action --
            // leaving a world stops a server and quitting ends the
            // loop, and both of those are this closure's.
            platform::Event::Keyboard { key, text, pressed, repeat } => {
                if let Some(action) = frame::events::on_key(
                    key,
                    text,
                    pressed,
                    repeat,
                    net.as_ref(),
                    &window,
                    &audio,
                    &inventory,
                    &body,
                    forced_look.as_ref(),
                    &mut settings,
                    &mut settings_dirty,
                    &mut paused,
                    &mut held_shift,
                    &mut held_ctrl,
                    &mut hud_hidden,
                    &mut input,
                    &mut menu,
                    &mut chat,
                    &mut console,
                    &mut journal,
                    &mut death,
                    &mut chest_screen,
                    &mut station_screen,
                    &mut inventory_screen,
                    &mut meal,
                    &mut hand,
                    &mut debug_stats,
                ) {
                    handle_action! { action }
                }
            }

            // The developer console, open, has the wheel for its page and
            // every click: a click on a candidate under its line takes it,
            // and no click reaches the world under the panel -- the cursor
            // is loose, and a loose cursor's click in the world is a blow
            // nobody meant.
            platform::Event::MouseWheel { lines } if console.is_open() => {
                console.scroll_by((lines.signum() * 3.0) as i32);
            }
            platform::Event::MouseButton { button, pressed } if console.is_open() => {
                if button == platform::MouseButton::Left { console.selecting = false; }
                if let (platform::MouseButton::Left, true, Some(at)) = (button, pressed, last_cursor) {
                    let layout = widgets::Layout::for_screen(graphics.aspect(), graphics.ui_scale());
                    if let Some(pos) = console::draw::caret_at(&console, layout, at, false).filter(|_| !window.ime_owns_text()) {
                        console.point(pos, held_shift);
                        console.selecting = true;
                    } else if let Some(console::draw::Clicked::Candidate(index)) = console::draw::clicked(&console, layout, at) {
                        console.pick(index);
                    }
                }
            }
            platform::Event::MouseWheel { lines } => frame::events::on_wheel(
                lines,
                net.as_ref(),
                paused,
                &graphics,
                &player,
                &camera,
                &mut input,
                &mut menu,
                &mut chat,
                &mut journal,
                &mut inventory_screen,
                &inventory,
            ),

            // Who gets a click, and what it means where it lands, is all
            // in `frame::events::on_mouse_button` -- including the whole
            // of the right button in the world, which the scenarios play
            // through the same code (see `frame::interact`).
            platform::Event::MouseButton { button, pressed } => {
                if let Some(action) = frame::events::on_mouse_button(
                    button,
                    pressed,
                    net.as_ref(),
                    paused,
                    traced,
                    thumb_quick,
                    held_ctrl,
                    touch_controls,
                    last_cursor,
                    &window,
                    &audio,
                    &graphics,
                    &settings,
                    &player,
                    &camera,
                    &body,
                    &inventory,
                    &remote_players,
                    &entities,
                    &mut chunks,
                    &mut light,
                    &mut arrivals,
                    &mut urgent,
                    &mut dirty_set,
                    &mut chunk_versions,
                    &mut input,
                    &mut menu,
                    &mut ime,
                    &mut chat,
                    &mut journal,
                    &mut death,
                    &mut chest_screen,
                    &mut station_screen,
                    &mut inventory_screen,
                    &mut mining,
                    &mut hand,
                    &mut cut,
                    &mut meal,
                    &mut notice,
                    &mut debug_stats,
                ) {
                    handle_action! { action }
                }
            }

            platform::Event::RedrawRequested => {
                    // Nothing to draw into. An Android activity that
                    // has been backgrounded is here until it is
                    // resumed; a desktop never is. Skipped rather than
                    // attempted, because `acquire` against a dead
                    // surface fails once per frame and says so once per
                    // frame.
                    if !graphics.surface_ready() {
                        return;
                    }
                    // `fps_cap` (the developer console): a floor under the
                    // frame, slept off here at the top, before anything of
                    // this frame is read -- the same place the wait for the
                    // card is, and for the same reason (`GraphicsState::acquire`).
                    if let Some(floor) = frame_floor {
                        let since = floor_at.elapsed();
                        if since < floor {
                            std::thread::sleep(floor - since);
                        }
                    }
                    floor_at = Instant::now();
                    // The server ended the session last frame. Close it
                    // down and put the reason on screen, rather than
                    // leaving a frozen world or closing the game.
                    if let Some(reason) = end_session.take() {
                        net = None;
                        if let Some(server) = local_server.take() {
                            runtime.block_on(server.stop());
                        }
                        journal.end_session();
                        // The world's geometry belongs to the session.
                        // The renderer owns it now, so leaving has to
                        // say so explicitly -- otherwise the menu would
                        // be drawn over the terrain of the world that
                        // just ended, and its space would stay held in
                        // the arena until the next world reclaimed it.
                        graphics.clear_chunk_meshes();
                        paused = false;
                        chat.close();
                        release_cursor(&window, &mut input);
                        // A server's window belonged to the session.
                        menu.drop_server_form();
                        let _ = menu.take_form_events();
                        menu.open(Screen::Main);
                        menu.fail(reason);
                        // **A session that ended because the game was not
                        // running is joined again, once, by itself.** A
                        // real server times out a client that froze while
                        // it ran -- a phone in a pocket, a laptop asleep --
                        // and it is right to (see `PAUSE_GAP` on the
                        // server). What the player did was put the game
                        // down, and what they should come back to is the
                        // game, not a failure screen they have to press
                        // RETRY on. Once: a server that refuses again is
                        // saying something, and the screen says what.
                        if woke_at.take().is_some_and(|at| at.elapsed() < WOKE_RECONNECT_WINDOW) {
                            println!("the session ended right after the game woke; joining again");
                            handle_action!(Action::Retry);
                        }
                    }

                    if let Some(index) = autostart_play.take() {
                        handle_action!(Action::PlayWorld(index));
                    }

                    // **`PRIMITIVE_LEAVE_AFTER=<seconds>` presses LEAVE
                    // WORLD once the world has stood that long** -- the
                    // pause menu's own action, not a copy of it. See
                    // `leave_after` for the bug it was written to catch.
                    // `PRIMITIVE_PACK`: the pack, opened on its page the
                    // way the Inventory key opens it -- and **held open
                    // for the next half minute**, then let go. A stray
                    // Escape from the terminal the run was launched from
                    // lands whenever the window takes focus, and it either
                    // shut the pack or paused the world over it: the first
                    // two runs photographed a pause menu and a pack with
                    // the pause menu on it (`forced_look` in
                    // `frame::events` is the same trouble, solved there by
                    // ignoring Escape for the whole run).
                    if let (Some(tab), Some(since)) = (open_pack, world_ready_since) {
                        let held = since.elapsed().as_secs_f32();
                        if net.is_some() && held >= 2.0 {
                            if paused {
                                handle_action!(Action::Resume);
                            }
                            if !inventory_screen.open {
                                chat.close();
                                inventory_screen.open_at(Some((0.0, 0.0)));
                                inventory_screen.set_tab(tab);
                                println!("[pack] open on {tab:?}");
                            }
                            if held >= 32.0 {
                                open_pack = None;
                            }
                        }
                    }

                    if let (Some(hook), Some(since)) = (map_hook, world_ready_since) {
                        if net.is_some() && since.elapsed().as_secs_f32() >= 2.0 {
                            if paused {
                                handle_action!(Action::Resume);
                            }
                            let mark = player_mark(player.position.as_vec3(), camera.yaw);
                            let aspect = graphics.aspect();
                            let page = if hook == MapHook::Book { ui::journal::Tab::Recipes } else { ui::journal::Tab::Map };
                            if journal.page() != Some(page) {
                                chat.close();
                                journal.set_carries_map(true);
                                // `PRIMITIVE_MAP_WALKED=1`: every surveyed
                                // chunk counted as walked, so the page has
                                // land to draw (`ExploredMap::pretend_walked`).
                                if std::env::var_os("PRIMITIVE_MAP_WALKED").is_some() {
                                    journal.explored.pretend_walked(Vec::new());
                                }
                                if journal.toggle(page) {
                                    release_cursor(&window, &mut input);
                                    input.release_all();
                                    println!("[map] open, {} chunks surveyed", journal.explored.surveyed());
                                }
                                map_drag_from = None;
                            } else if hook == MapHook::Zoom {
                                let body = ui::journal::body_rect(aspect);
                                let started = *map_drag_from.get_or_insert_with(Instant::now);
                                let notch = (started.elapsed().as_secs_f32() / 0.6) as u64;
                                if map_zoom_notches != notch {
                                    map_zoom_notches = notch;
                                    journal.set_cursor(Some((body.centre_x(), body.centre_y())), aspect, mark);
                                    journal.wheel(if notch % 8 < 4 { 1.0 } else { -1.0 }, aspect, mark);
                                }
                            } else if hook == MapHook::Drag {
                                // Straight across and back, a third of the
                                // page each way every two seconds: steady
                                // enough that every frame moves the land.
                                let body = ui::journal::body_rect(aspect);
                                let (mid, reach) = (body.centre_x(), body.width() / 6.0);
                                let started = *map_drag_from.get_or_insert_with(|| {
                                    journal.set_cursor(Some((mid, body.centre_y())), aspect, mark);
                                    let _ = journal.press(aspect, mark);
                                    Instant::now()
                                });
                                let phase = (started.elapsed().as_secs_f32() / 2.0).fract();
                                let along = if phase < 0.5 { phase * 4.0 - 1.0 } else { 3.0 - phase * 4.0 };
                                journal.set_cursor(Some((mid + along * reach, body.centre_y())), aspect, mark);
                            }
                        }
                    }

                    if let (Some(seconds), Some(since)) = (leave_after, world_ready_since) {
                        if net.is_some() && since.elapsed().as_secs_f32() >= seconds {
                            println!("[leave] leaving the world");
                            let leaving = Instant::now();
                            world_ready_since = None;
                            handle_action!(Action::LeaveWorld);
                            println!("[leave] back at the menu in {} ms", leaving.elapsed().as_millis());
                            // With `PRIMITIVE_BENCH` the run is over: the
                            // menu bench never starts after an attempt, so
                            // a scripted leave would otherwise sit on the
                            // menu until somebody killed it.
                            if bench_seconds.is_some() {
                                elwt.exit();
                                return;
                            }
                        }
                    }

                    // ---- the developer console: its scripts' turn ----
                    //
                    // Every frame, the menu's as well as the world's, so an
                    // `autoexec` runs before the first world and a `wait`
                    // counts the frames a player sees. Nothing at all while
                    // its row is off: a console that is switched off has no
                    // binds and no scripts either.
                    let console_dt = console_step_at.elapsed().as_secs_f32().min(0.25);
                    console_step_at = Instant::now();
                    if settings.dev_console && console::available() {
                        if !autoexec_done {
                            autoexec_done = true;
                            console::commands::autoexec(&mut console, std::path::Path::new(console::commands::CFG_DIR));
                        }
                        let mut game = frame::console::InTheGame {
                            settings: &mut settings,
                            graphics: &mut graphics,
                            camera: &mut camera,
                            chunks: &mut chunks,
                            light: &light,
                            render_distance: &mut render_distance,
                            server_view_distance,
                            net: net.as_ref(),
                            debug_stats: &mut debug_stats,
                            audio: &audio,
                            frame_floor: &mut frame_floor,
                        };
                        console::commands::step(&mut console, &mut game, console_dt);
                    } else if console.is_open() {
                        console.close();
                    }

                    // ---- a server's windows, on either side of `Welcome` ----
                    //
                    // Before the world they come through the lobby of the
                    // attempt in progress; in it, through `drain_network`.
                    // Either way they end up on the menu, and its answers
                    // go back the way the window came.
                    if let Some(lobby_ui) = lobby.as_mut() {
                        while let Ok(message) = lobby_ui.from_server.try_recv() {
                            menu.receive_form(&message);
                        }
                    }
                    for message in menu.take_form_outbox() {
                        if let Some(lobby_ui) = lobby.as_ref() {
                            let _ = lobby_ui.to_server.send(message);
                        } else if let Some(handle) = net.as_ref() {
                            handle.send(message);
                        }
                    }
                    // A window over a world holds it the way the pause
                    // screen does -- the pointer is the window's -- and lets
                    // it go when it closes.
                    for event in menu.take_form_events() {
                        if net.is_none() {
                            continue;
                        }
                        match event {
                            ui::menu::FormEvent::Opened => {
                                menu.form_over_world();
                                paused = true;
                                release_cursor(&window, &mut input);
                            }
                            ui::menu::FormEvent::Closed => {
                                if paused && menu.screen == Screen::Paused {
                                    handle_action!(Action::Resume);
                                }
                            }
                        }
                    }

                    // The controls on the glass, kept in step with the
                    // editor while it is open and with the settings while
                    // it is shut.
                    //
                    // **Outside the `net.is_none()` block below, and that
                    // is the whole of a bug a player reported as
                    // "настройки управления ни на что не влияют".** The
                    // pause menu is a menu over a world -- `net` is very
                    // much `Some` -- so in there the editor was never told
                    // the size of the glass, never had what it held copied
                    // into the settings, and never had the game's own
                    // controls rebuilt from it. Everything a player did on
                    // that screen was thrown away when they left it, and
                    // the route through the pause menu is the only one
                    // they have while they are in a world.
                    frame::menu_frame::arrangement(
                        frame::menu_frame::menu_is_up(net.is_some(), paused),
                        graphics.size,
                        graphics.ui_scale(),
                        &mut settings,
                        &mut menu,
                        &mut touch,
                        &mut touch_layout,
                        &mut arrangement_unsaved,
                    );

                    // --- menus ---
                    if net.is_none() {
                        let now = Instant::now();
                        let menu_dt = (now - last_menu_frame).as_secs_f32().min(0.25);
                        menu.tick(menu_dt);
                        last_menu_frame = now;

                        // The menus have music and nothing else -- there
                        // is no body to make footsteps and no world to
                        // rain on. Volumes are pushed every frame rather
                        // than on change: three atomic stores against
                        // one more thing to remember to do whenever a
                        // settings row moves.
                        audio.set_volumes(settings.master_volume, settings.music_volume);
                        soundscape.update(
                            &audio,
                            &audio::soundscape::Frame {
                                dt: menu_dt,
                                player: &player,
                                camera: &camera,
                                chunks: &chunks,
                                sky: &sky,
                                weather,
                                snowing: false,
                                health_fraction: 1.0,
                                in_world: false,
                                digging: None,
                                swinging: false,
                                held: None,
                                landed: false,
                            },
                        );

                        // How far the world inside the game has got with
                        // being made, for the connecting screen's line and
                        // bar (`worldgen::making`): the server writes it
                        // on its own thread, the screen reads it here.
                        menu.making = if pending_connect.is_some() { primitive_shared::worldgen::making::now() } else { None };
                        // Has the connection attempt finished?
                        if let Some(receiver) = pending_connect.as_mut() {
                            match receiver.try_recv() {
                                Ok(Ok(session)) => {
                                    pending_connect = None;
                                    // ---- the door, remembered ----
                                    // The login window, if there was one,
                                    // is over: the world is the answer.
                                    lobby = None;
                                    menu.drop_server_form();
                                    let _ = menu.take_form_events();
                                    if let Attempt::Server(index) = last_attempt {
                                        if let Some(entry) = menu.servers.servers.get(index).cloned() {
                                            // The key it showed, from now on
                                            // (a no-op when it is the one
                                            // already remembered).
                                            keyring.trust(&entry.address, session.connection.server_key);
                                            if let Some(key) = &session.connection.device_key {
                                                keyring.set_device_key(&entry.address, &settings.username, key);
                                            }
                                            if let Some((password, true)) = &typed_password {
                                                keyring.set_password(&entry.address, password);
                                            }
                                        }
                                    }
                                    typed_password = None;
                                    let welcome = session.connection.welcome.clone();
                                    println!(
                                        "connected to \"{}\" as player {} ({} Hz tick, server view distance {})",
                                        welcome.server_name,
                                        welcome.your_id,
                                        welcome.tick_rate_hz,
                                        welcome.server_view_distance,
                                    );

                                    // Reset every scrap of session state:
                                    // a second connection must not
                                    // inherit the first world's chunks,
                                    // light or player position.
                                    server_view_distance =
                                        welcome.server_view_distance.max(1);
                                    render_distance = settings
                                        .render_distance_chunks
                                        .min(welcome.server_view_distance.max(1));
                                    chunks = ChunkManager::new(render_distance);
                                    light = LightMap::new();
                                    // Takes the menu's own patch of
                                    // world with it, which is the whole
                                    // reason this call is here rather
                                    // than only where a session ends.
                                    graphics.clear_chunk_meshes();
                                    menu_scene = None;
                                    menu_scene_asked_for = None;
                                    dirty.clear();
                                    urgent.clear();
                                    dirty_set.clear();
                                    arrivals.clear();
                                    chunk_versions.clear();
                                    chunk_lod.clear();
                                    lod_scanned_from = None;
                                    remote_players = RemotePlayers::default();
                                    entities = entities::Entities::default();
                                    entities.know_item_shapes(graphics.textures.item_models_shared());
                                    // How long a server tick is, which is
                                    // what animals and other players are
                                    // played back in -- see
                                    // `Entities::apply_snapshot`. **After the
                                    // reset, not before it**: it was set a few
                                    // lines up and thrown away with the old
                                    // `Entities`, so a server ticking at any
                                    // rate but twenty had its animals eased as
                                    // though it ticked at twenty.
                                    entities.set_tick_rate(welcome.tick_rate_hz);
                                    remote_players.set_tick_rate(welcome.tick_rate_hz);
                                    my_id = welcome.your_id;
                                    world_seed = welcome.world_seed;
                                    // The preset as well as the seed:
                                    // the two together are the world,
                                    // and a client that took only the
                                    // seed would tint the test world
                                    // from noise the server never read.
                                    // ...and the zone: the same seed laid in
                                    // the tropics is another planet's worth
                                    // of climate.
                                    // ...and the scale, or an old world's
                                    // provinces are tinted from a planet
                                    // its server never drew.
                                    // ...and the planet's size, or the client's
                                    // copy of the lap is another planet's.
                                    // ...and where it was landed from
                                    // orbit, or the client's world is cut
                                    // from another place on the planet.
                                    //
                                    // **Built once, on this thread, and
                                    // cloned for the mesher.** It was built
                                    // twice, and each build of an
                                    // Earth-sized planet made the zone's
                                    // coast search before the landing threw
                                    // it away -- the window stopped
                                    // answering for as long as both took.
                                    // And built from the cut the server
                                    // found (`Welcome::origin`), so this
                                    // thread searches for nothing at all;
                                    // see `WorldGen::as_welcomed`.
                                    worldgen = primitive_shared::worldgen::WorldGen::as_welcomed(
                                        world_seed,
                                        welcome.preset,
                                        welcome.zone,
                                        welcome.scale,
                                        welcome.planet.unwrap_or_default(),
                                        welcome.landing,
                                        welcome.origin,
                                    );
                                    // The mesher colours foliage from
                                    // the same generator, so it has to
                                    // learn the new seed before the
                                    // first chunk of the new world is
                                    // submitted -- a chunk meshed with
                                    // the old one would wear another
                                    // world's climate until something
                                    // happened to dirty it.
                                    mesher.set_world(worldgen.clone());
                                    // ...and how thick its meadow grows,
                                    // which is the world's and not the
                                    // player's (`Mesher::set_meadow`).
                                    mesher.set_meadow(meadow_override().unwrap_or(welcome.grass));
                                    // ...and the sky over it is this seed's
                                    // (`engine::stars`), or every world
                                    // would share the first one's stars.
                                    graphics.set_star_seed(world_seed);
                                    sky = Sky::new(welcome.time_of_day, welcome.day_length_seconds);
                                    sky.on_welcome(welcome.time_of_day, welcome.world_days, welcome.clock_jumps);
                                    player = Player::new(
                                        glam::DVec3::new(welcome.spawn.0, welcome.spawn.1, welcome.spawn.2),
                                        settings.move_speed,
                                    );
                                    // The Rust mods' chain over the body's step,
                                    // if any mod wraps it (`rustmod::player_step`).
                                    player.chain = rustmod::process_hooks().step_chain();
                                    camera = Camera::new(player.eye_position(), graphics.aspect());
                                    camera.fov_y_radians = settings.fov_degrees.to_radians();
                                    // **On the test world's plaza, facing
                                    // the horses** (`showcase::spawn_yaw`):
                                    // the first thing that world is for is
                                    // the first thing seen. Only on the
                                    // plaza -- a player who comes back
                                    // somewhere else is turned the way any
                                    // world turns them.
                                    if welcome.preset == primitive_shared::worldgen::Preset::Test {
                                        let (sx, sz) = primitive_shared::showcase::spawn_column();
                                        let off = (welcome.spawn.0 - (f64::from(sx) + 0.5)).hypot(welcome.spawn.2 - (f64::from(sz) + 0.5));
                                        if off < 2.0 {
                                            camera.yaw = primitive_shared::showcase::spawn_yaw();
                                        }
                                    }
                                    world_ready = false;
                                    sequence = 0;
                                    last_sent_transform = None;
                                    last_frame = Instant::now();
                                    // A new session has not been away from
                                    // anything: no hold, no reconnect.
                                    last_world_frame = last_frame;
                                    woke_at = None;
                                    paused = false;
                                    input.release_all();
                                    // Survival state belongs to the
                                    // session, not to the process. The
                                    // server sends the real health with
                                    // the handshake; these values only
                                    // cover the frames before it lands,
                                    // and carrying the last world's
                                    // inventory into a new one would be
                                    // a duplication bug.
                                    inventory = Inventory::new();
                                    inventory_screen.close();
                                    mining.reset();
                                    stamina.reset();
                                    arms.reset();
                                    reported_slot = usize::MAX;
                                    health = survival_defaults::MAX;
                                    max_health = survival_defaults::MAX;
                                    recent_health = survival_defaults::MAX;
                                    death.reset();
                                    was_dead = false;
                                    // **...and everything the server only
                                    // mentions when it changes.** Asleep,
                                    // posture and breath are sent on change
                                    // against what *that* server last said,
                                    // and a fresh player on a fresh server
                                    // has said nothing -- so the new world
                                    // never corrected what the old one left
                                    // here. Lying in a bed and leaving
                                    // through the pause menu opened the next
                                    // world asleep: frozen, the camera on a
                                    // pillow that was not there, with no
                                    // message ever coming to wake it. A
                                    // connection lost at a chest opened the
                                    // next world with that chest on screen,
                                    // taking clicks for a container this
                                    // server never opened; and a breath bar
                                    // left half empty under water stayed on
                                    // the HUD, because full breath is the
                                    // one reading nobody sends.
                                    chest_screen = chest_screen::ChestScreen::new();
                                    // A new screen, the same glass.
                                    chest_screen.set_touch(touch_controls);
                                    chest_was_open = false;
                                    sleep = logic::posture::Sleep::default();
                                    resting = logic::posture::Resting::Standing;
                                    rising = logic::posture::Rising::default();
                                    looked_along_bed = false;
                                    breath = 1.0;
                                    // ...and the body, the ground under it
                                    // most of all. `Downed` is sent on change
                                    // too, so a body that collapsed in one
                                    // world and left (the profile keeps it
                                    // down there, `Profile::downed`) opened
                                    // the next world still crawling -- eye
                                    // at the grass, hands refused -- with no
                                    // message ever coming to stand it up.
                                    // That world's server sends its own
                                    // reading if this body is down in it.
                                    body = ui::hud::BodyGauges::default();
                                    equipment = primitive_shared::inventory::Equipment::new();
                                    notice = None;

                                    // Where this world's map is kept: beside
                                    // a singleplayer world, and under the
                                    // address, seed and name for a server
                                    // -- see `logic::map::cache_for_server`
                                    // for why all three.
                                    let map_cache = match last_attempt {
                                        Attempt::Singleplayer(index) => worlds
                                            .get(index)
                                            .map(|world| logic::map::cache_for_world(&world.directory)),
                                        Attempt::Server(index) => menu.servers.servers.get(index).map(|entry| {
                                            logic::map::cache_for_server(
                                                &entry.address,
                                                session.connection.welcome.world_seed,
                                                &settings.username,
                                            )
                                        }),
                                        Attempt::None => None,
                                    };
                                    journal.begin_session(map_cache);
                                    // ...and which pages of the book this
                                    // world keeps: its own choice in
                                    // singleplayer, all of them on a server
                                    // (`journal::Pages`). The pack's RECIPES
                                    // and the glass's follow the journal.
                                    let pages = match last_attempt {
                                        Attempt::Singleplayer(index) => worlds.get(index).map(|world| world.pages).unwrap_or_default(),
                                        Attempt::Server(_) | Attempt::None => ui::journal::Pages::default(),
                                    };
                                    journal.set_pages(pages);
                                    // ...and whether its pause screen offers to
                                    // open it to the network: a world this
                                    // game runs, and not a server somebody
                                    // else does.
                                    menu.hosting = match last_attempt {
                                        Attempt::Singleplayer(_) => ui::menu::Hosting::Closed,
                                        Attempt::Server(_) | Attempt::None => ui::menu::Hosting::NotHere,
                                    };
                                    inventory_screen.no_book = !pages.recipes;
                                    // The map closes round the planet as the
                                    // world does: see `ExploredMap::wrap`.
                                    journal.explored.set_wrap(worldgen.wrap());
                                    local_server = session.local_server;
                                    let mut handle = session.connection.handle;
                                    // Where the date line is, from the generator
                                    // just built: see `NetworkHandle::wrap`.
                                    handle.wrap = worldgen.wrap();
                                    // Asked once at the door as well as at every
                                    // journal and F3: a panel switched on from
                                    // the settings shows its position lines to
                                    // the host of a world without a key being
                                    // pressed (`ui::debug::may_know_position`).
                                    ask_if_operator(Some(&handle));
                                    // The Rust mods' frame and channels ride on
                                    // the socket they are about (`rustmod`).
                                    handle.mods = std::sync::Arc::clone(rustmod::process_hooks());
                                    net = Some(handle);
                                    grab_cursor(&window, &mut input);
                                }
                                Ok(Err(failure)) => {
                                    pending_connect = None;
                                    lobby = None;
                                    menu.drop_server_form();
                                    let _ = menu.take_form_events();
                                    eprintln!("connection failed: {failure:?}");
                                    let entry = match last_attempt {
                                        Attempt::Server(index) => menu.servers.servers.get(index).cloned().map(|e| (index, e)),
                                        _ => None,
                                    };
                                    use primitive_shared::protocol::DisconnectReason;
                                    match (failure, entry) {
                                        // A question, not a failure: is this
                                        // still the server it was?
                                        (ConnectFailure::KeyChanged { remembered, offered }, Some((index, entry))) => {
                                            offered_key = Some((entry.address.clone(), offered));
                                            menu.open(Screen::KeyChanged {
                                                index,
                                                remembered: primitive_shared::secure::fingerprint(&remembered),
                                                offered: primitive_shared::secure::fingerprint(&offered),
                                            });
                                        }
                                        // A box to type in: the server wants
                                        // its password. A kept one that was
                                        // refused is forgotten -- it would
                                        // only be offered again.
                                        (ConnectFailure::Refused(DisconnectReason::ServerPassword { wrong }), Some((index, entry))) => {
                                            if wrong && typed_password.is_none() {
                                                keyring.set_password(&entry.address, "");
                                            }
                                            menu.password_input.clear();
                                            menu.focus = ui::menu::Field::Password;
                                            menu.open(Screen::ServerPassword { index, wrong });
                                        }
                                        (ConnectFailure::Refused(reason), _) => {
                                            menu.fail(refusal_text(&reason, settings.language))
                                        }
                                        (ConnectFailure::KeyChanged { remembered, offered }, None) => menu.fail(
                                            network::ConnectError::KeyChanged { remembered, offered }.to_string(),
                                        ),
                                        (ConnectFailure::Said(reason), _) => menu.fail(reason),
                                    }
                                    typed_password = None;
                                }
                                Err(tokio::sync::oneshot::error::TryRecvError::Empty) => {}
                                Err(_) => {
                                    pending_connect = None;
                                    menu.fail("the connection task stopped".to_string());
                                }
                            }
                        }

                        if !menu_title_set {
                            window.set_title(&window_title_with_version());
                            menu_title_set = true;
                        }

                        // The world standing behind the menus, built,
                        // ticked or dropped. See `frame::backdrop` --
                        // including why it must not run on the one frame
                        // a session opens.
                        let scene_behind = frame::menu_frame::backdrop(
                            menu_dt,
                            net.is_some(),
                            &settings,
                            &mut graphics,
                            &mut camera,
                            &mut sky,
                            &mut render_origin,
                            &mut menu_scene,
                            &mut menu_scene_asked_for,
                            &mut menu_scene_started,
                        );

                        // **`PRIMITIVE_SHOT` on the menu, which it did
                        // not use to answer.** The shot below the world
                        // frame waits for the terrain to arrive, which
                        // is measured from `world_ready_since` -- and a
                        // menu never has one, so asking for a picture of
                        // the opening screen quietly produced nothing.
                        // That was fine while the menu was a colour;
                        // there is a world behind it now, it takes a
                        // fraction of a second to arrive, and it is a
                        // thing that has to be looked at on a device
                        // where nobody can drive the menu by hand.
                        //
                        // Measured from the scene being asked for, for
                        // the same reason the world's is measured from
                        // the world arriving: what makes the picture
                        // worth having is that the backdrop is in it.
                        //
                        // **On the orbit, from the planet being formed**,
                        // and with the backdrop off from the launch: the
                        // globe covers the scene behind it, and a run that
                        // switched the backdrop off to measure the globe
                        // alone otherwise never got its picture.
                        // `PRIMITIVE_ORBIT_TURN=<frames>x<degrees>` makes it
                        // a turn: a shot a frame, the globe turned that
                        // far between each, for a film of it made from the
                        // real renderer's frames.
                        let on_orbit = menu.screen == Screen::Orbit;
                        let orbit_formed = menu.orbit.as_ref().is_none_or(|orbit| orbit.is_formed());
                        let shot_clock = if on_orbit { Some(launched) } else { menu_scene_started.or(Some(launched)) };
                        if let (Some(shot), Some(started)) = (&pending_shot, shot_clock) {
                            if started.elapsed().as_secs_f32() >= shot.after && (!on_orbit || orbit_formed) {
                                match (on_orbit, orbit_turn) {
                                    (true, Some((frames, step))) => {
                                        graphics.request_shot(engine::capture::frame_path(&shot.path, shots_taken, frames));
                                        shots_taken += 1;
                                        if let Some(orbit) = menu.orbit.as_mut() {
                                            orbit.hold_still();
                                            orbit.view.longitude = (orbit.view.longitude + step + 180.0).rem_euclid(360.0) - 180.0;
                                        }
                                        if shots_taken >= frames {
                                            pending_shot = None;
                                        }
                                    }
                                    _ => {
                                        graphics.request_shot(shot.path.clone());
                                        pending_shot = None;
                                    }
                                }
                            }
                        }
                        // Rebuilt only when something on it changed --
                        // an idle menu is the stillest screen in the
                        // game, and it used to be relaid and re-uploaded
                        // every frame. See `UiKey`.
                        let ui_rebuilt = {
                            // The sheet first, so a saved edit is in the key below.
                            ui::style::poll();
                            let ctx = menu_context(&settings, &worlds, &graphics, scene_behind);
                            let key =
                                UiKey::menu_only(menu.ui_key(&ctx), graphics.aspect());
                            let changed = ui_key.as_ref() != Some(&key);
                            if changed {
                                ui_key = Some(key);
                                ui_vertices.clear();
                                // Not grown afterwards: the menu is the
                                // one screen that *lays itself out* for
                                // the window rather than being drawn for
                                // a desktop and multiplied. See
                                // `widgets::Layout`, and `MenuContext`,
                                // which carries it.
                                menu.build_into(&ctx, &mut ui_vertices);
                            }
                            changed
                        };
                        // Full health: there is no player behind the
                        // menu to be hurt.
                        let params = frame_params(
                            &settings,
                            &sky,
                            render_distance,
                            // With a scene behind the menu the fog *is*
                            // the horizon: the patch is the disc the
                            // render distance streams and ends in mid-air,
                            // so the fade has to finish inside it, where
                            // the world's own would, or the backdrop reads
                            // as a diorama on a table. With no scene there
                            // is nothing streamed for the fog to run past.
                            menu_scene
                                .as_ref()
                                .filter(|_| scene_behind.is_some())
                                .map_or(f32::INFINITY, |scene| scene.reach().view_radius_blocks()),
                            // ...and it is on whenever there is a
                            // scene, for the same reason: the
                            // alternative to haze here is seeing the
                            // edge of the ground.
                            scene_behind.is_some(),
                            if scene_behind.is_some() { render_origin } else { Vec3::ZERO },
                            Eye {
                                underwater: false,
                                // ...so there is no water round it either.
                                water: crate::engine::water::WaterTint::PLAIN,
                                overhead: 0.0,
                                // The backdrop is a hillside in the open
                                // air, and there is no eye in a world to
                                // ask about a roof over it.
                                underground: 0.0,
                                smoke: 0.0,
                                // ...nor a bog behind a menu.
                                mist: 0.0,
                                health_fraction: 1.0,
                                // Nobody is holding anything behind a menu.
                                held: None,
                            },
                        );
                        // The menus are not a place anyone is aiming,
                        // so the wait stays where it always was: right
                        // before the draw. Only the world frame below
                        // pays to move it.
                        let frame = match graphics.acquire() {
                            Ok(frame) => frame,
                            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                                graphics.resize(graphics.size);
                                return;
                            }
                            Err(wgpu::SurfaceError::OutOfMemory) => {
                                elwt.exit();
                                return;
                            }
                            Err(e) => {
                                eprintln!("render error: {e:?}");
                                return;
                            }
                        };
                        // No world, so no particles and no hand:
                        // there is nobody standing behind the menu
                        // holding anything, and nothing is raining on
                        // them. Every mesh field defaults to `None`.
                        graphics.render(
                            frame,
                            &camera,
                            &params,
                            &Scene {
                                hotbar: &ui_vertices,
                                ui_changed: ui_rebuilt,
                                ..Default::default()
                            },
                        );

                        // **`PRIMITIVE_BENCH` on the menu, which used to
                        // hang there.** The world's bench clock starts
                        // at the first frame with terrain in front of it
                        // and there is never one here, so a benched run
                        // that stayed on the menu ran until somebody
                        // killed it -- and that is now the run somebody
                        // wants, because the menu draws a world.
                        //
                        // Only when nothing is on its way into a
                        // session: with `PRIMITIVE_AUTOSTART` the menu
                        // is on screen for a second or two while the
                        // local server comes up, and ending the run
                        // there would turn every world benchmark into a
                        // measurement of the loading screen.
                        if let Some(seconds) = bench_seconds {
                            if pending_connect.is_none() && last_attempt == Attempt::None {
                                let since = *menu_bench_started.get_or_insert_with(Instant::now);
                                menu_frames += 1;
                                let ran = since.elapsed().as_secs_f32();
                                if ran >= seconds {
                                    println!(
                                        "bench: {menu_frames} menu frames in {ran:.1}s                                          ({:.0} fps, {:.2} ms a frame), backdrop {}",
                                        menu_frames as f32 / ran,
                                        ran * 1000.0 / menu_frames as f32,
                                        match scene_behind {
                                            Some(place) => place.name(),
                                            None => "off",
                                        },
                                    );
                                    elwt.exit();
                                }
                            }
                        }
                        return;
                    }

                    // Past this point there is a connection; the early
                    // return above is what guarantees it.
                    let net = net.as_mut().expect("connected");

                    // The frame's one deliberate block, and it is first
                    // on purpose. Under vsync this sleeps until the
                    // display is ready for another image; doing that
                    // here means the mouse is read *after* the sleep
                    // rather than before it, so what gets drawn is
                    // where the player is pointing now and not where
                    // they were pointing a frame ago. See
                    // `GraphicsState::acquire`.
                    let frame = match graphics.acquire() {
                        Ok(frame) => frame,
                        Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                            // The swapchain went stale -- a resize, or
                            // the window moving to another monitor.
                            // Rebuild it and let the next frame have
                            // the image; there is nothing to draw into
                            // this one.
                            graphics.resize(graphics.size);
                            return;
                        }
                        Err(wgpu::SurfaceError::OutOfMemory) => {
                            elwt.exit();
                            return;
                        }
                        Err(e) => {
                            eprintln!("render error: {e:?}");
                            return;
                        }
                    };

                    let now = Instant::now();
                    // Clamp so a long stall (window drag, first-frame
                    // shader compile) doesn't teleport the player through
                    // the floor -- and doesn't look like speed-hacking to
                    // the server's anti-cheat either.
                    let frame_time = now - last_frame;
                    // Physics gets a clamped step so a long stall can't
                    // teleport the player through the floor. The debug
                    // stats get the *real* frame time -- recording the
                    // clamped value made every slow frame report as
                    // exactly 100 ms, which hid how slow they really were.
                    let dt = frame_time.as_secs_f32().min(0.1);
                    last_frame = now;
                    last_world_frame = now;
                    // Drawing again: let the world go, if it was held.
                    hold_the_world(local_server.as_ref(), Duration::ZERO);
                    if frame_time > GAME_WAS_NOT_RUNNING {
                        woke_at = Some(now);
                    }
                    debug_stats.record_frame(frame_time);
                    // `[cpu]`: `sim`, phase by phase. See `DebugStats::cpu_phase_ms`.
                    debug_stats.split_start(now);

                    let mut disconnected: Option<String> = None;
                    drain_network(
                        net,
                        &mut chunks,
                        &mut light,
                        &mut sky,
                        my_id,
                        &mut player,
                        &mut remote_players,
                        &mut entities,
                        &mut arrivals,
                        &mut urgent,
                        &mut dirty_set,
                        &mut chunk_versions,
                        &mut debug_stats,
                        &mut disconnected,
                        &mut inventory,
                        &mut inventory_screen,
                        &mut mining,
                        &mut particles,
                        &mut health,
                        &mut max_health,
                        &mut recent_health,
                        &mut breath,
                        &mut smoke,
                        &mut nourishment,
                        &mut body,
                        &mut sleep,
                        &mut resting,
                        &mut equipment,
                        &mut weather,
                        &mut shake,
                        &mut stamina,
                        &mut death,
                        &mut chest_screen,
                        &mut station_screen,
                        &mut notice,
                        settings.language,
                        &mut chat,
                        &mut world_ready,
                        &audio,
                        &mut soundscape,
                        &mut menu,
                        &mut journal,
                        &mut fishing_float,
                        &mut arms,
                        &worldgen,
                    );

                    // The owner's client hook and whatever anything asked
                    // to show or sound (`game`), into the banner and the log
                    // the messages just drained into -- after them, so a
                    // line asked for this frame is not covered by a notice
                    // that arrived in the same frame.
                    game::frame(
                        &game::View {
                            chunks: &chunks,
                            camera: &camera,
                            player: &player,
                            settings: &settings,
                            health,
                            slot: input.hotbar_slot,
                            holding: inventory.block_in(input.hotbar_slot).unwrap_or(BLOCK_AIR),
                            stamina: stamina.fraction(),
                        },
                        &mut notice,
                        Some(&mut chat),
                        &audio,
                    );
                    // The Rust mods' frame (`rustmod`), after the socket so
                    // a message just heard is already in the player, before
                    // the body so what a mod changes is what this frame
                    // steps. One test of an empty list when there are none.
                    if !net.mods.frame.is_empty() {
                        let mods = std::sync::Arc::clone(&net.mods);
                        mods.run_frame(&mut rustmod::Frame { player: &mut player, camera: &mut camera, net, dt });
                    }
                    debug_stats.split(0);

                    // The screens the messages just drained caused: the
                    // cairn's name, the morning, dying, a chest or a
                    // station the server opened. The cursor changes hands
                    // here and nowhere else -- see `frame::screens`.
                    frame::screens::hand_off(
                        dt,
                        paused,
                        &settings,
                        net,
                        &window,
                        &audio,
                        &chunks,
                        resting,
                        &mut sleep,
                        &mut mining,
                        &mut input,
                        &mut chat,
                        &mut journal,
                        &mut inventory_screen,
                        &mut chest_screen,
                        &mut station_screen,
                        &mut death,
                        &mut notice,
                        &mut was_dead,
                        &mut chest_was_open,
                        &mut station_was_open,
                        &mut chest_lid,
                        &mut debug_stats,
                    );
                    debug_stats.split(1);

                    // The session ended without the player asking. Tear
                    // it down here, at the top of the frame, rather than
                    // rendering a world that is no longer connected to
                    // anything.
                    if let Some(reason) = disconnected {
                        eprintln!("{reason}");
                        end_session = Some(reason);
                    }

                    // Chunks that have arrived, lit and put into the
                    // world, and the map's survey of them -- both on a
                    // ration of the frame. See `frame::streaming`.
                    frame::streaming::integrate(
                        &settings,
                        dt,
                        world_ready,
                        net,
                        &mut arrivals,
                        &mut chunks,
                        &mut mesher,
                        &mut journal.explored,
                        &mut debug_stats,
                    );
                    debug_stats.split(2);

                    // **The frame's whole length, not the clamped `dt`**:
                    // the clamp is the body's, so a stall does not step it
                    // through the floor, and the sky has no floor. Clamped,
                    // a machine drawing five frames a second ran the sun at
                    // half the server's pace between syncs and had it hauled
                    // forward at each one. How far the sky may run past the
                    // server's last word is the sky's own business
                    // (`bad_engine_render::sky::SkyClock::tick`).
                    sky.tick(frame_time.as_secs_f32());
                    // What a line said now will be stamped with. Once a
                    // frame from the sky rather than read by the chat
                    // itself, which has no business knowing there is a
                    // sky -- and pushed rather than pulled because the
                    // stamp has to be taken at the moment the line
                    // arrives, not at the moment it is drawn.
                    chat.set_world_time(sky.time_of_day);
                    chat.show_stamps(settings.chat_timestamps);
                    // The sky is what the weather darkens, so it is the
                    // one thing that has to be told. Everything else --
                    // the sun on the blocks, the colour behind them, the
                    // fog drawn from that colour -- follows from it. See
                    // `Sky::set_weather`.
                    sky.set_weather(weather);

                    // Which chunks deserve their detail back, what goes
                    // to the workers and what comes back from them, each
                    // with its slice of the frame. See
                    // `frame::streaming`.
                    frame::streaming::mesh(
                        &settings,
                        sky.world_days(),
                        dt,
                        world_ready,
                        &player,
                        &mut chunks,
                        &mut light,
                        &mut mesher,
                        &mut graphics,
                        &mut urgent,
                        &mut dirty,
                        &mut dirty_set,
                        &mut chunk_versions,
                        &mut chunk_lod,
                        &mut lod_scanned_from,
                        &mut debug_stats,
                    );

                    // What the fingers are *still* doing, as opposed to
                    // what they just did -- which came through as events
                    // above. Read here, beside the mouse delta, because
                    // that is what these are: the stick is a direction
                    // the way held keys are, and the look drag is a
                    // mouse delta in the same pixels.
                    //
                    // Nothing happens on a desktop: no finger has ever
                    // touched `touch`, so the stick is centred, the
                    // buttons are up and the drag is zero.
                    if touch_controls {
                        touch.resize(graphics.size, touch_layout, graphics.ui_scale());
                        // **Every button is up the moment a screen takes
                        // the glass, whether or not the lift arrived.**
                        //
                        // A finger is routed by what is on screen *at
                        // the moment of the event* -- see the comment on
                        // `Event::Touch`. So a thumb that presses the
                        // button opening the inventory is delivered here
                        // as a press, the screen opens, and the lift is
                        // delivered to the menu pointer instead: this
                        // never hears the finger leave. The slot stayed
                        // in `held` for ever, and since a button became
                        // a key that means a key held down for ever --
                        // the player comes back out of the inventory
                        // still mining.
                        //
                        // Said as a fact about the world rather than as
                        // a repair: while a screen is up the world's
                        // buttons *are* all up, so this is the truth
                        // being restated every frame rather than a lift
                        // being guessed at.
                        //
                        // ...and the other way round, for the menu
                        // pointer: see `frame::events::settle_the_glass`.
                        let world_owns = world_owns_the_glass(
                            // In a world by construction: this whole
                            // branch is inside the one that unwrapped
                            // the connection.
                            true,
                            paused,
                            inventory_screen.open,
                            chest_screen.is_open() || station_screen.is_open(),
                            death.is_open(),
                            chat.is_typing(),
                        ) && !journal.is_open();
                        frame::events::settle_the_glass(
                            world_owns,
                            &mut touch,
                            &mut pointer,
                            &mut bar_gestures,
                        );
                        let (dx, dy) = touch.take_look_delta();
                        input.accumulate_mouse(dx, dy);

                        let stick = touch.stick();
                        input.stick = (stick != (0.0, 0.0)).then_some(stick);

                        // **Only mining is polled here now.** Jump and
                        // sprint used to be, each with its own copy of
                        // "which key does this button stand for"; they
                        // are ordinary key events since a button became
                        // a key, and go down the same path a keyboard
                        // does. What is left is the one thing that
                        // cannot: `breaking` is a level rather than an
                        // edge, and the event path gates it on the
                        // cursor being grabbed -- which never happens
                        // on a phone, because there is no cursor to
                        // grab.
                        //
                        // The conditions are the ones the left mouse
                        // button is held under: a thumb on the mine
                        // button while a screen is open is a thumb on
                        // a screen.
                        // A finger resting on the bar is eating. Polled
                        // for the reason every rest is: a still finger
                        // sends no events, so the moment it stops being
                        // a tap arrives when the platform has nothing
                        // to say.
                        if let ui::hotbar::Touched::Eat(slot) =
                            bar_gestures.resting(Instant::now())
                        {
                            eat_from(
                                Some(slot),
                                &inventory,
                                &mut meal,
                                &mut hand,
                            );
                        }
                        // The hand in the look area, plus any button a
                        // player still has bound to mining. The hand is
                        // the ordinary way now -- see
                        // `touch::Touch::is_mining` -- and the button
                        // path stays because `Emits::Mine` is still a
                        // thing an arrangement may carry.
                        // ...and the act button as the careful dig, which it
                        // is only with no bow in the hand and the crosshair
                        // on something it digs up whole, and which counts
                        // only then (`Touch::is_uprooting`).
                        let here = aimed_block_to_mine(&chunks, &camera).is_some_and(|((x, y, z), block)| {
                            primitive_shared::garden::uproots(block, chunks.block_at(x, y + 1, z).unwrap_or(BLOCK_AIR))
                        });
                        touch.set_uproot_here(here);
                        input.uprooting = touch.is_uprooting();
                        // ...and PICK UP, with a thing lying in the
                        // crosshair: the same test the key makes.
                        touch.set_pick_up_here(
                            frame::interact::aimed_pickup(&camera, &chunks, &entities).is_some(),
                        );
                        // ...and CLEAVER, at a butcher's table the cleaver
                        // goes into or out of: the same test the click makes.
                        touch.set_cleaver_here(aimed_block(&chunks, &camera).is_some_and(|(_, block)| {
                            frame::interact::cleaver_at_table(block, inventory.block_in(input.hotbar_slot))
                        }));
                        // ...and WORK, at a mortar, a churn: the same test
                        // the hands make before they send a stroke, and the
                        // held thumb is the held button (`frame::hands`).
                        touch.set_work_here(aimed_block(&chunks, &camera).is_some_and(|(_, block)| {
                            logic::mortar::worked_by_holding(block, inventory.block_in(input.hotbar_slot), player.crouched)
                        }));
                        input.working = touch.is_working();
                        // ...and the rein or the bags, with a horse at hand.
                        touch.set_horse_here(frame::interact::horse_at_hand(
                            entities.horseback.is_some(),
                            &camera,
                            &chunks,
                            &entities,
                        ));
                        frame::events::thumb_off_the_rein(&touch, &mut input, &settings.keybinds);
                        // ...and CHAT held long enough to whistle
                        // (`touch::WHISTLE_HOLD`), read by the body's step.
                        input.whistle_thumb |= touch.take_whistle(Instant::now());
                        let mining = touch.is_mining(Instant::now())
                            || input.uprooting
                            || touch.held_slots().any(|slot| {
                                matches!(touch_layout.placement(slot).emits, settings::Emits::Mine)
                            });
                        input.breaking = mining
                            && !paused
                            && !inventory_screen.open
                            && !chest_screen.is_open()
                            && !station_screen.is_open()
                            && !journal.is_open()
                            && !chat.is_typing();
                    }

                    // --- the sail takes the mouse, or the head does ---
                    //
                    // **Held down at the sail, the look moves the yard.** The
                    // player's own words: "зажав ЛКМ движение от мышки
                    // перейдёт к парусу". One button and one gesture, because
                    // a raft has no spare keys to learn and a phone has none
                    // at all -- on glass this is the same finger held in the
                    // look area that mines, and the same accumulated look it
                    // feeds (`Touch::take_look_delta`), so trimming a sail
                    // needs no touch control of its own.
                    //
                    // Read from where the feet were at the end of the last
                    // frame, which is a frame old and has to be: this is
                    // ahead of the collider, and the alternative is turning
                    // the head for one frame every time a player steps up to
                    // the mast.
                    //
                    // Rejected: a key. A key that braces the yard needs two
                    // (round and back), or three with a "square it" -- and a
                    // sail set by tapping is a sail nobody aims, because the
                    // thing being aimed is an angle against the wind and the
                    // hand already knows how to sweep an angle.
                    let trimming = (input.breaking
                        && world_ready
                        && !paused
                        && !death.is_open()
                        && !chat.is_typing())
                    .then(|| {
                        riding.sail_at_hand(
                            entities.steering().map(|steering| steering.id),
                            player.position,
                        )
                    })
                    .flatten();
                    if input.mouse_grabbed && !paused {
                        match trimming {
                            // Every frame the hand is down, even one the mouse
                            // did not move on: that is what keeps the held
                            // angle alive (`riding::TRIM_HOLD`) rather than
                            // letting it lapse under a still hand.
                            Some(raft) => {
                                riding.turn_sail(
                                    raft,
                                    input.mouse_dx
                                        * settings.mouse_sensitivity
                                        * logic::riding::TRIM_PER_LOOK,
                                    now,
                                );
                            }
                            None => camera.apply_mouse_delta(
                                input.mouse_dx,
                                input.mouse_dy,
                                settings.mouse_sensitivity,
                            ),
                        }
                    }

                    // The forced view, set after the mouse rather than
                    // instead of it, so the pin holds however the aim
                    // got there.
                    //
                    // The shake goes with it. Two frames meant to differ
                    // by a fifth of a degree and nothing else cannot
                    // also differ by an idle sway: the whole point of
                    // the sweep is that the *only* thing that moved is
                    // the number that was asked to move.
                    if let Some(look) = &forced_look {
                        let (yaw, pitch) = look.angles(shots_taken);
                        let seconds = world_ready_since.map_or(0.0, |since| since.elapsed().as_secs_f32());
                        let turned = look.turned(seconds);
                        camera.yaw = yaw + turned.to_radians();
                        camera.pitch = pitch - look.nodded(seconds).to_radians();
                        camera.shake = Vec3::ZERO;
                        camera.shake_angles = Vec3::ZERO;
                    }
                    // **The head alone, while the free-look key is down**
                    // (`logic::free_look`): after the mouse, which it holds
                    // inside the body's reach, and before the walk, which
                    // goes the way the body faces. The server is told when
                    // it changes, so everybody else sees a head turned and
                    // not a body spun round.
                    let looking_about = input.mouse_grabbed
                        && world_ready
                        && !paused
                        && !death.is_open()
                        && !chat.is_typing()
                        && input.action_down(&settings.keybinds, ui::keybinds::Action::FreeLook);
                    let was_looking_about = free_look.is_held();
                    free_look.step(looking_about, dt, &mut camera.yaw, &mut camera.pitch);
                    if free_look.is_held() != was_looking_about {
                        net.send(ClientMessage::FreeLook { on: free_look.is_held() });
                        debug_stats.network_messages_out_this_second += 1;
                    }
                    debug_stats.split(7);
                    menu.tick(dt);

                    remote_players.tick(dt);
                    // ...and how the dead lie, while they are there to be
                    // seen: see `RemotePlayers::keep_the_dead`.
                    remote_players.keep_the_dead(&chunks);
                    // ...and where their figures are drawn, which is what
                    // a click at one aims at (`ChunkManager::body_figures`).
                    chunks.set_body_figures(net::remote_players::body_figures(&remote_players, &chunks));
                    // ...and then, if the environment asked for them, a
                    // rank of posed ones in front of the camera. After
                    // `tick` rather than before it: that is what drops
                    // anybody who has gone quiet, and these arrive in no
                    // snapshot at all. See `pose_for_a_photograph`.
                    remote_players.pose_for_a_photograph(player.position.as_vec3(), camera.yaw);
                    // Where the world's day is, for the animals' own clocks
                    // (`Entities::set_world_clock`).
                    entities.set_world_clock(sky.world_days());
                    entities.tick(dt);
                    // The prints wear on here as they do on the server, by the
                    // same rule under the sky it last named (`logic::tracks`).
                    entities.tracks.wear(dt, weather);
                    // Into a buffer that lives across frames. It is
                    // empty in singleplayer and a handful of entries
                    // otherwise, but this runs every frame, and a heap
                    // allocation per frame for nothing is exactly the
                    // sort of cost that only shows up once the frame
                    // rate is high enough for it to matter.
                    other_positions.clear();
                    other_positions.extend(remote_players.iter_positions());

                    let player_chunk =
                        ChunkManager::chunk_for_world_pos(player.position.x, player.position.z);
                    let (area_loaded, area_needed) = chunks.spawn_area_progress(player_chunk);
                    if !world_ready && area_loaded == area_needed {
                        world_ready = true;
                        world_ready_since = Some(Instant::now());
                        println!("world ready -- spawning");
                        // The planet the load was drawn over is done with:
                        // let its overview go, and its thread with it.
                        menu.orbit = None;

                        // **`PRIMITIVE_CHAT_SEND=<line>` says one line
                        // to the server the moment the world is there.**
                        //
                        // The only way to photograph anywhere but a
                        // spawn point without a person at the keyboard.
                        // A render fault reported underground -- pale
                        // specks on a mine ceiling -- cannot be
                        // reproduced from a beach, and driving the game
                        // to the mine means a mouse and a keyboard,
                        // which is exactly the "hand-run experiment
                        // nobody can repeat" this project refuses. With
                        // `/tp` on the far end this is a seat in a
                        // screenshot, in one command line.
                        //
                        // Sent here rather than at connect: the server
                        // has to know who is asking, and until the
                        // spawn area is loaded there is nowhere to
                        // teleport *to*.
                        //
                        // **Latched, because `world_ready` is not a
                        // one-way door.** `respawn_gate` puts it back to
                        // false on a respawn and on every position
                        // correction, which is right for what it is for
                        // -- gravity must not run over terrain that has
                        // not arrived -- and it means this arm runs again
                        // the moment the new ground is there. The line
                        // being `/tp` hid it: the second teleport went to
                        // the same place. `/give flint 32` does not hide
                        // it, and neither does a walk that starts over,
                        // so a measurement driven from the environment
                        // quietly stopped being the measurement asked
                        // for.
                        //
                        // **Several lines, split on ` ; `, three seconds
                        // apart and only while the world is there.** A
                        // forest fire to photograph is `/biometp forest`,
                        // then `/drought 1`, then `/lightning` -- and a
                        // bolt thrown in the same breath as the teleport
                        // lands in country that has not been generated,
                        // so each line waits for the ground the one
                        // before it may have moved the player onto --
                        // which is why it is sent below, every frame the
                        // world is ready, and not only on the frame it
                        // became so.
                    }
                    if world_ready {
                        let pending = chat_lines.get_or_insert_with(|| {
                            std::env::var("PRIMITIVE_CHAT_SEND")
                                .map(|all| all.split(" ; ").map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect())
                                .unwrap_or_default()
                        });
                        if chat_line_at.elapsed().as_secs_f32() >= 3.0 {
                            if let Some(line) = pending.pop_front() {
                                println!("[chat] sending {line:?}");
                                net.send(ClientMessage::Chat(line));
                                chat_line_at = std::time::Instant::now();
                            }
                        }
                    }

                    // Measured from the world arriving rather than from
                    // the process starting: what makes a screenshot
                    // worth having is that the terrain is in it, and how
                    // long that takes depends on the machine.
                    if let (Some(shot), Some(since)) = (&pending_shot, world_ready_since) {
                        if since.elapsed().as_secs_f32() >= shot.after + shot.every * shots_taken as f32 {
                            // One shot per frame through the sweep. The
                            // camera above is already aimed at
                            // `shots_taken`, so the file and the angle
                            // cannot come apart.
                            graphics.request_shot(engine::capture::frame_path(
                                &shot.path,
                                shots_taken,
                                look_frames,
                            ));
                            shots_taken += 1;
                            if shots_taken >= look_frames {
                                pending_shot = None;
                            }
                        }
                    }

                    // The oars, the reins, the load, the collider and
                    // the stamina bill -- one frame of the body, and
                    // whether the player is really running. See
                    // `frame::body`.
                    debug_stats.split(8);
                    // The figure behind the eye is part of the player: its
                    // heels and back are kept out of walls by the collider
                    // (`primitive_shared::heels`), as the body was drawn
                    // last frame -- and only where it is drawn at all.
                    player.heels = logic::own_body::wanted(settings.first_person_body)
                        .then(|| own_body.heels())
                        .flatten();
                    let really_running = frame::body::step(
                        dt,
                        frame_time.as_secs_f32(),
                        now,
                        world_ready,
                        paused,
                        &settings,
                        &chunks,
                        &worldgen,
                        &sky,
                        weather,
                        &inventory,
                        &equipment,
                        &body,
                        &sleep,
                        &death,
                        &inventory_screen,
                        &chest_screen,
                        &station_screen,
                        &journal,
                        &chat,
                        &input,
                        free_look.steering(camera.yaw),
                        &other_positions,
                        net,
                        &mut player,
                        &mut camera,
                        &mut entities,
                        &mut riding,
                        &mut remote_players,
                        &mut stamina,
                        &mut rising,
                        &mut resting,
                        &mut arms,
                        &mut debug_stats,
                    );
                    debug_stats.split(9);
                    // The weather, the particles, the small life, the
                    // wind and the line in the water -- after the body
                    // and before the camera draws them. See
                    // `frame::effects`.
                    frame::effects::step(
                        dt,
                        &settings,
                        &worldgen,
                        &sky,
                        weather,
                        &chunks,
                        &light,
                        &player,
                        &camera,
                        &input,
                        &inventory,
                        &audio,
                        net,
                        &mut particles,
                        &mut critters,
                        &mut breeze,
                        &face_layers,
                        &mut entities,
                        &mut hand,
                        &mut rod_hold,
                        &mut fishing_float,
                        &mut notice,
                        &mut bleed_in,
                        &mut debug_stats,
                    );
                    // The pestles, a frame on: crumbs and a knock where one
                    // pressed down (`logic::mortar::step`).
                    logic::mortar::step(&mut chunks, dt, &mut particles, &audio);
                    // ...and the spits: a turn eased round, fat dripping
                    // into the fire (`logic::spit::step`).
                    logic::spit::step(&mut chunks, dt, &mut particles, &audio);
                    debug_stats.split(10);
                    // The eye of a body that is sitting or lying is not at
                    // standing height: see `logic::posture`. Only the view
                    // moves -- the aim still comes from `eye_position`,
                    // the point the server measures reach from.
                    // ...and a crouched eye under a standing one, eased down
                    // and up with the knees (`Player::eye_drop`).
                    let crouch = if matches!(resting, logic::posture::Resting::Standing) { player.eye_drop() } else { 0.0 };
                    camera.position = resting.ducked(
                        resting.eye(player.position) - glam::DVec3::Y * f64::from(crouch),
                        |x, y, z| chunks.block_at(x, y, z),
                    );
                    // **Once a ride, how to get off it**, when the banner is
                    // free -- after "the horse is yours" rather than over it.
                    if let Some(horseback) = entities.horseback.as_mut() {
                        let quiet = notice
                            .as_ref()
                            .is_none_or(|(_, at)| now.duration_since(*at).as_secs_f32() >= ui::hud::NOTICE_SECONDS);
                        if quiet && !horseback.told_how_down {
                            horseback.told_how_down = true;
                            let key = if cfg!(target_os = "android") {
                                settings.language.text(ui::lang::Msg::ThumbRein)
                            } else {
                                settings
                                    .keybinds
                                    .key(ui::keybinds::Action::Rein)
                                    .map_or("C", ui::keybinds::key_name)
                            };
                            let text = settings.language.text(ui::lang::Msg::HowToGetDown).replace("{key}", key);
                            notice = Some((text, now));
                        }
                    }
                    // **A hoe in the hand, what it is for**, on the same
                    // terms: when the banner is free, once a session. "I
                    // still have not figured out how to use a hoe ... they
                    // only break the dirt" -- held down, it digs; the right
                    // click, or a short tap on glass, tills.
                    ui::hints::tell_the_hand(
                        &mut told_hands,
                        inventory.block_in(input.hotbar_slot),
                        &mut notice,
                        now,
                        settings.language,
                        ui::lang::touch_primary(),
                    );
                    // **On the ground the eye is on the ground**, a little
                    // under half a block up (`downed::CRAWL_EYE`), which is
                    // the first thing that says to a player that something
                    // has changed -- before the red, before the words. The
                    // clock the screen draws is counted here, off the last
                    // reading the server sent (see `ServerMessage::Downed`).
                    if let Some(down) = body.downed.as_mut() {
                        camera.position = player.position
                            + glam::DVec3::new(0.0, f64::from(primitive_shared::downed::CRAWL_EYE), 0.0);
                        down.tick(dt);
                    }
                    // ...and the red and the vignette eased toward it, held
                    // while the death screen is up (`ui::downed::Red`).
                    let hurt_now = hurt_from(if max_health > 0.0 { health / max_health } else { 1.0 });
                    body.red.step(body.downed, death.is_open(), hurt_now, dt);
                    match resting.look_on_lying_down() {
                        Some((yaw, pitch)) if !looked_along_bed => {
                            camera.yaw = yaw;
                            camera.pitch = pitch;
                            looked_along_bed = true;
                        }
                        Some(_) => {}
                        None => looked_along_bed = false,
                    }
                    match resting.face_on_sitting_down() {
                        Some(yaw) if !faced_the_chair => {
                            camera.yaw = yaw;
                            faced_the_chair = true;
                        }
                        Some(_) => {}
                        None => faced_the_chair = false,
                    }

                    // --- camera motion that is not the player moving ---
                    //
                    // The bob follows the *actual* speed and only counts
                    // while the player is on their feet and getting
                    // somewhere, so walking into a wall, jumping and
                    // swimming do not sway the view.
                    //
                    // Two flags rather than one: a walk bobs at
                    // `WALK_SHARE` of a sprint's, which is what makes
                    // the gait readable without watching the stamina
                    // bar. `really_running` already carries the
                    // grounded and not-swimming half of the test, so
                    // this is the same question asked one notch lower.
                    let footed = player.grounded
                        && !player.swimming
                        && player.horizontal_speed() > 0.5;
                    shake.update(dt, player.horizontal_speed(), footed, really_running);
                    // The step lag rides with the bob rather than with
                    // the position, and that is the point: `camera.shake`
                    // moves the *view* only, so walking up onto a drift
                    // of snow rises smoothly while the interaction ray
                    // -- and therefore what the server is told was
                    // clicked -- stays exactly where the player is.
                    //
                    // **...and a horse's climb with it**: in the saddle the
                    // body is not stepped and the lip the horse went up is
                    // the horse's (`Horseback::view_lag`), eased the same
                    // way and taken off the same things -- the view, the
                    // body under it, the horse drawn under that.
                    let view_lag = player.view_step_lag()
                        + entities.horseback.as_ref().map_or(0.0, |horseback| horseback.view_lag());
                    camera.shake = shake.offset(camera.right_horizontal(), Vec3::Y)
                        - Vec3::Y * view_lag;
                    camera.shake_angles = shake.angles();
                    // **...and off the water's lid**, by more than the near
                    // plane reaches, on the side the fog below is drawn for
                    // (`posture::clear_of_the_lid`): afloat, the eye rode a
                    // few hundredths over the water and the lid under it was
                    // clipped off, the pool's bed drawn dry through the cut.
                    // Last of the view's own offsets, so the bob and the
                    // step's trail cannot carry it back into the band; in
                    // the shake, so it moves the picture and not the ray.
                    {
                        let under = resting.head_under_water(player.position, player.submerged, |x, y, z| chunks.wet_block_at(x, y, z));
                        let drawn = camera.eye();
                        let cleared = logic::posture::clear_of_the_lid(drawn, under, f64::from(camera.near_reach()), |x, y, z| {
                            chunks.wet_block_at(x, y, z)
                        });
                        camera.shake += (cleared - drawn).as_vec3();
                    }

                    // **The placed camera, last, because it is the only
                    // thing in the frame that is not the player.**
                    //
                    // Everything above -- the physics, the posture, the
                    // bob, the step lag -- has had its say and is then
                    // overwritten, rather than being skipped. Skipping
                    // it drifts: the body still exists, still swims,
                    // still falls, and a frame with half its state unrun
                    // comes out with the water and the light disagreeing
                    // with where the camera is. Run it all, then move
                    // the eye where `PRIMITIVE_EYE` says. The bob and
                    // the shake go with it for `Look`'s reason -- a
                    // camera that was told exactly where to be must not
                    // also sway.
                    //
                    // The feet are carried under the eye so the chunks
                    // stream around the shot (`request_and_unload`
                    // below reads them) and so the server is told
                    // somewhere sensible; the velocity is zeroed every
                    // frame so a camera held in the air is not a fall
                    // the server bills for. See `capture::forced_eye`.
                    if let Some(place) = forced_eye {
                        let seconds = world_ready_since.map_or(0.0, |since| since.elapsed().as_secs_f64());
                        let place = place + glam::DVec3::new(eye_drift.x, 0.0, eye_drift.y) * seconds;
                        player.position = place
                            - glam::DVec3::new(
                                0.0,
                                f64::from(logic::physics::EYE_HEIGHT),
                                0.0,
                            );
                        player.velocity = Vec3::ZERO;
                        player.grounded = true;
                        camera.position = place;
                        camera.shake = Vec3::ZERO;
                        camera.shake_angles = Vec3::ZERO;
                    }

                    // **The player's own body, under the eye as it now is**
                    // -- after the posture, the downed eye and the placed
                    // camera have all had their say, so the neck goes
                    // where the eye ended up and not where it began the
                    // frame. Stepped every frame, drawn or not, so the
                    // switch turned on mid-stride shows a stride.
                    //
                    // **Lowered by the step's trail, feet and eye alike**,
                    // because the view is (`Player::view_step_lag`): a body
                    // put on the tread in the frame the collider was, under
                    // a view still easing up to it, was the figure leaping
                    // half a block under the player's own eyes.
                    let trail = glam::DVec3::Y * f64::from(view_lag);
                    // The deck under the feet came about and moved on: so does
                    // the body, before it follows the look, and the deck's
                    // travel is not a stride (`OwnBody::carried`).
                    own_body.carried(riding.turned_this_frame(), riding.shifted_this_frame());
                    let selected_item = shown_in_hand(inventory.block_in(input.hotbar_slot));
                    own_body.set_local_view(camera.aspect, player.crouched, crouch);
                    own_body.step_local(
                        dt,
                        &logic::own_body::Moment {
                            feet: player.position - trail,
                            look_yaw: camera.yaw,
                            pitch: camera.pitch,
                            on_ground: player.grounded,
                            own: remote_players.own_state(),
                            horse_yaw: entities.horseback.as_ref().map(|horseback| horseback.body.yaw),
                            oars_yaw: entities.steering().map(|steering| steering.body.yaw),
                            free_look: free_look.looking_about(camera.yaw, camera.pitch),
                            fov_y: camera.fov_y_radians,
                        },
                        selected_item,
                        Some(&graphics.textures),
                    );
                    // On foot no body part changes render passes at a wall.
                    if own_body.body_on_foot() {
                        own_body.fit_to_walls(&chunks, player.position.y);
                    } else {
                        let (drawn_at, floor) = (player.position - trail, player.position.y);
                        own_body.leave_out_the_buried(dt, |corners| {
                            logic::physics::box_in_solid(&chunks, drawn_at, floor, corners)
                        });
                    }

                    // The view is settled here, which is the only place
                    // it can be compared with the last one. See
                    // `DebugStats::record_view`: a frame that aims
                    // exactly where the frame before it aimed is a frame
                    // the player cannot tell apart from the frame before
                    // it, however quickly it was drawn.
                    debug_stats.record_aim(
                        camera.yaw + camera.shake_angles.y,
                        camera.pitch + camera.shake_angles.x,
                    );

                    // The ghost on the health bar drains back to the
                    // real value. Fast enough to be over before the next
                    // hit, slow enough to be seen.
                    const HEALTH_GHOST_DRAIN_PER_SEC: f32 = 8.0;
                    recent_health =
                        (recent_health - HEALTH_GHOST_DRAIN_PER_SEC * dt).max(health);
                    debug_stats.split(11);

                    request_and_unload(
                        &mut chunks,
                        &mut light,
                        net,
                        &player,
                        now,
                        &mut graphics,
                        &mut debug_stats,
                    );
                    debug_stats.split(12);

                    // On a raft, the feet are sent as a place on its deck; see
                    // `ClientMessage::Deck` for why a world position is the
                    // wrong thing to tell the server about somebody on a
                    // moving floor.
                    match riding.deck_message(
                        player.position,
                        camera.yaw,
                        camera.pitch,
                        player.grounded,
                        now,
                        player_update_interval,
                        &mut sequence,
                    ) {
                        logic::riding::DeckTransform::Send(message) => {
                            net.send(message);
                            debug_stats.network_messages_out_this_second += 1;
                        }
                        logic::riding::DeckTransform::Quiet => {}
                        logic::riding::DeckTransform::NotAboard => maybe_send_transform(
                            net,
                            &player,
                            &camera,
                            now,
                            now,
                            player_update_interval,
                            &mut last_player_update_sent,
                            &mut last_sent_transform,
                            &mut sequence,
                            &mut debug_stats,
                        ),
                    }

                    // Which slot is selected is the server's business
                    // too: it decides what a placement spends and which
                    // blocks a swing can get through. Sent only on a
                    // change.
                    //
                    // **Before the mining below, not after it.** It used
                    // to be sent at the end of the frame, which meant a
                    // player who switched to a pick and finished a block
                    // in the same frame sent the break first and the
                    // slot second: the server judged the break against
                    // the slot they had a moment ago, refused it as
                    // impossible with bare hands, and the block came
                    // back. Rare, and infuriating when it happened,
                    // because everything on screen said the block was
                    // gone. The client's own prediction reads
                    // `input.hotbar_slot` directly and so was always a
                    // frame ahead of what the server had been told.
                    //
                    // **Reported only once it is really on its way.** The
                    // send is a try into a queue that refuses when full
                    // (`NetworkHandle::send`), and the square used to be
                    // counted as told either way: a refused change left
                    // the server spending from the square before it for as
                    // long as the player stayed on this one -- the bar
                    // showing earth in the hand and the server answering
                    // "you are not carrying that" from the square of
                    // handfuls beside it. Refused, it is tried again next
                    // frame.
                    if input.hotbar_slot != reported_slot
                        && net.send(ClientMessage::SelectSlot { slot: input.hotbar_slot as u8 })
                    {
                        reported_slot = input.hotbar_slot;
                        debug_stats.network_messages_out_this_second += 1;
                    }

                    // --- mining, and hitting people ---
                    //
                    // The whole of it, and what it decided, in
                    // `frame::hands`: the ear below reads the answer
                    // rather than working it out again from the keys.
                    // The shield and the bow, before the hands: whether a
                    // blow may start depends on whether the shield is up.
                    // See `frame::arms`.
                    frame::arms::step(
                        dt,
                        now,
                        world_ready && !paused && !death.is_open() && body.downed.is_none() && trimming.is_none(),
                        &settings,
                        &input,
                        touch_arms(&touch, &settings),
                        &inventory,
                        &chunks,
                        primitive_shared::raft::wind(sky.world_days(), weather).vector(),
                        net,
                        &audio,
                        &mut camera,
                        &mut stamina,
                        &mut strikes,
                        &mut hand,
                        &mut arms,
                        &mut notice,
                        &mut debug_stats,
                    );
                    // The glass carries SHIELD and BOW only while there is
                    // one to raise or draw. See `touch::Touch::set_holding`.
                    touch.set_holding(platform::touch::Holding {
                        shield: logic::arms::shield_in_belt(&inventory).is_some(),
                        bow: inventory.block_in(input.hotbar_slot).is_some_and(primitive_shared::arms::is_bow),
                        throw: inventory
                            .block_in(input.hotbar_slot)
                            .is_some_and(|held| primitive_shared::throwing::throwable(held).is_some()),
                        no_book: inventory_screen.no_book,
                        riding: entities.horseback.is_some(),
                    });
                    // This player's arrows are drawn from their own flight
                    // while they fly, and every other arrow in the air hisses
                    // once as it goes past the ear.
                    entities.set_own_arrows(&arms, my_id);
                    for at in entities.arrows_passing(camera.position) {
                        frame::arms::heard(&audio, frame::arms::Heard::Whistle, Some(at));
                    }
                    let worked = frame::hands::step(
                        dt,
                        now,
                        world_ready,
                        paused,
                        trimming,
                        &death,
                        &body,
                        &arms,
                        &input,
                        input.action_down(&settings.keybinds, crate::ui::keybinds::Action::Sprint) || input.uprooting,
                        input.action_pressed(&settings.keybinds, crate::ui::keybinds::Action::PickUp),
                        &inventory,
                        equipment.in_slot(primitive_shared::equipment::Slot::Hands).is_some(),
                        &player,
                        &mut remote_players,
                        &chunks,
                        &camera,
                        &entities,
                        &rod_hold,
                        net,
                        &audio,
                        &mut soundscape,
                        &mut mining,
                        &mut stamina,
                        &mut strikes,
                        &mut hand,
                        &mut dig_signal,
                        &mut cut,
                        &mut meal,
                        &mut meal_sent,
                        &mut debug_stats,
                    );
                    // An axe that bit into a trunk nudges the view.
                    if let Some(chop) = hand.take_chop() {
                        shake.on_chop(chop);
                    }
                    // The figure follows the visible hand on its next step.
                    own_body.follow_hand(hand.body_motion(own_body.visual_slot(selected_item)).stroke);
                    // The swing the tool in the hand cannot finish, said.
                    if let Some(why) = worked.refused {
                        notice = Some((settings.language.text(why).to_string(), now));
                    }

                    // What the world sounds like this frame, read off
                    // everything above it. See `frame::sound`.
                    debug_stats.split(13);
                    frame::sound::update(
                        dt,
                        &settings,
                        world_ready,
                        health,
                        max_health,
                        weather,
                        // The same door the flakes come through, so what is
                        // heard and what is seen falling cannot disagree.
                        falling_on(&worldgen, &sky, weather, player.position).0
                            == primitive_shared::weather::Precipitation::Snow,
                        &worked,
                        &input,
                        &player,
                        &camera,
                        &chunks,
                        &sky,
                        &critters,
                        &mut entities,
                        &audio,
                        &mut soundscape,
                        &mut shake,
                    );
                    debug_stats.split(14);

                    input.end_frame();

                    // Decided by the head, not the feet: standing
                    // waist-deep in a lake shouldn't tint the screen.
                    // Physics already samples this, so there's one
                    // definition of "under water" rather than two.
                    //
                    // **Except lying down**, where the head is not over the
                    // feet at all and `submersion` -- which is measured to
                    // a standing crown -- says "dry" for a bedroom the
                    // water is standing in over the pillow. The same rule
                    // the server bills the breath from
                    // (`body::sleeper_head_under_water`), so the tint and
                    // the drowning arrive together instead of the tint
                    // arriving alone. One function with the view's
                    // clearance off the lid above, which keeps the eye on
                    // the side this says.
                    let underwater = resting.head_under_water(player.position, player.submerged, |x, y, z| chunks.wet_block_at(x, y, z));

                    // Asked of the eye and not of the feet, because
                    // this is a fact about what the *view* runs into: a
                    // player standing in a pit with their head above
                    // the rim is looking across a meadow, and one whose
                    // head is under the rim is looking at earth.
                    let underground_fraction =
                        underground.advance(&chunks, camera.position.as_vec3(), dt);

                    let mut params = frame_params(
                        &settings,
                        &sky,
                        render_distance,
                        chunks.loaded_radius_blocks(),
                        // Always: the fog is not a setting any more (see
                        // `ClientSettings`, under "fog").
                        true,
                        render_origin,
                        Eye {
                            underwater,
                            // **Which water, from the camera and not from
                            // the feet.** A player standing waist-deep in
                            // a marsh is looking across it, and one who
                            // has ducked under is inside it; the murk is
                            // the second one's and the first sees none of
                            // it. The same eye `underground` is asked of,
                            // and for the same reason.
                            water: crate::engine::water::WaterTint::around_the_eye(
                                &worldgen,
                                |x, y, z| chunks.block_at(x, y, z),
                                camera.position.as_vec3(),
                            ),
                            overhead: if underwater {
                                crate::engine::water::WaterTint::over_the_eye(
                                    |x, y, z| chunks.block_at(x, y, z),
                                    camera.position.as_vec3(),
                                )
                            } else {
                                0.0
                            },
                            underground: underground_fraction,
                            smoke: {
                                smoke_shown += (smoke - smoke_shown) * (dt * 1.5).min(1.0);
                                smoke_shown
                            },
                            // The humidity under their feet and the
                            // hour, which is all a mist is made of. The
                            // same field the leaf tint and the rain read
                            // (`WorldGen::climate_at`), so a player
                            // standing where the ground is black peat
                            // gets the mist the ground says they should.
                            mist: primitive_shared::weather::dawn_mist(
                                worldgen
                                    .climate_at(
                                        player.position.x.floor() as i32,
                                        player.position.y.floor() as i32,
                                        player.position.z.floor() as i32,
                                    )
                                    .1,
                                sky.time_of_day,
                            ),
                            health_fraction: if max_health > 0.0 {
                                health / max_health
                            } else {
                                1.0
                            },
                            held: shown_in_hand(inventory.block_in(input.hotbar_slot)),
                        },
                    );
                    // The vignette as eased, not as the bar read this frame:
                    // a bar that ticks down and up is a drift, not a blink.
                    params.hurt = body.red.hurt;
                    // The curve of the horizon: the planet's own radius, or
                    // the stronger step's, or flat (`engine::curvature`).
                    params.curvature = settings.curvature.drop_per_square_block(worldgen.planet_size().map(|size| size.radius()));
                    // The stars as they stand at the player's latitude, for
                    // the same reason as the curve: only this caller knows
                    // the planet (`engine::stars`).
                    params.stars = sky.star_uniform(worldgen.latitude_degrees(player.position.z.floor() as i32));
                    // The water the Full step mirrors in: the lid the player
                    // is looking at (`engine::reflection::plane_for`). Only
                    // looked for at that step -- a few hundred block lookups
                    // nobody else needs.
                    if engine::opt::water_reflections().draws_the_mirror() {
                        params.water_plane =
                            engine::reflection::plane_for(|x, y, z| chunks.block_at(x, y, z), camera.position, camera.forward());
                    }
                    debug_stats.split(15);
                    // **The heat haze** (`engine::haze`): the hot ground
                    // under a high sun, and the fires the smoke rises from.
                    // Only this caller knows all of it -- the air the server
                    // reported, the ground's biome, the sky, and the hearths
                    // the particles keep.
                    if let Some(strength) = engine::opt::heat_haze() {
                        // The instrument: see `opt::heat_haze`.
                        params.heat_haze.ground = strength;
                    } else if settings.heat_haze {
                        use primitive_shared::worldgen::Biome;
                        let feet = player.position;
                        let hot_ground = match worldgen.biome_at(feet.x.floor() as i32, feet.z.floor() as i32) {
                            Biome::Desert => 1.0,
                            Biome::Savanna => 0.6,
                            Biome::Beach => 0.4,
                            _ => 0.0,
                        };
                        let sheltered = if body.shelter.indoors || underwater { 1.0 } else { underground_fraction };
                        params.heat_haze.ground = engine::haze::ground_heat(
                            body.shelter.air_c,
                            hot_ground,
                            sky.sun_intensity(),
                            sky.rain_arrived(),
                            sheltered,
                        );
                        let eye = camera.position;
                        for (x, y, z) in particles.hearth_cells() {
                            // **As hot as the fire is big** (`campfire::Flame::heat`):
                            // a handful of kindling shimmers a third as much as
                            // a fire stacked with logs. Whatever the particles
                            // keep that says no flame -- a pit, a log pile --
                            // is a steady fire's.
                            let block = chunks.block_at(x, y, z).unwrap_or(primitive_shared::types::BLOCK_AIR);
                            let flame = primitive_shared::campfire::flame_of(block)
                                .or_else(|| primitive_shared::wildfire::blaze_flame(block))
                                .unwrap_or(primitive_shared::campfire::Flame::Steady);
                            let base = engine::haze::plume_base((x, y, z));
                            let sight = engine::haze::plume_sight((x, y, z));
                            let strength = engine::haze::plume_strength((sight - eye).length() as f32) * flame.heat();
                            if strength > 0.01
                                && engine::haze::in_sight(eye, sight, |x, y, z| {
                                    chunks.block_at(x, y, z).is_some_and(primitive_shared::types::is_opaque)
                                })
                            {
                                params.heat_haze.add_plume(base, strength);
                            }
                        }
                    }
                    // **The sun in the eye** (`engine::sun_fx`): the glare, the
                    // ghosts and the shafts, and how much of the light the
                    // blocks between the eye and the sun leave. Only this
                    // caller has the chunks, the sky and the fog together.
                    debug_stats.split(16);
                    let sun_level = engine::opt::sun_effects(settings.sun_effects);
                    params.sun_fx = if sun_level == engine::sun_fx::SunEffects::Off {
                        engine::sun_fx::SunFx::default()
                    } else if engine::opt::sun_force() {
                        // The instrument: see `opt::sun_force`.
                        engine::sun_fx::SunFx::forced(camera.forward(), sun_level)
                    } else {
                        let eye = camera.position;
                        // As far as anything is drawn: past the fog's end the
                        // sky, sun and all, is what is there.
                        let reach = if params.fog_enabled { params.fog_end.min(params.view_distance) } else { params.view_distance };
                        let top = primitive_shared::types::CHUNK_SIZE_Y as i32;
                        // Through a cursor: seven rays of two hundred cells,
                        // each a dozen chunks long, are two thousand lookups
                        // of a few hundred chunks. See `BlockCursor`.
                        let cursor = chunks.cursor();
                        let seen = |toward: glam::Vec3| {
                            if engine::opt::sun_cursor() {
                                engine::sun_fx::seen_through(eye, toward, reach, top, |x, y, z| cursor.block_at(x, y, z))
                            } else {
                                engine::sun_fx::seen_through(eye, toward, reach, top, |x, y, z| chunks.block_at(x, y, z))
                            }
                        };
                        let sun_toward = -sky.sun_direction();
                        let moon_toward = -sky.moon_direction();
                        let sun_up = sky.sun_elevation() > -0.03;
                        let sun_seen = sun_sight.follow(if sun_up { seen(sun_toward) } else { 0.0 }, dt);
                        // The moon uses the sky's depth mask. A ray through the
                        // cell cannot tell a solid leaf texel from a gap in it.
                        let moon_seen = 1.0;
                        let conditions = engine::sun_fx::Conditions {
                            sun_toward,
                            sun_elevation: sky.sun_elevation(),
                            moon_toward,
                            moonlight: sky.moonlight(),
                            overcast: sky.overcast(),
                            rain: sky.rain_arrived(),
                            air_clear: if params.fog_enabled { params.fog_end / params.view_distance.max(1.0) } else { 1.0 },
                            underground: underground_fraction,
                            underwater,
                        };
                        engine::sun_fx::effects(sun_level, &conditions, sun_seen, moon_seen)
                    };
                    debug_stats.split(17);
                    let loading = if world_ready {
                        None
                    } else {
                        Some(area_loaded as f32 / area_needed.max(1) as f32)
                    };

                    // The page of figures behind F3, the window title and
                    // the fire within working range -- none of them every
                    // frame. See `frame::readout`.
                    let (info, heat) = frame::readout::gather(
                        now,
                        &settings,
                        debug_panel_allowed,
                        &window,
                        &graphics,
                        &player,
                        &chunks,
                        &light,
                        &mesher,
                        &dirty,
                        &urgent,
                        &arrivals,
                        &remote_players,
                        &entities,
                        &sky,
                        &worldgen,
                        weather,
                        world_seed,
                        nourishment,
                        &particles,
                        &audio,
                        &inventory,
                        &input,
                        &chunk_lod,
                        underwater,
                        health,
                        max_health,
                        &mining,
                        &mut inventory_screen,
                        &mut debug_stats,
                        &mut last_title_update,
                        &mut menu_title_set,
                        &mut counted_bytes,
                        &mut last_heat,
                        &mut heat_was_open,
                    );
                    debug_stats.split(18);
                    // The bench clock starts on the first frame with a
                    // world in front of it, not at launch: loading one
                    // takes seconds and none of them are frame time. Here
                    // rather than in the readout because ending the run
                    // is the event loop's, not a readout's. See
                    // `bench_seconds`.
                    //
                    // **Every world frame, not only the ones with a
                    // readout.** It asked `info.is_some()`, which was every
                    // frame of a bench while the readout was built every
                    // frame the stats were on; built only for its readers now
                    // (`readout::gather`), a clock gated on it would start and
                    // stop up to a quarter of a second late.
                    {
                        if let Some(seconds) = bench_seconds {
                            let started = *bench_started.get_or_insert_with(Instant::now);
                            // **`PRIMITIVE_MSAA_SWEEP=<seconds>` steps
                            // the sample count while the world is up.**
                            //
                            // The anti-aliasing row rebuilds the colour
                            // target, the depth buffer and every
                            // pipeline in the main pass on the frame it
                            // is pressed, and a pipeline built for the
                            // wrong count is a validation error that
                            // takes the game down. That is a thing no
                            // unit test can reach -- it needs a real
                            // device and a real swapchain -- and a thing
                            // no script can reach either, because the
                            // row is a menu tap. So the row's own code
                            // is reachable from the environment, for the
                            // reason every other `PRIMITIVE_` variable
                            // exists: what cannot be asked for without a
                            // person is not checked.
                            //
                            // It walks 1, 2, 4, 8 and round again (or
                            // `PRIMITIVE_MSAA_SWEEP_STOPS`), one
                            // step every `<seconds>`, printing the
                            // `msaa:` line each time. A run that ends
                            // with `bench: done` rather than a panic is
                            // the live rebuild working on this machine.
                            if let Some(step) = msaa_sweep {
                                let want = sweep_stops[(started.elapsed().as_secs_f32()
                                    / step)
                                    as usize
                                    % sweep_stops.len()];
                                graphics.set_msaa(want);
                            }
                            if started.elapsed().as_secs_f32() >= seconds {
                                println!("bench: done");
                                elwt.exit();
                            }
                        }
                    }

                    // **Where the frame is drawn from.**
                    //
                    // Everything that reaches the GPU is measured from
                    // this point, so that no coordinate on the card is
                    // ever a seven-digit number -- see
                    // `engine::mesh::Vertex::instance_layout` for what
                    // that was costing. It follows the player in whole
                    // blocks and only when they have gone far enough,
                    // because the geometry built against it has to stay
                    // valid between rebuilds.
                    let wanted_origin = render_origin_for(camera.position, render_origin);
                    let origin_moved = wanted_origin != render_origin;
                    render_origin = wanted_origin;
                    // **The frame is drawn from the origin its meshes
                    // are about to be built against.** `params` was
                    // filled in above, before this moved, and every
                    // dynamic mesh below is rebuilt from the new origin
                    // on the frame it moves -- so for that one frame the
                    // animals, the items, the other players and every
                    // particle were drawn through the old origin's
                    // matrix, sixty-four blocks or more from where they
                    // are.
                    params.render_origin = render_origin;

                    // The clock the *moving* geometry below rebuilds on,
                    // and the pace the interface falls back to while
                    // something on it is animating. A frame the origin
                    // moved in is always a rebuild: the geometry that
                    // exists was measured from somewhere else, and
                    // drawing it unchanged would put every entity a
                    // hundred blocks from where it is.
                    // ...and a frame a chest lid changed hands between the
                    // chunk mesh and this geometry, which has to draw its
                    // half on the frame the mesh stops drawing its own. See
                    // `ChunkManager::note_meshed_lids`.
                    let rebuild_due = dynamic_rebuild_due(
                        origin_moved,
                        // ...or a horse: the eye is on its saddle
                        // (`Horseback::rider_feet`), so a horse drawn on
                        // the clock is a horse a frame behind the eye.
                        view_is_carried(riding.is_aboard(), entities.horseback.is_some()),
                        last_rebuild,
                        now,
                    ) | chunks.take_lid_handover()
                        // ...and every frame a felled tree is in the air, and
                        // the one its picture hands over to the mesh on
                        // (`tree_fall`): a trunk drawn at the rebuild clock's
                        // thirty a second tips in steps, and a picture let go
                        // on a frame that was not rebuilt stays a frame too
                        // long over the logs that replaced it.
                        | entities.falls.step(now, |pos| chunks.mesh_on_screen(pos))
                        // ...and every frame a pestle is moving: a stroke
                        // drawn at the clock's thirty a second goes round the
                        // bowl in jerks (`logic::mortar`).
                        | chunks.mortars.moving()
                        // ...and every frame a roast is coming round on its
                        // spit (`logic::spit`).
                        | chunks.spits.moving(|(x, y, z)| {
                            chunks.block_at(x, y, z).filter(|&b| primitive_shared::spit::piece(b).is_some()).map(primitive_shared::spit::facing)
                        });
                    // How long the moving geometry has stood as it is. What a
                    // chest's lid swings by on the frame it is rebuilt: it is
                    // drawn on this clock, so it moves on this clock, and the
                    // swing takes the same third of a second whether the
                    // clock ticks thirty times a second or the origin moved.
                    let since_rebuild = last_rebuild.map_or(0.0, |last| now.duration_since(last).as_secs_f32());
                    if rebuild_due {
                        last_rebuild = Some(now);
                    }

                    // --- UI ---
                    //
                    // Laid out only when something on it changed, and it
                    // says whether it did -- which is what tells the
                    // renderer to re-upload. See `frame::interface`.
                    debug_stats.split(19);
                    journal.set_detailed_numbers(settings.detailed_numbers);
                    // Every frame, as the numbers are: a switch in the menu
                    // reaches every figure on the next one.
                    crate::logic::player_model::set_censor_nudity(settings.censor_nudity);
                    // The map's walk, a point every few blocks while a map
                    // is carried, and its tiles: drawn under a ration of
                    // the frame and on the card before the interface that
                    // places them is laid out (`ui::map_sketch`).
                    if journal.carries_map() {
                        let feet = player.position.as_vec3();
                        journal.explored.walked_to(feet.x.floor() as i32, feet.z.floor() as i32);
                    }
                    journal.set_pixels_per_unit(graphics.size.height as f32 / 2.0);
                    // Every frame, before the journal is laid out or a
                    // finger reaches it: its physical size on a phone,
                    // one on a desktop (`Journal::set_growth`).
                    journal.set_growth(ui::journal::growth_for(ui::widgets::Layout::for_screen(graphics.aspect(), graphics.ui_scale())));
                    journal.prepare_map(player_mark(player.position.as_vec3(), camera.yaw), graphics.aspect(), MAP_TILE_BUDGET);
                    let tiles = journal.take_map_uploads();
                    if !tiles.is_empty() {
                        graphics.upload_map_tiles(&tiles);
                    }
                    // «E — поднять» under the crosshair, while it is on a
                    // thing a hand can take and the hands are free to.
                    let pick_up_hint = frame::interact::pick_up_hint(
                        world_ready && !paused && !death.is_open() && body.downed.is_none(),
                        &camera,
                        &chunks,
                        &entities,
                        &settings.keybinds,
                        settings.language,
                        touch_controls,
                    );
                    let ui_rebuilt = frame::interface::build(
                        now,
                        &settings,
                        &worlds,
                        &graphics,
                        rebuild_due,
                        loading,
                        paused,
                        hud_hidden,
                        touch_controls,
                        debug_panel_allowed,
                        health,
                        max_health,
                        recent_health,
                        breath,
                        nourishment,
                        heat,
                        weather,
                        trimming,
                        &face_layers,
                        info.as_ref(),
                        &notice,
                        &player,
                        &camera,
                        &light,
                        &sky,
                        &inventory,
                        &equipment,
                        body,
                        &input,
                        &entities,
                        &remote_players.whistles,
                        &riding,
                        &stamina,
                        &sleep,
                        &rod_hold,
                        arms.draw_power(),
                        arms.throw_charge(),
                        fishing_float,
                        pick_up_hint.as_deref(),
                        &touch,
                        &journal,
                        &chat,
                        &console,
                        &death,
                        &chest_screen,
                        &station_screen,
                        &inventory_screen,
                        &mut menu,
                        &debug_stats,
                        &mut hud_attention,
                        &mut ui_key,
                        &mut ui_vertices,
                    );
                    debug_stats.split(20);

                    // The moving geometry, on the rebuild clock, and the
                    // lamp volume that lights it. See `frame::scene`.
                    frame::scene::build(
                        rebuild_due,
                        since_rebuild,
                        render_origin,
                        world_ready,
                        loading,
                        &face_layers,
                        &light,
                        &camera,
                        &sky,
                        &inventory,
                        &input,
                        &entities,
                        &remote_players,
                        // Not for a camera that is not the player's: the
                        // loading bar, a death, a placed eye
                        // (`PRIMITIVE_EYE`) whose photographs are of the
                        // world and not of whoever stood under it.
                        (logic::own_body::wanted(settings.first_person_body)
                            && world_ready
                            && loading.is_none()
                            && !death.is_open()
                            && forced_eye.is_none())
                        .then_some(&own_body),
                        &particles,
                        &critters,
                        &breeze,
                        &mining,
                        &hand,
                        &death,
                        &inventory_screen,
                        &chest_screen,
                        &station_screen,
                        &journal,
                        console.state.chunk_borders,
                        &mut chunks,
                        &mut graphics,
                        &mut urgent,
                        &mut dirty_set,
                        &mut chunk_versions,
                        &mut dynamic,
                    );
                    debug_stats.split(21);

                    // Everything above was this frame's own work; what
                    // follows is the renderer's. See
                    // `DebugStats::record_phases`.
                    let simulation = now.elapsed();
                    graphics.render(
                        frame,
                        &camera,
                        &params,
                        &Scene {
                            actor_mesh: Some(&dynamic.actor_mesh),
                            outline_mesh: Some(&dynamic.outline_mesh),
                            figure_shadow_mesh: Some(&dynamic.figure_shadow_mesh),
                            figures_moved: dynamic.figures_moved,
                            own_figure_moved: dynamic.own_figure_moved,
                            own_figure_shift: dynamic.own_figure_shift,
                            own_figure_casts: dynamic.own_figure_casts,
                            entities_moved: dynamic.entities_moved,
                            mover_boxes: Some(&dynamic.mover_boxes),
                            own_figure_boxes: Some(&dynamic.own_figure_boxes),
                            entity_mesh: Some(&dynamic.entity_mesh),
                            item_mesh: Some(&dynamic.item_mesh),
                            break_mesh: Some(&dynamic.break_mesh),
                            track_mesh: Some(&dynamic.track_mesh),
                            particle_mesh: Some(&dynamic.particle_mesh),
                            particles_behind_water: dynamic.particles_behind_water,
                            hand_mesh: Some(&dynamic.hand_mesh),
                            arms_mesh: Some(&dynamic.arms_mesh),
                            own_held_mesh: Some(&dynamic.own_held_mesh),
                            own_item_mesh: Some(&dynamic.own_item_mesh),
                            own_trunk_mesh: Some(&dynamic.own_trunk_mesh),
                            loading,
                            hotbar: &ui_vertices,
                            ui_changed: ui_rebuilt,
                        },
                    );
                    debug_stats.record_phases(
                        simulation,
                        graphics.encode_time_last_frame,
                        graphics.acquire_time_last_frame,
                        graphics.present_time_last_frame,
                        graphics.gpu_time_last_frame(),
                        graphics.gpu_stage_ms_last_frame(),
                    );
                }

            // FIX: nothing was listening for this, and the game has
            // always claimed it was. `InputState::release_all` says in
            // its own doc comment that it is called when the player
            // "alt-tabs away" -- and it was called when the *cursor*
            // was released, which is not the same event and does not
            // happen when a window loses focus. So a player who
            // alt-tabbed mid-stride came back with the walk key still
            // held: key-up is delivered to whichever window has focus,
            // and that was no longer this one. The player returned to
            // find themselves running into a wall, and the only way out
            // was to press and release the key again.
            platform::Event::Focused(false) => {
                chat.selecting = false;
                console.selecting = false;
                // Releasing Ctrl or the mouse in another window sends no
                // key-up here. The next letter must not run a shortcut.
                held_ctrl = false;
                held_shift = false;
                menu.release_control();
                input.release_all();
                touch.release_all();
                pointer.release();
                // ...and the map, for the same reason: a button let go
                // over another window is a release this one never hears,
                // and the map would come back stuck to a free mouse.
                journal.release();
            }

            // **Ask again for whatever the interface already wanted.**
            //
            // The keyboard is requested on an edge -- when the answer to
            // "is something taking text" changes -- which is right,
            // because asking every frame is asking sixty times a second
            // for a thing that has not moved. What it misses is that the
            // edge can fall at a moment when the request cannot be
            // granted: Android refuses to raise a keyboard for a window
            // that does not have focus, and this game opens straight
            // onto whichever screen it was last on, text field and all.
            // So the one request went out on the first frame, before the
            // activity had focus, and was dropped without a word -- and
            // nothing asked again, because as far as the edge was
            // concerned the keyboard was already up.
            //
            // Forgetting what the platform is holding rather than
            // calling directly: the next `AboutToWait` re-reads what the
            // interface actually wants, which is one place deciding it
            // rather than two.
            platform::Event::Focused(true) => {
                ime.forget();
            }

            // The activity is going away and the surface with it.
            //
            // Two things to do. The fingers are forgotten for the same
            // reason focus loss forgets them, and more urgently: on a
            // phone there is no key to press again to clear a stuck
            // one. And the renderer is told it has nothing to draw
            // into -- Android destroys the native window here, and
            // every frame attempted against a dead surface is an error
            // logged sixty times a second for as long as the player is
            // reading their messages.
            platform::Event::Suspended => {
                // **The world goes to disk here, and this is the only
                // warning there will be.**
                //
                // `Suspended` is the last thing Android delivers before
                // the activity is destroyed, before a low-memory kill,
                // and before the watchdog kills a process that stopped
                // answering -- and not one of those three ever delivers
                // anything afterwards. A world saved only on the way out
                // of the pause menu is a world lost every time the
                // player takes a call, and that is what was happening:
                // the saves directory on a phone that had been played in
                // held a world with no edits in it at all.
                //
                // Synchronously, on this thread, and never spawned onto
                // the runtime: the process can stop existing the moment
                // `onStop` returns, and a save that was still being
                // waited on somewhere else is a save that did not
                // happen.
                //
                // The server is *not* taken or stopped -- checking a
                // message must not end the session. `/save` is the same
                // command the console runs and reaches
                // `save_everything`: profiles, world, chests, fires and
                // racks.
                if let Some(server) = local_server.as_ref() {
                    for line in server.console_command("/save") {
                        println!("{line}");
                    }
                }
                // ...and the map of it, for the same reason: this is the
                // last word Android gives, and a walk that was never
                // written down is a walk the map forgets.
                journal.save_map();
                // ...and then held still until the player is back. Not
                // left ticking in the background: the loop stops here
                // (`winit_backend::run_inner` blocks without a surface),
                // so nothing answers the server's keepalives or drains
                // what it sends, and a world that went on would time its
                // only player out -- which is what "internal server error
                // on minimising" was. See `Server::set_paused`; the frame
                // that draws again lets it go.
                if let Some(server) = local_server.as_ref() {
                    server.set_paused(true);
                }
                // No hands frame runs in a suspended activity. Don't let
                // time spent in the pocket finish a cut on the first frame back.
                cut = None;
                input.release_all();
                touch.release_all();
                pointer.release();
                // ...and the speaker, which nothing else stops. The
                // frame loop blocks here and the audio callback does
                // not: Android goes on asking the mixer for buffers
                // while the game is off the screen, and the mixer goes
                // on answering with the music that was playing. See
                // `Audio::set_suspended`.
                audio.set_suspended(true);
                graphics.surface_lost();
            }

            // ...and a *new* window on the way back, not the old one.
            //
            // This is the half that is easy to miss, because on a
            // desktop it never happens: the surface is as long-lived as
            // the process. On Android an activity that has been away
            // comes back with a different native window, so the old
            // surface names something that no longer exists -- and a
            // game that only handled `Suspended` would resume to a
            // black screen it could never recover from.
            //
            // Only the surface is rebuilt. The device, the pipelines
            // and every chunk mesh already on the card are untouched,
            // so glancing at a notification costs a frame rather than a
            // reload of the world.
            platform::Event::Resumed => {
                audio.set_suspended(false);
                if let Err(e) = graphics.recreate_surface(window.raw(), window.size()) {
                    crash::report_fatal("the display could not be reattached", &e);
                    quit!();
                }
                camera.aspect = graphics.aspect();
            }

            platform::Event::MouseMotion { dx, dy } => {
                if input.mouse_grabbed {
                    input.accumulate_mouse(dx, dy);
                }
            }

            platform::Event::AboutToWait => {
                // The scripted run of the text path, if one was asked
                // for. Before the keyboard sync below rather than after,
                // because each step is meant to be picked up by the
                // sync on the frame it happens. See `ime_probe`.
                if let Some(probe) = ime_probe.as_ref() {
                    let elapsed = ime_probe_started.elapsed();
                    match ime_probe_step {
                        // Nothing until there is a menu to open a form
                        // on. The game comes up on whichever screen it
                        // was last on, and that can be a world.
                        0 if elapsed >= Duration::from_secs(3) => {
                            if net.is_some() && !paused {
                                println!(
                                    "[ime-probe] waiting: the game is in a world, not the menu"
                                );
                            } else {
                                println!("[ime-probe] opening the new-world form");
                                menu.apply(Action::NewWorld);
                                ime_probe_step = 1;
                            }
                        }
                        // The name, all but its last character, so that
                        // the editor and the mirror are agreed on
                        // something before the interesting frame.
                        1 if elapsed >= Duration::from_secs(5) => {
                            let mut stem: String = probe.name.chars().collect();
                            if probe.seed.is_some() {
                                stem.pop();
                            }
                            println!("[ime-probe] committing {stem:?} as an input method would");
                            window.set_ime_text(&stem);
                            ime_probe_step = 2;
                        }
                        // **The frame the seed bug lived on**, and it
                        // has to be one frame. The input method's copy
                        // is polled rather than delivered, so a
                        // character committed between two frames arrives
                        // on the *same* frame as the tap that moved the
                        // focus -- and the mirror, which had no idea
                        // whose text it was holding, read it as
                        // something typed into the box just tapped.
                        // Committing and focusing separately would let
                        // the game off exactly the hook this is for.
                        2 if elapsed >= Duration::from_secs(7) => {
                            if probe.seed.is_some() {
                                println!(
                                    "[ime-probe] committing {:?} and tapping the seed box                                      on the same frame",
                                    probe.name,
                                );
                                window.set_ime_text(&probe.name);
                                // **The three things a press on that box
                                // does, in the order the mouse arm does
                                // them**, because the one thing this
                                // hook cannot do is produce a finger:
                                // the editor is read before the focus
                                // moves, the menu takes the action, and
                                // the frame loop answers it. Skipping
                                // the first would let the probe pass
                                // against a game that still loses the
                                // last letter of the name; skipping the
                                // third would let it pass against one
                                // that never asks for a keyboard.
                                reconcile_the_editor(
                                    &mut ime, &window, &mut menu, &mut chat, traced,
                                );
                                let tap = Action::Focus(menu::Field::Seed);
                                menu.apply(tap.clone());
                                handle_action! { tap }
                            }
                            ime_probe_step = 3;
                        }
                        3 if elapsed >= Duration::from_secs(9) => {
                            if let Some(seed) = probe.seed.as_deref() {
                                println!("[ime-probe] committing {seed:?} into the seed box");
                                window.set_ime_text(seed);
                            }
                            ime_probe_step = 4;
                        }
                        4 if elapsed >= Duration::from_secs(11) => {
                            // Both fields, always, because the failure
                            // this catches moves text from one to the
                            // other: a name that lost its last
                            // character is the same bug as a seed that
                            // gained one.
                            println!(
                                "[ime-probe] the name holds {:?} and the seed {:?}",
                                menu.name_input.text(),
                                menu.seed_input.text(),
                            );
                            handle_action! { Action::CreateWorld }
                            ime_probe_step = 5;
                        }
                        // **...and landed, the way Escape on the orbit
                        // does.** A new world on a planet's scale opens on
                        // the orbit ("where to land"), not in the world,
                        // and the probe used to stop there: the run sat on
                        // a turning globe until its bench ran out, and a
                        // check of the first minutes in a new world could
                        // not get into one. The world's own search picks
                        // the place, which is what a player who does not
                        // care where they land is given.
                        5 if elapsed >= Duration::from_secs(13) => {
                            let world = menu.orbit.as_ref().map(|orbit| orbit.world);
                            if let (true, Some(world)) = (menu.screen == Screen::Orbit, world) {
                                println!("[ime-probe] landing anywhere from the orbit");
                                let land = Action::LandAnywhere(world);
                                menu.apply(land.clone());
                                handle_action! { land }
                            }
                            ime_probe_step = 6;
                        }
                        _ => {}
                    }
                }
                // Whether the platform's own editor holds the focused
                // field, told to the menu once a frame: it decides
                // whether a tap in a field may move the caret. See
                // `Menu::place_caret_under_cursor`.
                menu.set_ime_owns_text(menu.accepts_text() && window.ime_owns_text());
                // Two copies of one text field, reconciled once a
                // frame. All of the thinking is in `ui::ime`; what is
                // left here is asking the platform and doing what it
                // is told, which is the only part that needs a window.
                reconcile_the_editor(&mut ime, &window, &mut menu, &mut chat, traced);
                if net.is_some() {
                    hold_the_world(local_server.as_ref(), last_world_frame.elapsed());
                }
                window.request_redraw()
            }

            _ => {}
        }
    })?;

    Ok(())
}

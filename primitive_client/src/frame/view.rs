//! What a frame works out from the state before it draws: the eye and
//! what it is looking through, the hand shown, the frame's parameters,
//! where the render origin sits, and the clocks that decide what is
//! rebuilt this frame and what is not.
//!
//! `UiKey` is the interface's half of that: everything the interface
//! draws, fingerprinted, so it is rebuilt when one of those changed and
//! not on a timer. A field the interface draws and the key leaves out
//! is a number that goes stale on the screen.

use crate::*;

#[derive(PartialEq, Default)]
pub(crate) struct UiKey {
    /// Numbers or words on the body's readings (`ui::words`): the HUD's
    /// health well and the pack's pages are drawn differently for each.
    pub(crate) detailed_numbers: bool,
    /// Which of the two frame paths built it: the menus outside a
    /// session, or the world's overlay. Comparing across the boundary
    /// must always fail, whatever the other fields happen to hold.
    pub(crate) in_game: bool,
    /// `f32::to_bits` of the window's aspect, which anchors chat, the
    /// debug panel and the menu wallpaper to the window's edges.
    pub(crate) aspect: u32,
    /// Behind the loading screen there is no interface at all.
    pub(crate) loading: bool,
    pub(crate) hotbar_slot: usize,
    /// Fingerprint of the whole pack: the hotbar icons, the stack
    /// counts and the inventory screen all draw from it.
    pub(crate) inventory: u64,
    pub(crate) health: u32,
    pub(crate) max_health: u32,
    /// The ghost strip on the health bar. It drains a little every
    /// frame after a hit, so for those moments its bits change -- and
    /// that is correct, because the bar genuinely looks different.
    pub(crate) recent_health: u32,
    pub(crate) stamina: u32,
    pub(crate) exhausted: bool,
    pub(crate) breath: u32,
    /// How full the player is. Its own bar, so its own bits.
    pub(crate) nourishment: u32,
    /// What is burning within working range, which decides which
    /// recipes the crafting column offers -- so the screen genuinely
    /// looks different on either side of it. A campfire and a kiln open
    /// different halves of the table, so it is the pair rather than a
    /// yes or no.
    pub(crate) heat: primitive_shared::crafting::Heat,
    /// The server's last refusal: a fingerprint of the text, and
    /// whether it is still fully opaque. The fade itself stays out --
    /// while it runs, the notice reports as animating instead.
    pub(crate) notice: Option<(u64, bool)>,
    pub(crate) chat: u64,
    /// The developer console: shut, or a fingerprint of its page, its line
    /// and its caret's blink (`Console::ui_key`).
    pub(crate) console: u64,
    pub(crate) inventory_screen: u64,
    /// Fingerprint of every wound: the figure in the pack is coloured by
    /// them and the marks beside the health bar come and go with them, so
    /// a bandage that goes on or a cut that fades is a changed screen.
    pub(crate) wounds: u64,
    /// The water, the tiredness, the warmth and the load, as the HUD's
    /// rows write them. **They were missing**, and while the rows were
    /// strips that cost only a length nobody measured against the last
    /// frame; a row writes its reading as a number now, and a number
    /// that waited for a stride of stamina to be redrawn was a reading
    /// that said 48 while the jug went down to 30. `f32::to_bits` each.
    pub(crate) readings: [u32; 4],
    pub(crate) chest_screen: u64,
    /// The anvil's and the wheel's screen: open or not, what is under the
    /// pointer, the blows struck and the last verdict. **It was missing**, so
    /// the screen was drawn only when something else on this key happened to
    /// change -- it opened a frame or a minute late, its buttons did not light
    /// under the pointer, the verdict never appeared and the marker stood
    /// still for the whole run ("меню мини игр сломано полностью"). The
    /// marker itself moves with no event behind it and is rebuilt every frame
    /// a run is up (`StationScreen::is_running`); see `ui_rebuilt`.
    pub(crate) station_screen: u64,
    pub(crate) death: u64,
    /// The dark a sleeper's screen goes. Changes every frame it is falling
    /// or lifting, and not at all otherwise -- see `Sleep::ui_key`.
    pub(crate) sleep: Option<(u8, bool, bool)>,
    /// The journal, open or shut. See `Journal::ui_key` for what moves it.
    pub(crate) journal: u64,
    /// Only presence. The panel's numbers change every frame it is on
    /// screen, so while it is up the interface reports as animating
    /// rather than hashing a page of figures to learn what it already
    /// knows.
    pub(crate) debug_panel: bool,
    /// The heads-up display hidden with its key (`Action::ToggleHud`).
    pub(crate) hud_hidden: bool,
    /// The thumb controls on a phone, as drawn: which are out, which are
    /// held, where the walking thumb is (`Touch::ui_key`). **It was
    /// missing**, so the wheel opened under the finger and stayed drawn
    /// shut until something else on this key moved -- a jump, as it
    /// happened. Zero on a desktop, where none of it is drawn.
    pub(crate) touch: u64,
    /// `Some` whenever a menu is on screen -- the pause screen in a
    /// session, every screen outside one.
    pub(crate) menu: Option<u64>,
    /// The interface language. The in-game screens draw their words in
    /// it, and it can change under them: settings are reachable from
    /// the pause menu while the inventory or the chest sits behind it.
    pub(crate) language: ui::lang::Language,
    /// Which version of the style sheet drew it: a sheet saved while the
    /// game runs restyles what is on screen. See `ui::style::poll`.
    pub(crate) style: u64,
    /// The sky's reading of north, once it is on screen, and whether it has
    /// finished coming in. See `hud::Attention::sky_hint`.
    pub(crate) sky_hint: Option<(logic::bearing::Reading, bool)>,
    /// The gauge at the crosshair: a rod, a bow or a throw wound back, or a
    /// fish on the line, at this frame's fill. **It was missing**, so a throw
    /// held on the drop key -- which holds the breath and so moves nothing
    /// else here -- was never drawn at full breath, and appeared at a stale
    /// fill whenever something else happened to move the key ("полоска силы
    /// при замахе лагает и не всегда появляется"). Its exact fill and not a
    /// step of it, so the bar is laid out again on every frame it moves and
    /// on none once it is full. See `hud::LineGauge`.
    pub(crate) line_gauge: hud::LineGauge,
    /// The line under the crosshair on a thing a hand can take, by its
    /// words: it comes and goes with the look, and a look moves nothing
    /// else on this key. See `hud::pick_up_hint`.
    pub(crate) pick_up_hint: Option<u64>,
    /// The whistles' marks at the edge of the view (`ui::whistle`), by
    /// where they point and how faded.
    pub(crate) whistles: u64,
}

impl UiKey {
    /// The key for the out-of-session path, where the menu is the whole
    /// of the interface.
    pub(crate) fn menu_only(menu: u64, aspect: f32) -> Self {
        Self {
            in_game: false,
            aspect: aspect.to_bits(),
            menu: Some(menu),
            ..Self::default()
        }
    }
}

/// Fingerprint of what the player is carrying, for [`UiKey`].
///
/// The type lives in `primitive_shared` and does not hash itself, so
/// the reduction happens here: forty small slots, a few dozen
/// nanoseconds, cheap enough to take every frame.
pub(crate) fn inventory_fingerprint(inventory: &Inventory) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for slot in inventory.slots() {
        slot.map(|stack| (stack.block, stack.count)).hash(&mut h);
    }
    h.finish()
}

/// ...and of every wound, on the same terms: the type is shared and does
/// not hash itself. The severities by their bits, because the server only
/// sends a new set when one has moved far enough to see
/// (`Injuries::worth_reporting`), so every change that arrives is one worth
/// redrawing for.
pub(crate) fn wounds_fingerprint(injuries: &primitive_shared::injury::Injuries) -> u64 {
    use primitive_shared::injury::{Kind, Part};
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for part in Part::ALL {
        for kind in Kind::ALL {
            let wound = injuries.wound(part, kind);
            (wound.severity.to_bits(), wound.dressed).hash(&mut h);
        }
    }
    h.finish()
}

/// Fingerprint of a piece of text, for [`UiKey`].
pub(crate) fn text_fingerprint(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

/// Everything the shaders need for this frame, derived from the
/// server-synced sky plus local render settings.
#[allow(clippy::too_many_arguments)]
/// The handful of facts about where the eye *is* that a frame's
/// parameters depend on.
///
/// Together rather than as four more arguments, and the reason is
/// arithmetic: `frame_params` began at six arguments and grew to ten as
/// the water, the caves, the hurt flash and the torch each turned out
/// to change how a frame is lit. Ten positional arguments, four of them
/// `bool` and `f32`, is a call nobody can read and two can be swapped
/// in without the compiler noticing.
///
/// These four and not the others because they are the ones that answer
/// one question -- what is the player standing in, and what are they
/// carrying. The settings, the sky and the render distance are facts
/// about the *world*, and putting them in the same bag would be tidying
/// rather than grouping.
pub(crate) struct Eye {
    pub(crate) underwater: bool,
    /// **Which water**, where `underwater` is true.
    ///
    /// The murk a swimmer sees is that water's own colour now
    /// (`water::WaterTint::murk`) rather than one teal for the world, and
    /// the fog is where it is decided -- so the eye has to arrive carrying
    /// it. Always filled in, even out of the water, because the thing that
    /// reads it is a `then_some` and a colour nobody looks at costs two
    /// noise samples a frame.
    pub(crate) water: crate::engine::water::WaterTint,
    /// Cells of water over the eye, for how dark the murk is down there
    /// (`Fog::go_deeper`). Nought out of the water.
    pub(crate) overhead: f32,
    /// How much of the sky is shut out where the eye is, 0..1, already
    /// settled over time by `fog::Underground`.
    pub(crate) underground: f32,
    /// How thick the smoke of a closed room is where the eye is, 0..1,
    /// already eased. See `Fog::fill_with_smoke`.
    pub(crate) smoke: f32,
    /// How thick the dawn mist on this ground is, 0..1
    /// (`weather::dawn_mist`).
    ///
    /// **A place rather than a sky**: it wants sodden ground and the
    /// hour the ground is colder than the air, so it is worked out from
    /// the humidity under the player's feet and the clock, and it owes
    /// nothing to what the weather is doing. A bog at first light is the
    /// one country in the game that is *harder to cross* than it looks,
    /// and this is the whole of how a player is told.
    pub(crate) mist: f32,
    pub(crate) health_fraction: f32,
    /// What is in the player's hand, so a lit torch can light the world
    /// around them. See `FrameParams::carried_light`.
    pub(crate) held: Option<primitive_shared::types::BlockId>,
}

/// What the camera is to be shown in the hand, which is normally just
/// what the player is holding.
///
/// **`PRIMITIVE_HOLD=<block>` overrides it, and only for the drawing.**
/// A hook rather than a convenience, on the rule CLAUDE.md states: what
/// cannot be reached from the environment cannot be checked unattended.
/// A held item is a grip, a scale, a flame quad and -- for a lit torch
/// -- the light it throws on the ground, and photographing any of that
/// meant `/give`, which is operator-only, in a singleplayer world that
/// has no operator.
///
/// It changes *what is drawn* and nothing else: the inventory belongs
/// to the server and is not touched, so this cannot desync anything or
/// put an item in a save. What the player is really holding is what
/// they mine with a moment later.
///
/// **Both the model and the light go through here**, because the first
/// draft fed only the model and the photograph came back with a torch
/// burning in the hand and a meadow as dark as it was without one --
/// which looks exactly like a broken shader and was a broken hook.
///
/// Read once. The variable cannot change while the game runs, and this
/// is asked twice a frame.
pub(crate) fn shown_in_hand(
    held: Option<primitive_shared::types::BlockId>,
) -> Option<primitive_shared::types::BlockId> {
    static OVERRIDE: std::sync::OnceLock<Option<primitive_shared::types::BlockId>> =
        std::sync::OnceLock::new();
    OVERRIDE
        .get_or_init(|| {
            let name = std::env::var("PRIMITIVE_HOLD").ok()?;
            let name = name.trim().to_string();
            if name.is_empty() {
                return None;
            }
            let found = primitive_shared::types::ALL_BLOCK_IDS
                .iter()
                .find(|(_, known)| *known == name)
                .map(|&(id, _)| id);
            if found.is_none() {
                println!("[hold] no block called {name:?}");
            }
            found
        })
        .or(held)
}

/// Which phase of a blow the hand is to be held at, for a photograph.
///
/// **`PRIMITIVE_SWING=<0..1>`.** A blow is under a third of a second
/// long and starts when the player clicks, so `PRIMITIVE_SHOT` -- which
/// photographs a frame at a chosen second -- can only ever catch a hand
/// at rest. Every pose *inside* a blow, which is where an animation is
/// right or wrong, was reachable only with a finger on a mouse button.
///
/// A phase and not a flag, because the frame rate is the enemy here: at
/// a thousand frames a second a sweep of sixteen shots covers a
/// sixtieth of one blow, so "keep swinging and photograph every frame"
/// photographs the same pose sixteen times. `PRIMITIVE_SWING=0.42` is
/// the moment a thrust lands, every time, on any machine.
///
/// It moves the *arm* and nothing else: no block is broken, nothing is
/// sent to the server, and the ray under the crosshair is the untouched
/// camera's -- the hand's geometry lives in a space of its own and
/// touches nothing the ray is built from. See
/// `camera::tests::the_bob_moves_the_picture_and_never_the_ray_the_crosshair_casts`,
/// which is the same property for the other thing that moves the view.
pub(crate) fn photographed_swing() -> Option<f32> {
    static PHASE: std::sync::OnceLock<Option<f32>> = std::sync::OnceLock::new();
    *PHASE.get_or_init(|| {
        let raw = std::env::var("PRIMITIVE_SWING").ok()?;
        let phase: f32 = raw.trim().parse().ok()?;
        if !phase.is_finite() || !(0.0..=1.0).contains(&phase) {
            println!("[swing] PRIMITIVE_SWING wants a phase of a blow, 0 to 1");
            return None;
        }
        Some(phase)
    })
}

/// Is the player to bleed on a timer for a photograph?
///
/// **`PRIMITIVE_BLEED=1`.** Blood, and the marks it leaves on the
/// ground, happen when something takes damage -- and taking damage on
/// purpose means finding a wolf, letting it bite, and holding still
/// while it does. That is a hand-run experiment nobody can repeat,
/// which is exactly what this project's rule says to replace with a
/// hook.
///
/// It emits the same burst the `Health` message does, at the same place
/// on the player's own body, every [`BLEED_EVERY`] seconds. Nothing
/// about the world or the player's health is touched: this is a
/// drawing, not damage.
pub(crate) fn bleeding_for_a_photograph() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("PRIMITIVE_BLEED")
            .map(|value| matches!(value.trim(), "1" | "true" | "yes"))
            .unwrap_or(false)
    })
}

/// How often `PRIMITIVE_BLEED` throws a burst.
///
/// Slower than a wolf and fast enough to have laid several marks by the
/// time a screenshot is due: at three quarters of a second a shot taken
/// six seconds in has eight blows' worth of spatter under the player,
/// which is a picture of the budget as well as of the effect.
pub(crate) const BLEED_EVERY: f32 = 0.75;

/// What is coming down on the column a player is standing in.
///
/// **One door**, because two callers need the same answer in the same
/// frame -- what the particles draw and what the F3 line says -- and a
/// second copy of the season's snow line is exactly the mistake
/// `weather::SNOW_TEMPERATURE` is a monument to. Everything it reads is
/// a pure function of the seed, the clock and the sky the server sent,
/// so it costs four noise samples and nothing else.
pub(crate) fn falling_on(
    worldgen: &primitive_shared::worldgen::WorldGen,
    sky: &Sky,
    weather: primitive_shared::weather::Weather,
    feet: glam::DVec3,
) -> (primitive_shared::weather::Precipitation, f32) {
    let (warmth, wetness) = worldgen.climate_at(
        feet.x.floor() as i32,
        feet.y.floor() as i32,
        feet.z.floor() as i32,
    );
    // The season's snow line and the latitude's: a tropical winter is no
    // winter, and rain in the tropics must not turn to snow because the
    // calendar says January. See `season::falls_as_snow_with_swing`.
    let snowing = primitive_shared::season::falls_as_snow_with_swing(
        warmth,
        sky.world_days(),
        primitive_shared::season::seasonal_swing(worldgen.latitude_degrees(feet.z.floor() as i32)),
    );
    (
        primitive_shared::weather::Precipitation::of(weather, snowing, warmth, wetness),
        wetness,
    )
}

pub(crate) fn frame_params(
    settings: &ClientSettings,
    sky: &Sky,
    render_distance: i32,
    // How far the streamed disc reaches, in blocks. The fog is clamped
    // to it so the fade is finished before the terrain is -- see
    // `Fog::clamp_to`. Infinite where there is no world to stream, which
    // is the menu.
    loaded_radius: f32,
    fog_enabled: bool,
    render_origin: Vec3,
    eye: Eye,
) -> FrameParams {
    let Eye { underwater, water, overhead, underground, smoke, mist, health_fraction, held } = eye;
    // What distance looks like this frame, worked out in one place --
    // see `engine::fog`, which exists because the colour, the range and
    // the underwater case used to live in three files that each held a
    // third of the answer.
    let mut fog =
        fog::Fog::for_frame(settings, sky, render_distance, fog_enabled, underwater.then_some(water));
    // Before the clamp, because both only ever pull the fade *in* and
    // the clamp is the one that knows where the streamed world stops:
    // taking the cave's twenty-four blocks and then letting the disc
    // push them back out would be a fog that ends past the terrain,
    // which is the line round the edge of the world all over again.
    fog.go_deeper(overhead);
    fog.go_underground(underground);
    fog.fill_with_smoke(smoke);
    // ...and the mist over a bog at first light, on the same terms: it
    // only ever pulls the fade in, and it is before the clamp for the
    // clamp's reason.
    //
    // **Thinned by whatever is over the player's head**, which is the
    // same number the cave fog is settled by: a mist lies on the ground
    // under the open sky, and one that filled a mine under a marsh would
    // be a cave that fogs up at dawn.
    // A bog at dawn must not paint a fair-weather white veil over the
    // storm horizon after the rain curtain has already been chosen.
    fog.lie_as_mist(mist * (1.0 - underground).clamp(0.0, 1.0) * (1.0 - fog::storm_cover(sky)));
    fog.clamp_to(loaded_radius);

    FrameParams {
        sun_direction: sky.sun_direction(),
        sun_intensity: sky.sun_intensity(),
        // Hue only -- how bright it is, is the line above. See
        // `Sky::sun_color` for why the two are kept apart, and
        // `Sky::sun_color_for` for why the step changes the ramp.
        sun_color: sky.sun_color_for(settings.lighting),
        fill_color: sky.fill_color_for(settings.lighting),
        // Off the fog rather than off the sky, because the fog is what
        // knows the eye is under water or under ground -- where there is
        // no horizon for a sunset to be on.
        horizon_glow: fog.glow,
        sun_haze: fog.haze,
        fog_color: fog.color,
        fog_start: fog.start,
        fog_end: fog.end,
        // What is drawn, as opposed to what fades: see `view_distance`.
        // Taken from the render distance actually in force, which is
        // the player's setting capped by what the server streams --
        // never from the fog, which the player can switch off.
        view_distance: (render_distance as f32) * 16.0,
        ambient: settings.ambient_light,
        // **The one light that walks.** Read off what is actually in the
        // hand rather than off a flag somebody has to remember to clear:
        // a torch that went out is a different block, so putting it out
        // and putting this to zero are the same event and cannot come
        // apart. The strength is the block's own `emission` **in
        // levels** -- the same number the fire would pour into the light
        // map if a torch were ever placed, handed over unscaled because
        // the shader falls off by one level a block exactly as the map
        // floods. Divide it here and the reach stops meaning anything.
        // **`PRIMITIVE_SPECKS=1` turns the world flat black on white.**
        // A hook rather than a setting, on the rule CLAUDE.md states:
        // what cannot be reached from the environment cannot be checked
        // unattended. See `FrameParams::speck_hunt` for what it draws
        // and why the three instruments before it measured the sky.
        speck_hunt: {
            static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            *ON.get_or_init(|| std::env::var("PRIMITIVE_SPECKS").is_ok())
        },
        // A tarred torch at full strength, a twist of fibre dimmer
        // (`types::carried_light`).
        carried_light: held.map_or(0.0, |block| f32::from(primitive_shared::types::carried_light(block))),
        block_light_boost: settings.block_light_boost,
        ao_strength: settings.ambient_occlusion,
        fog_enabled: fog.enabled,
        underwater: fog.underwater,
        fog_cull_distance: fog.cull_distance(),
        time_of_day: sky.time_of_day,
        cloudiness: settings.cloudiness,
        overcast: sky.overcast(),
        // What the ground is wet by: rain that has actually arrived, not a
        // deck that has only just closed. See `FrameParams::rain`.
        rain: sky.rain_arrived(),
        render_origin,
        hurt: hurt_from(health_fraction),
        elapsed_seconds: sky.elapsed(),
        cloud_drift: sky.cloud_drift(),
        detail_distance: settings.detail_distance,
        // Where the moon is and how dark its night is: `primitive_shared::moon`.
        moon: sky.moon_uniform(),
        // **The wind the rain slants in and the clouds run with**, bending
        // the grass: one wind, so a player reading the meadow reads the
        // weather (`engine::sway`). Under water and under ground the eye
        // sees no meadow, and the wind is left to blow; the plants in a cave
        // mouth still move, which is what a cave mouth looks like.
        breeze: crate::engine::sway::Breeze::at(
            primitive_shared::raft::wind(sky.world_days(), sky.weather()),
            settings.wind_sway,
            [f64::from(render_origin.x), f64::from(render_origin.y), f64::from(render_origin.z)],
            f64::from(sky.elapsed()),
        ),
        blade_line: settings.grass_reach.fade_line(),
        // Flat here, and set by the one caller that knows the planet
        // (`engine::curvature`): the menu's backdrop has no world to be round.
        curvature: 0.0,
        // The equator's sky, and set again by the caller that knows where on
        // the planet the player stands; the menu's backdrop has no latitude.
        stars: sky.star_uniform(None),
        // Nothing hot until the caller that knows the air and the fires
        // says so (`engine::haze`); the menu's backdrop never shimmers.
        heat_haze: crate::engine::haze::Haze::default(),
        sun_fx: crate::engine::sun_fx::SunFx::default(),
        // Found by the frame loop, which has the blocks: see where it is set.
        water_plane: None,
    }
}

/// How far the player may walk before the frame's origin moves with
/// them, in blocks.
///
/// Sixty-four. The two costs pull opposite ways: a bigger step means
/// larger numbers reaching the card (at 64 the worst case is a few
/// hundred, which an `f32` holds to a thousandth of a millimetre), and a
/// smaller one means the moving geometry is rebuilt more often than it
/// otherwise would be. Sixty-four blocks is four chunks -- rare enough
/// that the forced rebuild is lost among the ones the clock was going to
/// ask for anyway.
pub(crate) const ORIGIN_STEP: f32 = 64.0;

/// Where to draw this frame from, given where the player is and where it
/// was drawn from last.
///
/// **Whole blocks, and sticky.** Whole, so that the offsets built from
/// it are exact and a chunk boundary lands where a chunk boundary is;
/// sticky, so that walking about does not move it every frame and force
/// the entity meshes to be rebuilt every frame with it.
///
/// Measured in `f64`: the eye is kept in it, and the whole blocks this
/// answers are exact in `f32` everywhere a world is (below sixteen million).
pub(crate) fn render_origin_for(at: glam::DVec3, current: Vec3) -> Vec3 {
    if (at - current.as_dvec3()).length_squared() <= f64::from(ORIGIN_STEP * ORIGIN_STEP) {
        return current;
    }
    at.floor().as_vec3()
}

/// Whether the eye is carried by something drawn in the moving geometry --
/// a raft's deck under the feet or a horse's saddle under the seat -- which
/// is every frame a rebuild (`dynamic_rebuild_due`'s `carried`).
pub(crate) fn view_is_carried(aboard_raft: bool, on_horse: bool) -> bool {
    aboard_raft || on_horse
}

/// Whether the moving geometry -- entities, rafts, other players, particles --
/// is built again this frame. See [`DYNAMIC_REBUILD_HZ`].
///
/// **On every frame a raft carries the view**, whatever the clock says. The
/// clock is right for things that move by themselves in front of a camera
/// that is still or walking: an animal drawn as it was a frame ago is where it
/// was a frame ago, and nobody can see that. A deck under a passenger is the
/// other way round. The camera rides the deck as it is *this* frame
/// (`riding::Riding::carry_player`), so a deck drawn as it was a frame ago
/// slides a frame's travel back and forth under the view on every frame past
/// a hundred and twenty a second -- measured over a socket as a deck drawn up
/// to 1.5 cm from the one the feet stood on. The rebuild is paid only while
/// standing on a raft -- **or sitting a horse**, for the same reason and with
/// a worse picture: "лошадь дёргается под игроком при поворотах и просто
/// езде, но при поворотах сильнее". The eye is on the predicted saddle and
/// the rider's own figure is rebuilt every frame (`figures_rebuild_due`),
/// while the horse under both was drawn on this clock, so past a hundred and
/// twenty frames a second every other frame showed the horse where it had
/// been a frame before: a gallop's 7 cm of travel at 144 Hz, back and forth
/// under the eye, and in a bend the horse's head swung across the view by
/// the frame's turn as well. Measured in
/// `a_ridden_horse_drawn_on_the_frame_clock_never_slips_under_the_eye`.
/// Rejected: **the ridden horse moved into the figures' buffer**, which is
/// rebuilt every frame anyway -- the cheaper frame, but a second way of
/// drawing one animal, with its own light and its own tack, for the one the
/// eye is on.
pub(crate) fn dynamic_rebuild_due(origin_moved: bool, carried: bool, last: Option<Instant>, now: Instant) -> bool {
    origin_moved
        || carried
        || last.is_none_or(|last| now.duration_since(last).as_secs_f32() >= 1.0 / DYNAMIC_REBUILD_HZ)
}

/// Whether other players' figures -- and the block outline that rides in
/// their buffer -- are built again this frame: when the moving geometry is
/// (`dynamic_rebuild_due`), and on every frame anybody else is drawn at all.
///
/// "модель игрока рендерится будто в 30 фпс". A figure is played back between
/// snapshots so that it moves on every frame
/// (`remote_players::PLAYBACK_DELAY_TICKS`), and past a hundred and twenty
/// frames a second the clock above still drew it on every other one: 72
/// pictures a second of a walking figure at 144, measured
/// (`what_a_walking_remote_player_looks_like_frame_by_frame`). A person crossing
/// the view is what the eye follows, which is not the bobbing item the clock
/// was set for.
///
/// Two ways were weighed, measured in release on the same machine:
///
/// * *Everything that moves, every frame, while somebody else is near.* What a
///   player carries rides the entities' buffers (`build_held_items_into`), so
///   this is the only way to keep a tool in step with the hand holding it --
///   and those buffers are the animals: 1.08 ms a rebuild for a full field of
///   sixty (`entities::what_a_full_field_costs_a_frame`). At 144 frames a
///   second that is 72 more of them a second, half a millisecond on the average
///   frame of 6.9, for animals nobody asked about.
/// * **The figures alone (chosen).** 0.006 ms a frame for one player, 0.018 for
///   four, 0.080 for sixteen, playback included
///   (`what_drawing_other_players_costs_a_frame`). What it gives up, above 120
///   frames a second only: a tool in somebody else's hand can trail that hand by
///   one frame, three centimetres at a walking pace at 144.
///
/// Singleplayer has nobody else and pays nothing.
pub(crate) fn figures_rebuild_due(dynamic_due: bool, others_drawn: bool) -> bool {
    dynamic_due || others_drawn
}

/// How dark the edges of the screen go, from how much health is left.
///
/// Nothing at all above two thirds: a frame that is always there is not
/// information, it is the picture. Below that it comes in with the
/// square of how far the bar has fallen, so the first sign of it is a
/// hint in the corners and being nearly dead is unmistakable.
///
/// Here rather than in the renderer because it is a design decision
/// about health, and it belongs next to the other ones.
pub(crate) fn hurt_from(health_fraction: f32) -> f32 {
    const STARTS_AT: f32 = 0.65;
    if !health_fraction.is_finite() {
        return 0.0;
    }
    ((STARTS_AT - health_fraction.clamp(0.0, 1.0)) / STARTS_AT).clamp(0.0, 1.0)
}

/// Which way the player is asking to go, as a unit vector.
///
/// A direction only. *How fast* is `input::stick_speed` and the
/// sprint flag, both folded into physics at the call site -- this
/// answers one question so that a keyboard and a thumb can answer it
/// the same way.
/// What tiredness does to a pace, as a multiplier on speed.
///
/// The client's copy of the server's ramp (`survival::tiredness_factor`
/// against `body::EXHAUSTED_SPEED`), and it is a copy for the reason
/// every predicted number is one: the player has to *feel* the slowdown
/// at their own frame rate rather than be corrected into it a fifth of a
/// second later. The server still owns the fatigue itself -- this reads
/// the number it sent.
pub(crate) fn tiredness_speed(fatigue: f32) -> f32 {
    use primitive_shared::body::{EXHAUSTED_SPEED, TIRED_AT};
    if !fatigue.is_finite() || fatigue <= TIRED_AT {
        return 1.0;
    }
    let past = ((fatigue - TIRED_AT) / (1.0 - TIRED_AT)).clamp(0.0, 1.0);
    1.0 - past * (1.0 - EXHAUSTED_SPEED)
}

#[cfg(test)]
mod ui_key_tests {
    use super::*;

    fn game_key() -> UiKey {
        UiKey {
            in_game: true,
            aspect: 1.78f32.to_bits(),
            health: 20.0f32.to_bits(),
            max_health: 20.0f32.to_bits(),
            recent_health: 20.0f32.to_bits(),
            stamina: 1.0f32.to_bits(),
            breath: 1.0f32.to_bits(),
            inventory: inventory_fingerprint(&Inventory::new()),
            ..UiKey::default()
        }
    }

    #[test]
    fn the_same_frame_twice_compares_equal() {
        // The whole mechanism: no change, no rebuild.
        assert!(game_key() == game_key());
    }

    #[test]
    fn a_hit_changes_the_key() {
        let hurt = UiKey {
            health: 14.0f32.to_bits(),
            ..game_key()
        };
        assert!(game_key() != hurt, "losing health was invisible to the key");
    }

    /// A look onto a stone and off it moves nothing else the key holds --
    /// no gauge, no breath, no pack -- so a line the key did not carry
    /// would come up on whatever frame something else happened to change,
    /// the throw gauge's old bug (`hud::LineGauge`).
    #[test]
    fn a_look_onto_a_thing_lying_and_off_it_changes_the_key_both_ways() {
        let looking = UiKey { pick_up_hint: Some(text_fingerprint("E — pick up")), ..game_key() };
        assert!(game_key() != looking, "the pick-up line coming up was invisible to the key");
        let rebound = UiKey { pick_up_hint: Some(text_fingerprint("G — pick up")), ..game_key() };
        assert!(looking != rebound, "a rebound pick-up key left the old key's name on the screen");
    }

    #[test]
    fn picking_something_up_changes_the_key() {
        let mut carrying = Inventory::new();
        carrying.add(primitive_shared::types::BLOCK_STONE, 3);
        let key = UiKey {
            inventory: inventory_fingerprint(&carrying),
            ..game_key()
        };
        assert!(game_key() != key, "a changed pack was invisible to the key");
    }

    #[test]
    fn a_bandage_going_on_changes_the_key() {
        // The figure in an open pack is drawn from the wounds and nothing
        // else; a key blind to them would leave an arm red on screen after
        // the bandage the player just watched go on.
        use primitive_shared::injury::{Injuries, Kind, Part};
        let mut cut = Injuries::default();
        cut.inflict(Part::LeftArm, Kind::Cut, 0.6);
        let mut dressed = cut;
        dressed
            .treat(Part::LeftArm, primitive_shared::types::BLOCK_BANDAGE)
            .expect("a cut takes a bandage");
        let key = |injuries: &Injuries| UiKey {
            wounds: wounds_fingerprint(injuries),
            ..game_key()
        };
        assert!(key(&cut) != key(&dressed), "a bandage going on was invisible to the key");
        assert!(key(&cut) != key(&Injuries::default()), "a cut was invisible to the key");
    }

    #[test]
    fn the_menu_path_and_the_game_path_never_collide() {
        // Leaving a world swaps which path builds the interface. The two
        // must not compare equal whatever their fields hold, or the
        // first menu frame would show the world's hotbar.
        let menu = UiKey::menu_only(0, 1.78);
        let mut game = game_key();
        game.menu = Some(0);
        assert!(menu != game);
    }
}

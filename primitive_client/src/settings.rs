//! Настройки клиента. Same pattern as the server: read `settings.toml`
//! next to the binary, write out defaults if it's missing.

use serde::{Deserialize, Serialize};

use crate::logic::menu_scene::Place;

/// What `menu_background_scene` says when the player has not picked a
/// place and wants a different one each launch.
///
/// A name rather than an empty string, because the settings row shows
/// this value and "" is not something to show anybody.
pub const MENU_SCENE_ANY: &str = "random";

/// The name a player has before they have been asked for one.
pub const DEFAULT_USERNAME: &str = "player";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ClientSettings {
    pub server_addr: String,
    /// Sent to the server in the handshake and shown to other players.
    pub username: String,
    /// Whether the player has said what they are called -- on the screen
    /// a first launch opens on (`menu::Screen::ChoosingName`).
    ///
    /// **A flag and not "the name is still `player`"**, because `player`
    /// is a name somebody may pick, and asking them again every launch
    /// for having picked it would be a screen that cannot be got past.
    /// The name alone still answers for files written before the flag:
    /// see [`ClientSettings::needs_a_name`].
    #[serde(default)]
    pub username_chosen: bool,
    pub window_width: u32,
    pub window_height: u32,
    /// Start in fullscreen, and stay there next time.
    ///
    /// Borderless rather than exclusive: exclusive changes the display
    /// mode, which on Windows means a black flicker on every alt-tab
    /// and a real chance of leaving the desktop at the wrong resolution
    /// if the game exits badly. Borderless is a window the size of the
    /// screen with no frame, which is what "fullscreen" means to almost
    /// everybody who asks for it.
    #[serde(default)]
    pub fullscreen: bool,
    /// **Numbers on the body's readings, or words.** Off by default: the
    /// health page, the HUD's health well, the pack's load line and a
    /// recipe's odds say "hungry", "very heavy", "down to luck" rather
    /// than "41%", "62 kg, speed 72%", "50%" (`ui::words`). A body knows
    /// it is hungry, not by how much; the numbers are for the player who
    /// is reading an instrument -- tuning, comparing, reporting a bug --
    /// and this brings every one of them back. `serde(default)` so a
    /// settings file from before it opens with words.
    #[serde(default)]
    pub detailed_numbers: bool,
    /// **"Цензура наготы"**, as Rust has it: a player starts with nothing
    /// on, and with this on (the default) every body -- the player's own and
    /// everybody else's -- is drawn in a loincloth; off, as it is. The
    /// client's alone: what one player chooses to be shown is nothing the
    /// server or another player hears about (`player_model::skin_layer`).
    /// `serde(default = ..)` so a settings file from before it opens
    /// censored.
    #[serde(default = "default_censor_nudity")]
    pub censor_nudity: bool,
    /// **A dot in the middle of the picture**, where the eye is pointing:
    /// ТОЧКА В ЦЕНТРЕ. Off by default, everywhere.
    ///
    /// **It is the crosshair coming back, and only as a choice.** There was
    /// a white cross with a dark rim there, and the owner had it taken away
    /// («убери прицел»): what is aimed at is already drawn where it is --
    /// the outline round the block, the crack on it -- and a mark on top
    /// of the world said nothing the outline did not. A phone player then
    /// asked for one, because with a thumb on the glass and nothing at the
    /// middle, an animal or a block at the edge of reach has no outline to
    /// find it by. So it is a dot, not the cross -- the least there can be
    /// and still be seen -- and nobody sees it who did not turn it on.
    /// `serde(default)` so a file from before it opens without one.
    #[serde(default)]
    pub centre_dot: bool,
    /// **How much of each on-glass button is drawn**: ПРОЗРАЧНОСТЬ КНОПОК,
    /// from a fifth to all of it (`BUTTON_OPACITY_RANGE`). One for every
    /// control on the glass, the stick's ring with them.
    ///
    /// **The drawing only, never the pressing.** A faint button is pressed
    /// exactly where a solid one is (`platform::touch::Layout::button_at`
    /// reads nothing of this), so a player who turns them down to see the
    /// world through them has not moved a single target. Rejected: one
    /// opacity per button, beside the per-button size -- a second number
    /// on every button is a second thing to set eleven times, and what a
    /// player asks for is "the buttons are in the way of the view", which
    /// is all of them at once. `serde(default = ..)` so a file from before
    /// it opens with the buttons as they were, solid.
    #[serde(default = "default_button_opacity")]
    pub button_opacity: f32,
    /// **The player's own body under the eye** -- the torso and the legs
    /// another player would see, drawn for a look down (`logic::own_body`).
    /// On by default: it is what the owner asked for, and thirty-odd quads
    /// in a draw the frame already makes. A switch because a body at the
    /// bottom of the view is a matter of taste, and somebody who builds
    /// with their eyes on their feet may want the ground back.
    /// `serde(default)` to on, so a settings file from before it opens
    /// with the body.
    #[serde(default = "default_first_person_body")]
    pub first_person_body: bool,
    /// **The world's clock in front of every open chat line.** Off by
    /// default: it was always on, and a column of `14:05` down the left
    /// of every line is five characters of each row spent on a question
    /// -- "was that before dark?" -- that is asked of a conversation now
    /// and then, not of every sentence in it. A switch, because on a busy
    /// server it is exactly the question. See `chat::Chat::show_stamps`.
    #[serde(default)]
    pub chat_timestamps: bool,
    /// **How the planet is drawn on the landing screen** -- pixels, a smooth
    /// globe, hexagons or an old chart (`ui::orbit::PlanetStyle`). The chart
    /// by default: the owner chose it out of the four. `PRIMITIVE_PLANET_STYLE`
    /// overrides it for a photograph.
    #[serde(default)]
    pub planet_style: crate::ui::orbit::PlanetStyle,
    /// **Whether the player has pressed the planet's style button**, ever.
    ///
    /// Every settings file written before the chart became the default says
    /// `planet_style = "pixels"` -- not because anybody chose pixels, but
    /// because the field is written out whole and pixels was the default.
    /// A file *without this flag* is such a file, and its `pixels` is read
    /// as "never chose" and opened on the chart (`parse`); any other style
    /// in it was a press of the button and is kept. Rejected: keeping
    /// every old file's `pixels` as written, which is every player there
    /// is still on the pixels after the owner chose the chart; and
    /// renaming the field, which would throw away a hexagon somebody did
    /// pick. What it costs is one player who pressed round the ring back to
    /// pixels on purpose seeing the chart once -- one press away, and from
    /// then on this flag holds their choice.
    #[serde(default)]
    pub planet_style_chosen: bool,
    /// **The text window beside the game, on Windows.** Off by default:
    /// the program used to be a console program, so every launch opened a
    /// black window of log lines behind the game, which a player took for
    /// part of it and closed -- and closing it closed the game. On, it is
    /// opened (and closed again when switched off) by
    /// `platform::console::show`. Output sent to a file or a pipe goes
    /// there whatever this says, which is how a measurement reads it.
    #[serde(default)]
    pub console: bool,
    /// **The developer console** (`crate::console`): the key left of 1 opens
    /// it over the world. Off by default -- it is a tool for whoever works on
    /// the game, and a key that opens a black panel by surprise is a bug report
    /// from everybody else. Never on a phone, which has no row for it
    /// (`console::available`). Not the `console` above, which is the
    /// *system's* text window beside the game.
    #[serde(default)]
    pub dev_console: bool,
    pub vsync: bool,
    pub fov_degrees: f32,
    pub render_distance_chunks: i32,
    pub mouse_sensitivity: f32,
    /// How hard the view rises, falls and rolls in step with the
    /// player's feet: 0 is off, 1 is the full effect.
    ///
    /// **A setting because this is the one effect in the game people
    /// have opposite and equally strong opinions about.** A walk with a
    /// perfectly still head is what makes a first-person game read as a
    /// camera on rails; a walk that heaves is what makes some people
    /// put the game down after ten minutes, and they are not wrong
    /// either. Neither default satisfies both, so the number itself is
    /// the answer.
    ///
    /// **Not on the settings screen, on purpose.** It is a row that
    /// would be read as a graphics option and fiddled with by everyone,
    /// and the two players it is for -- the one who wants it off and
    /// the one who wants it doubled -- are both people who will happily
    /// edit a file. See `ClientSettings::clamp`, which treats this the
    /// way it treats every other hand-edited number.
    ///
    /// It never reaches the aim. See `logic::shake` and
    /// `engine::camera::Camera::shake`.
    pub view_bob: f32,
    pub move_speed: f32,
    /// How often (Hz) we send our own position/look to the server.
    pub player_update_hz: f32,

    // ---- fog ----
    //
    // **Always on, and no longer a setting.** `fog_enabled` was a switch
    // from 1.0.0, and what it switched off was the one thing that hides
    // where the streamed world ends: with it off the edge of the world was
    // a wall of sky at the render distance, and the switch existed for
    // nobody but a player who had found that out. A file that still says
    // `fog_enabled = false` loads -- an unknown key is ignored -- and opens
    // with the fog on.
    /// Where the fog begins, as a share of how far the world is streamed.
    /// It is complete exactly where the world ends; see `fog_range`.
    ///
    /// **A new name, because the old pair meant something else and every
    /// file carried it.** `fog_start_ratio = 0.55` and `fog_end_ratio =
    /// 0.95` were shares of `render distance x 16`, and at a render distance
    /// of 24 they tinted the world from 211 blocks out -- thirteen chunks of
    /// twenty-four, which is the report "24 looks like 10 to 15, and the fog
    /// hides half of it". Every settings file ever saved holds that pair, so
    /// a new default under the old names would have reached nobody (the
    /// trap `move_speed` describes). Under a new name the old keys are
    /// ignored, and a file that has them opens on this fog.
    pub fog_start_share: f32,
    /// Underwater fog closes in to this many blocks.
    pub underwater_fog_distance: f32,

    // ---- sound ----
    /// Everything, together. The one a player reaches for when the game
    /// is too loud next to whatever else they have running.
    ///
    /// Below one by default, because the first thing a game should not
    /// do is be the loudest thing on the machine.
    pub master_volume: f32,
    /// The composer. Separately, and quieter by default, because it is
    /// the part people turn off -- and a music slider that is really a
    /// master volume is the thing that makes them turn the game off
    /// instead.
    pub music_volume: f32,

    // ---- lighting ----
    /// Floor light level: what a surface is lit by when nothing is
    /// lighting it.
    ///
    /// **This is the whole of what a mine looks like without fire.** A
    /// cave has no skylight by construction, so the sun term and the sky
    /// fill are both zero down there and this number is the only thing
    /// left in `shade`. At 0.06 a torchless shaft was legible -- you
    /// could mine by it -- which quietly made every lamp in the game
    /// decoration. At 0.02 it is not: stone at 78 comes out at about
    /// one and a half levels, which is black with a hint of shape in it.
    ///
    /// Kept as a setting, and this is the setting it is kept for. A
    /// player on a bright screen, or one who simply does not want to
    /// play in the dark, raises it and nothing else in the game
    /// changes. See `NIGHT_INTENSITY`, which was lowered with it.
    pub ambient_light: f32,
    /// Multiplier on block light (glowstone and friends).
    pub block_light_boost: f32,
    /// 0.0 disables ambient occlusion, 1.0 makes creases very dark.
    pub ambient_occlusion: f32,
    /// Anisotropic filtering, as a sample count: 1 turns it off.
    ///
    /// Only the *minification* end of filtering changes with it --
    /// magnification stays nearest-neighbour, so a block you are
    /// standing next to keeps its hard texel edges. What it cures is the
    /// crawl on faces seen edge-on at a distance.
    ///
    /// **Four on a desktop, off on a phone** -- see `default_anisotropy`.
    pub anisotropy: u16,
    /// Multisampling of the world, as a sample count: 1 turns it off;
    /// 2, 4 and 8 are the sizes a GPU offers.
    ///
    /// **What it cures is the dots.** A block whose texture differs
    /// from its neighbour's meets it at an edge where a sliver of a
    /// face is seen nearly edge-on -- the side of a plank against a
    /// cobble wall, a doorway jamb, the risers of a stair. Such a
    /// sliver is narrower than a pixel, and a rasteriser samples each
    /// pixel once, at its centre: the sliver hits some centres and
    /// misses others, and what it draws is a broken one-pixel line
    /// that pops in and out as the camera moves. It is not a crack
    /// in the mesh (the mesher's T-junction test says there is none)
    /// and no amount of texture filtering reaches it, because it is
    /// the *geometry* being sampled too coarsely. Several samples per
    /// pixel, averaged, is the one cure: the sliver contributes a
    /// fraction of a pixel wherever it is, instead of a whole pixel
    /// wherever it happens to be hit.
    ///
    /// Anisotropy is the sibling setting and the two answer different
    /// questions: that one is how the *texture* is read inside a
    /// face, this one is how a face's *edge* lands on the pixel grid.
    /// A flat single-texture world shows none of this and pays for
    /// it all the same, which is why it is a setting.
    ///
    /// Only what the adapter offers is used: an unsupported count
    /// falls back to the largest one supported, and the F3 line shows
    /// the count in force rather than the one asked for.
    #[serde(default = "default_msaa")]
    pub msaa: u32,
    /// What share of the window's pixels the game is actually drawn at,
    /// before the display stretches the result back over the window.
    /// 1.0 draws every pixel the screen has; `None` lets the game pick
    /// from the size of the screen it woke up on.
    ///
    /// **This is the one lever that scales the whole frame**, and the
    /// measurement says the whole frame is worth scaling. The same
    /// scene, the same 59k triangles and the same window on a GTX
    /// 1050 Ti with the settings a phone opens on (MSAA off, six
    /// chunks), at 1600x900:
    ///
    /// ```text
    ///                     gpu     solid  cutout  sky    water   draws
    /// 100%                0.672   0.264  0.279   0.063  0.056   9
    /// 70% (0.7 Mpx)       0.429   0.171  0.181   0.038  0.034   10
    /// 70% + no anisotropy 0.413   0.167  0.167   0.039  0.034   10
    /// ```
    ///
    /// Forty-nine per cent of the pixels for thirty-six per cent less
    /// GPU time, and every pass fell with the area rather than with the
    /// geometry -- the sky and the water too, which is how you can tell
    /// it is the pixels and not a scene that happened to be different.
    /// The tenth draw call is the blit that puts the frame back on the
    /// window; it measured 0.022 ms. That is a *desktop* card at
    /// 1.4 Mpx; the phone this was written for has 3.3 Mpx and a
    /// tile-based GPU that pays for every pixel twice, once shading it
    /// and once writing it out.
    ///
    /// **The frame is drawn into a texture and copied, rather than the
    /// swapchain being made smaller.** The second is the version that
    /// costs nothing in theory -- no extra pass, the compositor scales
    /// something anyway -- and it was written first and measured: a
    /// 1120x630 swapchain in a 1600x900 window ran at **102 fps against
    /// 921**, three times worse than drawing every pixel. See
    /// `renderer::surface_config` for what that looked like and why.
    /// What the copy also buys, if it is ever wanted, is an interface
    /// drawn at full resolution over a scaled world; it does not do
    /// that today.
    ///
    /// **Not a share of the window on a desktop**: `default_resolution_scale`
    /// hands a desktop 1.0 and only a touch platform the automatic
    /// choice, because a monitor's pixels were chosen by the person
    /// looking at them and a phone's were not.
    /// **Written to the file as the word `auto`, not left out.** `None` is a
    /// choice the row can be stepped onto -- it is the step below sixty per
    /// cent -- and serde writes an absent `Option` as an absent key, which
    /// on the next launch is the *missing* key and therefore the platform
    /// default. So a desktop player who stepped down to AUTO found
    /// themselves back at 100% every time they restarted, with nothing in
    /// the file to say why. See `resolution_scale_field`. A file that
    /// genuinely has no such key still means "whatever this platform
    /// starts at", which is what an upgrade must keep meaning.
    #[serde(default = "default_resolution_scale", with = "resolution_scale_field")]
    pub resolution_scale: Option<f32>,
    /// How much smaller than the frame the sky is drawn, before being
    /// stretched back over it. 1 draws it at full size.
    ///
    /// The sky is the single most expensive thing in the frame -- with
    /// the horizon in view it measured 0.68 ms of a 1.25 ms one -- and
    /// every attempt to make its shader cheaper failed on measurement.
    /// Giving it fewer pixels is the one saving left, and it cannot
    /// fail, because it is less work rather than faster work: a quarter
    /// of the pixels at 2, a ninth at 3.
    ///
    /// What softens is stars and the rims of the sun and the moon. The
    /// gradient and the clouds barely notice -- the clouds are already
    /// drawn on a grid about twelve blocks square, far coarser than a
    /// pixel.
    ///
    /// **On by default at 3.** The sky is the largest single item in
    /// the frame and three attempts to make its shader cheaper were
    /// measured and failed, one of them making it a third slower.
    /// Fewer pixels is the only saving there is. Measured on the
    /// benchmark world, twenty-five samples each:
    ///
    /// ```text
    /// sky_scale=1   930 fps   gpu 0.759   sky 0.253
    /// sky_scale=2   997 fps   gpu 0.676   sky 0.186
    /// sky_scale=3  1087 fps   gpu 0.599   sky 0.103
    /// ```
    ///
    /// Three rather than two because the stars stopped being the reason
    /// not to: they are grid-aligned squares now (see `sky.wgsl`), and a
    /// square survives being drawn small and stretched in a way a
    /// sub-pixel point never could. `sky_scale = 1` puts it back.
    pub sky_scale: u32,

    /// How much bigger the interface is drawn than it was authored.
    ///
    /// **A physical size, not a pixel count, and that is why a number
    /// of pixels cannot decide it.** The interface is laid out as a
    /// fraction of the screen's height, so a button is about the same
    /// number of pixels on a 1080p monitor and on this phone -- 1080
    /// against 1220. What differs is that one of those screens is
    /// twenty-four inches across and the other is six, so the same
    /// button is a third of the size in the hand that is meant to
    /// press it.
    ///
    /// One is the size it was drawn at, and stays the default on a
    /// desktop. A touch platform starts at two, which is roughly what
    /// closes the gap -- and it is a setting rather than a constant
    /// because "roughly" is doing real work in that sentence: screens
    /// and eyes differ, and the player is the one holding both.
    pub ui_scale: f32,
    /// How far out, in chunks, leaves are drawn see-through; past it a
    /// canopy is a solid shell drawn in the opaque pass.
    /// Zero is solid everywhere and eight the most there is
    /// (`TRANSPARENT_LEAVES_STOPS` says why). See `lod::leaves_see_through_at` for why the line is
    /// decided at the mesher.
    ///
    /// **This was a switch, and the switch's note is kept below**, because
    /// every word of it is still true of one chunk either side of the
    /// line. What changed is that "on" was a distance already -- it hid a
    /// line at 0.45 of the view distance, past which the renderer drew
    /// leaves solid anyway -- and a distance the player cannot see is one
    /// they cannot move. A solid chunk is now also meshed without the
    /// insides of its crowns, which the old far half always drew and never
    /// showed.
    ///
    /// **Six by default.** A leaf picture is thirty-two texels to a block
    /// and a hole in it two or three; at ninety-five degrees and 1080 lines
    /// a block is about 500/d pixels tall at d blocks, so a hole is under a
    /// pixel from about 45 blocks and the mip chain has averaged it into
    /// the leaf colour by a hundred -- six chunks. Nearer, the holes are
    /// what a canopy looks like; further, they are the sparkle of a
    /// sub-pixel alpha test, the flicker of distant gaps this setting was
    /// asked for to remove.
    ///
    /// Written as `transparent_leaves = false` by versions before this,
    /// which `clamp` reads as zero: a player who turned the canopy solid
    /// keeps it solid.
    ///
    /// The switch's note, as it was:
    ///
    /// On, a leaf texture's holes are cut out and you can see through a
    /// canopy into the tree. That costs the GPU early depth rejection on
    /// every draw the cutout shader touches -- and a canopy is layer
    /// over layer of fragments, each shaded before the depth test throws
    /// it away, which is why standing under one is the slowest place in
    /// the world.
    ///
    /// Off, leaves are solid. The tree is a shape rather than a texture
    /// with gaps, and the pass gets its early-Z back. It is the classic
    /// detail-versus-speed setting, and it is offered for the classic
    /// reason: on a weak machine it is worth several tens of frames a
    /// second, and that is the sort of thing a player should get to
    /// decide.
    ///
    /// **Measured, and it is not free in the direction you would
    /// expect.** On a GTX 1050 Ti at 1920x1080, render distance 24,
    /// turning it *off* moved the solid pass from 1.78 ms to 1.91 ms
    /// and the cutout pass from 0.137 ms to 0.053 ms -- a net GPU loss
    /// of about 0.2 ms. The triangle count does not change; the same
    /// leaf faces simply move from the cutout pipeline to the solid one
    /// (see `renderer::render`, where `leaf_cutout_limit` goes to -1),
    /// and on that card they are *dearer* there than the early-Z is
    /// worth. Where it pays is a weaker part, and standing inside a
    /// canopy rather than looking across a valley -- so the setting
    /// stays and the note is here so the next person measures their own
    /// machine instead of assuming the argument above settles it.
    #[serde(default = "default_transparent_leaves_chunks")]
    pub transparent_leaves_chunks: i32,
    /// The old switch, read from a file written before the distance and
    /// never written back. See `transparent_leaves_chunks`.
    #[serde(default, skip_serializing)]
    pub transparent_leaves: Option<bool>,
    /// How far out, in chunks, stones, sticks and flint lying on the ground
    /// keep their thickness (`engine::relief`); past it each is the flat
    /// quad it used to be. **Zero is flat everywhere**, which is what the
    /// game drew before they had any.
    ///
    /// Four by default, which is the line `lod::RELIEF_CHUNKS` measured:
    /// a stone's rim is under a pixel and a half at forty blocks. Further
    /// costs memory for thickness nobody sees -- a world given it
    /// everywhere held 132 MB more -- so the stops end at eight; nearer,
    /// or none, is for a machine where the extra forty quads a stone are
    /// felt. Grass is not in this: a tuft was never flat.
    #[serde(default = "default_relief_chunks")]
    pub relief_chunks: i32,
    /// How far from the eye the turf's own blades are drawn
    /// (`engine::meadow::Reach`): off, near, middle, far.
    ///
    /// **Only how far, since the world says how thick** (`World::grass`,
    /// chosen when the world is made). It was one step for both, and the
    /// owner asked for the thickness to be the world's and the rest to stay
    /// here. Read from `grass_density` too, the name the one step had, so a
    /// phone that had it off keeps it off. What it costs is measured beside
    /// `meadow::Density::clumps`, and all of it is paid inside this line.
    /// Off on a phone by default, where nothing of it has been measured yet,
    /// and middle on a desktop.
    #[serde(default = "default_grass_reach", alias = "grass_density")]
    pub grass_reach: crate::engine::meadow::Reach,
    /// How much the wind moves the grass, the plants and the leaves
    /// (`engine::sway`): off, gentle, or as the world's wind blows. Applied
    /// the frame it is changed -- it is a number the shader reads, not a
    /// mesh. Off on a phone by default, for `grass_reach`'s reason.
    #[serde(default = "default_wind_sway")]
    pub wind_sway: crate::engine::sway::Sway,
    /// How much a planet's horizon bends for the eye (`engine::curvature`):
    /// off, as it is, or stronger for the picture. A number the vertex
    /// shader reads, applied the frame it is changed. A file without it
    /// draws the planet as it is.
    #[serde(default)]
    pub curvature: crate::engine::curvature::Curvature,
    /// Shadows cast by the sun and by fire: Off, Hard or Soft.
    ///
    /// The sun's are a depth picture of the world around the player taken
    /// from the sun's side; they lengthen toward evening, go at night and
    /// thin under cloud (`engine::shadow`). A fire's are its light walked
    /// cell by cell to what it lights, so a pillar by a hearth throws a
    /// spoke of shadow across the floor (`engine::lamp_shadow`). The step
    /// is the edge of both -- see `shadow::Mode`.
    ///
    /// **Off by default, and off costs nothing** -- no pass, no texture,
    /// and the terrain draws through exactly the pipelines it had before
    /// the setting existed. On, it is a second drawing of the nearby
    /// terrain on every frame the sun is up and a walk to the nearest fires
    /// on every pixel they light, which on a weak card or a phone is a
    /// price a player should choose to pay rather than find they are
    /// paying. A file written before the setting existed opens with it
    /// off, which is what the game looked like then; one written while it
    /// was a switch opens with `true` as Soft, the shadows it had.
    #[serde(default)]
    pub shadows: crate::engine::shadow::Mode,
    /// How far from the eye the sun's shadows reach, in blocks.
    ///
    /// **A setting now, and it was a constant** (`shadow::RADIUS`): "добавь
    /// настройку дальности теней". The picture has one resolution whatever
    /// it covers, so this is a trade a player makes with their eyes rather
    /// than with their frame rate alone -- nearer is a crisper edge on the
    /// things beside them, further is shadow on the hill across the valley
    /// at a softer edge. The steps are in `SHADOW_DISTANCES`.
    #[serde(default = "default_shadow_distance")]
    pub shadow_distance: f32,
    /// Texels along each side of the sun's shadow picture: one of
    /// `SHADOW_RESOLUTIONS`.
    ///
    /// **A setting, and it was a constant** (`shadow::RESOLUTION`):
    /// «РАЗРЕШЕНИЕ ТЕНЕЙ». The distance row trades a crisp edge for reach;
    /// this trades memory and the shadow pass's fill for the edge itself,
    /// which is the other half of the same question -- 4096 at a 96-block
    /// radius is a fortieth of a block a texel, 1024 a tenth. Absent is the
    /// platform's old constant, so a file from before it draws the shadows
    /// it drew.
    #[serde(default = "default_shadow_resolution")]
    pub shadow_resolution: u32,
    /// Which plants throw the sun's shadow: none, the trees' crowns, or the
    /// grass, flowers and crops as well ("добавь настройку теней от
    /// растений"). See `shadow::PlantShadows` for what each costs.
    ///
    /// **Trees by default**, in a file from before the row too: it is what
    /// the game drew then, and a setting that changes the picture on its own
    /// the day it appears is a regression report.
    #[serde(default)]
    pub plant_shadows: crate::engine::shadow::PlantShadows,
    /// How many hearths throw a shadow of their own: none, the nearest, the
    /// nearest four, or every one in reach ("добавь настройку теней от
    /// костров"). See `lamp_shadow::FireShadows` for why a *count* is the
    /// only honest knob here, and what each step costs.
    ///
    /// **All in a file from before the row**, for the rule every switch above
    /// follows: it is what the game drew then, and a setting that changes the
    /// picture on the day it appears is a regression report.
    ///
    /// Does nothing while `shadows` is Off -- there is no shadowed pipeline
    /// for a fire to be drawn through -- which is what the row says when it
    /// is asked (`Setting::FireShadows`).
    #[serde(default)]
    pub fire_shadows: crate::engine::lamp_shadow::FireShadows,
    /// How much colour the light carries: Simple, Balanced or High. See
    /// `engine::lighting` for what each step does and how it reaches the
    /// shader.
    ///
    /// **Simple until the player picks otherwise**, on a fresh install and
    /// in a file from before the row -- the rule the two switches above
    /// follow, and for their reason: the warmer steps were measured at up
    /// to 0.7 ms a frame on a GTX 1050 Ti (see `lighting::default_quality`),
    /// which is a price a player should choose to pay rather than find
    /// they are paying.
    #[serde(default)]
    pub lighting: crate::engine::lighting::Quality,
    /// How far out the small stuff is drawn, as a fraction of the fog
    /// distance.
    ///
    /// Tufts of grass and loose stones are the densest thing in the
    /// world -- a plains chunk is a tuft every three columns -- and the
    /// least worth drawing at range, where each one is a couple of
    /// pixels the fog is already washing out. Cutting them short is the
    /// single biggest lever on frame rate in open country.
    ///
    /// 1.0 draws them as far as anything else. Below about three quarters
    /// the line where they stop lies in clear air, because the fog does
    /// not begin until three quarters of the streamed reach (`fog_range`).
    /// This said "below about 0.4" while the fog began at 55% of the
    /// distance.
    #[serde(default = "default_detail_distance")]
    pub detail_distance: f32,
    /// How far out chunks are meshed out of bigger blocks, in chunks.
    ///
    /// The first coarse band starts here and merges 2x2 columns; the
    /// second starts at twice this and merges 4x4. **0 turns it off**,
    /// and that is a real answer: a player who would rather have the
    /// triangles than the frames should be able to say so, and on a
    /// small render distance the first threshold is never reached
    /// anyway.
    ///
    /// Ten by default, against a stock render distance of 24: a hundred
    /// and sixty blocks out, which is past everything a player builds
    /// or fights in and short enough that most of the world is in a
    /// coarse band. See `engine::lod` for what it costs to look at.
    #[serde(default = "default_lod_distance")]
    pub lod_distance_chunks: i32,
    /// Whether every block wears a shade of its own -- the hash in
    /// `mottled_shade`, which is what stops a wall of one material reading
    /// as one flat rectangle.
    ///
    /// **A setting because one machine can afford it and another cannot.**
    /// The same feature measured 0.07 ms on a GTX 1050 Ti and 1.87 ms on
    /// an Adreno 710 -- 13% of that phone's solid pass, for a five per
    /// cent wobble in a block's colour. So it is on where it is nearly
    /// free and off where it is not, and `default_block_shade` is the only
    /// place that decides which is which.
    ///
    /// It is compiled into the shader rather than branched on
    /// (`engine::opt::block_shade`), so moving it rebuilds the terrain
    /// pipelines exactly as the lighting row does.
    #[serde(default = "default_block_shade")]
    pub block_shade: bool,
    /// Whether the open ground wears its own large-scale variation -- lush
    /// and dry patches tens of blocks across, clover, thin turf
    /// (`ground_variation` in shader.wgsl) -- so that a meadow seen from a
    /// hill is not a board of one tile repeated.
    ///
    /// **A setting for the reason `block_shade` is one**: it is work on
    /// every fragment of the ground, which a desktop does not notice and a
    /// phone, whose frame is spent on exactly that, has not been asked
    /// about. Compiled into the shader (`engine::opt::ground_variation`),
    /// and `PRIMITIVE_OPT_GROUND=0|1` decides it on a device without a menu.
    #[serde(default = "default_ground_variation")]
    pub ground_variation: bool,
    /// The air shimmering over hot ground at noon and over a fire
    /// ("МАРЕВО", `engine::haze`).
    ///
    /// **On wherever a desktop preset is and off on a phone's**, the owner's
    /// line: on a hot frame it is a second pass over the whole screen,
    /// which a desktop card pays a fraction of a millisecond for and a
    /// tile-based phone pays a store and a load of every tile for. On a
    /// frame with nothing hot in view it costs nothing either way.
    #[serde(default = "default_heat_haze")]
    pub heat_haze: bool,
    /// What a water surface reflects (`engine::water::Reflections`): the
    /// row ОТРАЖЕНИЯ В ВОДЕ. The screen's reflection on a desktop and the
    /// sky on a phone, the owner's two; a phone is never offered the two
    /// steps that break its pass (`Reflections::offered`), and a file
    /// carried over from a desktop is brought down to what it offers in
    /// `clamp`.
    #[serde(default = "default_water_reflections")]
    pub water_reflections: crate::engine::water::Reflections,
    /// How sharp the mirrored world is (`engine::reflection::MirrorResolution`):
    /// the row РАЗРЕШЕНИЕ ОТРАЖЕНИЙ under ОТРАЖЕНИЯ В ВОДЕ, read only at its
    /// top step. Half by default on every device, which is what the mirror
    /// was before the row -- a file written before it reads as that.
    ///
    /// **Not one of the presets' rows** (`Graphics`): a preset says which
    /// passes are drawn, and this sizes one picture inside a pass a phone is
    /// never offered. Put in the table, every preset would have to choose
    /// a number for a mirror most of them never draw, and a player who
    /// sharpened it would find a preset change had blurred it again.
    #[serde(default)]
    pub mirror_resolution: crate::engine::reflection::MirrorResolution,
    /// Whether ice and worked metal mirror the world (`engine::shine`): the
    /// row БЛЕСК БЛОКОВ, last of LIGHT. ULTRA's alone of the presets,
    /// and drawn only at a water step that copies the screen, which the
    /// shine marches (`opt::block_shine_drawn`) -- so never on a phone,
    /// which is never offered that step. Off in a file written before the
    /// row, which is the frame that file drew.
    #[serde(default)]
    pub block_shine: bool,
    /// The sun in the eye (`engine::sun_fx`): the row СОЛНЦЕ -- off, the
    /// glare, the glare and the ghosts, or all of it with the shafts.
    ///
    /// **The glare on a desktop and nothing on a phone**, the owner's line:
    /// the ghosts and the shafts are HIGH's and ULTRA's, never MEDIUM's or
    /// LOW's, and a phone's default is LOW. A file written before the row
    /// existed is read as the step of the preset it otherwise matches (see
    /// `parse`), so a player on ULTRA does not wake up on СВОЙ.
    #[serde(default = "default_sun_effects")]
    pub sun_effects: crate::engine::sun_fx::SunEffects,
    /// How much a coarse chunk is allowed to give up.
    ///
    /// The other half of the setting above, and the one that decides
    /// what the simplification *looks* like rather than where it
    /// starts. Three steps, because the decision is "I would rather
    /// have the picture" or "I would rather have the frames" -- see
    /// `engine::lod::Quality`, which carries the measurements each step
    /// is made of.
    ///
    /// Ignored entirely while `lod_distance_chunks` is zero: with the
    /// simplification off there is no coarse chunk to have an opinion
    /// about.
    #[serde(default)]
    pub lod_quality: crate::engine::lod::Quality,
    /// How much of the sky the cloud layer covers, 0 (clear) to 1
    /// (overcast). Weather is not simulated, so this is a dial rather
    /// than something the world decides.
    #[serde(default = "default_cloudiness")]
    pub cloudiness: f32,
    /// What language the interface is in. See `ui::lang`.
    ///
    /// Defaults to English rather than to the system locale: guessing
    /// wrong puts a player into a language they cannot read *and*
    /// cannot navigate out of, and the settings row that fixes it is
    /// two screens in. English until asked is the recoverable mistake.
    #[serde(default)]
    pub language: crate::ui::lang::Language,
    /// What each key does. See `keybinds`.
    #[serde(default)]
    pub keybinds: crate::ui::keybinds::Keybinds,

    // ---- performance ----
    /// Worker threads for chunk meshing and lighting. 0 = use every
    /// core except one (the main thread still renders, runs physics and
    /// drives the network).
    pub worker_threads: usize,
    /// Milliseconds per frame the client may spend integrating newly
    /// arrived chunks (mostly lighting them). Separate from the mesh
    /// budget because they're separate stages with separate costs.
    pub chunk_budget_ms: f32,
    /// Milliseconds per frame the client may spend building chunk meshes.
    /// A budget rather than a fixed count, because mesh cost varies wildly
    /// between an empty sky chunk and a cave system.
    pub mesh_budget_ms: f32,

    // ---- singleplayer ----
    /// Folder that holds singleplayer worlds, one subfolder each. Kept
    /// separate from the standalone server's `world/` so running a
    /// server in the same folder doesn't overwrite your own worlds --
    /// which, since both read their config from the working directory,
    /// is easy to do by accident.
    pub singleplayer_world_dir: String,
    /// Seed offered when creating a new world, and used for a world
    /// carried over from before worlds had their own metadata. The seed
    /// of an existing world lives with the world, not here: it *is* the
    /// world, and changing it would drop the saved edits onto completely
    /// different terrain.
    pub singleplayer_seed: u32,
    // **There is no singleplayer view distance any more**, and a file that
    // still carries `singleplayer_view_distance_chunks` opens fine: the
    // struct is `serde(default)` and an unknown key is ignored. See
    // `singleplayer_server` for why it had to go.

    // ---- menus ----
    /// Generate a patch of world and stand the menus in front of it.
    ///
    /// **On by default, which it was not when the backdrop was
    /// wallpaper.** The old default was off because a wall of tiled
    /// stone behind small text bought nothing and cost legibility. What
    /// is behind the menus now is a real place -- see
    /// `logic::menu_scene` -- and it is the first thing the game says
    /// about itself, so it is worth the twenty-five chunks. The switch
    /// stays because the cost is real on a weak phone, and switching it
    /// off is the difference between building a scene and not.
    pub menu_background: bool,
    /// Which kind of place: a name from `menu_scene::Place`, or
    /// `MENU_SCENE_ANY` for a different one each launch.
    ///
    /// **This row used to choose a block**, back when the backdrop was
    /// one texture tiled across the screen. A block is not a thing to
    /// choose about a landscape, so the row now chooses the landscape.
    /// An old file naming a block parses and lands on `random` -- see
    /// `menu_background_place` and the test that opens one.
    pub menu_background_scene: String,

    /// Where to look for `textures/blocks.toml` and the PNGs it
    /// references. Empty string = auto-detect (next to the executable,
    /// then the workspace path baked in at compile time).
    pub assets_dir: String,
    /// Print detailed per-second stats to the console. Toggle with F3.
    pub debug_overlay_on_start: bool,

    /// Where the thumb controls sit. See [`TouchLayout`].
    ///
    /// **This was the missing half of an arrangeable layout.** The type
    /// existed, with a `Default` written out so RESET had somewhere to
    /// go back to and a `same_as` so the screen could tell a changed
    /// arrangement from an untouched one -- and nothing ever stored one.
    /// The frame loop asked for `TouchLayout::default()` outright, so a
    /// player could not move a button and could not have been given the
    /// screen to move it on, because there was nowhere for the answer
    /// to live.
    #[serde(default)]
    pub touch_layout: TouchLayout,
}

/// Where the thumb controls sit and how big they are, written down as
/// fractions rather than pixels.
///
/// Fractions of the **shorter** side, measured inward from a corner.
/// Three separate reasons, and each one is a way this has gone wrong
/// before:
///
///   * Pixels do not survive a rotation. The same phone is a tall
///     screen and a wide one depending on how it is held, and a button
///     written down as "1900 px from the left" is a button off the
///     glass the first time it is turned.
///   * The shorter side rather than the window, because a phone held
///     sideways is twice as wide as it is tall. A thumb ring sized
///     against the long side is a ring the size of a fist.
///   * Inward from a corner rather than from the origin, because that
///     is what the player is actually arranging: how far the button is
///     from the corner their hand is wrapped around. Which corner is
///     part of the placement, so a button put on the right stays on
///     the right when the phone is turned.
///
/// The defaults reproduce, exactly, the layout that was computed in
/// code before this was arrangeable, so a player who never opens the
/// editor sees no change at all.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct TouchLayout {
    pub stick: Placement,
    /// One entry per `touch::Control`, in `Control::ALL` order.
    #[serde(deserialize_with = "buttons_of_any_length")]
    pub buttons: [Placement; TouchLayout::BUTTONS],
    /// **The player's own buttons**, each pressing the key of one of the
    /// game's bindings ([`Emits::Bound`]): "свои кнопки, эмулирующие
    /// клавиши ПК". A slot is in use while it is `shown`; an empty one is
    /// `Placement::default()`, which is switched off. They are slots
    /// `BUTTONS..SLOTS` of the glass (`TouchLayout::placement`).
    ///
    /// **Beside `buttons`, not more of them.** The shipped list is matched
    /// by what each button does (`laid_over_the_shipped`), so that a file
    /// from before a button was added still finds every button's place;
    /// the player's own laid in there would be leftovers taken for a
    /// renamed shipped button, and a shipped button added later would be
    /// handed the place of the first of them. Kept apart, each list means
    /// one thing.
    ///
    /// **A fixed array, not a `Vec`**, because the whole arrangement is
    /// `Copy` and is copied every frame the editor is open and into every
    /// `touch::Layout`: a `Vec` would make each of those a clone to
    /// remember and an allocation in the frame. Written to the file as a
    /// list of the ones in use, and left out while there are none, so a
    /// player who never adds a button has the file they had.
    #[serde(serialize_with = "custom_in_use", deserialize_with = "custom_of_any_length", skip_serializing_if = "no_custom")]
    pub custom: [Placement; TouchLayout::CUSTOM],
    /// **Where the gauges' panel stands on a phone**, when the player has
    /// moved it: `None` is the top-left corner it ships in
    /// (`hud::gauge_panel`).
    ///
    /// **In the arrangement, not in the style sheet**, which also moves the
    /// panel (`hud.gauges`) and which the interface editor writes: the sheet
    /// is the game's look, one for every player of a build, and authored at
    /// a desk; this is one player's hand, set on the glass among the thumbs
    /// it has to stay clear of. Kept with them so RESET puts it back with
    /// them, and so a phone turned round keeps it in its corner the way it
    /// keeps the buttons in theirs. Left out of the file while it is where
    /// it ships, so a player who never moves it has the file they had.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauges: Option<PanelAt>,
}

/// Where a panel that is not a button stands on the glass: its middle, in
/// from a corner, in fractions of the shorter side -- a `Placement` with no
/// size, because the panel's size is the HUD's to work out (it grows with
/// INTERFACE SIZE, and a thumb control does not).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PanelAt {
    pub corner: Corner,
    pub inset: (f32, f32),
}

/// Writes the player's own buttons as the list of those in use.
fn custom_in_use<S>(custom: &[Placement; TouchLayout::CUSTOM], serializer: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    use serde::ser::SerializeSeq;
    let mut seq = serializer.serialize_seq(None)?;
    for placement in custom.iter().filter(|p| p.shown) {
        seq.serialize_element(placement)?;
    }
    seq.end()
}

/// Whether there is nothing of the player's own to write.
fn no_custom(custom: &[Placement; TouchLayout::CUSTOM]) -> bool {
    custom.iter().all(|p| !p.shown)
}

/// Reads the player's own buttons, keeping every one that can be read.
///
/// **One button that cannot be read costs that button, not the file.** A
/// button names a binding by its name in the settings file (`rein`,
/// `eat`), and a binding can be retired -- `toggle_fog` and `throw` both
/// were. Read strictly, a file with a button for a retired binding would
/// not parse, and a settings file that does not parse is replaced by the
/// defaults whole: the language, the keys and the arrangement with it. So
/// each entry is tried on its own and one that does not read is passed
/// over. More than [`TouchLayout::CUSTOM`] in a hand-edited file keeps the
/// first ones.
fn custom_of_any_length<'de, D>(deserializer: D) -> Result<[Placement; TouchLayout::CUSTOM], D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Entry {
        Read(Placement),
        Unreadable(serde::de::IgnoredAny),
    }
    let listed: Vec<Entry> = Vec::deserialize(deserializer)?;
    let mut custom = [Placement::default(); TouchLayout::CUSTOM];
    let readable = listed.into_iter().filter_map(|entry| match entry {
        Entry::Read(placement) => Some(placement),
        Entry::Unreadable(_) => None,
    });
    for (slot, placement) in custom.iter_mut().zip(readable) {
        // In use because it was written, and never in the wheel: the
        // wheel's members are the shipped three, placed by the ring
        // (`touch::arrange_the_wheel`), and a player's button dragged into
        // it would be a button whose place nothing reads.
        *slot = Placement { shown: true, in_wheel: false, ..placement };
    }
    Ok(custom)
}

/// Reads the buttons out of a file that has more or fewer of them.
///
/// **A file saved before a button was added must still load.** serde reads
/// `[Placement; N]` as exactly N entries, so the day this array grew its
/// seventh member -- the journal's MAP -- every arrangement a player had
/// saved stopped parsing; and a settings file that does not parse is
/// replaced by defaults whole, which takes the language, the keys and the
/// sensitivity down with the buttons. So the list is read as a list and
/// laid over the arrangement that ships: what the file names keeps the
/// player's placement, and what it does not name comes out where it ships.
///
/// **Matched by what a button does, and only then by where it stood.** The
/// list used to be laid over the slots in order, which is right for as long
/// as buttons are only ever appended -- and the bow and the careful dig were
/// two buttons appended by two people and then folded into one
/// ([`Emits::Act`]). A file saved with nine buttons (the dig's at the end),
/// one saved with ten (the bow's and the shield's) and one with eleven all
/// have to come out with the act button where the player put it and the
/// shield where the player put *it*; by position, the ten-button file would
/// hand the shield's place to the act button. So each shipped slot first
/// takes the listed placement that does the same thing (the dig and the bow
/// both read as the act button -- see the aliases on it), and whatever in
/// the file does something no shipped slot does -- a key the player bound
/// to a button -- takes the slots left over, in order. (A file from before
/// a button said what it does reads every one as [`Emits::Mine`], which no
/// shipped slot is, so it is laid in order, as it always was.)
///
/// **A file with both, the bow's wins**: the eleven-button arrangement had
/// the dig's button before the bow's, and its place was the top corner
/// under the wheel, which crowded PACK at 1280x720 and INTERFACE SIZE 2.0
/// -- the act button lives in the bow's place, so an untouched eleven-button
/// file must come out with it there. Hence the last act button listed, not
/// the first.
fn buttons_of_any_length<'de, D>(deserializer: D) -> Result<[Placement; TouchLayout::BUTTONS], D::Error>
where
    D: serde::Deserializer<'de>,
{
    let listed: Vec<Placement> = Vec::deserialize(deserializer)?;
    Ok(laid_over_the_shipped(&listed))
}

/// See [`buttons_of_any_length`].
fn laid_over_the_shipped(listed: &[Placement]) -> [Placement; TouchLayout::BUTTONS] {
    let mut buttons = TouchLayout::default().buttons;
    let mut used = vec![false; listed.len()];
    let mut matched = [false; TouchLayout::BUTTONS];
    for (slot, button) in buttons.iter_mut().enumerate() {
        let same = |i: &usize| !used[*i] && listed[*i].emits == button.emits;
        let found = if button.emits == Emits::Act {
            (0..listed.len()).rev().find(same)
        } else {
            (0..listed.len()).find(same)
        };
        if let Some(index) = found {
            used[index] = true;
            matched[slot] = true;
            *button = listed[index];
        }
    }
    // What the player bound to something of their own, into the slots no
    // listed placement matched, in the order both were written. A second
    // act button (a file from the days there were two) is not one of
    // these: the one above is the one.
    //
    // **Nor is MAP, which no longer ships** (the book and the map are the
    // pack's buttons now -- see the note where it stood in
    // `TouchLayout::default`). Every file written while it shipped names
    // it, and as a leftover it would be laid into the first slot nothing
    // matched: in a file from before the shield, that is SHIELD's, and the
    // shield button would have pressed `M`. It is dropped instead, which is
    // what a retired button is.
    let retired = Emits::Key(crate::platform::Key::KeyM);
    let mut leftovers =
        (0..listed.len()).filter(|&i| !used[i] && listed[i].emits != Emits::Act && listed[i].emits != retired);
    for (slot, button) in buttons.iter_mut().enumerate() {
        if matched[slot] {
            continue;
        }
        match leftovers.next() {
            Some(index) => *button = listed[index],
            None => break,
        }
    }
    buttons
}

/// The corner a placement is measured from.
///
/// Not a decoration: it is what makes an arrangement mean the same
/// thing on a screen of another shape. A button two thumbs in from the
/// right edge is two thumbs in from the right edge on any phone; the
/// same button written as "nine tenths of the way across" drifts over
/// the glass as the screen gets wider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Corner {
    BottomLeft,
    BottomRight,
    TopLeft,
    TopRight,
}

impl Corner {
    /// Whether the horizontal inset counts from the left edge.
    pub fn counts_from_left(self) -> bool {
        matches!(self, Corner::BottomLeft | Corner::TopLeft)
    }

    /// Whether the vertical inset counts from the top edge.
    pub fn counts_from_top(self) -> bool {
        matches!(self, Corner::TopLeft | Corner::TopRight)
    }
}

/// What pressing a button on the glass sends.
///
/// **A key, not an action.** A button carries the key it emulates, and
/// the game below it never learns the press came from a thumb -- it
/// arrives through the same door a keyboard's does, at the same moment,
/// with the same release afterwards. That is what makes this worth
/// having: every binding the game already has works on a phone without
/// being taught to, and so does every one it grows later, and so does
/// anything a mod binds.
///
/// The cost, and it is a real one: a button emits `Space`, not "jump".
/// Rebind jump to G and a button set to `Space` stops jumping, exactly
/// as a keyboard with SPACE printed on it would. That is the honest
/// behaviour for something called an on-screen *key*, and the editor
/// shows the key's name on the button so the player can see what it is
/// rather than having to remember.
///
/// Mining and placing are the two exceptions and cannot be keys: they
/// are mouse buttons, and there is no key on any board that does them.
///
/// ## Why there is no button that changes with what you are looking at
///
/// It was asked for, and the complaint behind it is real: on glass a
/// short tap in the look area is both "put a block down" and "use the
/// thing in front of me", and which one a player gets depends on what
/// is under the crosshair. One button that said OPEN at a chest and
/// LIGHT at a hearth would take the guessing away.
///
/// It was not built, and the reason is that the ambiguity is not the
/// phone's. A mouse has exactly the same one: the right button is
/// use-or-place and the *server* decides which, from the block. A
/// thumb button that sent anything else would be a second set of rules
/// for touching the world, living on one platform -- which is the one
/// thing the note at the top of `platform::touch` says must not happen:
/// a control scheme nobody can test daily stays working only by
/// producing exactly the state a keyboard and mouse produce. If the
/// ambiguity is worth removing it is worth removing in
/// `primitive_shared`, for both hands at once.
///
/// What would genuinely help a thumb is the *label* -- knowing before
/// the tap that it is about to open a chest rather than place a plank.
/// That needs a name for every block worth interacting with, and names
/// are translated: they live in `ui::lang`, which is not somewhere a
/// control scheme should be adding entries to on its own initiative.
/// That is the shape the feature should come back in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
pub enum Emits {
    /// The left mouse button, held.
    ///
    /// The default because a `Placement` needs one and mining is the
    /// first thing anybody does in this game.
    #[default]
    Mine,
    /// The right mouse button.
    Place,
    /// A key, pressed when the thumb lands and released when it lifts.
    Key(crate::platform::Key),
    /// Opens the wheel: the buttons marked [`Placement::in_wheel`] come
    /// out around this one, and go away again when one is pressed.
    ///
    /// **Not a key, and it cannot be one.** Everything else here is a
    /// thing the game already understands arriving through the door a
    /// keyboard uses; this one is about the glass itself -- which
    /// controls are on it -- and there is nothing downstream to send.
    /// It is the price of the wheel: one `Emits` the game's own event
    /// path ignores. See `platform::touch::Touch::wheel_is_open`.
    More,
    /// **The shield, held up for as long as the thumb is on it.** Not a key:
    /// on a keyboard the shield is V (`keybinds::Action::Guard`), and a
    /// button that emitted V would stop raising the shield the day the
    /// player moved it -- which is fine for a key the player chose and wrong
    /// for a button that exists *because* of the shield. Read by the arms as
    /// a level (`frame::arms::Thumbs`), and **on the glass only while there
    /// is a shield in the belt** (`touch::Touch::set_holding`).
    Guard,
    /// **The crouch, toggled** (`physics::Player::crouch_key`): the rein key
    /// on foot, under a thumb. Not `Key(C)` for `Guard`'s reason -- a
    /// button that sent C would stop crouching the day the player moved the
    /// crouch to another key -- so it sends whatever the rein key is bound
    /// to (`frame::events::glass_button_event`). Off the glass in the
    /// saddle (`touch::Holding::riding`), where the act button is the rein.
    Crouch,
    /// **The act button: the bow, or the careful dig, by what is at hand**
    /// (`platform::touch::ActOnGlass`).
    ///
    /// * **A bow in the hand: BOW.** Held draws, lifted looses, aimed where
    ///   the camera looks, and a thumb that slides while it holds turns the
    ///   camera -- so one finger draws, aims and shoots (`touch::aims`).
    /// * **No bow, and the crosshair on something that can be dug up whole
    ///   (`garden::uproots`): DIG UP.** Held, it is the mouse's left button
    ///   with the sprint key down, as one thumb -- the plant comes up whole,
    ///   root and clod, in three times the swing -- and it counts only while
    ///   the plant is there (`Touch::is_uprooting`), so the held thumb does
    ///   not go on into the turf once the plant is out.
    /// * **In the saddle, no bow: REIN** -- the rein key under a thumb: a walk
    ///   with the stick pushed, and off the horse with it standing. **On foot
    ///   at a horse wearing saddlebags: BAGS**, which opens them
    ///   (`touch::ActOnGlass::Rein`, `ActOnGlass::Bags`). Before these a
    ///   rider on a phone could not get down at all.
    /// * **The crosshair on a thing lying or an arrow in a tree: PICK UP**,
    ///   the pick-up key under a thumb (`touch::ActOnGlass::PickUp`).
    /// * **None of them: off the glass.**
    ///
    /// **One button and not two**, because the two could not both have a
    /// place under the aiming thumb. They were made apart, in the same days,
    /// and landed on the same spot beside JUMP. Moved apart, they did not
    /// fit: on a 1280x720 screen at INTERFACE SIZE 2.0 the right-hand edge
    /// is spoken for from top to bottom -- the dig's button a row above
    /// SHIELD (column 1, row 2 from the bottom corner) crowded SHIELD, and in
    /// the top corner under the wheel's `...` (column 0, row 1) it crowded
    /// PACK, which the lift off the bar had raised to meet it. And the two never mean something at once: a careful dig
    /// with a bow in the hand digs with nothing, and a plant in the
    /// crosshair while drawing is a plant behind the deer. So the one place
    /// holds whichever is at hand, and the role a thumb pressed is the role
    /// it keeps until it lifts -- a draw that swings across a fern is still
    /// a draw.
    ///
    /// **Read from files that had either**: `Draw` (the bow's own button)
    /// and `Uproot` (the dig's) both come in as this, so an arrangement
    /// saved with one of them keeps its place (`buttons_of_any_length`).
    #[serde(alias = "Draw", alias = "Uproot")]
    Act,
    /// **The key of one of the game's bindings, whatever key that is now**
    /// -- what the player's own buttons press ([`TouchLayout::custom`]).
    ///
    /// Pressed when the thumb lands and released when it lifts, sent down
    /// the very path a keyboard's key takes (`frame::events::
    /// glass_button_event`): a held binding (sprint, free look) is held for
    /// as long as the thumb is, a toggled one (the crouch, the stats)
    /// toggles, and nothing about either is written a second time here.
    ///
    /// **The binding, not the key it had when the button was made**, for
    /// [`Emits::Crouch`]'s reason: the button is chosen from a list of what
    /// the game does and is labelled with it, so a button that said EAT and
    /// went on pressing F after eating moved to another key would be a
    /// label that lies. A shipped `Key` button is the other honest choice
    /// -- it says the key it presses -- and stays as it was.
    ///
    /// Rejected: **a button per action, each doing its action itself**
    /// (eat the selected slot, open the map). That is a second copy of
    /// every rule the keyboard path already carries -- when eating is
    /// allowed, what the drop key held does, which screen a key may open
    /// over which -- and the copy is the one nobody plays on a desktop,
    /// so it is the one that drifts. A key down and a key up cannot drift.
    Bound(crate::ui::keybinds::Action),
}

impl Emits {
    /// What is printed on the button.
    ///
    /// **What it does, where the key name would not say it.** The rule
    /// used to be "the key's own label", on the argument that the key
    /// is the one name a player already knows -- and that is true of a
    /// player with a keyboard. On glass there is no keyboard to know:
    /// `ESC` is not a thing a phone has, and the two keys a touch
    /// player most needs are exactly the two whose names mean nothing
    /// to them. So the buttons that stand for a *place to go* are
    /// named for the place.
    ///
    /// A word rather than a picture, still: a glyph would need
    /// inventing for every key and the font carries ASCII, Cyrillic and
    /// the Polish diacritics and nothing to invent one out of. See
    /// `texture::GLYPHS`.
    ///
    /// Anything else falls back to the key's name, which is right for
    /// the keys a player chose themselves.
    pub fn label(self) -> &'static str {
        use crate::platform::Key;
        match self {
            Emits::Mine => "MINE",
            Emits::Place => "PLACE",
            Emits::Key(Key::Escape) => "MENU",
            Emits::Key(Key::Enter) => "CHAT",
            Emits::Key(Key::Space) => "JUMP",
            Emits::Key(Key::KeyI) => "PACK",
            Emits::Key(Key::KeyM) => "MAP",
            Emits::Key(Key::KeyB) => "RECIPES",
            // **"SHIFT" rather than the key's own "L SHIFT".** There is
            // no left and right shift on glass -- there is one button --
            // and a name that says there are two is a name that makes a
            // player look for the other. The word itself stays English
            // in every language (see `label_in`); it is the one modifier every
            // phone keyboard also calls SHIFT, so it is not a word only
            // a desktop player knows. See [`Emits::label`] on why a
            // picture was not an option.
            Emits::Key(Key::ShiftLeft) => "SHIFT",

            // Three dots, because that is what the gesture is: there
            // is more here, and it is not worth a button each. The
            // font has a full stop and no ellipsis glyph -- see
            // `texture::GLYPHS` -- so it is three of them.
            Emits::More => "...",
            Emits::Guard => "SHIELD",
            Emits::Crouch => "CROUCH",
            Emits::Act => "BOW/DIG UP",
            Emits::Bound(action) => action.short_label(crate::ui::lang::Language::English),
            Emits::Key(key) => crate::ui::keybinds::key_name(key),
        }
    }

    /// What is printed on the button, in the player's language.
    ///
    /// **The places are words, so they are translated.** [`Emits::label`]
    /// is the English, and it was all the glass ever said: a phone set to
    /// Russian -- the language this game is most played in on a phone --
    /// showed `PACK`, `MAP` and `JUMP` over a pack screen headed
    /// `ИНВЕНТАРЬ` and a map tab called `КАРТА`. The same place named in
    /// two languages is two places to a player who reads one of them.
    /// What stays is what is a key's name rather than a word: `SHIFT`
    /// (see the note in `label`), the dots, and any key a player chose.
    pub fn label_in(self, language: crate::ui::lang::Language) -> &'static str {
        use crate::platform::Key;
        use crate::ui::lang::Msg;
        let msg = match self {
            Emits::Mine => Msg::ThumbMine,
            Emits::Place => Msg::ThumbPlace,
            Emits::Key(Key::Escape) => Msg::ThumbMenu,
            Emits::Key(Key::Enter) => Msg::ThumbChat,
            Emits::Key(Key::Space) => Msg::ThumbJump,
            Emits::Key(Key::KeyI) => Msg::ThumbPack,
            Emits::Key(Key::KeyM) => Msg::ThumbMap,
            Emits::Key(Key::KeyB) => Msg::ThumbRecipes,

            Emits::Guard => Msg::ThumbGuard,
            Emits::Crouch => Msg::ThumbCrouch,
            Emits::Act => Msg::ThumbAct,
            // The binding's short name in the player's language: a word
            // for what it does, because the player chose it by that word.
            Emits::Bound(action) => return action.short_label(language),
            _ => return self.label(),
        };
        language.text(msg)
    }
}

impl Emits {
    /// What is printed on the button **now**: the act button by the role it
    /// has on the glass (`platform::touch::ActOnGlass`), everything else as
    /// [`Emits::label_in`]. The act button with no role yet -- the editor,
    /// which shows the one button that is both -- says both.
    pub fn label_as(self, act: crate::platform::touch::ActOnGlass, language: crate::ui::lang::Language) -> &'static str {
        use crate::platform::touch::ActOnGlass;
        use crate::ui::lang::Msg;
        match (self, act) {
            (Emits::Act, ActOnGlass::Bow) => language.text(Msg::ThumbDraw),
            (Emits::Act, ActOnGlass::Uproot) => language.text(Msg::ThumbUproot),
            (Emits::Act, ActOnGlass::Rein) => language.text(Msg::ThumbRein),
            (Emits::Act, ActOnGlass::Bags) => language.text(Msg::ThumbBags),
            (Emits::Act, ActOnGlass::Throw) => language.text(Msg::ThumbThrow),
            (Emits::Act, ActOnGlass::PickUp) => language.text(Msg::ThumbPickUp),
            (Emits::Act, ActOnGlass::Cleaver) => language.text(Msg::ThumbCleaver),
            (Emits::Act, ActOnGlass::Work) => language.text(Msg::ThumbWork),
            _ => self.label_in(language),
        }
    }
}

/// One control: where its middle is, how big it is, and whether it is
/// on the glass at all.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct Placement {
    pub corner: Corner,
    /// Middle of the control, in from `corner` on each axis.
    pub inset: (f32, f32),
    pub width: f32,
    pub height: f32,
    /// Whether it is drawn and can be pressed.
    ///
    /// A hidden control is not a deleted one: its place, size and key
    /// are kept, so switching it back on brings it back as it was
    /// rather than as a default the player has to set up again.
    pub shown: bool,
    /// What this button sends. Ignored for the stick, which sends a
    /// direction rather than a press.
    #[serde(default)]
    pub emits: Emits,
    /// Whether this button lives inside the wheel rather than on the
    /// glass.
    ///
    /// A wheel member is drawn and pressed only while the wheel is
    /// open, and **its own `corner` and `inset` are not read**: the
    /// wheel decides where its members go, because the one thing that
    /// makes a wheel a wheel is that the members are arranged around
    /// its middle. The size is still the member's own, so a player who
    /// wants a bigger MENU gets one.
    ///
    /// This is what the wheel buys: three buttons that a player wants
    /// a few times an hour used to stand along the top edge for the
    /// whole game. See `platform::touch::Layout::for_size`.
    #[serde(default)]
    pub in_wheel: bool,
}

impl Default for Placement {
    fn default() -> Self {
        Self {
            corner: Corner::BottomRight,
            inset: (0.15, 0.15),
            width: 0.18,
            height: 0.18,
            shown: false,
            emits: Emits::Mine,
            in_wheel: false,
        }
    }
}

impl Placement {
    /// Half the width and half the height, which is what every
    /// hit-test and every clamp actually wants.
    pub fn half(&self) -> (f32, f32) {
        (self.width / 2.0, self.height / 2.0)
    }

    /// Whether two placements are the same one. See
    /// [`TouchLayout::same_as`] for why the comparison is exact.
    #[allow(clippy::float_cmp)]
    fn same_as(&self, other: &Self) -> bool {
        self.corner == other.corner
            && self.inset == other.inset
            && self.width == other.width
            && self.height == other.height
            && self.shown == other.shown
            && self.emits == other.emits
            && self.in_wheel == other.in_wheel
    }
}

impl Default for TouchLayout {
    fn default() -> Self {
        // The layout the game shipped with, which used to be worked out
        // in code: a ring 0.16 of the short side across with a 0.06
        // margin, and a column of 0.09-radius buttons 2.3 radii apart
        // up the right edge. Written out here so the arrangement has
        // somewhere to start and RESET has somewhere to go back to.
        const MARGIN: f32 = 0.06;
        const RING: f32 = 0.16;
        const BUTTON: f32 = 0.09;
        /// Middle to middle, between two buttons in a column.
        ///
        /// **Widened from 2.3 radii, and the reason is what is drawn
        /// rather than what is hit-tested.** At 2.3 the boxes stood 33
        /// px apart on the phone this is played on, and the two frames
        /// -- each drawn a stroke and a half outside its own box, see
        /// `hud::frame_overhang` -- closed all but six of that. A player
        /// sent a picture of the result: three buttons that read as one
        /// bar with words running into the lines between them.
        const GAP: f32 = BUTTON * 2.6;
        /// How big a wheel member is against a button on the glass.
        ///
        /// Smaller, and it buys the wheel its room: the ring has to be
        /// wide enough that the members clear each other, so the ring
        /// grows with the member, and a wheel of full-sized buttons
        /// reaches far enough down from the corner to meet the buttons
        /// the hotbar has pushed up. Still most of two fingers across
        /// on the screen this was cut for -- `widgets::FINGER` is 0.075
        /// of the shorter side and this is 0.144 of it.
        const WHEEL_BUTTON: f32 = BUTTON * 0.8;
        /// ...and how big the modifier is, which is smaller again.
        ///
        /// **Because of the band it has to fit in, not because it
        /// matters less.** It stands on the left edge, above the stick,
        /// and the two rules that bracket it leave 0.14 of the shorter
        /// side between them: `touch::crowds` keeps it clear of the
        /// ring, and
        /// `the_buttons_pressed_while_moving_are_the_ones_under_the_thumb`
        /// keeps every mid-stride control inside the bottom 55% of the
        /// glass, which is how far a thumb swinging from the corner
        /// actually reaches. Still 141 px on the 2712x1220 phone this
        /// was cut for -- 57 dp, above the 44 dp that every platform
        /// calls the smallest honest target, and wider than
        /// `widgets::FINGER` is.
        const MOD_BUTTON: f32 = 0.058;

        use crate::platform::Key;

        // ## Where each button goes, and why not all in one corner
        //
        // **A button pressed while moving and a button that stops the
        // game do not belong in the same place.** They were all stacked
        // into the bottom-right block, which is exactly where the right
        // thumb lives: that thumb is resting on the glass to mine and
        // tapping it to place (see `touch::Touch::is_mining`), so chat
        // and the pause menu sat under the finger doing the playing.
        // Opening a text box by mis-aiming a swing is worse than having
        // no button at all.
        //
        // So the corner nearest the thumb holds only what is wanted
        // *mid-stride*, and everything that takes the player out of the
        // world is put along the top edge, where no thumb rests and
        // nothing is aimed. Reaching them means letting go and reaching
        // -- which is the right cost for an action that was going to
        // interrupt the game anyway.
        //
        // The top row is on the right rather than the left because the
        // left is where the debug overlay writes, and a button under a
        // wall of text is a button nobody can read.
        //
        // ## ...and why that row is now one button
        //
        // Three buttons stood along the top edge for the whole game to
        // answer three things a player does a few times an hour. On a
        // 2712x1220 phone that is 3 x 220 px of world behind glass,
        // permanently, for the pause menu, the chat box and a debug
        // readout. They are now *in* the wheel: one `...` where the row
        // began, and the three come out around it when it is pressed.
        //
        // The rule for what belongs in there is the one the arrangement
        // already draws a line along: a control wanted mid-stride is on
        // the glass, and a control that takes the player out of the
        // world can cost an extra tap, because it was going to
        // interrupt them anyway.
        struct Spot {
            emits: Emits,
            corner: Corner,
            /// In from that corner, in short sides, middle of the
            /// button. Not read for a wheel member -- see
            /// `Placement::in_wheel` -- and written down all the same,
            /// so that switching one out of the wheel puts it
            /// somewhere rather than at the origin.
            inset: (f32, f32),
            in_wheel: bool,
            /// Half the side of the button.
            ///
            /// **A field rather than "wheel members are smaller".** The
            /// size used to be worked out from `in_wheel` alone, which
            /// was true of every button there was and stopped being true
            /// with the modifier: it is on the glass and it is small,
            /// because the band it has to fit in is narrow. A rule that
            /// happens to hold is a rule that breaks silently.
            radius: f32,
        }
        let spots = [
            // Under the thumb: jump, and the pack directly above it.
            Spot {
                emits: Emits::Key(Key::Space),
                corner: Corner::BottomRight,
                inset: (MARGIN + BUTTON, MARGIN + BUTTON),
                in_wheel: false,
                radius: BUTTON,
            },
            Spot {
                emits: Emits::Key(Key::KeyI),
                corner: Corner::BottomRight,
                inset: (MARGIN + BUTTON, MARGIN + BUTTON + GAP),
                in_wheel: false,
                radius: BUTTON,
            },
            // The wheel itself, where the top row used to start.
            Spot {
                emits: Emits::More,
                corner: Corner::TopRight,
                inset: (MARGIN + BUTTON, MARGIN + BUTTON),
                in_wheel: false,
                radius: BUTTON,
            },
            // Inside it, in the order they are wanted. Where they were
            // is kept, so a player who takes one out of the wheel gets
            // the old top row back a button at a time.
            Spot {
                emits: Emits::Key(Key::Escape),
                corner: Corner::TopRight,
                inset: (MARGIN + BUTTON + GAP, MARGIN + BUTTON),
                in_wheel: true,
                radius: WHEEL_BUTTON,
            },
            Spot {
                emits: Emits::Key(Key::Enter),
                corner: Corner::TopRight,
                inset: (MARGIN + BUTTON + GAP * 2.0, MARGIN + BUTTON),
                in_wheel: true,
                radius: WHEEL_BUTTON,
            },
            Spot {
                emits: Emits::Key(Key::F3),
                corner: Corner::TopRight,
                inset: (MARGIN + BUTTON + GAP * 3.0, MARGIN + BUTTON),
                in_wheel: true,
                radius: WHEEL_BUTTON,
            },
            // **There was a MAP here**, on the top edge beside the wheel
            // and not in it (a fourth member breaks the wheel -- it put F3
            // under the mining thumb on a 2712x1220 phone). It was the
            // journal's one door on a phone, and it stood on the glass only
            // while a map was in the pack, so a player with no map had no
            // way to the recipe book at all. The book and the map are
            // buttons in the pack's title band now
            // (`inventory_screen::journal_button_rect`), with or without a
            // map. A saved arrangement that still names MAP is read
            // without it: see `laid_over_the_shipped`. The place it stood
            // is RECIPES' now -- the last spot in this list, for the reason
            // written there.
            // ## Shift, held -- "добавь эмуляцию shift путем удерживания"
            //
            // Shift is not one thing in this game. It sprints, it drops
            // a whole stack instead of one, it lays a log on a pile
            // rather than placing it, it sends a stack across a chest
            // and it is how a flying player goes down. A phone had one
            // of those five: a thumb pushed to the rim of the stick
            // runs (`touch::Touch::stick_sprinting`). The other four
            // needed a key that no glass has, so they could not be
            // asked for at all.
            //
            // ### Why a button that is held, and not a gesture
            //
            // Because a modifier *is* a held thing, and every other
            // finger on this glass is already spoken for. A long press
            // on the stick is what walking looks like -- a thumb pushed
            // out and kept there for as long as the walk lasts -- so a
            // hold there would sprint-modify every journey longer than
            // half a second and leave no way to simply walk. A long
            // press in the look area is already the pick swinging, and
            // it is the one gesture a player holds for whole seconds. A
            // second finger, which is what shift is on the menus
            // (`touch::Chord::Quick`), has nothing to land on in the
            // world: the glass there is divided into zones that must
            // not overlap, and the two halves are the stick and the
            // aim. A button is the only place left, and a button held
            // down is exactly what the player asked for.
            //
            // A latch -- tap once, stays on -- was the other candidate
            // and is refused for the reason `Hit::Released` exists: a
            // modifier that outlives the finger holding it is a key
            // stuck down, and the player finds out about it three
            // actions later, when the log they meant to place has gone
            // onto a pile instead.
            //
            // ### Why above the stick, on the left
            //
            // Because what it modifies is a *tap by the other thumb*.
            // Sprinting is the one use the phone already had; the four
            // it did not are all "hold shift and then do something",
            // and the something is placing, dropping or moving a stack
            // -- all of them the right thumb's. So the modifier goes
            // under the left thumb, which is the one free at that
            // moment, and it goes above the stick because the stick
            // owns the corner: a control in the bottom-left corner is a
            // control a walking thumb is already sitting on.
            //
            // It is not on the right, beside JUMP and PACK, for the
            // same reason the arrangement keeps the chat button off
            // that corner: that thumb is resting on the glass to mine,
            // and a button under it is a button pressed by a mis-aimed
            // swing. Here a mis-aim costs a modifier nobody asked for;
            // there it would cost the swing itself.
            //
            // Its state is the frame and the word, drawn bright while
            // it is down (`hud::touch_controls`, `EDGE_PRESSED`), which
            // is how every other button on the glass says the same
            // thing.
            Spot {
                emits: Emits::Key(Key::ShiftLeft),
                corner: Corner::BottomLeft,
                // Clear of the stick's *drawn* edge, which is a stroke
                // and a half outside its box on every side -- the sum
                // `touch::crowds` uses, so what ships cannot be an
                // arrangement the game's own rule calls crowded.
                inset: (
                    MARGIN + MOD_BUTTON,
                    MARGIN
                        + RING * 2.0
                        + crate::ui::hud::frame_overhang(RING)
                        + crate::ui::hud::frame_overhang(MOD_BUTTON)
                        + 0.02
                        + MOD_BUTTON,
                ),
                in_wheel: false,
                radius: MOD_BUTTON,
            },
            // ## The crouch -- "сделай функцию присесть на c"
            //
            // **Beside SHIFT, at its size, and not beside JUMP**, where it
            // was first asked to stand. Every spot round JUMP is spoken for
            // and written down where it is: the column beside it is the act
            // button and the shield, the row over PACK is past the 55% a
            // thumb swinging from the corner reaches
            // (`the_buttons_pressed_while_moving_are_the_ones_under_the_thumb`),
            // and the column beyond is the stick's ring on a phone held
            // upright. Beside SHIFT it is with the other thing that changes
            // how the body walks, under the thumb that walks: a crouch is
            // toggled, so the left thumb leaves the stick for a tap and is
            // back on it at once -- and the right thumb, which aims and
            // digs, never has to come off what it is doing to stalk.
            Spot {
                emits: Emits::Crouch,
                corner: Corner::BottomLeft,
                inset: (
                    MARGIN + MOD_BUTTON * 3.0 + crate::ui::hud::frame_overhang(MOD_BUTTON) * 2.0 + 0.03,
                    MARGIN
                        + RING * 2.0
                        + crate::ui::hud::frame_overhang(RING)
                        + crate::ui::hud::frame_overhang(MOD_BUTTON)
                        + 0.02
                        + MOD_BUTTON,
                ),
                in_wheel: false,
                radius: MOD_BUTTON,
            },
            // ## The shield, and the act button: beside the thumb that fights
            //
            // **On the glass only while there is something to raise, to draw
            // or to dig up** (`touch::Touch::set_holding`,
            // `Touch::set_uproot_here`): a shield in the belt puts SHIELD up,
            // a bow in the hand puts BOW up, a plant in the crosshair with no
            // bow puts DIG UP in the bow's place (`Emits::Act`, which says
            // why they are one), and without them the glass is as it was.
            // Beside JUMP and PACK rather than on the left, because both
            // *aim* -- a thumb on them turns the camera as it holds
            // (`touch::aims`) -- and aiming is the right thumb's work: the
            // left keeps the stick, so a player can back away from a wolf
            // with the shield up, or stand and draw with the other.
            // In the column beside JUMP's, BOW level with it and SHIELD
            // level with PACK, at the spacing the column already keeps. Not
            // a column further in: on a phone held upright that is the
            // stick's ring (`no_two_controls_are_drawn_on_top_of_one_another`).
            Spot {
                emits: Emits::Act,
                corner: Corner::BottomRight,
                inset: (MARGIN + BUTTON + GAP, MARGIN + BUTTON),
                in_wheel: false,
                radius: BUTTON,
            },
            Spot {
                emits: Emits::Guard,
                corner: Corner::BottomRight,
                inset: (MARGIN + BUTTON + GAP, MARGIN + BUTTON + GAP),
                in_wheel: false,
                radius: BUTTON,
            },
            // ## The recipe book, on the glass from the first minute
            //
            // "I found out you get the recipe book only after you get the
            // map" -- a phone player on itch, on 1.5.1, where the one door
            // to the journal on glass was MAP and it stood only while a map
            // was carried. The pack's title band (RECIPES, MAP --
            // `inventory_screen::journal_button_rect`) fixed the reaching
            // and not the finding: a door inside another screen is a door a
            // player has to be told about, and nothing told them. A desktop
            // player has B from the first second; this is the phone's B.
            //
            // **Where MAP stood, and for MAP's argument**: the top edge
            // beside the wheel and not in it (a fourth member breaks the
            // wheel -- it put F3 under the mining thumb on a 2712x1220
            // phone), out of the way of both thumbs, because opening the
            // book takes the player out of the world anyway. An open wheel
            // takes it off the glass while it is out (`yield_to_the_wheel`).
            //
            // **Always on the glass**, unlike MAP: the book is there for a
            // player who has held nothing (it lists what a stone and a
            // stick lead to), so there is no state in which this button
            // answers nothing -- which was the whole complaint against a
            // MAP without a map.
            //
            // **The book and not the journal's last page.** The key is B,
            // the recipe key, so the button opens the book whatever page was
            // read last; the map is a tab away inside it for a player who
            // has one.
            //
            // **Last in this list**, because a saved arrangement from
            // before it has nine buttons and is laid over these slots
            // (`laid_over_the_shipped`): the slot nothing in the file
            // matches is this one, and it comes in where it ships.
            Spot {
                emits: Emits::Key(Key::KeyB),
                corner: Corner::TopRight,
                inset: (MARGIN + BUTTON + GAP, MARGIN + BUTTON),
                in_wheel: false,
                radius: BUTTON,
            },
        ];

        let mut buttons = [Placement::default(); Self::BUTTONS];
        for (button, spot) in buttons.iter_mut().zip(spots) {
            let side = spot.radius * 2.0;
            *button = Placement {
                corner: spot.corner,
                inset: spot.inset,
                width: side,
                height: side,
                shown: true,
                emits: spot.emits,
                in_wheel: spot.in_wheel,
            };
        }

        Self {
            stick: Placement {
                corner: Corner::BottomLeft,
                inset: (MARGIN + RING, MARGIN + RING),
                width: RING * 2.0,
                height: RING * 2.0,
                shown: true,
                // Unread: the stick reports a direction, not a press.
                // It is here because a placement is one shape, and a
                // shape with a hole in it for one case is a shape every
                // reader has to check.
                emits: Emits::Mine,
                in_wheel: false,
            },
            buttons,
            // None of the player's own: what ships is what shipped.
            custom: [Placement::default(); Self::CUSTOM],
            // The gauges where they ship (`hud::gauge_panel`).
            gauges: None,
        }
    }
}

impl TouchLayout {
    /// One placement per `touch::Control`. Indexed against
    /// `Control::ALL`, which nothing in the type system enforces, so a
    /// test in `touch` checks the two agree.
    pub const BUTTONS: usize = 11;

    /// How many buttons of their own a player may add.
    ///
    /// **Eight, because of the glass, not the list.** Every button is a
    /// piece of the world the player cannot see past (the note on
    /// `platform::touch::Slot`), and the shipped arrangement already has
    /// eleven. Eight at their starting size (`touch::NEW_BUTTON_SIDE`) all
    /// find room below the arrangement screen's own band on every phone
    /// held sideways up to INTERFACE SIZE 1.5 -- a test says so
    /// (`every_new_button_of_the_players_own_crowds_nothing_and_stays_below_the_editors_band`)
    /// -- and every one of them is a hole in the look area, the middle of
    /// the glass where they go. It is also enough for every binding a phone has no
    /// other door to (eat, drop, pick up, whistle, free look, sprint, the
    /// HUD, the give page) -- and a player who wants more than that is
    /// building a keyboard, which a phone already has.
    pub const CUSTOM: usize = 8;

    /// Every slot on the glass: the shipped buttons, then the player's own.
    pub const SLOTS: usize = Self::BUTTONS + Self::CUSTOM;

    /// The placement in a slot, shipped or the player's own.
    ///
    /// **One way to look a slot up**, so a slot number from
    /// `touch::Layout::button_at` -- which counts across both lists --
    /// can never be read against the shipped list alone and land on the
    /// wrong button, or off the end of it.
    pub fn placement(&self, slot: usize) -> &Placement {
        if slot < Self::BUTTONS {
            &self.buttons[slot]
        } else {
            &self.custom[slot - Self::BUTTONS]
        }
    }

    /// [`TouchLayout::placement`], to change.
    pub fn placement_mut(&mut self, slot: usize) -> &mut Placement {
        if slot < Self::BUTTONS {
            &mut self.buttons[slot]
        } else {
            &mut self.custom[slot - Self::BUTTONS]
        }
    }

    /// Whether a slot is one of the player's own buttons, in use.
    pub fn is_custom(&self, slot: usize) -> bool {
        (Self::BUTTONS..Self::SLOTS).contains(&slot) && self.placement(slot).shown
    }

    /// How many of the player's own buttons are in use.
    pub fn custom_count(&self) -> usize {
        self.custom.iter().filter(|p| p.shown).count()
    }

    /// Puts one of the player's own buttons into the first free slot,
    /// answering which slot -- or `None` when all [`TouchLayout::CUSTOM`]
    /// are taken. Where it stands is the caller's to choose
    /// (`touch::room_for`): this is only the bookkeeping.
    pub fn add_custom(&mut self, placement: Placement) -> Option<usize> {
        let free = self.custom.iter().position(|p| !p.shown)?;
        self.custom[free] = Placement { shown: true, in_wheel: false, ..placement };
        Some(Self::BUTTONS + free)
    }

    /// Takes one of the player's own buttons off the glass for good.
    ///
    /// **Removed, not hidden** -- unlike a shipped button, whose `shown`
    /// keeps its place for when it is switched back on. A button the
    /// player made and then threw away has no place worth keeping, and a
    /// hidden one would still take one of the eight slots. A shipped slot
    /// is refused: those are switched off, never removed.
    pub fn remove_custom(&mut self, slot: usize) -> bool {
        if !self.is_custom(slot) {
            return false;
        }
        *self.placement_mut(slot) = Placement::default();
        true
    }

    /// Whether two arrangements are the same one.
    ///
    /// Exact float equality, deliberately. The question is not "are
    /// these near enough" but "did the player just move something",
    /// and both sides of the comparison are the *same* numbers copied
    /// -- never two results of arithmetic that ought to agree. A
    /// tolerance here would swallow the smallest nudge the editor can
    /// make, which is exactly the nudge someone lining a button up
    /// with their thumb is making.
    pub fn same_as(&self, other: &Self) -> bool {
        self.stick.same_as(&other.stick)
            && self
                .buttons
                .iter()
                .zip(other.buttons.iter())
                .all(|(a, b)| a.same_as(b))
            && self
                .custom
                .iter()
                .zip(other.custom.iter())
                .all(|(a, b)| a.same_as(b))
            && self.gauges == other.gauges
    }

}

/// See-through near and solid past six chunks: see
/// `ClientSettings::transparent_leaves_chunks` for the arithmetic.
fn default_transparent_leaves_chunks() -> i32 {
    6
}

/// The stops the see-through leaves row walks, in chunks: solid
/// everywhere, then out to eight and no further.
///
/// **Eight is the ceiling, and ULTRA's step too.** There were three more
/// stops, twelve, sixteen and no limit, and ULTRA stood on the last: the
/// owner's wood at ULTRA spent 4.8 ms of a 7.7 ms frame in the cut-out
/// pass (`frame_bench`, GTX 1050 Ti, 1080p, MSAA 4), most of it far crowns
/// whose holes are under a pixel past six chunks (`lod::CROWN_INSIDES_CHUNKS`
/// has the arithmetic). Offered the trade, the owner chose it: "поставь
/// лимит до 8 чанков". A saved file with twelve, sixteen or no limit is
/// read as eight (`nearest_stop` in `sanitize`).
pub const TRANSPARENT_LEAVES_STOPS: [i32; 6] = [0, 2, 3, 4, 6, 8];

fn default_relief_chunks() -> i32 {
    // A phone opens on LOW, and LOW's line is two chunks for the plants'
    // sake (see `Preset::Low`); a fresh settings file must agree with the
    // preset it opens on, or the row reads CUSTOM before anyone touched it.
    if cfg!(target_os = "android") {
        2
    } else {
        crate::engine::lod::RELIEF_CHUNKS
    }
}

fn default_grass_reach() -> crate::engine::meadow::Reach {
    if cfg!(target_os = "android") {
        crate::engine::meadow::Reach::Off
    } else {
        crate::engine::meadow::Reach::Middle
    }
}

fn default_wind_sway() -> crate::engine::sway::Sway {
    if cfg!(target_os = "android") {
        crate::engine::sway::Sway::Off
    } else {
        crate::engine::sway::Sway::Full
    }
}

/// The stops the relief row walks, in chunks: flat everywhere, then out
/// to eight. See `ClientSettings::relief_chunks` for why no further.
pub const RELIEF_STOPS: [i32; 6] = [0, 2, 3, 4, 6, 8];

/// The stop in `stops` nearest `value`. A settings file is user input,
/// and a line at seven chunks is a line the row can neither show nor
/// step from.
fn nearest_stop(stops: &[i32], value: i32) -> i32 {
    stops
        .iter()
        .copied()
        .min_by_key(|stop| (i64::from(*stop) - i64::from(value)).abs())
        .unwrap_or(0)
}

/// What the presets from MEDIUM up ask for: four samples on a desktop, two
/// on a phone.
///
/// **Measured on the owner's Adreno 710** (2026-10-30, the same world and
/// seat, 60 s a run): one sample 57 fps and a 17.6 ms frame, two samples 57
/// and 17.7 ms, four samples 45 fps and 21.9 ms -- the solid pass alone 4.4
/// ms dearer. A tile GPU resolves two samples in its own memory for next to
/// nothing and pays for four, so a preset that meant "a bit nicer" was
/// costing a phone ten frames a second. The row still goes to four for a
/// player who asks; only what a preset picks for them moved.
const PRESET_MSAA: u32 = if cfg!(target_os = "android") { 2 } else { 4 };

/// Four on a desktop, off on a phone.
///
/// It is not free, which is what the old comment on the field
/// ("free on anything with a discrete GPU") had wrong. The same scene
/// on a GTX 1050 Ti at 1600x900 with MSAA already off, four samples
/// against one:
///
/// ```text
///            gpu     solid  cutout   fps
/// aniso 4    0.692   0.264  0.279    845
/// aniso 1    0.615   0.240  0.233    920
/// ```
///
/// Eleven per cent of the frame's GPU time on a card with bandwidth to
/// spare, and the extra fetches it pays for come out of exactly the
/// budget a tile-based mobile GPU has least of. What it buys is the
/// crawl on distant edge-on faces -- on a six-inch screen at 446 ppi,
/// where a distant face is a couple of pixels tall and the player is
/// walking, that crawl is close to invisible.
///
/// A phone that can afford it turns the row back on; this is the
/// default, not a ceiling.
fn default_anisotropy() -> u16 {
    if cfg!(target_os = "android") {
        1
    } else {
        4
    }
}

/// Four on a desktop, off on a phone.
///
/// A discrete card resolves four samples in a fraction of a
/// millisecond; on a phone every sample is shaded and stored by a
/// GPU that was already the frame's bottleneck, into a framebuffer
/// several times the size of the one it has now, and the screen the
/// result lands on is six inches across -- the dotted line this
/// setting exists to remove is a pixel wide there and hard to see
/// at all. A player with a strong phone can turn it on; the default
/// is the one that does not cost the weak phone its frame rate.
fn default_msaa() -> u32 {
    if cfg!(target_os = "android") {
        1
    } else {
        4
    }
}

/// Full size on a desktop, and the game's own choice on a phone.
///
/// `None` means "look at the screen and decide" -- see
/// `auto_resolution_scale`. A desktop gets `Some(1.0)` instead, and that
/// asymmetry is the whole point: a monitor's resolution was chosen by
/// the person sitting in front of it, and quietly drawing their game at
/// four fifths of it would be answering a question they did not ask. A
/// phone's resolution was chosen by whoever priced the panel.
///
/// It is a `serde` default as well as the `Default`, so a settings file
/// written before this row existed takes the same road: a desktop file
/// keeps its full resolution and a phone file gets the automatic choice
/// the next time the game opens.
fn default_resolution_scale() -> Option<f32> {
    if cfg!(target_os = "android") {
        None
    } else {
        Some(1.0)
    }
}

/// The word `resolution_scale` is written as when the game is choosing.
///
/// The same word the row shows (`Msg::Auto`), lower case, because that is
/// how everything else in this file is written -- `shadows = "hard"`,
/// `lighting = "balanced"`.
const RESOLUTION_AUTO: &str = "auto";

/// How the resolution share is written down and read back.
///
/// A number, or the word `auto` for the game's own choice. Three ways were
/// weighed:
///
/// * **Leaving `None` out**, which is what serde does by itself and what
///   this is here to stop: the key's absence already means "the platform
///   default", so AUTO on a desktop was written as nothing and read back as
///   100%.
/// * **A second boolean key** (`resolution_auto = true`). Two keys for one
///   choice, and a file where they disagree has no right answer.
/// * **A sentinel number**, 0 or -1. It is a number in a field of numbers,
///   so the clamp has to know it is not one, and a player reading the file
///   learns nothing from it.
mod resolution_scale_field {
    use serde::{Deserialize, Serialize};

    pub fn serialize<S: serde::Serializer>(value: &Option<f32>, serializer: S) -> Result<S::Ok, S::Error> {
        match value {
            Some(scale) => scale.serialize(serializer),
            None => super::RESOLUTION_AUTO.serialize(serializer),
        }
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<f32>, D::Error> {
        /// A share, a whole number of them (`resolution_scale = 1`, which a
        /// hand-edited file is entitled to say), or a word.
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Written {
            Share(f32),
            Whole(i64),
            Named(String),
        }
        Ok(match Written::deserialize(deserializer)? {
            Written::Share(scale) => Some(scale),
            Written::Whole(scale) => Some(scale as f32),
            // Anything else is a typo, and a typo means the same as no
            // opinion -- `clamp` would have had to answer for it anyway.
            Written::Named(name) if name.eq_ignore_ascii_case(super::RESOLUTION_AUTO) => None,
            Written::Named(_) => super::default_resolution_scale(),
        })
    }
}

/// How many pixels the automatic choice aims to draw.
///
/// 1.6 million -- comfortably more than the 1280x720 this game was
/// developed against, and a little under half of the 3.3 million on the
/// phone it was tested on. The measurement behind the number is in
/// `ClientSettings::resolution_scale`: cost follows area, so aiming at
/// an area is aiming at a frame time.
const AUTO_RESOLUTION_PIXELS: f32 = 1_600_000.0;

/// The stops the RESOLUTION row walks, past the automatic one.
///
/// Sixths of nothing and thirds of nothing: twentieths, because that is
/// what `auto_resolution_scale` rounds to and a player stepping away
/// from the automatic choice should land on the step beside it rather
/// than somewhere between two.
pub const RESOLUTION_SCALES: [f32; 9] = [0.6, 0.65, 0.7, 0.75, 0.8, 0.85, 0.9, 0.95, 1.0];

/// The share of a screen's pixels worth drawing, for a screen of
/// `pixels` pixels.
///
/// **Screen size is the only thing there is to go on, and it is
/// honestly a weak signal**: a flagship and a budget phone can carry
/// the same panel and be three times apart in fill rate. The
/// alternatives were considered and rejected. A table of GPU names is
/// the list `GraphicsState::new` deliberately does not keep, and it is
/// wrong for every device released after it was written. Measuring the
/// first few seconds and adjusting -- proper dynamic resolution -- is
/// the right answer and a much larger one: it needs a resize that does
/// not hitch, a rule that does not oscillate, and a device to tune the
/// rule on, and this was written without a device on the desk.
///
/// So: a starting point, never below six tenths (past which the
/// interface's small text starts to break up), never above 1.0, and in
/// twentieths so that the number a player sees in the row is one of the
/// steps the row can walk back to. A 720p phone gets 1.0 and never
/// knows this function exists.
pub fn auto_resolution_scale(pixels: u32) -> f32 {
    if pixels == 0 {
        return 1.0;
    }
    let exact = (AUTO_RESOLUTION_PIXELS / pixels as f32).sqrt();
    // To the nearest twentieth rather than down to it. Rounding down
    // looks like the safe direction and is not: the phone this was
    // written for lands on 0.695, and a floor would take it to 0.65 --
    // a fifth of the pixels below what the target asked for, paid in
    // blur, to satisfy a number that is itself a judgement call. The
    // target is a target, not a ceiling.
    let stepped = (exact * 20.0).round() / 20.0;
    stepped.clamp(0.6, 1.0)
}

/// Seven tenths of the render distance: near enough to be worth having.
///
/// This used to add "far enough that the cut is inside haze", which was
/// true only while the fog began at 55% of the distance. It begins at three
/// quarters of the disc's reach now (`ClientSettings::fog_range`) -- 271
/// blocks at 24 -- and seven tenths of 384 is 269, so the tufts stop a
/// couple of blocks short of the haze, where a tuft is about two pixels
/// tall. Left at 0.7 rather than raised: it is the frame-rate lever for open
/// country, every saved file already holds it, and a player who sees the
/// line raises the row.
/// The stops the shadow distance row walks, in blocks: two chunks to
/// twelve.
pub const SHADOW_DISTANCES: [f32; 7] = [32.0, 48.0, 64.0, 96.0, 128.0, 160.0, 192.0];

fn default_shadow_distance() -> f32 {
    crate::engine::shadow::RADIUS
}

fn default_shadow_resolution() -> u32 {
    crate::engine::shadow::RESOLUTION
}

/// The steps of the shadow resolution row. Powers of two, because the
/// picture is a square texture and the steps are what a card allocates
/// anyway. The top was 4096 -- 64 MB of depth and the largest a phone's
/// GLES promises to make -- and was raised to 16384 on the owner's word
/// («повысь максимальное разрешение теней в 4 раза»): a gigabyte of depth,
/// which a desktop card with room for it can spend on a sharper edge, and
/// which `Renderer::set_shadow_resolution` holds to whatever the device
/// offers, so a phone asking for it still gets its own ceiling and not a
/// validation error.
pub const SHADOW_RESOLUTIONS: [u32; 5] = [1024, 2048, 4096, 8192, 16384];

fn default_detail_distance() -> f32 {
    0.7
}

/// Ten chunks: a hundred and sixty blocks, which is past anything a
/// player is interacting with and near enough that the bands cover most
/// of a stock render distance.
fn default_lod_distance() -> i32 {
    10
}

/// Blocks wear their own shade everywhere but on a phone.
///
/// **The one platform test in this file, and it is a measurement rather
/// than a guess.** See `ClientSettings::block_shade`: 1.87 ms of an Adreno
/// 710's 14.10 ms solid pass, against 0.07 ms on a desktop card. A player
/// on a phone who wants it back writes `block_shade = true` in the file;
/// the row does not exist yet.
fn default_first_person_body() -> bool {
    true
}

/// On, as in Rust: a game nobody has opened the settings of draws its
/// naked bodies in a loincloth.
/// The buttons as they were before they could be turned down: solid.
fn default_button_opacity() -> f32 {
    1.0
}

/// The least and the most of a button `button_opacity` draws. A fifth at
/// the bottom, not nothing: a button the player cannot see is one they
/// cannot find to press, and nothing at all is a control scheme of
/// invisible targets.
pub const BUTTON_OPACITY_RANGE: (f32, f32) = (0.2, 1.0);

fn default_censor_nudity() -> bool {
    true
}

fn default_block_shade() -> bool {
    !cfg!(target_os = "android")
}

/// The ground varies everywhere but on a phone, **until a phone has been
/// asked**. Measured on a desktop (see `ClientSettings::ground_variation`
/// and `GROUND_LOOK` in shader.wgsl); the device's number is what moves this
/// line, the way 1.87 ms moved `default_block_shade`'s. Until then a phone is
/// on LOW, and LOW is the step that holds sixty frames there.
fn default_ground_variation() -> bool {
    !cfg!(target_os = "android")
}

/// The screen on a desktop, the sky on a phone: see
/// `ClientSettings::water_reflections`.
fn default_water_reflections() -> crate::engine::water::Reflections {
    crate::engine::water::Reflections::default_on(cfg!(target_os = "android"))
}

/// On a desktop, off on a phone: see `ClientSettings::heat_haze`.
fn default_heat_haze() -> bool {
    !cfg!(target_os = "android")
}

/// The glare on a desktop, nothing on a phone: see
/// `ClientSettings::sun_effects`.
fn default_sun_effects() -> crate::engine::sun_fx::SunEffects {
    if cfg!(target_os = "android") {
        crate::engine::sun_fx::SunEffects::Off
    } else {
        crate::engine::sun_fx::SunEffects::Glare
    }
}

/// The furthest the RENDER DISTANCE row goes, in chunks.
///
/// **One owner, because two readers have to agree on it.** The row clamps
/// to it and the singleplayer server streams to it (`singleplayer_server`),
/// and the second reader used to be a separate setting with its own limit
/// of 32 and its own default of 10 -- which quietly held a render distance
/// of 24 at ten. A copy of this number that drifts is that bug again.
pub const MAX_RENDER_DISTANCE: i32 = 24;

/// Enough cloud to break the sky up, not enough to close it in.
fn default_cloudiness() -> f32 {
    0.45
}

impl Default for ClientSettings {
    fn default() -> Self {
        Self {
            touch_layout: TouchLayout::default(),
            server_addr: "127.0.0.1:7878".to_string(),
            username: DEFAULT_USERNAME.to_string(),
            username_chosen: false,
            window_width: 1280,
            window_height: 720,
            fullscreen: false,
            detailed_numbers: false,
            censor_nudity: default_censor_nudity(),
            centre_dot: false,
            button_opacity: default_button_opacity(),
            planet_style: crate::ui::orbit::PlanetStyle::Chart,
            planet_style_chosen: false,
            first_person_body: default_first_person_body(),
            chat_timestamps: false,
            console: false,
            dev_console: false,
            vsync: true,
            fov_degrees: 70.0,
            render_distance_chunks: 6,
            mouse_sensitivity: 0.0025,
            // Modest rather than full. The bob used to be the sprint's
            // alone and is now on at every step, so it is in front of
            // the player many times more often than the number it was
            // tuned at ever was; the peak comes down to pay for that.
            // A player who wants the old sprint kick sets this to one.
            view_bob: 0.7,
            // **The one number, not the second copy of it.** The base
            // speed was lowered to 4.3 in the physics
            // (`DEFAULT_MOVE_SPEED`) and this default stayed at 5.5, so
            // the reduction reached nobody: every new player got the old
            // speed from here and the constant was decoration. It also
            // put a sprinting player at 8.25 blocks a second, which is
            // faster than anything in the world can run -- see
            // `animals::Species::run_speed`, where a deer is 7.6.
            move_speed: crate::logic::physics::DEFAULT_MOVE_SPEED,
            player_update_hz: 20.0,

            // Three quarters of the way to where the world ends. See the
            // field for why the old pair had to go, and `fog_range` for
            // what the share is of.
            fog_start_share: 0.75,
            underwater_fog_distance: 18.0,

            master_volume: 0.8,
            music_volume: 0.7,

            ambient_light: 0.02,
            block_light_boost: 1.0,
            ambient_occlusion: 0.45,
            // On by default at a modest level on a desktop: the shimmer
            // it removes is most of what makes distant terrain look
            // noisy. It is *not* free -- it measured eleven per cent of
            // the frame's GPU time on a 1050 Ti, which is why the phone
            // does not pay it. See `default_anisotropy`.
            anisotropy: default_anisotropy(),
            msaa: default_msaa(),
            resolution_scale: default_resolution_scale(),
            sky_scale: 3,
            // The default differs by platform, and `Default` is the
            // right place for it: it is the base both for a fresh
            // install *and* for a key missing from an older settings
            // file, so a phone gets a readable interface either way
            // without a second code path deciding when to apply it.
            //
            // Two, on the arithmetic in the field's own note: a phone
            // has about as many pixels down the screen as a monitor and
            // is a quarter of the size. It is a starting point, not a
            // measurement -- the settings row is what makes it right.
            //
            // One and a half rather than two, and the difference is
            // what a phone actually showed: at two the hotbar was
            // comfortable and the menus were a third of a screen too
            // big in both directions. The panels are held to what fits
            // by `widgets::fit_scale` whatever this says, so the number
            // is really the size of the *in-world* interface -- the bar
            // and the gauges, which are pinned to the bottom edge and
            // have room to grow into.
            ui_scale: if cfg!(target_os = "android") { 1.5 } else { 1.0 },
            transparent_leaves_chunks: default_transparent_leaves_chunks(),
            transparent_leaves: None,
            relief_chunks: default_relief_chunks(),
            grass_reach: default_grass_reach(),
            wind_sway: default_wind_sway(),
            curvature: crate::engine::curvature::Curvature::default(),
            shadows: crate::engine::shadow::Mode::Off,
            shadow_distance: default_shadow_distance(),
            shadow_resolution: default_shadow_resolution(),
            plant_shadows: crate::engine::shadow::PlantShadows::Trees,
            fire_shadows: crate::engine::lamp_shadow::FireShadows::All,
            lighting: crate::engine::lighting::default_quality(),
            detail_distance: 0.7,
            lod_distance_chunks: default_lod_distance(),
            block_shade: default_block_shade(),
            ground_variation: default_ground_variation(),
            heat_haze: default_heat_haze(),
            water_reflections: default_water_reflections(),
            mirror_resolution: crate::engine::reflection::MirrorResolution::default(),
            block_shine: false,
            sun_effects: default_sun_effects(),
            lod_quality: crate::engine::lod::Quality::default(),
            cloudiness: 0.45,
            language: crate::ui::lang::Language::English,
            keybinds: crate::ui::keybinds::Keybinds::default(),

            worker_threads: 0,
            chunk_budget_ms: 3.0,
            mesh_budget_ms: 4.0,

            singleplayer_world_dir: "saves".to_string(),
            singleplayer_seed: 1337,

            menu_background: true,
            menu_background_scene: MENU_SCENE_ANY.to_string(),

            assets_dir: String::new(),
            debug_overlay_on_start: false,
        }
    }
}

impl ClientSettings {
    /// Fog distances in blocks for a render distance: clear to
    /// `fog_start_share` of where the world ends, and complete exactly
    /// there.
    ///
    /// **Measured from the end of the streamed disc, not from
    /// `render distance x 16`.** The disc is whole chunks and reaches less
    /// far off the axes (`ChunkManager::reach_blocks`): 362 blocks at 24,
    /// not 384. The old pair laid the fade out against 384, began it at
    /// 211 and relied on `Fog::clamp_to` to pull the end in -- so it was
    /// the *clear* field that was a share of a number the world never
    /// reached, and the fog that took what was left. Laid out against the
    /// reach, the share means what it says at every distance.
    ///
    /// What the two layouts come to at the player's 24 chunks, with the
    /// squared ramp `shade` applies:
    ///
    /// ```text
    ///               begins      10%          50%          complete
    /// 0.55 x 384    211 (13.2)  259 (16.2)   318 (19.9)   362 (22.6)   <- was
    /// 0.75 x 362    271 (17.0)  300 (18.8)   335 (21.0)   362 (22.6)   <- is
    /// ```
    ///
    /// (blocks, and chunks in brackets.)
    pub fn fog_range(&self, render_distance_chunks: i32) -> (f32, f32) {
        let reach = crate::logic::chunk_manager::ChunkManager::reach_blocks(render_distance_chunks);
        let start = (reach * self.fog_start_share).max(4.0);
        let end = reach.max(start + 8.0);
        (start, end)
    }

    /// Writes the settings back to disk.
    ///
    /// Called when the player leaves the settings screen, so there is no
    /// separate save step to forget and nothing that only takes effect
    /// after a manual file edit. Returns the error rather than logging
    /// it, because the settings screen has somewhere to show it.
    pub fn save(&self) -> Result<(), String> {
        let text = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(SETTINGS_PATH, text)
            .map_err(|e| format!("could not write {SETTINGS_PATH}: {e}"))
    }

    /// What kind of place to open on, or `None` for "surprise me".
    ///
    /// Falls back rather than failing: the name comes from a file a
    /// person can edit, and anything unrecognised -- a typo, or the
    /// block name an older version wrote here -- means the same thing as
    /// asking for no particular place. See `menu_scene::look_for`.
    pub fn menu_background_place(&self) -> Option<Place> {
        Place::parse(&self.menu_background_scene)
    }

    /// Clamps every value into its supported range.
    ///
    /// Public because the settings screen edits these fields directly
    /// and has to re-clamp afterwards -- the same values arriving from a
    /// hand-edited file and from a button in the game deserve the same
    /// treatment, and duplicating the limits is how the two drift.
    pub fn sanitize(&mut self) {
        self.clamp();
        self.keybinds.sanitize();
    }

    /// Whether a launch should open on the name screen.
    ///
    /// Not only the flag: a settings file from before the screen existed
    /// has no flag, and a player who had typed a name into the settings
    /// row then has said what they are called already. Only the untouched
    /// default with no flag is somebody nobody has asked.
    pub fn needs_a_name(&self) -> bool {
        !self.username_chosen && self.username == DEFAULT_USERNAME
    }

    /// `PRIMITIVE_RESOLUTION=<auto|60..100>`, `PRIMITIVE_VSYNC=<0|1>`
    /// and `PRIMITIVE_MSAA=<1|2|4|8>` for this run only, read through
    /// `var` so a test can hand it a map instead of the process
    /// environment.
    ///
    /// **Exists because a phone's settings cannot be changed by
    /// anything but a thumb.** The file is readable through `run-as`
    /// and not writable (SELinux on the test device refuses every
    /// write), and the settings screen is taps nobody can send. So
    /// "AUTO against 100%" and "vsync off while measuring" -- the two
    /// questions every frame time on a phone raises first -- were
    /// unanswerable without a person holding the device. Through
    /// `/data/local/tmp/primitive.env` they are one line each.
    ///
    /// Applied after loading and never written by itself; a player who
    /// opens the settings screen in the same run and leaves it does
    /// save what they see, which is what they were shown. Unparseable
    /// values are ignored and said so, rather than guessed at.
    pub fn apply_measurement_overrides(&mut self, var: impl Fn(&str) -> Option<String>) {
        if let Some(raw) = var("PRIMITIVE_RESOLUTION") {
            let raw = raw.trim();
            if raw.eq_ignore_ascii_case("auto") {
                self.resolution_scale = None;
            } else if let Ok(percent) = raw.trim_end_matches('%').parse::<f32>() {
                self.resolution_scale = Some(percent / 100.0);
            } else {
                eprintln!("PRIMITIVE_RESOLUTION={raw} is neither auto nor a percentage; ignored");
            }
        }
        if let Some(raw) = var("PRIMITIVE_VSYNC") {
            match raw.trim() {
                "0" => self.vsync = false,
                "1" => self.vsync = true,
                other => eprintln!("PRIMITIVE_VSYNC={other} is neither 0 nor 1; ignored"),
            }
        }
        // **The third question a frame time raises**, and the one the
        // anti-aliasing row was added for: what the samples cost here.
        // Four runs that differ in one number is the only honest answer
        // to "should four be the default", and stepping the row between
        // them would mean four runs that also differ in a menu having
        // been opened. On a phone it is worse than inconvenient -- the
        // settings screen is taps nobody can send (see the note above).
        //
        // The clamp below rounds anything else down to a power of two,
        // and the adapter has the last word after that
        // (`renderer::choose_sample_count`), so what a run was really
        // drawn at is the `msaa:` line the renderer prints rather than
        // this.
        // **The two vegetation rows, reachable without a menu**, for the
        // reason every row here is: the table of what each blade step costs
        // was taken by running one binary once a step, and a phone cannot be
        // made to tap a row.
        if let Some(raw) = var("PRIMITIVE_GRASS") {
            // How far out, now that how thick is the world's
            // (`PRIMITIVE_MEADOW` overrides that one). The old step's names
            // still work, for the bench scripts that were written with them.
            use crate::engine::meadow::Reach;
            match raw.trim() {
                "off" | "0" => self.grass_reach = Reach::Off,
                "near" | "sparse" | "1" => self.grass_reach = Reach::Near,
                "middle" | "thick" | "2" => self.grass_reach = Reach::Middle,
                "far" | "lush" | "3" => self.grass_reach = Reach::Far,
                other => eprintln!("PRIMITIVE_GRASS={other} is none of off, near, middle, far; ignored"),
            }
        }
        if let Some(raw) = var("PRIMITIVE_WIND") {
            use crate::engine::sway::Sway;
            match raw.trim() {
                "off" | "0" => self.wind_sway = Sway::Off,
                "gentle" | "1" => self.wind_sway = Sway::Gentle,
                "full" | "2" => self.wind_sway = Sway::Full,
                other => eprintln!("PRIMITIVE_WIND={other} is none of off, gentle, full; ignored"),
            }
        }
        // **The horizon's curve, reachable without a menu**, for the frame
        // its arithmetic costs to be measured one run with it and one
        // without (`engine::curvature`), on a phone as on a desktop.
        if let Some(raw) = var("PRIMITIVE_CURVE") {
            use crate::engine::curvature::Curvature;
            match raw.trim() {
                "off" | "0" => self.curvature = Curvature::Off,
                "as_is" | "1" => self.curvature = Curvature::AsIs,
                "strong" | "2" => self.curvature = Curvature::Strong,
                other => eprintln!("PRIMITIVE_CURVE={other} is none of off, as_is, strong; ignored"),
            }
        }
        if let Some(raw) = var("PRIMITIVE_MSAA") {
            match raw.trim().parse::<u32>() {
                Ok(count) => self.msaa = count,
                Err(_) => eprintln!("PRIMITIVE_MSAA={raw} is not a number of samples; ignored"),
            }
        }
        self.clamp();
    }
}

/// Every graphics row a preset owns, in one value.
///
/// **The list is the contract.** A field in here is a field the NABOR row
/// sets when it is stepped and a field that turns the row to СВОЙ when it is
/// touched on its own; a field outside it is one the row never reads and
/// never writes. Written as a struct rather than as nineteen lines of
/// assignment in two places precisely so that those two questions cannot
/// drift apart: `Preset::of` compares one of these against another, and a
/// field added to `set_graphics` but forgotten in `graphics` would not
/// compile.
///
/// What is deliberately *not* here, and why: the language, the name, the
/// look sensitivity, the two volumes, vsync and the interface size. None of
/// them is about how well the world is drawn -- vsync is a choice about the
/// screen, the interface size is about the player's eyes, and a graphics
/// preset that silently muted the music would be the sort of thing that
/// teaches a player never to touch the top row again. The field of view is
/// out for the same reason: it costs nothing and it is taste. The menu
/// backdrop is out because it is about the *menu*, not the world -- and
/// therefore stepping it must not turn the set to СВОЙ either, which falls
/// out of it not being here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Graphics {
    pub render_distance_chunks: i32,
    pub resolution_scale: Option<f32>,
    pub msaa: u32,
    pub anisotropy: u16,
    pub shadows: crate::engine::shadow::Mode,
    pub shadow_distance: f32,
    pub shadow_resolution: u32,
    pub plant_shadows: crate::engine::shadow::PlantShadows,
    pub fire_shadows: crate::engine::lamp_shadow::FireShadows,
    pub lighting: crate::engine::lighting::Quality,
    pub block_shade: bool,
    pub ground_variation: bool,
    pub heat_haze: bool,
    pub water_reflections: crate::engine::water::Reflections,
    pub block_shine: bool,
    pub sun_effects: crate::engine::sun_fx::SunEffects,
    pub sky_scale: u32,
    pub ambient_occlusion: f32,
    pub detail_distance: f32,
    pub lod_distance_chunks: i32,
    pub lod_quality: crate::engine::lod::Quality,
    pub cloudiness: f32,
    pub transparent_leaves_chunks: i32,
    pub relief_chunks: i32,
    pub grass_reach: crate::engine::meadow::Reach,
    pub wind_sway: crate::engine::sway::Sway,
    pub curvature: crate::engine::curvature::Curvature,
}

/// A whole graphics screen in one row: "НАБОР".
///
/// ## Why five named steps and a sixth that cannot be chosen
///
/// The screen below this row has nineteen questions on it, most of which
/// only mean anything to somebody who has read the field they set. A player
/// whose game runs badly wants to answer one question -- "make it cheaper"
/// -- and a player on a strong machine wants to answer the other one once.
/// The rows stay, because every one of them was added for a player who
/// wanted exactly that knob; the preset is the way in for everyone else.
///
/// [`Preset::Custom`] is not a step the row can be *put* on: it is what the
/// row *reads* when the settings match none of the five. It is derived, not
/// stored -- `Preset::of` compares the live settings against each table --
/// and that is the whole reason the menu cannot lie about it. A stored
/// preset is a second copy of nineteen fields, and the first time a player
/// steps a single row it is a copy that disagrees with them: the screen says
/// ВЫСОКИЙ while the settings are something else, which is the exact failure
/// the owner named when asking for this.
///
/// ## Where the numbers come from
///
/// **The two middle steps are the two defaults the game already ships**, one
/// for each kind of machine. LOW, field for field, is `ClientSettings`'s
/// Android default; MEDIUM is its desktop one. That is not a coincidence
/// arranged after the fact -- it is the constraint the table was built under,
/// because a new row must not move a single existing player's picture, and
/// because the phone's default is the one combination that has been measured
/// at sixty frames a second on an Adreno 710 (see CLAUDE.md, "Where the frame
/// goes"). So a desktop opens on СРЕДНИЙ and a phone on НИЗКИЙ, both of them
/// showing exactly the game their owner had yesterday.
///
/// The three steps out from there are each a different lever, because the
/// measurement says no one lever wins a frame back:
///
/// * **ULTRA** spends the render distance (24 chunks against 6), turns the
///   simplification off entirely, and turns on every picture the game has:
///   soft shadows out to 192 blocks with the plants in them, the High light,
///   the full-size sky, eight samples and sixteen-tap anisotropy.
/// * **HIGH** is the same picture at half the reach, with the *hard* shadows
///   -- which is the cheaper of the two steps (`shadow::Mode`) -- and the
///   coarse bands left on.
/// * **POTATO** is the phone step. Everything that can be off is off, the
///   world is four chunks across at six tenths of the pixels, and what
///   survives is exactly what the owner said had to: the world is there,
///   the water is there, and the night is still night (`ambient_light` is
///   not a graphics field and no preset touches it).
///
/// ## Rejected
///
/// * **A preset that also sets vsync.** It is the single biggest thing a
///   player can do to their frame rate and it is not a picture setting: a
///   preset that unlocked the frame rate would be one that made the game
///   tear, on a row whose promise is "make it look worse and run better".
/// * **Storing the chosen preset in the file** -- see above.
/// * **Hiding the rows a preset owns.** It would make the screen shorter and
///   it would take away the one thing the rows are for: a player whose
///   machine is fast at everything except shadows has to be able to say so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    /// None of the five: the player has stepped a row of their own.
    Custom,
    Potato,
    Low,
    Medium,
    High,
    Ultra,
}

impl Preset {
    /// The five a player can actually choose, cheapest first -- the order the
    /// row walks, so that pressing *right* makes the picture better, as on
    /// every other row on the screen.
    pub const CHOOSABLE: [Preset; 5] = [Preset::Potato, Preset::Low, Preset::Medium, Preset::High, Preset::Ultra];

    /// The whole graphics screen this step stands for.
    ///
    /// **Read the two middle rows against `ClientSettings::default()`**: LOW
    /// is the Android default and MEDIUM the desktop one, field for field.
    /// `the_two_middle_steps_are_the_defaults_this_machine_already_had` is
    /// what holds that, and it is the test to read first if a default here
    /// ever moves.
    pub fn graphics(self) -> Graphics {
        use crate::engine::lamp_shadow::FireShadows;
        use crate::engine::lighting::Quality as Light;
        use crate::engine::lod::Quality as Lod;
        use crate::engine::meadow::Reach;
        use crate::engine::shadow::{Mode, PlantShadows};
        use crate::engine::sway::Sway;
        match self {
            // Custom has no table of its own: it is what the settings read
            // as when they match none of the five. Asked for one anyway --
            // by a hand-edited file, or by a caller that walked `CHOOSABLE`
            // wrong -- it gives back the middle, which is the answer that
            // changes least.
            Preset::Custom | Preset::Medium => Graphics {
                render_distance_chunks: 6,
                resolution_scale: Some(1.0),
                msaa: PRESET_MSAA,
                anisotropy: 4,
                shadows: Mode::Off,
                shadow_distance: 96.0,
                shadow_resolution: crate::engine::shadow::RESOLUTION,
                plant_shadows: PlantShadows::Trees,
                fire_shadows: FireShadows::All,
                lighting: Light::Simple,
                block_shade: true,
                ground_variation: true,
                heat_haze: true,
                water_reflections: crate::engine::water::Reflections::Screen.offered_or_below(cfg!(target_os = "android")),
                block_shine: false,
                // The glare and nothing dearer: the owner's line is that the
                // ghosts and the shafts start at HIGH.
                sun_effects: crate::engine::sun_fx::SunEffects::Glare,
                sky_scale: 3,
                ambient_occlusion: 0.45,
                detail_distance: 0.7,
                lod_distance_chunks: 10,
                lod_quality: Lod::Normal,
                cloudiness: 0.45,
                transparent_leaves_chunks: 6,
                relief_chunks: 4,
                grass_reach: Reach::Middle,
                wind_sway: Sway::Full,
                curvature: crate::engine::curvature::Curvature::AsIs,
            },
            // The phone, and the one row on the screen that is allowed to
            // ask the game to pick a resolution: `None` is `auto`, which
            // sizes itself to the screen it wakes up on
            // (`auto_resolution_scale`). On a desktop at 1080p that comes
            // out at 90%, which is a real step down from MEDIUM's 100% and
            // still a step a monitor's owner can read.
            Preset::Low => Graphics {
                render_distance_chunks: 6,
                resolution_scale: None,
                msaa: 1,
                anisotropy: 1,
                shadows: Mode::Off,
                shadow_distance: 64.0,
                shadow_resolution: 1024,
                plant_shadows: PlantShadows::Trees,
                fire_shadows: FireShadows::All,
                lighting: Light::Simple,
                block_shade: false,
                ground_variation: false,
                heat_haze: false,
                water_reflections: crate::engine::water::Reflections::Sky,
                block_shine: false,
                // The phone's: nothing over the frame it has not measured.
                sun_effects: crate::engine::sun_fx::SunEffects::Off,
                sky_scale: 3,
                ambient_occlusion: 0.45,
                detail_distance: 0.7,
                lod_distance_chunks: 10,
                lod_quality: Lod::Normal,
                cloudiness: 0.45,
                transparent_leaves_chunks: 6,
                // Two, not four: the plants' shapes (ferns, flower heads,
                // clumps, the hop) are drawn inside this same line, and on
                // the 1050 Ti they put 0.1-0.3 ms on the cut-out pass. By the
                // Adreno's known ratio that is +1.8 ms in a meadow and up to
                // +4 ms in a conifer wood -- a quarter of the frame LOW keeps
                // at sixty. Halving the line takes three quarters of the
                // shaped plants back to crosses, at the distance where a
                // frond and a cross are the same few pixels.
                relief_chunks: 2,
                // The phone's: none of the meadow's cost has been measured on
                // one, and LOW is the step that holds sixty frames there.
                grass_reach: Reach::Off,
                wind_sway: Sway::Off,
                curvature: crate::engine::curvature::Curvature::AsIs,
            },
            // **Playable, not a joke.** The fog stays on: at four chunks the
            // world ends close enough that without it the edge is a wall,
            // and a wall is worse to look at than haze. The water, the
            // night and the light map are untouched -- none of them is a
            // graphics field. What goes is everything that is drawn *as
            // well as* the world: shadows of any kind, the blocks' own
            // shade, the creases, the stones' thickness, the holes in the
            // canopy, the clouds, and three fifths of the tufts.
            Preset::Potato => Graphics {
                render_distance_chunks: 4,
                resolution_scale: Some(0.6),
                msaa: 1,
                anisotropy: 1,
                shadows: Mode::Off,
                shadow_distance: 32.0,
                shadow_resolution: 1024,
                plant_shadows: PlantShadows::Off,
                fire_shadows: FireShadows::Off,
                lighting: Light::Simple,
                block_shade: false,
                ground_variation: false,
                heat_haze: false,
                water_reflections: crate::engine::water::Reflections::Off,
                block_shine: false,
                sun_effects: crate::engine::sun_fx::SunEffects::Off,
                sky_scale: 4,
                ambient_occlusion: 0.0,
                detail_distance: 0.2,
                lod_distance_chunks: 4,
                lod_quality: Lod::Coarse,
                cloudiness: 0.0,
                transparent_leaves_chunks: 0,
                relief_chunks: 0,
                grass_reach: Reach::Off,
                wind_sway: Sway::Off,
                curvature: crate::engine::curvature::Curvature::AsIs,
            },
            // Twice the world MEDIUM draws, with the hard shadows on. Hard
            // rather than Soft because it is the cheaper step and the one
            // whose edge is the edge of a block, which is the look this
            // game's shadows were asked for -- and, since the owner said
            // «режь», every shadow on it is drawn in the ground's own
            // pixels (`texel_snapped`). The light is Vivid, the light of
            // the hour drawn harder (`lighting::Quality::Vivid`); it was
            // Balanced, and a file written then reads as СВОЙ until the
            // preset row is pressed again: a file HIGH field for field but
            // for the light cannot say whether the light was chosen.
            Preset::High => Graphics {
                render_distance_chunks: 12,
                resolution_scale: Some(1.0),
                msaa: PRESET_MSAA,
                anisotropy: 8,
                shadows: Mode::Hard,
                shadow_distance: 96.0,
                shadow_resolution: crate::engine::shadow::RESOLUTION,
                plant_shadows: PlantShadows::Trees,
                fire_shadows: FireShadows::Few,
                lighting: Light::Vivid,
                block_shade: true,
                ground_variation: true,
                heat_haze: true,
                water_reflections: crate::engine::water::Reflections::Screen.offered_or_below(cfg!(target_os = "android")),
                block_shine: false,
                sun_effects: crate::engine::sun_fx::SunEffects::Rays,
                sky_scale: 2,
                ambient_occlusion: 0.45,
                detail_distance: 0.85,
                lod_distance_chunks: 12,
                lod_quality: Lod::Fine,
                cloudiness: 0.45,
                transparent_leaves_chunks: 8,
                relief_chunks: 6,
                grass_reach: Reach::Middle,
                wind_sway: Sway::Full,
                curvature: crate::engine::curvature::Curvature::AsIs,
            },
            // The whole streamed world, meshed block for block to its edge.
            // `lod_distance_chunks: 0` is the simplification off, which is
            // the one step here that costs triangles rather than pixels --
            // see `engine::lod_bands_repro` for where they are.
            //
            // **Not every row at its top.** Two of them cost more than the
            // eye gets back, measured on a GTX 1050 Ti in the leaves pass
            // (`engine::lod`, the 2026-10-03 rounds): MSAA 8 against 4 is
            // 0.4 ms for edges a 4x resolve already smooths, and relief past
            // four chunks is 0.8 ms for fine relief nobody makes out that far.
            // The owner left the call to us ("сейчас есть настройки, которые
            // не особо влияют на графику, но на ультра выкручены в максимум").
            // Shadows stay: they are 1.6 ms and the whole of the light.
            Preset::Ultra => Graphics {
                render_distance_chunks: MAX_RENDER_DISTANCE,
                resolution_scale: Some(1.0),
                msaa: PRESET_MSAA,
                anisotropy: 16,
                shadows: Mode::Soft,
                shadow_distance: 192.0,
                // Twice the 4096 it was: 256 MB of depth, the price of an
                // edge a 192-block reach would otherwise blur.
                shadow_resolution: 8192,
                plant_shadows: PlantShadows::All,
                fire_shadows: FireShadows::All,
                lighting: Light::High,
                block_shade: true,
                ground_variation: true,
                heat_haze: true,
                water_reflections: crate::engine::water::Reflections::Full.offered_or_below(cfg!(target_os = "android")),
                // The owner's line: the shine starts at ULTRA, and never on a
                // phone, where the screen it marches is not copied.
                block_shine: !cfg!(target_os = "android"),
                sun_effects: crate::engine::sun_fx::SunEffects::Rays,
                sky_scale: 1,
                ambient_occlusion: 0.6,
                detail_distance: 1.0,
                lod_distance_chunks: 0,
                lod_quality: Lod::Fine,
                cloudiness: 0.45,
                transparent_leaves_chunks: 8,
                relief_chunks: 4,
                grass_reach: Reach::Far,
                wind_sway: Sway::Full,
                curvature: crate::engine::curvature::Curvature::AsIs,
            },
        }
    }

    /// Which step these settings are on, or [`Preset::Custom`].
    ///
    /// Derived on every read rather than remembered. It is a comparison of
    /// nineteen fields against five tables -- ninety-five comparisons, once,
    /// when a settings row is drawn -- against a stored field that would be
    /// wrong the first time anybody stepped a row.
    pub fn of(settings: &ClientSettings) -> Preset {
        let wanted = settings.graphics();
        Self::CHOOSABLE.into_iter().find(|preset| preset.graphics() == wanted).unwrap_or(Preset::Custom)
    }

    /// The step this machine's defaults are on.
    ///
    /// **Where the row goes when it is pressed from СВОЙ.** СВОЙ is not on
    /// the ring -- there is no table to apply -- so the first press has to
    /// land somewhere, and the only honest somewhere is the set this machine
    /// ships with: MEDIUM on a desktop, LOW on a phone, worked out from
    /// `ClientSettings::default()` rather than written down twice.
    ///
    /// Rejected: **landing on POTATO** (the ring's first step), which is
    /// what a naive "step from -1" gives and which would take a player who
    /// nudged one row and pressed right down to four chunks at six tenths of
    /// the pixels.
    pub fn shipped() -> Preset {
        Self::of(&ClientSettings::default())
    }

    /// One step along the ring, held at both ends; from [`Preset::Custom`],
    /// [`Preset::shipped`]. Walked rather than wrapped, for the reason
    /// `Setting::Lighting` gives.
    pub fn step(self, delta: i32) -> Preset {
        let Some(at) = Self::CHOOSABLE.iter().position(|preset| *preset == self) else {
            return Self::shipped();
        };
        Self::CHOOSABLE[(at as i32 + delta).clamp(0, Self::CHOOSABLE.len() as i32 - 1) as usize]
    }
}

impl ClientSettings {
    /// What the СОЛНЦЕ row should read in a file written before it existed:
    /// the step of whichever preset the rest of the file matches with it.
    /// See `parse`.
    ///
    /// **A set of the player's own goes by the light row**, on a desktop:
    /// the Balanced and High light are HIGH's and ULTRA's, and a player who
    /// chose either by hand -- every row near the top, eight samples where
    /// ULTRA has four -- is the player the shafts were made for, and would
    /// otherwise be the one player who never sees them. A phone keeps its
    /// default whatever its light says: nothing over a phone's frame that
    /// nobody there asked for.
    pub fn sun_effects_before_the_row(&self) -> crate::engine::sun_fx::SunEffects {
        let mut probe = self.clone();
        for preset in Preset::CHOOSABLE {
            probe.sun_effects = preset.graphics().sun_effects;
            if Preset::of(&probe) == preset {
                return probe.sun_effects;
            }
        }
        if cfg!(target_os = "android") || self.lighting == crate::engine::lighting::Quality::Simple {
            default_sun_effects()
        } else {
            crate::engine::sun_fx::SunEffects::Rays
        }
    }

    /// The graphics rows as they stand. See [`Graphics`].
    pub fn graphics(&self) -> Graphics {
        Graphics {
            render_distance_chunks: self.render_distance_chunks,
            resolution_scale: self.resolution_scale,
            msaa: self.msaa,
            anisotropy: self.anisotropy,
            shadows: self.shadows,
            shadow_distance: self.shadow_distance,
            shadow_resolution: self.shadow_resolution,
            plant_shadows: self.plant_shadows,
            fire_shadows: self.fire_shadows,
            lighting: self.lighting,
            block_shade: self.block_shade,
            ground_variation: self.ground_variation,
            heat_haze: self.heat_haze,
            water_reflections: self.water_reflections,
            block_shine: self.block_shine,
            sun_effects: self.sun_effects,
            sky_scale: self.sky_scale,
            ambient_occlusion: self.ambient_occlusion,
            detail_distance: self.detail_distance,
            lod_distance_chunks: self.lod_distance_chunks,
            lod_quality: self.lod_quality,
            cloudiness: self.cloudiness,
            transparent_leaves_chunks: self.transparent_leaves_chunks,
            relief_chunks: self.relief_chunks,
            grass_reach: self.grass_reach,
            wind_sway: self.wind_sway,
            curvature: self.curvature,
        }
    }

    /// Puts every graphics row where `graphics` says, and leaves everything
    /// else exactly as it was.
    ///
    /// Not followed by `sanitize` here: the caller does that, and it is the
    /// same caller that does it for a single stepped row (`Setting::step`).
    /// A table with a value outside a clamp would then be a table that reads
    /// back as СВОЙ, which is what
    /// `every_step_survives_being_written_down_and_read_back` catches.
    pub fn set_graphics(&mut self, graphics: Graphics) {
        let Graphics {
            render_distance_chunks,
            resolution_scale,
            msaa,
            anisotropy,
            shadows,
            shadow_distance,
            shadow_resolution,
            plant_shadows,
            fire_shadows,
            lighting,
            block_shade,
            ground_variation,
            heat_haze,
            water_reflections,
            block_shine,
            sun_effects,
            sky_scale,
            ambient_occlusion,
            detail_distance,
            lod_distance_chunks,
            lod_quality,
            cloudiness,
            transparent_leaves_chunks,
            relief_chunks,
            grass_reach,
            wind_sway,
            curvature,
        } = graphics;
        self.render_distance_chunks = render_distance_chunks;
        self.resolution_scale = resolution_scale;
        self.msaa = msaa;
        self.anisotropy = anisotropy;
        self.shadows = shadows;
        self.shadow_distance = shadow_distance;
        self.shadow_resolution = shadow_resolution;
        self.plant_shadows = plant_shadows;
        self.fire_shadows = fire_shadows;
        self.lighting = lighting;
        self.block_shade = block_shade;
        self.ground_variation = ground_variation;
        self.heat_haze = heat_haze;
        self.water_reflections = water_reflections;
        self.block_shine = block_shine;
        self.sun_effects = sun_effects;
        self.sky_scale = sky_scale;
        self.ambient_occlusion = ambient_occlusion;
        self.detail_distance = detail_distance;
        self.lod_distance_chunks = lod_distance_chunks;
        self.lod_quality = lod_quality;
        self.cloudiness = cloudiness;
        self.transparent_leaves_chunks = transparent_leaves_chunks;
        self.relief_chunks = relief_chunks;
        self.grass_reach = grass_reach;
        self.wind_sway = wind_sway;
        self.curvature = curvature;
    }
}

/// Where a singleplayer world looks for native mods.
///
/// The same rule as [`crate::engine::texture::resolve_assets_dir`], and
/// deliberately the same: a `mods` folder next to the executable in a
/// packaged build, else the one in the repository for `cargo run`. A
/// bare relative path would be read against the working directory,
/// which for a game started from a shortcut, from a file manager, or by
/// Steam is not the folder the game lives in -- and the symptom would
/// be a mod the player installed correctly and the game never mentions.
///
/// Falls back to a plain `mods` when there is no executable path to ask
/// about, which is the answer the server has always used.
pub fn resolve_mods_dir() -> std::path::PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join("mods");
            if candidate.is_dir() {
                return candidate;
            }
        }
    }
    let in_repository =
        std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../mods"));
    if in_repository.is_dir() {
        return in_repository;
    }
    std::path::PathBuf::from("mods")
}

impl ClientSettings {
    /// Server settings for a singleplayer world.
    ///
    /// Derived from the server's own defaults rather than written out
    /// fresh, so a change to any of the dozens of knobs that don't differ
    /// between local and hosted play applies to both.
    ///
    /// Three things do differ. It binds to loopback on port 0, so the
    /// world is unreachable from the network and two copies of the game
    /// can run side by side. It has no plugin directory. And the
    /// anti-cheat is off: it exists to stop a client lying to a server it
    /// doesn't own, and here they are the same process -- leaving it on
    /// would only add the chance of rubber-banding the player for a
    /// physics disagreement with themselves.
    pub fn singleplayer_server(
        &self,
        world: &crate::logic::worlds::World,
    ) -> primitive_server::settings::ServerSettings {
        let default_start_time = primitive_server::settings::ServerSettings::default().start_time_of_day;
        primitive_server::settings::ServerSettings {
            bind_addr: "127.0.0.1:0".to_string(),
            server_name: world.name.clone(),
            // A world carried over from the old single-folder layout has
            // no recorded seed; fall back to the configured default,
            // which is what generated it back then.
            world_seed: world.seed.unwrap_or(self.singleplayer_seed),
            // ...and which generator to hand that seed to. A world
            // records both, because both are what its saved edits were
            // written against.
            world_preset: world.preset,
            // ...and where on the planet, which is the third half.
            world_zone: world.zone,
            // ...and at which scale: an old world keeps the one its
            // buildings stand on.
            world_scale: world.scale,
            // ...and, on a planet, how long its lap is.
            world_planet: world.planet,
            // ...and, if it was landed from orbit, where.
            world_landing: world.landing,
            // ...and how often its ground moves, which the form asked.
            ground_events: world.ground_events,
            // ...and how thick its meadow grows, which the form asked too:
            // the server sends it in `Welcome`, so a world's own player and
            // a guest on it see the same meadow.
            grass_density: world.grass,
            max_players: 4,
            // **Eight times what a shared server sends.**
            //
            // The budget exists so that one player joining cannot
            // starve everyone else's traffic -- that is what its own
            // documentation says it is for. Here there is exactly one
            // player, no network, and a socket on loopback: there is
            // nobody to starve and nothing to share.
            //
            // At the shared figure the visible world took eleven
            // seconds to fill in at a hundred and sixty chunks a
            // second. What limits it now is the client's own integration
            // and meshing budgets, which is where that decision belongs
            // -- they exist to spread the work across frames, and they
            // do it whether the chunks arrive in a trickle or a flood.
            chunk_send_budget_per_tick: 64,
            // **The render distance row's own ceiling, not a second
            // number.** This was `singleplayer_view_distance_chunks`, a
            // row of its own at ten by default -- and the client draws the
            // smaller of what it asks for and what `Welcome` says the
            // server streams. So a player who set RENDER DISTANCE to 24
            // and never found LOCAL WORLD DISTANCE was drawing ten chunks
            // under a menu saying twenty-four; that row's limit of 32 was
            // a number nothing could reach, because RENDER DISTANCE stops
            // at 24; and it was read once, when the world opened, so
            // raising the distance in the pause menu stopped short at
            // whatever the world had been opened with.
            //
            // A view distance is a cap for a *shared* server, where one
            // player's radius is everyone's bandwidth. Here there is one
            // player: the client's own disc is the whole of what is asked
            // for, and nothing else on the server reads the number except
            // to prune requests from outside it. Set to the ceiling so the
            // cap can never be the smaller of the two.
            view_distance_chunks: MAX_RENDER_DISTANCE,
            // **`PRIMITIVE_TIME=<0..1>` opens a new world at that hour**,
            // where 0 is midnight and 0.5 is noon.
            //
            // A hook rather than a convenience, on the rule CLAUDE.md
            // states: anything that has to be verified has to be
            // reachable from the environment or it cannot be verified
            // unattended at all. Night is exactly that -- a singleplayer
            // world starts mid-morning, a day is fifteen minutes long,
            // and photographing a dark cliff meant waiting seven of them
            // with a hand on the keyboard. `/time` is operator-only and
            // a singleplayer world has no operator.
            //
            // Only the *start*: a world that has been played remembers
            // its own clock (see `load_time_of_day`), so this cannot
            // quietly rewind somebody's evening.
            start_time_of_day: std::env::var("PRIMITIVE_TIME")
                .ok()
                .and_then(|raw| raw.trim().parse::<f32>().ok())
                .filter(|hour| hour.is_finite())
                .map(|hour| hour.rem_euclid(1.0))
                .unwrap_or(default_start_time),
            world_dir: world.directory.display().to_string(),
            plugin_dir: String::new(),
            // ...but the mods **are** loaded, and the folder is found
            // the way `assets/` is rather than trusted to be under the
            // working directory. A game started from a shortcut has
            // whatever working directory the shortcut felt like, and a
            // player who put `mods/` next to the executable would
            // otherwise be told there is no such folder.
            mod_dir: resolve_mods_dir().display().to_string(),
            stats_interval_secs: 0.0,
            anticheat: primitive_server::settings::AntiCheatSettings {
                enabled: false,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn clamp(&mut self) {
        // Normalise the name so the settings screen and the file always
        // agree on what is selected. An unrecognised name -- including
        // the block name a version before 1.5 wrote into this row --
        // becomes `random`, which is what it is being treated as.
        self.menu_background_scene = match self.menu_background_place() {
            Some(place) => place.name().to_string(),
            None => MENU_SCENE_ANY.to_string(),
        };
        // The environment first, and then the same clamp a settings file
        // gets: `PRIMITIVE_OPT_VIEW` is the other way to send the solid
        // pass fewer triangles, and it has to be measurable against
        // `PRIMITIVE_OPT_LOD` on a device where changing either through
        // the menu is a tap a human has to make. See
        // `engine::opt::view_distance`.
        self.render_distance_chunks = crate::engine::opt::view_distance(self.render_distance_chunks);
        self.render_distance_chunks = self.render_distance_chunks.clamp(1, MAX_RENDER_DISTANCE);
        // A desktop's file on a phone: the screen's reflection and the
        // mirror are never offered there (`Reflections::offered`), and a
        // step the row cannot show is a row that cannot be stepped back.
        self.water_reflections = self.water_reflections.offered_or_below(cfg!(target_os = "android"));
        // To the nearest stop the row can show, and NaN to the default: a
        // hand-edited radius of zero is a shadow picture of nothing, and
        // one of a thousand is a texel the size of a house.
        self.shadow_distance = if self.shadow_distance.is_finite() {
            SHADOW_DISTANCES
                .iter()
                .copied()
                .min_by(|a, b| (a - self.shadow_distance).abs().total_cmp(&(b - self.shadow_distance).abs()))
                .unwrap_or_else(default_shadow_distance)
        } else {
            default_shadow_distance()
        };
        // To the nearest step the row shows: a hand-edited 3000 is not a
        // size the card is asked for.
        self.shadow_resolution = SHADOW_RESOLUTIONS
            .iter()
            .copied()
            .min_by_key(|r| r.abs_diff(self.shadow_resolution))
            .unwrap_or_else(default_shadow_resolution);
        // A hand-edited share, so NaN as well as the range: this one
        // multiplies a window size and the product configures a
        // swapchain, and a swapchain asked for NaN pixels is a
        // validation panic before the first frame rather than a bad
        // picture. `None` is the automatic choice and stays itself.
        self.resolution_scale = self.resolution_scale.map(|scale| {
            if scale.is_finite() {
                scale.clamp(RESOLUTION_SCALES[0], 1.0)
            } else {
                1.0
            }
        });
        self.fov_degrees = self.fov_degrees.clamp(30.0, 120.0);
        self.mouse_sensitivity = self.mouse_sensitivity.clamp(0.0001, 0.05);
        // A hand-edited amplitude, so NaN as well as the range: a NaN
        // here multiplies the eye offset and the roll, and a view
        // matrix built from NaN is a black screen with no message on
        // it. Off is the safe answer to a number that is not one.
        self.view_bob = if self.view_bob.is_finite() {
            self.view_bob.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.move_speed = self.move_speed.clamp(0.5, 20.0);
        self.player_update_hz = self.player_update_hz.clamp(1.0, 60.0);
        // Below one so there is a fade at all -- a fog that begins where
        // the world ends is a wall -- and NaN to the default rather than
        // through `clamp`, which hands a NaN straight back to the shader.
        self.fog_start_share = if self.fog_start_share.is_finite() {
            self.fog_start_share.clamp(0.0, 0.95)
        } else {
            Self::default().fog_start_share
        };
        self.underwater_fog_distance = self.underwater_fog_distance.clamp(2.0, 200.0);
        self.master_volume = self.master_volume.clamp(0.0, 1.0);
        self.music_volume = self.music_volume.clamp(0.0, 1.0);
        self.ambient_light = self.ambient_light.clamp(0.0, 0.6);
        self.block_light_boost = self.block_light_boost.clamp(0.0, 3.0);
        self.ambient_occlusion = self.ambient_occlusion.clamp(0.0, 1.0);
        // Powers of two only, and never past 16: wgpu rejects anything
        // else outright, and a settings file is user input.
        self.detail_distance = self.detail_distance.clamp(0.2, 1.0);
        // The switch this distance replaced: off was solid everywhere, and
        // a player who chose it keeps it. On says nothing a default does
        // not, and is dropped either way so it is read exactly once.
        if self.transparent_leaves.take() == Some(false) {
            self.transparent_leaves_chunks = 0;
        }
        self.transparent_leaves_chunks = nearest_stop(&TRANSPARENT_LEAVES_STOPS, self.transparent_leaves_chunks);
        self.relief_chunks = nearest_stop(&RELIEF_STOPS, self.relief_chunks);
        // Off, or far enough out that the near band is not the ground
        // under the player's feet. A settings file is user input, and a
        // threshold of one would mesh the chunk they are standing in out
        // of two-block lumps.
        //
        // **The environment is asked first, and this is the one place it
        // can be.** `lod_distance_chunks` is read by the mesher, by the
        // arena's ring bookkeeping and by the stones; an override applied
        // at one of those would leave the other two meshing to a
        // different line. Applied here, before the clamp, it is the value
        // every reader sees and it is bounded by the same rule a settings
        // file is. See `engine::opt::lod_distance` for why a phone needs
        // it reachable without a menu -- at the default of ten chunks
        // inside a render distance of twelve, only the outermost ring of
        // the world is coarse at all, and the phone's own stage line says
        // the solid pass is paying for triangles.
        self.lod_distance_chunks = crate::engine::opt::lod_distance(self.lod_distance_chunks);
        self.lod_distance_chunks = if self.lod_distance_chunks <= 0 {
            0
        } else {
            self.lod_distance_chunks.clamp(4, 64)
        };
        self.cloudiness = self.cloudiness.clamp(0.0, 1.0);
        self.anisotropy = match self.anisotropy {
            0..=1 => 1,
            2..=3 => 2,
            4..=7 => 4,
            8..=15 => 8,
            _ => 16,
        };
        // Powers of two up to 8, rounding *down*: a count wgpu has no
        // flag for is a validation error at the first pipeline, before
        // a frame is drawn, and 16 is refused by every desktop driver
        // this has been tried on. What the adapter actually offers is
        // a further cut the renderer makes; see `choose_sample_count`.
        self.msaa = match self.msaa {
            0..=1 => 1,
            2..=3 => 2,
            4..=7 => 4,
            _ => 8,
        };
        self.sky_scale = self.sky_scale.clamp(1, 4);
        // Half size is the smallest anybody could still read; four
        // times is one letter filling a phone. Outside that the player
        // cannot get back to the settings screen to undo it, which is
        // the only thing a clamp on a hand-editable file has to
        // prevent. **Not lowered for a phone**: a phone's 0.5 was inert,
        // not too high -- every step under its default was drawn as the
        // default -- and it means something now (`widgets::phone_share`).
        self.ui_scale = if self.ui_scale.is_finite() {
            self.ui_scale.clamp(crate::ui::widgets::SMALLEST_SIZE, 4.0)
        } else {
            1.0
        };
        self.button_opacity = if self.button_opacity.is_finite() {
            self.button_opacity.clamp(BUTTON_OPACITY_RANGE.0, BUTTON_OPACITY_RANGE.1)
        } else {
            default_button_opacity()
        };
        self.mesh_budget_ms = self.mesh_budget_ms.clamp(0.5, 33.0);
        self.chunk_budget_ms = self.chunk_budget_ms.clamp(0.5, 33.0);
        self.worker_threads = self.worker_threads.min(64);
        self.window_width = self.window_width.clamp(320, 7680);
        self.window_height = self.window_height.clamp(240, 4320);
    }
}

/// The client's own file, deliberately *not* `settings.toml`.
///
/// Both binaries read their config from the current working directory,
/// so running the server and the client from the same folder (which is
/// what `cargo run -p ...` does from the workspace root) had them
/// fighting over one `settings.toml`: whichever started last rewrote it
/// with its own defaults and the other one's settings vanished.
const SETTINGS_PATH: &str = "client_settings.toml";

/// The old shared name. Read once, for people upgrading, then left
/// alone -- a config file the user has edited shouldn't silently
/// disappear because the game renamed it.
const LEGACY_SETTINGS_PATH: &str = "settings.toml";

impl ClientSettings {
    pub fn load_or_default() -> Self {
        let mut settings = match std::fs::read_to_string(SETTINGS_PATH) {
            Ok(text) => Self::parse(&text, SETTINGS_PATH),
            Err(_) => match std::fs::read_to_string(LEGACY_SETTINGS_PATH) {
                Ok(text) => {
                    // Migrate: parse the old file, write the new one,
                    // and say so. The old file stays where it is.
                    println!(
                        "migrating settings from {LEGACY_SETTINGS_PATH} to {SETTINGS_PATH}"
                    );
                    let migrated = Self::parse(&text, LEGACY_SETTINGS_PATH);
                    migrated.write_defaults();
                    migrated
                }
                Err(_) => {
                    let settings = Self::default();
                    settings.write_defaults();
                    settings
                }
            },
        };
        settings.clamp();
        settings
    }

    fn parse(text: &str, path: &str) -> Self {
        match toml::from_str::<Self>(text) {
            Ok(mut settings) => {
                println!("loaded {path}");
                // **A file from before the СОЛНЦЕ row** is read as the step
                // of the preset it matches, not as the machine's default:
                // the default is MEDIUM's glare, and a file that was ULTRA
                // field for field would come back as ULTRA with the glare
                // only -- СВОЙ, on a screen the player never touched.
                let has_row = toml::from_str::<toml::Table>(text).is_ok_and(|table| table.contains_key("sun_effects"));
                if !has_row {
                    settings.sun_effects = settings.sun_effects_before_the_row();
                }
                settings.settle_the_planet_style(text);
                settings
            }
            Err(e) => {
                eprintln!("{path} is invalid ({e}), using defaults");
                Self::default()
            }
        }
    }

    /// **A file from before the chart was the default** opens on the chart
    /// unless it chose something else: see `planet_style_chosen`.
    fn settle_the_planet_style(&mut self, text: &str) {
        let has_flag = toml::from_str::<toml::Table>(text).is_ok_and(|table| table.contains_key("planet_style_chosen"));
        if !has_flag && !self.planet_style_chosen && self.planet_style == crate::ui::orbit::PlanetStyle::Pixels {
            self.planet_style = crate::ui::orbit::PlanetStyle::Chart;
        }
    }

    fn write_defaults(&self) {
        if let Ok(text) = toml::to_string_pretty(self) {
            if std::fs::write(SETTINGS_PATH, text).is_ok() {
                println!("wrote {SETTINGS_PATH}");
            }
        }
    }
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "settings_file_tests.rs"]
mod file_tests;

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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ClientSettings {
    pub server_addr: String,
    /// Sent to the server in the handshake and shown to other players.
    pub username: String,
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
    /// **The text window beside the game, on Windows.** Off by default:
    /// the program used to be a console program, so every launch opened a
    /// black window of log lines behind the game, which a player took for
    /// part of it and closed -- and closing it closed the game. On, it is
    /// opened (and closed again when switched off) by
    /// `platform::console::show`. Output sent to a file or a pipe goes
    /// there whatever this says, which is how a measurement reads it.
    #[serde(default)]
    pub console: bool,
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
    pub fog_enabled: bool,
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
    /// `lod::LEAVES_SEE_THROUGH_EVERYWHERE` is no limit, zero is solid
    /// everywhere. See `lod::leaves_see_through_at` for why the line is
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
    /// How thick the turf's own blades are drawn between the tufts
    /// (`engine::meadow`): off, sparse, thick, lush. "сделай так, чтобы
    /// трава и растительность была густой, как в жизни".
    ///
    /// **A graphics step and not a world rule**: the blades are the mesher's
    /// and nobody else's -- they cannot be pulled up, walked into or aimed
    /// at -- so a phone can draw bare turf and a desktop a hayfield over the
    /// same world. What each step costs is measured beside
    /// `meadow::Density::clumps`. Off on a phone by default, where nothing of
    /// it has been measured yet, and thick on a desktop.
    #[serde(default = "default_grass_density")]
    pub grass_density: crate::engine::meadow::Density,
    /// How much the wind moves the grass, the plants and the leaves
    /// (`engine::sway`): off, gentle, or as the world's wind blows. Applied
    /// the frame it is changed -- it is a number the shader reads, not a
    /// mesh. Off on a phone by default, for `grass_density`'s reason.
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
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
            Emits::Act => "BOW/DIG UP",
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

            Emits::Guard => Msg::ThumbGuard,
            Emits::Act => Msg::ThumbAct,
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
            // map, and that piece of the top edge is the world's again. A
            // saved arrangement that still names MAP is read without it:
            // see `laid_over_the_shipped`.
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
        }
    }
}

impl TouchLayout {
    /// One placement per `touch::Control`. Indexed against
    /// `Control::ALL`, which nothing in the type system enforces, so a
    /// test in `touch` checks the two agree.
    pub const BUTTONS: usize = 9;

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
    }

}

/// See-through near and solid past six chunks: see
/// `ClientSettings::transparent_leaves_chunks` for the arithmetic.
fn default_transparent_leaves_chunks() -> i32 {
    6
}

/// The stops the see-through leaves row walks, in chunks: solid
/// everywhere, then out to sixteen, then no limit.
pub const TRANSPARENT_LEAVES_STOPS: [i32; 9] =
    [0, 2, 3, 4, 6, 8, 12, 16, crate::engine::lod::LEAVES_SEE_THROUGH_EVERYWHERE];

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

fn default_grass_density() -> crate::engine::meadow::Density {
    if cfg!(target_os = "android") {
        crate::engine::meadow::Density::Off
    } else {
        crate::engine::meadow::Density::Thick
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

/// On a desktop, off on a phone: see `ClientSettings::heat_haze`.
fn default_heat_haze() -> bool {
    !cfg!(target_os = "android")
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
            username: "player".to_string(),
            window_width: 1280,
            window_height: 720,
            fullscreen: false,
            detailed_numbers: false,
            first_person_body: default_first_person_body(),
            chat_timestamps: false,
            console: false,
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

            fog_enabled: true,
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
            grass_density: default_grass_density(),
            wind_sway: default_wind_sway(),
            curvature: crate::engine::curvature::Curvature::default(),
            shadows: crate::engine::shadow::Mode::Off,
            shadow_distance: default_shadow_distance(),
            plant_shadows: crate::engine::shadow::PlantShadows::Trees,
            fire_shadows: crate::engine::lamp_shadow::FireShadows::All,
            lighting: crate::engine::lighting::default_quality(),
            detail_distance: 0.7,
            lod_distance_chunks: default_lod_distance(),
            block_shade: default_block_shade(),
            ground_variation: default_ground_variation(),
            heat_haze: default_heat_haze(),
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
            use crate::engine::meadow::Density;
            match raw.trim() {
                "off" | "0" => self.grass_density = Density::Off,
                "sparse" | "1" => self.grass_density = Density::Sparse,
                "thick" | "2" => self.grass_density = Density::Thick,
                "lush" | "3" => self.grass_density = Density::Lush,
                other => eprintln!("PRIMITIVE_GRASS={other} is none of off, sparse, thick, lush; ignored"),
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
    pub plant_shadows: crate::engine::shadow::PlantShadows,
    pub fire_shadows: crate::engine::lamp_shadow::FireShadows,
    pub lighting: crate::engine::lighting::Quality,
    pub block_shade: bool,
    pub ground_variation: bool,
    pub heat_haze: bool,
    pub sky_scale: u32,
    pub fog_enabled: bool,
    pub ambient_occlusion: f32,
    pub detail_distance: f32,
    pub lod_distance_chunks: i32,
    pub lod_quality: crate::engine::lod::Quality,
    pub cloudiness: f32,
    pub transparent_leaves_chunks: i32,
    pub relief_chunks: i32,
    pub grass_density: crate::engine::meadow::Density,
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
        use crate::engine::meadow::Density;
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
                msaa: 4,
                anisotropy: 4,
                shadows: Mode::Off,
                shadow_distance: 96.0,
                plant_shadows: PlantShadows::Trees,
                fire_shadows: FireShadows::All,
                lighting: Light::Simple,
                block_shade: true,
                ground_variation: true,
                heat_haze: true,
                sky_scale: 3,
                fog_enabled: true,
                ambient_occlusion: 0.45,
                detail_distance: 0.7,
                lod_distance_chunks: 10,
                lod_quality: Lod::Normal,
                cloudiness: 0.45,
                transparent_leaves_chunks: 6,
                relief_chunks: 4,
                grass_density: Density::Thick,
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
                plant_shadows: PlantShadows::Trees,
                fire_shadows: FireShadows::All,
                lighting: Light::Simple,
                block_shade: false,
                ground_variation: false,
                heat_haze: false,
                sky_scale: 3,
                fog_enabled: true,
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
                grass_density: Density::Off,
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
                plant_shadows: PlantShadows::Off,
                fire_shadows: FireShadows::Off,
                lighting: Light::Simple,
                block_shade: false,
                ground_variation: false,
                heat_haze: false,
                sky_scale: 4,
                fog_enabled: true,
                ambient_occlusion: 0.0,
                detail_distance: 0.2,
                lod_distance_chunks: 4,
                lod_quality: Lod::Coarse,
                cloudiness: 0.0,
                transparent_leaves_chunks: 0,
                relief_chunks: 0,
                grass_density: Density::Off,
                wind_sway: Sway::Off,
                curvature: crate::engine::curvature::Curvature::AsIs,
            },
            // Twice the world MEDIUM draws, with the hard shadows on. Hard
            // rather than Soft because it is the cheaper step and the one
            // whose edge is the edge of a block, which is the look this
            // game's shadows were asked for.
            Preset::High => Graphics {
                render_distance_chunks: 12,
                resolution_scale: Some(1.0),
                msaa: 4,
                anisotropy: 8,
                shadows: Mode::Hard,
                shadow_distance: 96.0,
                plant_shadows: PlantShadows::Trees,
                fire_shadows: FireShadows::Few,
                lighting: Light::Balanced,
                block_shade: true,
                ground_variation: true,
                heat_haze: true,
                sky_scale: 2,
                fog_enabled: true,
                ambient_occlusion: 0.45,
                detail_distance: 0.85,
                lod_distance_chunks: 12,
                lod_quality: Lod::Fine,
                cloudiness: 0.45,
                transparent_leaves_chunks: 8,
                relief_chunks: 6,
                grass_density: Density::Thick,
                wind_sway: Sway::Full,
                curvature: crate::engine::curvature::Curvature::AsIs,
            },
            // The whole streamed world, meshed block for block to its edge.
            // `lod_distance_chunks: 0` is the simplification off, which is
            // the one step here that costs triangles rather than pixels --
            // see `engine::lod_bands_repro` for where they are.
            Preset::Ultra => Graphics {
                render_distance_chunks: MAX_RENDER_DISTANCE,
                resolution_scale: Some(1.0),
                msaa: 8,
                anisotropy: 16,
                shadows: Mode::Soft,
                shadow_distance: 192.0,
                plant_shadows: PlantShadows::All,
                fire_shadows: FireShadows::All,
                lighting: Light::High,
                block_shade: true,
                ground_variation: true,
                heat_haze: true,
                sky_scale: 1,
                fog_enabled: true,
                ambient_occlusion: 0.6,
                detail_distance: 1.0,
                lod_distance_chunks: 0,
                lod_quality: Lod::Fine,
                cloudiness: 0.45,
                transparent_leaves_chunks: crate::engine::lod::LEAVES_SEE_THROUGH_EVERYWHERE,
                relief_chunks: 8,
                grass_density: Density::Lush,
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
    /// The graphics rows as they stand. See [`Graphics`].
    pub fn graphics(&self) -> Graphics {
        Graphics {
            render_distance_chunks: self.render_distance_chunks,
            resolution_scale: self.resolution_scale,
            msaa: self.msaa,
            anisotropy: self.anisotropy,
            shadows: self.shadows,
            shadow_distance: self.shadow_distance,
            plant_shadows: self.plant_shadows,
            fire_shadows: self.fire_shadows,
            lighting: self.lighting,
            block_shade: self.block_shade,
            ground_variation: self.ground_variation,
            heat_haze: self.heat_haze,
            sky_scale: self.sky_scale,
            fog_enabled: self.fog_enabled,
            ambient_occlusion: self.ambient_occlusion,
            detail_distance: self.detail_distance,
            lod_distance_chunks: self.lod_distance_chunks,
            lod_quality: self.lod_quality,
            cloudiness: self.cloudiness,
            transparent_leaves_chunks: self.transparent_leaves_chunks,
            relief_chunks: self.relief_chunks,
            grass_density: self.grass_density,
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
            plant_shadows,
            fire_shadows,
            lighting,
            block_shade,
            ground_variation,
            heat_haze,
            sky_scale,
            fog_enabled,
            ambient_occlusion,
            detail_distance,
            lod_distance_chunks,
            lod_quality,
            cloudiness,
            transparent_leaves_chunks,
            relief_chunks,
            grass_density,
            wind_sway,
            curvature,
        } = graphics;
        self.render_distance_chunks = render_distance_chunks;
        self.resolution_scale = resolution_scale;
        self.msaa = msaa;
        self.anisotropy = anisotropy;
        self.shadows = shadows;
        self.shadow_distance = shadow_distance;
        self.plant_shadows = plant_shadows;
        self.fire_shadows = fire_shadows;
        self.lighting = lighting;
        self.block_shade = block_shade;
        self.ground_variation = ground_variation;
        self.heat_haze = heat_haze;
        self.sky_scale = sky_scale;
        self.fog_enabled = fog_enabled;
        self.ambient_occlusion = ambient_occlusion;
        self.detail_distance = detail_distance;
        self.lod_distance_chunks = lod_distance_chunks;
        self.lod_quality = lod_quality;
        self.cloudiness = cloudiness;
        self.transparent_leaves_chunks = transparent_leaves_chunks;
        self.relief_chunks = relief_chunks;
        self.grass_density = grass_density;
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
        // prevent.
        self.ui_scale = if self.ui_scale.is_finite() {
            self.ui_scale.clamp(0.5, 4.0)
        } else {
            1.0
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
            Ok(settings) => {
                println!("loaded {path}");
                settings
            }
            Err(e) => {
                eprintln!("{path} is invalid ({e}), using defaults");
                Self::default()
            }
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
mod tests {
    use super::*;

    /// The mods folder is looked for where the game is, not where the
    /// game happens to have been started from.
    ///
    /// A bare `mods` is read against the working directory, and a game
    /// launched from a shortcut, a file manager or a store client has
    /// whatever working directory the launcher felt like -- usually not
    /// the folder holding the executable. The symptom is the worst kind
    /// there is: a mod installed correctly, in the right folder, that
    /// the game never mentions and cannot be told about.
    #[test]
    fn the_mods_folder_is_found_beside_the_game_rather_than_beside_the_shortcut() {
        let found = resolve_mods_dir();
        assert!(
            found.is_absolute() || found == std::path::Path::new("mods"),
            "either a real location or the honest fallback, not something in between: {}",
            found.display()
        );
        // Running the tests, the repository's own `mods/` is there, so
        // this must have resolved to a real folder rather than to the
        // fallback.
        assert!(
            found.is_dir(),
            "the repository has a mods folder and this did not find it: {}",
            found.display()
        );
    }

    /// A moved button is still moved after the game is shut.
    ///
    /// **The half that was missing.** `TouchLayout` had a `Default`
    /// written out so RESET had somewhere to go back to, and a
    /// `same_as` so a screen could tell a changed arrangement from an
    /// untouched one -- and nothing ever stored one. The frame loop
    /// asked for `TouchLayout::default()` outright, so the arrangement
    /// could not be changed, and could not have been given a screen to
    /// change it on, because there was nowhere for the answer to live.
    ///
    /// Round-tripped through the file rather than compared in memory:
    /// what broke here would break in `serde`, not in the struct.
    #[test]
    fn a_moved_thumb_control_survives_being_written_down() {
        let mut settings = ClientSettings::default();
        let shipped = settings.touch_layout;
        settings.touch_layout.buttons[0].inset = (0.31, 0.29);
        settings.touch_layout.buttons[0].corner = Corner::TopLeft;
        settings.touch_layout.stick.width = 0.21;

        let written = toml::to_string(&settings).expect("settings must serialise");
        let read: ClientSettings = toml::from_str(&written).expect("and parse back");

        assert!(
            !read.touch_layout.same_as(&shipped),
            "the arrangement came back as the one that shipped",
        );
        assert!(
            read.touch_layout.same_as(&settings.touch_layout),
            "the arrangement did not survive the file",
        );
    }

    /// A file written before any of this opens, and opens on the
    /// arrangement the game shipped with.
    ///
    /// Every player's settings file is one of these, so this is not a
    /// corner case -- it is the first launch after the update.
    #[test]
    fn a_settings_file_with_no_arrangement_in_it_gets_the_one_that_shipped() {
        let read: ClientSettings =
            toml::from_str("username = \"кто-то\"
").expect("an old file must still parse");
        assert_eq!(read.username, "кто-то");
        assert!(
            read.touch_layout.same_as(&TouchLayout::default()),
            "an old file came back with an arrangement nobody chose",
        );
    }

    /// The word on the modifier is one a phone player can read.
    ///
    /// `key_name` calls it `L SHIFT`, which names a key that glass does
    /// not have a second of. See [`Emits::label`].
    #[test]
    fn the_modifier_button_is_labelled_for_the_glass_and_not_for_a_keyboard() {
        assert_eq!(Emits::Key(crate::platform::Key::ShiftLeft).label(), "SHIFT");
    }

    /// A phone in Russian names its places in Russian, and every word on
    /// the glass in every language is one the font can draw. The key names
    /// stay what the key is called. See [`Emits::label_in`].
    #[test]
    fn a_thumb_button_names_its_place_in_the_players_language() {
        use crate::platform::Key;
        use crate::ui::lang::Language;
        assert_eq!(Emits::Key(Key::KeyM).label_in(Language::Russian), "КАРТА");
        assert_eq!(Emits::Key(Key::KeyI).label_in(Language::English), Emits::Key(Key::KeyI).label());
        assert_eq!(Emits::Key(Key::ShiftLeft).label_in(Language::Russian), "SHIFT");
        for language in Language::ALL.iter().copied() {
            for emits in [Emits::Mine, Emits::Place, Emits::More, Emits::Act, Emits::Guard]
                .into_iter()
                .chain([Key::Escape, Key::Enter, Key::Space, Key::KeyI, Key::KeyM, Key::ShiftLeft].map(Emits::Key))
            {
                use crate::platform::touch::ActOnGlass;
                for act in [ActOnGlass::Either, ActOnGlass::Bow, ActOnGlass::Uproot] {
                    let word = emits.label_as(act, language);
                    assert!(!word.is_empty(), "{emits:?} as {act:?} says nothing in {language:?}");
                    for c in word.chars() {
                        assert!(crate::engine::texture::GLYPHS.contains(c), "{c:?} of {word:?} is not in the font");
                    }
                }
            }
        }
    }

    #[test]
    fn the_background_scene_is_stored_by_name_and_survives_sanitising() {
        // The value goes on the settings screen as well as into the
        // file, so it has to be a word in both places -- an earlier
        // version of this row held a block *id* stringified, and a
        // fresh install showed a numeral where a word goes.
        let fresh = ClientSettings::default();
        assert_eq!(fresh.menu_background_scene, MENU_SCENE_ANY);
        assert_eq!(fresh.menu_background_place(), None, "random is not a place");
        // Sanitising leaves a good value alone rather than rewriting it.
        let mut same = fresh.clone();
        same.sanitize();
        assert_eq!(same.menu_background_scene, fresh.menu_background_scene);
        for place in Place::ALL {
            let mut chosen = ClientSettings {
                menu_background_scene: place.name().to_string(),
                ..Default::default()
            };
            chosen.sanitize();
            assert_eq!(chosen.menu_background_place(), Some(place));
        }
    }

    #[test]
    fn fog_scales_with_render_distance() {
        let s = ClientSettings::default();
        let (near_start, near_end) = s.fog_range(4);
        let (far_start, far_end) = s.fog_range(12);
        assert!(far_start > near_start && far_end > near_end);
        assert!(near_start < near_end, "fog must start before it ends");
    }

    #[test]
    fn a_nonsense_config_is_clamped_not_obeyed() {
        let mut s = ClientSettings {
            render_distance_chunks: 9999,
            fov_degrees: 0.0,
            fog_start_share: 5.0,
            mesh_budget_ms: -3.0,
            ..Default::default()
        };
        s.clamp();
        assert!(s.render_distance_chunks <= 24);
        assert!(s.fov_degrees >= 30.0);
        assert!(s.fog_start_share < 1.0, "a fog that begins where the world ends is a wall");
        let mut nan = ClientSettings { fog_start_share: f32::NAN, ..Default::default() };
        nan.clamp();
        assert!(nan.fog_start_share.is_finite());
        assert!(s.mesh_budget_ms > 0.0);
    }

    #[test]
    fn a_settings_file_saved_before_the_last_button_still_loads_and_gains_it() {
        // The seventh thumb button arrived with the journal and the
        // eighth with the modifier that stands in for shift, and this is
        // the first launch after either: a file written with one fewer
        // must keep what the player set and grow the new one where it
        // ships -- the alternative is the whole file replaced by
        // defaults, language and keys included.
        //
        // **Against the arrangement rather than against a named key**,
        // which is what it used to do: the assertion said the last
        // button is `M`, so the day an eighth was appended a test about
        // old files went red for a reason that had nothing to do with
        // old files.
        let mut settings = ClientSettings {
            username: "old hand".to_string(),
            ..ClientSettings::default()
        };
        settings.touch_layout.buttons[0].inset = (0.3, 0.4);
        let mut value = toml::Value::try_from(&settings).expect("a value");
        value
            .get_mut("touch_layout")
            .and_then(|layout| layout.get_mut("buttons"))
            .and_then(|buttons| buttons.as_array_mut())
            .expect("the buttons are a list")
            .pop();
        let text = toml::to_string(&value).expect("written");
        let read: ClientSettings = toml::from_str(&text).expect("a six-button file must still parse");
        assert_eq!(read.username, "old hand", "the rest of the file was thrown away");
        assert_eq!(read.touch_layout.buttons[0].inset, (0.3, 0.4), "the player's arrangement was lost");
        let last = TouchLayout::BUTTONS - 1;
        assert!(
            read.touch_layout.buttons[last].same_as(&TouchLayout::default().buttons[last]),
            "the new button did not arrive where it ships"
        );
    }

    /// The arrangements players have on disk from the days the bow and the
    /// careful dig were two buttons: nine (the dig's appended after the
    /// eight), ten (the bow's and the shield's appended instead) and eleven
    /// (both). Each must come out with the act button where the player put
    /// it and nothing else moved -- and by position, the ten-button file
    /// used to hand the shield's place to whatever sat ninth.
    #[test]
    fn an_arrangement_saved_with_a_bow_button_or_a_dig_up_button_or_both_reads_into_the_one_act_button() {
        let shipped = TouchLayout::default();
        let slot = |emits: Emits| shipped.buttons.iter().position(|b| b.emits == emits).expect("shipped");
        let (act, guard) = (slot(Emits::Act), slot(Emits::Guard));
        // The eight that every one of these files begins with, the first
        // moved so a positional mix-up would show: the seven that still
        // ship, and MAP where it stood, after F3 -- every file from those
        // days has it, and none of them may come out with it.
        let mut seven: Vec<Placement> = shipped.buttons.iter().copied().filter(|b| !matches!(b.emits, Emits::Act | Emits::Guard)).collect();
        assert_eq!(seven.len(), 7);
        seven[0].inset = (0.31, 0.29);
        let map = Placement { corner: Corner::TopRight, inset: (0.43, 0.13), emits: Emits::Key(crate::platform::Key::KeyM), ..shipped.buttons[0] };
        let mut eight = seven.clone();
        eight.insert(6, map);
        let dig = Placement { corner: Corner::TopRight, inset: (0.11, 0.21), emits: Emits::Act, ..shipped.buttons[act] };
        let bow = Placement { inset: (0.17, 0.13), ..shipped.buttons[act] };
        let shield = Placement { inset: (0.23, 0.19), ..shipped.buttons[guard] };
        let file = |tail: &[(Placement, &str)]| {
            let mut buttons = Vec::new();
            for (placement, name) in eight.iter().map(|b| (*b, "")).chain(tail.iter().copied()) {
                let mut entry = toml::Value::try_from(placement).expect("a placement writes");
                // Written as the old names were, not as the new one.
                if !name.is_empty() {
                    entry.as_table_mut().expect("a table").insert("emits".into(), toml::Value::String(name.into()));
                }
                buttons.push(entry);
            }
            let mut value = toml::Value::try_from(ClientSettings::default()).expect("a value");
            *value.get_mut("touch_layout").and_then(|layout| layout.get_mut("buttons")).expect("the buttons") = toml::Value::Array(buttons);
            let text = toml::to_string(&value).expect("written");
            let read: ClientSettings = toml::from_str(&text).unwrap_or_else(|e| panic!("an old arrangement did not parse: {e}
{text}"));
            read.touch_layout
        };
        let everyone_else_kept = |read: &TouchLayout, which: &str| {
            assert!(read.buttons.iter().all(|b| b.emits != map.emits), "{which}: the retired MAP came back on the glass");
            for placement in &seven {
                let at = read.buttons.iter().position(|b| b.emits == placement.emits).expect("kept");
                assert!(read.buttons[at].same_as(placement), "{which}: {:?} lost its place", placement.emits);
            }
            assert_eq!(read.buttons.iter().filter(|b| b.emits == Emits::Act).count(), 1, "{which}: other than one act button");
        };

        let nine = file(&[(dig, "Uproot")]);
        everyone_else_kept(&nine, "nine");
        assert!(nine.buttons[act].same_as(&dig), "nine: the dig's place was lost");
        assert!(nine.buttons[guard].same_as(&shipped.buttons[guard]), "nine: SHIELD did not arrive where it ships");

        let ten = file(&[(bow, "Draw"), (shield, "")]);
        everyone_else_kept(&ten, "ten");
        assert!(ten.buttons[act].same_as(&bow), "ten: the bow's place was lost");
        assert!(ten.buttons[guard].same_as(&shield), "ten: the shield's place was lost");

        let eleven = file(&[(dig, "Uproot"), (bow, "Draw"), (shield, "")]);
        everyone_else_kept(&eleven, "eleven");
        assert!(eleven.buttons[act].same_as(&bow), "eleven: the act button did not keep the bow's place");
        assert!(eleven.buttons[guard].same_as(&shield), "eleven: the shield's place was lost");

        // ...and what this build writes, it reads back as it was.
        let mut now = shipped;
        now.buttons[act].inset = (0.19, 0.17);
        let settings = ClientSettings { touch_layout: now, ..ClientSettings::default() };
        let read: ClientSettings = toml::from_str(&toml::to_string(&settings).expect("written")).expect("read");
        assert!(read.touch_layout.same_as(&now));
    }

    #[test]
    fn partial_config_keeps_defaults() {
        let parsed: ClientSettings = toml::from_str("username = \"shamkhan\"").unwrap();
        assert_eq!(parsed.username, "shamkhan");
        assert!(parsed.fog_enabled);
    }

    fn test_world() -> crate::logic::worlds::World {
        crate::logic::worlds::World {
            name: "Test".to_string(),
            seed: Some(77),
            preset: primitive_shared::worldgen::Preset::Normal,
            zone: primitive_shared::worldgen::Zone::Temperate,
            scale: primitive_shared::worldgen::Scale::Earth,
            planet: primitive_shared::worldgen::PlanetSize::default(),
            ground_events: primitive_shared::upheaval::Frequency::Rare,
            landing: None,
            world_time: None,
            bytes: 0,
            directory: std::path::PathBuf::from("saves/test"),
            last_played: 0,
        }
    }

    #[test]
    fn a_singleplayer_world_is_not_reachable_from_the_network() {
        // Binding 0.0.0.0 would quietly turn "playing alone" into
        // "hosting a public server".
        let server = ClientSettings::default().singleplayer_server(&test_world());
        assert!(
            server.bind_addr.starts_with("127.0.0.1:"),
            "bound to {}",
            server.bind_addr
        );
        assert!(
            server.bind_addr.ends_with(":0"),
            "should let the OS pick the port so two copies can run at once"
        );
    }

    #[test]
    fn in_singleplayer_the_render_distance_row_is_the_distance_drawn() {
        // **A render distance of 24 that looked like ten.** The local
        // server had a view distance of its own -- LOCAL WORLD DISTANCE,
        // ten by default -- and the client draws the smaller of what it
        // asks for and what `Welcome` says is streamed. So the row read 24
        // and ten chunks were drawn. Stated as that same `min` over every
        // value the row can hold, so no second number can come back in
        // under it.
        for wanted in 1..=MAX_RENDER_DISTANCE {
            let settings = ClientSettings {
                render_distance_chunks: wanted,
                ..ClientSettings::default()
            };
            let cap = settings.singleplayer_server(&test_world()).view_distance_chunks;
            assert_eq!(
                settings.render_distance_chunks.min(cap.max(1)),
                wanted,
                "the row says {wanted} and the local server streams {cap}"
            );
        }
    }

    #[test]
    fn a_file_with_the_old_local_world_distance_still_draws_what_its_row_says() {
        // The player's own file: 24 in the row and a leftover local
        // distance. It has to open, and the leftover has to mean nothing.
        let mut parsed: ClientSettings = toml::from_str(
            "render_distance_chunks = 24\nsingleplayer_view_distance_chunks = 10\n",
        )
        .expect("a file from before the row went must still parse");
        parsed.sanitize();
        let cap = parsed.singleplayer_server(&test_world()).view_distance_chunks;
        assert_eq!(parsed.render_distance_chunks.min(cap), 24);
    }

    #[test]
    fn a_singleplayer_world_runs_no_plugins_and_no_anticheat() {
        let server = ClientSettings::default().singleplayer_server(&test_world());
        assert!(server.plugin_dir.is_empty());
        assert!(!server.anticheat.enabled);
    }

    #[test]
    fn the_world_supplies_its_own_seed_and_folder() {
        // Not the client config: two worlds must keep their own terrain.
        let server = ClientSettings::default().singleplayer_server(&test_world());
        assert_eq!(server.world_seed, 77);
        assert!(server.world_dir.contains("test"));
        assert_eq!(server.server_name, "Test");
    }

    #[test]
    fn the_world_supplies_its_own_type_as_well_as_its_seed() {
        // The other half of what a world is. A test world whose preset
        // did not reach the server is a test world that generates
        // ordinary terrain and drops the player wherever the noise puts
        // them, with a `world.toml` that still says "test".
        use primitive_shared::worldgen::Preset;
        let showcase = crate::logic::worlds::World {
            preset: Preset::Test,
            ..test_world()
        };
        let server = ClientSettings::default().singleplayer_server(&showcase);
        assert_eq!(server.world_preset, Preset::Test);
        assert_eq!(
            ClientSettings::default()
                .singleplayer_server(&test_world())
                .world_preset,
            Preset::Normal
        );
    }

    #[test]
    fn a_world_with_no_recorded_seed_falls_back_to_the_configured_one() {
        // The layout from before worlds had metadata genuinely didn't
        // record a seed, and that default is what generated it.
        let client = ClientSettings {
            singleplayer_seed: 4242,
            ..Default::default()
        };
        let legacy = crate::logic::worlds::World {
            seed: None,
            ..test_world()
        };
        assert_eq!(client.singleplayer_server(&legacy).world_seed, 4242);
    }

    #[test]
    fn worlds_are_saved_somewhere_of_their_own() {
        // The standalone server defaults to `world/` in the working
        // directory, and the client is normally run from the same one.
        let client = ClientSettings::default();
        let server_default = primitive_server::settings::ServerSettings::default();
        assert_ne!(client.singleplayer_world_dir, server_default.world_dir);
        assert!(!client.singleplayer_world_dir.is_empty());
    }

    #[test]
    fn an_unknown_background_scene_falls_back_instead_of_failing() {
        // The name comes from a file a person can edit. A typo should
        // give some place or other, not an empty screen.
        let mut s = ClientSettings {
            menu_background_scene: "cheese".to_string(),
            ..Default::default()
        };
        assert_eq!(s.menu_background_place(), None);
        s.sanitize();
        assert_eq!(
            s.menu_background_scene, MENU_SCENE_ANY,
            "the file should be corrected"
        );
    }

    #[test]
    fn a_settings_file_from_before_the_menu_had_a_world_behind_it_still_opens() {
        // **The upgrade path, and the reason this test exists.** Every
        // installed copy of the game has `menu_background_block` in its
        // file, and that row is gone: it chose which block to tile, and
        // there is no tiling any more. A file naming one has to load,
        // keep every other setting in it, and quietly land on `random`
        // -- not fail to parse and hand the player back the defaults,
        // which would silently reset their language and their key
        // bindings along with it.
        let old = r#"
username = "somebody"
menu_background = true
menu_background_block = "cobblestone"
fov_degrees = 95.0
"#;
        let mut parsed: ClientSettings = toml::from_str(old).expect("an old file must parse");
        parsed.sanitize();
        assert_eq!(parsed.username, "somebody");
        assert_eq!(parsed.fov_degrees, 95.0);
        assert!(parsed.menu_background);
        assert_eq!(parsed.menu_background_scene, MENU_SCENE_ANY);
    }

    #[test]
    fn the_menu_opens_on_a_world_unless_the_player_turns_it_off() {
        // The switch is what a weak phone needs, and the default is
        // what the game says about itself on the first screen. It was
        // off while the backdrop was tiled wallpaper -- a legibility
        // cost that bought nothing. See `logic::menu_scene`.
        assert!(ClientSettings::default().menu_background);
    }

    #[test]
    fn settings_edited_in_game_are_clamped_the_same_way_a_file_is() {
        // The settings screen writes these fields directly, so nonsense
        // typed into it has to be caught by the same limits.
        let mut s = ClientSettings {
            render_distance_chunks: 999,
            fov_degrees: 5.0,
            mouse_sensitivity: 100.0,
            ..Default::default()
        };
        s.sanitize();
        assert!(s.render_distance_chunks <= 24);
        assert!(s.fov_degrees >= 30.0);
        assert!(s.mouse_sensitivity <= 0.05);
    }
}

#[cfg(test)]
mod file_tests {
    use super::*;

    #[test]
    fn the_client_and_server_no_longer_share_a_filename() {
        // Regression: both binaries used "settings.toml" in the working
        // directory, so running them from the same folder meant each
        // overwrote the other's config with its own defaults.
        assert_ne!(SETTINGS_PATH, "settings.toml");
        assert_eq!(SETTINGS_PATH, "client_settings.toml");
    }

    #[test]
    fn an_old_settings_file_still_parses() {
        // Migration path: the legacy file is read with the same parser,
        // so an upgrading player keeps their tweaks.
        let legacy = "server_addr = \"10.0.0.5:7878\"\nfov_degrees = 95.0\n";
        let parsed = ClientSettings::parse(legacy, LEGACY_SETTINGS_PATH);
        assert_eq!(parsed.server_addr, "10.0.0.5:7878");
        assert_eq!(parsed.fov_degrees, 95.0);
    }

    #[test]
    fn a_broken_file_falls_back_instead_of_refusing_to_start() {
        let parsed = ClientSettings::parse("this is not toml {{{", SETTINGS_PATH);
        assert_eq!(parsed.server_addr, ClientSettings::default().server_addr);
    }

    #[test]
    fn a_file_written_before_a_setting_existed_keeps_the_old_look() {
        // Every setting added later needs a `serde` default, and the
        // default has to be what the game did before it existed --
        // otherwise upgrading silently changes the picture. Leaves are
        // the case in hand: they have always been see-through.
        let old = "server_addr = \"127.0.0.1:7878\"
";
        let mut parsed = ClientSettings::parse(old, SETTINGS_PATH);
        parsed.clamp();
        assert!(
            parsed.transparent_leaves_chunks > 0,
            "upgrading turned the canopy solid"
        );
        assert!(parsed.relief_chunks > 0, "upgrading laid every stone flat");
    }

    #[test]
    fn a_player_who_turned_the_canopy_solid_keeps_it_solid_after_the_switch_became_a_distance() {
        // `transparent_leaves = false` is what the old switch wrote. Read
        // as a default it would quietly make a weak machine's canopy
        // see-through again -- the frames it was turned off to win.
        let mut off = ClientSettings::parse("transparent_leaves = false\n", SETTINGS_PATH);
        off.clamp();
        assert_eq!(off.transparent_leaves_chunks, 0);
        let mut on = ClientSettings::parse("transparent_leaves = true\n", SETTINGS_PATH);
        on.clamp();
        assert_eq!(on.transparent_leaves_chunks, default_transparent_leaves_chunks());
        // ...and it is never written back, so it is read once.
        let text = toml::to_string_pretty(&off).expect("settings should serialise");
        assert!(!text.contains("transparent_leaves ="), "the old switch was written back:\n{text}");
    }

    #[test]
    fn a_hand_edited_leaf_or_stone_distance_lands_on_a_stop_the_row_can_show() {
        let mut odd = ClientSettings::parse("transparent_leaves_chunks = 7\nrelief_chunks = -3\n", SETTINGS_PATH);
        odd.clamp();
        assert!(TRANSPARENT_LEAVES_STOPS.contains(&odd.transparent_leaves_chunks));
        assert_eq!(odd.relief_chunks, 0);
        let mut far = ClientSettings::parse("transparent_leaves_chunks = 2147483647\nrelief_chunks = 40\n", SETTINGS_PATH);
        far.clamp();
        assert_eq!(far.transparent_leaves_chunks, crate::engine::lod::LEAVES_SEE_THROUGH_EVERYWHERE);
        assert_eq!(far.relief_chunks, 8);
    }

    #[test]
    // Written field by field on purpose: the point of the test is that
    // *each* one round-trips, and a struct literal would silently keep
    // passing when a new field is added.
    #[allow(clippy::field_reassign_with_default)]
    fn every_setting_survives_being_written_and_read_back() {
        // The screen edits these and the file stores them; a setting
        // that does not round-trip is one that resets itself whenever
        // the player restarts.
        // Written field by field on purpose: the point of the test is
        // that *each* one round-trips, and a struct literal would
        // silently keep passing when a new field is added.
        let mut settings = ClientSettings::default();
        settings.transparent_leaves_chunks = 3;
        settings.relief_chunks = 0;
        settings.shadows = crate::engine::shadow::Mode::Hard;
        settings.lighting = crate::engine::lighting::Quality::High;
        settings.fog_enabled = false;
        settings.anisotropy = 8;
        settings.msaa = 2;
        settings.render_distance_chunks = 12;
        settings.sky_scale = 2;

        let text = toml::to_string_pretty(&settings).expect("settings should serialise");
        let parsed = ClientSettings::parse(&text, SETTINGS_PATH);
        assert_eq!(parsed.transparent_leaves_chunks, 3, "the see-through leaf distance reset itself");
        assert_eq!(parsed.relief_chunks, 0, "flat stones came back with a thickness");
        assert_eq!(parsed.shadows, crate::engine::shadow::Mode::Hard, "hard shadows came back as something else");
        assert_eq!(parsed.lighting, crate::engine::lighting::Quality::High, "the lighting step reset itself");
        assert!(!parsed.fog_enabled);
        assert_eq!(parsed.anisotropy, 8);
        assert_eq!(parsed.msaa, 2);
        assert_eq!(parsed.render_distance_chunks, 12);
        assert_eq!(parsed.sky_scale, 2);
    }

    /// **A settings file for each step, so a step can be measured.**
    ///
    /// ```text
    /// PRESET_FILES=C:/absolute/dir cargo test -p primitive_client --lib \
    ///     the_preset_files_for_measuring -- --ignored --nocapture
    /// ```
    ///
    /// The steps are a table in this file and the benchmark is a whole game
    /// reading `client_settings.toml`, and the way those two meet without
    /// anybody typing nineteen numbers five times is for the table to write
    /// the file. Copy one over `client_settings.toml` and run
    /// `PRIMITIVE_AUTOSTART=night PRIMITIVE_BENCH=60 PRIMITIVE_VSYNC=0`.
    ///
    /// A tool rather than an assertion: what it writes is checked by
    /// `every_step_survives_being_written_down_and_read_back`, which is the
    /// same round trip without the disk.
    #[test]
    #[ignore = "a tool: writes a settings file per preset to PRESET_FILES"]
    fn the_preset_files_for_measuring() {
        let out = std::env::var("PRESET_FILES").unwrap_or_else(|_| ".".to_string());
        std::fs::create_dir_all(&out).expect("output directory");
        for preset in Preset::CHOOSABLE {
            let mut settings = ClientSettings::default();
            settings.set_graphics(preset.graphics());
            // The conditions the measurement is taken under, and the same
            // for every step: the frame rate uncapped and the console line
            // printing. See CLAUDE.md, "vsync = true caps the frame rate
            // and hides everything".
            settings.window_width = 1920;
            settings.window_height = 1080;
            settings.vsync = false;
            settings.fullscreen = false;
            settings.debug_overlay_on_start = true;
            settings.sanitize();
            assert_eq!(Preset::of(&settings), preset, "the file would not be the step it claims to be");
            let name = format!("{out}/client_settings.{preset:?}.toml").to_lowercase();
            std::fs::write(&name, toml::to_string_pretty(&settings).expect("serialise")).expect("write");
            println!("{name}");
        }
    }

    /// **The row must be invisible on the day it ships.**
    ///
    /// A preset that named no step for the settings a player already has
    /// would greet every one of them with СВОЙ -- which is true, and useless,
    /// and looks like the row is broken. So the two middle steps are the two
    /// defaults the game ships, field for field: MEDIUM on a desktop, LOW on
    /// a phone. Read `Preset::graphics` if this goes red; it is the table
    /// that has drifted from `ClientSettings::default`, or the default that
    /// has moved without the table.
    #[test]
    fn the_two_middle_steps_are_the_defaults_this_machine_already_had() {
        let shipped = Preset::of(&ClientSettings::default());
        assert_ne!(shipped, Preset::Custom, "a fresh install is on no named set at all");
        let wanted = if cfg!(target_os = "android") { Preset::Low } else { Preset::Medium };
        assert_eq!(shipped, wanted, "this machine's defaults are not the step they are meant to be");
        assert_eq!(Preset::shipped(), shipped, "the row would step out of СВОЙ onto a different set from the one that shipped");
        // ...and the *other* middle step is the other platform's, which is
        // the half of the claim this machine cannot check by running: the
        // five fields below are every one the two defaults differ in, so if
        // one of them stops differing the two steps have quietly become one.
        let (low, medium) = (Preset::Low.graphics(), Preset::Medium.graphics());
        assert_eq!(
            (low.resolution_scale.is_none(), low.msaa, low.anisotropy, low.block_shade),
            (true, 1, 1, false),
            "LOW is no longer the phone's default"
        );
        assert_eq!((medium.resolution_scale, medium.msaa, medium.anisotropy, medium.block_shade), (Some(1.0), 4, 4, true), "MEDIUM is no longer the desktop's default");
    }

    #[test]
    fn every_step_is_a_different_picture_from_the_one_beside_it() {
        // Named lists are cheap to write and easy to write twice over; two
        // steps that differ in nothing are a menu offering the player a
        // choice that does nothing.
        for (at, preset) in Preset::CHOOSABLE.iter().enumerate() {
            for other in &Preset::CHOOSABLE[at + 1..] {
                assert_ne!(preset.graphics(), other.graphics(), "{preset:?} and {other:?} are the same set of settings");
            }
        }
        // And the order is the order the row walks: pressing right never
        // asks for less world or a coarser sky.
        for pair in Preset::CHOOSABLE.windows(2) {
            let (cheap, dear) = (pair[0].graphics(), pair[1].graphics());
            assert!(cheap.render_distance_chunks <= dear.render_distance_chunks, "{:?} draws more world than {:?}", pair[0], pair[1]);
            assert!(cheap.sky_scale >= dear.sky_scale, "{:?} draws a finer sky than {:?}", pair[0], pair[1]);
            assert!(cheap.detail_distance <= dear.detail_distance, "{:?} draws tufts further than {:?}", pair[0], pair[1]);
            assert!(
                cheap.grass_density.clumps() <= dear.grass_density.clumps(),
                "{:?} draws a thicker meadow than {:?}",
                pair[0],
                pair[1]
            );
        }
    }

    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn a_set_writes_every_graphics_row_and_touches_nothing_else() {
        // A screen the player has already arranged to their taste: none of
        // these is about how well the world is drawn, and a preset that
        // muted the music or unlocked the frame rate would be a row nobody
        // dares press twice. See `settings::Graphics` for the list.
        let mut arranged = ClientSettings::default();
        arranged.username = "ingvar".to_string();
        arranged.language = crate::ui::lang::Language::Russian;
        arranged.vsync = false;
        arranged.ui_scale = 1.35;
        arranged.fov_degrees = 95.0;
        arranged.mouse_sensitivity = 0.004;
        arranged.master_volume = 0.15;
        arranged.music_volume = 0.0;
        arranged.menu_background = false;
        arranged.view_bob = 0.3;
        arranged.sanitize();
        for preset in Preset::CHOOSABLE {
            let mut trial = arranged.clone();
            trial.set_graphics(preset.graphics());
            trial.sanitize();
            assert_eq!(trial.graphics(), preset.graphics(), "{preset:?} did not survive the clamp a hand-edited file goes through");
            assert_eq!(Preset::of(&trial), preset, "{preset:?} does not read back as itself");
            assert_eq!(trial.username, arranged.username, "{preset:?} renamed the player");
            assert_eq!(trial.language, arranged.language, "{preset:?} changed the language");
            assert_eq!(trial.vsync, arranged.vsync, "{preset:?} touched vsync");
            assert_eq!(trial.ui_scale, arranged.ui_scale, "{preset:?} resized the interface");
            assert_eq!(trial.fov_degrees, arranged.fov_degrees, "{preset:?} moved the field of view");
            assert_eq!(trial.mouse_sensitivity, arranged.mouse_sensitivity, "{preset:?} changed how the view turns");
            assert_eq!((trial.master_volume, trial.music_volume), (arranged.master_volume, arranged.music_volume), "{preset:?} changed the volume");
            assert_eq!(trial.menu_background, arranged.menu_background, "{preset:?} turned the menu backdrop about");
            assert_eq!(trial.view_bob, arranged.view_bob, "{preset:?} changed how the view bobs");
            // `Keybinds` has no `PartialEq` and does not need one for this:
            // what it is written to the file as is the whole of what it is.
            assert_eq!(
                toml::to_string(&trial.keybinds).expect("keys serialise"),
                toml::to_string(&arranged.keybinds).expect("keys serialise"),
                "{preset:?} rebound a key"
            );
        }
    }

    #[test]
    fn every_step_survives_being_written_down_and_read_back() {
        // The row is derived from the fields rather than stored, so a value
        // the file rounds or the clamp moves is a set that reads as СВОЙ the
        // next time the game opens -- with nothing at all to say why.
        for preset in Preset::CHOOSABLE {
            let mut settings = ClientSettings::default();
            settings.set_graphics(preset.graphics());
            settings.sanitize();
            let text = toml::to_string_pretty(&settings).expect("settings should serialise");
            let parsed = ClientSettings::parse(&text, SETTINGS_PATH);
            assert_eq!(Preset::of(&parsed), preset, "{preset:?} came back from the file as something else");
        }
    }

    #[test]
    fn the_lowest_step_is_still_a_game_a_person_can_play() {
        // "наибольшее число кадров при играбельной картинке": the world is
        // visible, the water is visible, the night is still night. The first
        // two are the render distance and the fog; the third is
        // `ambient_light`, which is not a graphics field at all and which no
        // preset may therefore reach -- that is the property being pinned
        // here, because "make it cheap" and "make it bright enough to see"
        // are exactly the two things that get confused.
        let potato = Preset::Potato.graphics();
        assert!(potato.render_distance_chunks >= 3, "the world ends inside the player's own build");
        assert!(potato.fog_enabled, "with no fog the end of a four-chunk world is a wall");
        assert!(potato.resolution_scale.is_some_and(|scale| scale >= RESOLUTION_SCALES[0]), "the lowest step draws fewer pixels than the row can step back to");
        let mut trial = ClientSettings::default();
        let (night, boost) = (trial.ambient_light, trial.block_light_boost);
        trial.set_graphics(potato);
        assert_eq!((trial.ambient_light, trial.block_light_boost), (night, boost), "the lowest step turned the lights up");
    }

    #[test]
    fn shadows_are_off_until_the_player_asks_for_them() {
        // Both roads to a settings struct: a fresh install, and a file
        // from before the line existed. Either one arriving with shadows
        // on would hand every player a second terrain pass they did not
        // choose.
        assert!(!ClientSettings::default().shadows.is_on(), "a fresh install has shadows on");
        let old = "server_addr = \"127.0.0.1:7878\"\nfov_degrees = 80.0\n";
        let parsed = ClientSettings::parse(old, SETTINGS_PATH);
        assert!(!parsed.shadows.is_on(), "a file written before the setting opened with shadows on");
    }

    #[test]
    fn a_file_from_when_shadows_were_a_switch_opens_with_the_shadows_it_had() {
        // `shadows = true` was the soft shadows, the only ones there were.
        // Read as anything but a step, it would be a parse error -- and a
        // parse error is every setting in the file back at its default.
        use crate::engine::shadow::Mode;
        let base = "server_addr = \"127.0.0.1:7878\"\nfov_degrees = 83.0\n";
        for (line, mode) in [("shadows = true", Mode::Soft), ("shadows = false", Mode::Off), ("shadows = \"hard\"", Mode::Hard)] {
            let parsed = ClientSettings::parse(&format!("{base}{line}\n"), SETTINGS_PATH);
            assert_eq!(parsed.shadows, mode, "`{line}` opened as {:?}", parsed.shadows);
            assert_eq!(parsed.fov_degrees, 83.0, "`{line}` threw the rest of the file away");
        }
    }

    #[test]
    fn the_light_stays_as_it_was_until_the_player_asks_for_more() {
        // Both roads, as for the shadows: a fresh install and a file from
        // before the row. The warmer steps cost measurable frame time
        // (see `lighting::default_quality`), so neither road may arrive
        // on one.
        use crate::engine::lighting::Quality;
        assert_eq!(ClientSettings::default().lighting, Quality::Simple, "a fresh install has the warm light on");
        let parsed = ClientSettings::parse("server_addr = \"127.0.0.1:7878\"\n", SETTINGS_PATH);
        assert_eq!(parsed.lighting, Quality::Simple, "a file written before the row opened on a dearer step");
    }

    #[test]
    fn a_file_without_a_sample_count_gets_the_platform_default() {
        // The line is new; every settings file in the world lacks it.
        let parsed = ClientSettings::parse("server_addr = \"127.0.0.1:7878\"\n", SETTINGS_PATH);
        assert_eq!(parsed.msaa, default_msaa());
        assert_eq!(parsed.msaa, if cfg!(target_os = "android") { 1 } else { 4 });
    }

    #[test]
    fn a_phone_with_three_million_pixels_opens_drawing_about_half_of_them() {
        // The device this was measured against: 1220x2712, 3.3 Mpx.
        // The whole claim of the automatic choice is that a screen
        // nobody chose does not get to decide the frame rate.
        let scale = auto_resolution_scale(1220 * 2712);
        assert_eq!(scale, 0.7, "a 3.3 Mpx phone opened at {scale}");
        let drawn = (1220.0 * scale).floor() * (2712.0 * scale).floor();
        assert!(
            drawn / (1220.0 * 2712.0) < 0.55,
            "drawing {drawn} of 3.3 million is not half of them",
        );
    }

    #[test]
    fn a_screen_no_bigger_than_the_game_was_developed_on_is_drawn_whole() {
        // 720p and 800p phones, and the 1280x720 this game's frame
        // times were all measured at. Scaling one of these would be
        // paying for a phone that does not need it in blur that
        // everybody sees.
        for pixels in [1280 * 720, 1280 * 800, 1600 * 900] {
            assert_eq!(auto_resolution_scale(pixels), 1.0, "at {pixels} pixels");
        }
        // A 1080p screen is a fifth over the target and is nudged by
        // about that much -- not left alone, and nowhere near the
        // bottom of the row either.
        assert_eq!(auto_resolution_scale(1920 * 1080), 0.9);
    }

    #[test]
    fn the_automatic_choice_never_goes_below_the_lowest_step_the_row_can_show() {
        // A 4K phone, a tablet, and the absurd: the row is what a
        // player uses to undo this, and a value it cannot display is a
        // value they cannot step away from.
        for pixels in [3840 * 2160, 2960 * 1440, u32::MAX] {
            let scale = auto_resolution_scale(pixels);
            assert!(
                RESOLUTION_SCALES.contains(&scale),
                "{pixels} pixels chose {scale}, which is not a step on the row",
            );
        }
        // And a window of nothing at all, which Android reports
        // mid-rotation, is not a division by zero.
        assert_eq!(auto_resolution_scale(0), 1.0);
    }

    #[test]
    fn a_settings_file_from_before_the_resolution_row_leaves_a_desktop_at_full_size() {
        // The row is new; every settings file in the world lacks it.
        // On a desktop the missing line has to mean "all of them" --
        // a player who upgrades must not find their monitor being
        // second-guessed.
        let parsed = ClientSettings::parse("server_addr = \"127.0.0.1:7878\"\n", SETTINGS_PATH);
        assert_eq!(parsed.resolution_scale, default_resolution_scale());
        #[cfg(not(target_os = "android"))]
        assert_eq!(parsed.resolution_scale, Some(1.0));
        #[cfg(target_os = "android")]
        assert_eq!(parsed.resolution_scale, None, "a phone decides for itself");
    }

    #[test]
    fn the_automatic_resolution_is_written_down_and_comes_back() {
        // **The step below sixty per cent is a step the row can be put on**,
        // and serde writes an absent `Option` as an absent key -- which is
        // the same file a player who has never touched the row has, and
        // therefore reads back as the platform's default. A desktop player
        // who chose AUTO got 100% back on every restart.
        let settings = ClientSettings { resolution_scale: None, ..ClientSettings::default() };
        let text = toml::to_string_pretty(&settings).expect("settings should serialise");
        assert!(text.contains("resolution_scale = \"auto\""), "the automatic choice was not written down: {text}");
        assert_eq!(ClientSettings::parse(&text, SETTINGS_PATH).resolution_scale, None, "the automatic choice did not come back");
        // ...and a number still round-trips as a number.
        let settings = ClientSettings { resolution_scale: Some(0.75), ..ClientSettings::default() };
        let text = toml::to_string_pretty(&settings).expect("settings should serialise");
        assert_eq!(ClientSettings::parse(&text, SETTINGS_PATH).resolution_scale, Some(0.75));
        // A file from before the word, and one with a whole number or a
        // typo in it: the first two are what they say, the third is the
        // platform's own answer rather than a parse error that would throw
        // the whole file away.
        assert_eq!(ClientSettings::parse("fov_degrees = 81.0\n", SETTINGS_PATH).resolution_scale, default_resolution_scale());
        assert_eq!(ClientSettings::parse("resolution_scale = 1\n", SETTINGS_PATH).resolution_scale, Some(1.0));
        let typo = ClientSettings::parse("resolution_scale = \"atuo\"\nfov_degrees = 81.0\n", SETTINGS_PATH);
        assert_eq!(typo.resolution_scale, default_resolution_scale());
        assert_eq!(typo.fov_degrees, 81.0, "a typo in one row threw the rest of the file away");
    }

    #[test]
    fn a_hand_edited_resolution_that_is_not_a_number_does_not_reach_the_swapchain() {
        // This one multiplies a window size and the product configures
        // a swapchain: NaN pixels is a validation panic before the
        // first frame, and 5000% is a phone trying to allocate a
        // framebuffer the size of a wall.
        for (asked, got) in [("nan", 1.0), ("0.0", 0.6), ("-3.0", 0.6), ("50.0", 1.0), ("0.8", 0.8)] {
            let mut parsed =
                ClientSettings::parse(&format!("resolution_scale = {asked}\n"), SETTINGS_PATH);
            parsed.sanitize();
            assert_eq!(parsed.resolution_scale, Some(got), "resolution_scale = {asked}");
        }
    }

    #[test]
    fn the_environment_can_ask_a_phone_for_full_resolution_or_auto_and_vsync_off() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |key: &str| {
                pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| v.to_string())
            }
        };
        let mut settings = ClientSettings { resolution_scale: None, vsync: true, ..Default::default() };
        settings.apply_measurement_overrides(env(&[("PRIMITIVE_RESOLUTION", "100"), ("PRIMITIVE_VSYNC", "0")]));
        assert_eq!(settings.resolution_scale, Some(1.0));
        assert!(!settings.vsync);
        settings.apply_measurement_overrides(env(&[("PRIMITIVE_RESOLUTION", "auto")]));
        assert_eq!(settings.resolution_scale, None);
        // Out of range is clamped like a hand-edited file; nonsense is
        // left alone rather than read as some number.
        settings.apply_measurement_overrides(env(&[("PRIMITIVE_RESOLUTION", "30%")]));
        assert_eq!(settings.resolution_scale, Some(0.6));
        settings.apply_measurement_overrides(env(&[("PRIMITIVE_RESOLUTION", "big"), ("PRIMITIVE_VSYNC", "yes")]));
        assert_eq!(settings.resolution_scale, Some(0.6));
        assert!(!settings.vsync);
    }

    #[test]
    fn a_sample_count_can_be_asked_for_without_a_menu_and_is_clamped_like_the_file() {
        // The four runs that answer "what does anti-aliasing cost here"
        // have to differ in one number and nothing else -- not in a
        // settings screen having been opened between them -- and on a
        // phone the settings screen is taps nobody can send.
        let env = |value: &'static str| {
            move |key: &str| (key == "PRIMITIVE_MSAA").then(|| value.to_string())
        };
        let mut settings = ClientSettings::default();
        for (asked, got) in [("1", 1), ("2", 2), ("4", 4), ("8", 8), ("16", 8), ("3", 2)] {
            settings.apply_measurement_overrides(env(asked));
            assert_eq!(settings.msaa, got, "PRIMITIVE_MSAA={asked}");
        }
        // Nonsense is ignored rather than read as some number, the way
        // an unparseable resolution is.
        settings.apply_measurement_overrides(env("lots"));
        assert_eq!(settings.msaa, 2);
    }

    #[test]
    fn a_sample_count_wgpu_has_no_flag_for_is_rounded_down_to_one_it_has() {
        // Only 1, 2, 4 and 8 exist as pipeline states; anything else
        // from a hand-edited file would be a validation panic before
        // the first frame.
        for (asked, got) in [(0, 1), (1, 1), (3, 2), (5, 4), (7, 4), (16, 8), (1000, 8)] {
            let mut parsed = ClientSettings::parse(&format!("msaa = {asked}\n"), SETTINGS_PATH);
            parsed.sanitize();
            assert_eq!(parsed.msaa, got, "msaa = {asked}");
        }
    }
}

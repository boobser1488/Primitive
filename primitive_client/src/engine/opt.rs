//! Frame-cost experiments, each behind its own environment switch.
//!
//! ## Why they are switches and not decisions
//!
//! Every line in here exists because of one measurement from a real
//! phone -- a Redmi Note 13 Pro 5G, Adreno 710, Vulkan, the `bench`
//! world, the player standing still:
//!
//! ```text
//! fps=60  frame avg/p95/p99 = 16.7/17.4/18.5 ms  still=100%
//! chunks loaded=441 draws=8 tris=240k/329k cut=13k culled=298
//! frame sim/encode/wait/present = 0.57/0.93/14.54/0.55 ms   gpu=11.9 ms
//! gpu stages: solid 11.34  cutout 0.040  sky 0.46  ui 0.008  shadow 0.000
//! 1898x854 (1.6 Mpx) at 70% resolution, msaa=1x, aniso=1x, present=mailbox
//! ```
//!
//! The processor is asleep and the whole frame is one pass: **11.34 ms of
//! 11.9 is the solid terrain**. What nobody can say from a desktop is
//! *why*, because the two machines fail differently -- a tile-based GPU
//! bills a triangle for binning as well as for pixels, and its depth and
//! colour never leave the tile unless something asks them to.
//!
//! **A phone cannot be driven** (see CLAUDE.md): MIUI refuses synthetic
//! input, so every menu tap on a device under test is a tap a human has to
//! make. Anything that has to be compared on a device therefore has to be
//! reachable from the environment, or it cannot be compared at all. That
//! is what this module is: one switch per hypothesis, so that a run with
//! one and a run without it differ in exactly one thing. Most are off
//! until asked for; the one that has already won a comparison is on, and
//! turns off (see `flag_or`).
//!
//! ## The switches
//!
//! | variable | what it does |
//! |---|---|
//! | `PRIMITIVE_OPT_TRILINEAR=0` | back to the point-sampled minification the game had before the device answered |
//! | `PRIMITIVE_OPT_MIP_BIAS=-0.5` | the terrain fetch asks for a sharper mip level |
//! | `PRIMITIVE_OPT_ANISO=4` | overrides the anisotropy setting |
//! | `PRIMITIVE_OPT_RESOLUTION=50` | overrides the resolution scale, in per cent |
//! | `PRIMITIVE_OPT_LOD=4` | overrides where the coarse bands start, in chunks |
//! | `PRIMITIVE_OPT_VIEW=8` | overrides the render distance, in chunks |
//! | `PRIMITIVE_OPT_NO_TEXTURE=1` | the terrain fetch, ablated |
//! | `PRIMITIVE_OPT_NO_MOTTLE=1` | the per-block shade and its derivative, ablated |
//! | `PRIMITIVE_OPT_NO_LIGHT=1` | the light assembly, ablated |
//! | `PRIMITIVE_OPT_NO_FOG=1` | the fog and the aerial perspective, ablated |
//! | `PRIMITIVE_OPT_DEPTH16=1` | a 16-bit depth buffer instead of a 32-bit float one |
//! | `PRIMITIVE_OPT_CHEAP_LIGHT=1` | the light's arithmetic, ablated; its varyings still read |
//! | `PRIMITIVE_OPT_BLOCK_SHADE=1` | the blocks' own shade on (or `=0` off) whatever the settings say |
//! | `PRIMITIVE_OPT_GROUND=1` | the ground's own large-scale variation on (or `=0` off) whatever the settings say |
//! | `PRIMITIVE_OPT_GRADE=0` | the colour grade and the fog's new colour off, for the "before" of a before-and-after |
//! | `PRIMITIVE_OPT_CUTOUT_PREPASS=3` | the cut-out within 3 chunks drawn depth first, then shaded over its depth; for a tile-based GPU (no gain on a desktop, see the cut-out pass in `renderer::render`) |
//! | `PRIMITIVE_OPT_HAZE=1` | the heat haze drawn at that strength (0..1) over the ground whatever the weather, the hour and the setting say, or `=0` never drawn -- the haze pass priced in any world |
//! | `PRIMITIVE_OPT_CLOUDS=volume` | the cloud layer marched as a volume (`=flat` the cheap deck) whatever the lighting step and the device say (`engine::clouds`) -- the two paths priced against each other on one device |
//! | `PRIMITIVE_OPT_CLOUD_SCALE=2` | the volume marched at a half of the frame each way (any of 1..8) instead of `clouds::march_scale_for` the step -- the march's resolution priced on the device that has to pay for it |
//! | `PRIMITIVE_OPT_CLOUD_TEMPORAL=1` | the volume gathered frame by frame into a picture the frame's size instead of its small picture stretched (`clouds::CloudVolume::gathers`, off by default for its price) -- the sharp clouds, and what they cost |
//! | `PRIMITIVE_OPT_CROWN_INSIDES=1000` | see-through crowns keep their insides to the edge of the world, for the "before" of `lod::CROWN_INSIDES_CHUNKS` |
//! | `PRIMITIVE_OPT_HOLLOW_ROCK=1` | the near shadow picture's solid casters as they were, faces turned away from the sun only: the "before" of `shadow::NEAR_SOLID_CASTER_CULL`, lines of sun in a lit tunnel and all |
//! | `PRIMITIVE_OPT_SEASONS=0` | summer's pictures in every month: the turf and the crowns as they were before the year turned them (`engine::year`) |
//! | `PRIMITIVE_OPT_TWIGS=1` | a bare, thinning or budding crown as crossed planes of twigs (`year::planes_of`, `mesh::bare_crown`) instead of a cube of its thinned winter picture -- tried, and the owner found the wood worse for it |
//! | `PRIMITIVE_OPT_SNOWED_TURF=0` | a turf's side under snow, and an autumn or winter bank, as they were: the summer's green strands hanging from the cut and no cap of snow over the brow (`Turn::Snowed`, `FaceLayers::is_turned_cut`) |
//! | `PRIMITIVE_OPT_DRIFT_LIT=0` | the snow in a plant's cell lit flat from the cell's own light with no corner occluded, as it was before it took the layer's light and occlusion (`mesh::lit_as_a_block_face`) -- the pale square under a tuft by a rise |
//! | `PRIMITIVE_OPT_TURF_LIPS=1` | the mat of turf a sixteenth proud over every open cut and the strands a texel thick hanging from it, as before the owner asked for the small cubes along the edges of the blocks to go (`mesh::TurfLip`) |
//! | `PRIMITIVE_OPT_BLOCK_SHINE=1` | ice and worked metal mirror the screen (`engine::shine`) whatever the row БЛЕСК БЛОКОВ says, or `=0` never -- only at a water step that copies the screen, which the shine marches |
//! | `PRIMITIVE_OPT_WATER_LOOK=0` | water as it was before it was a surface over a volume: one window looked into and along, the sky at three tenths and nowhere in the alpha (the water lid in shader.wgsl, swapped for `water_before.wgsl`) |
//! | `PRIMITIVE_OPT_SMOOTH_LEAF_SHADOW=1` | leaf shadows as they were: holes cut by a filtered fetch from the half-size picture, and far casters read where the fragment is rather than at its texel's middle -- the "before" of `shadow::leaf_shadow_level` and `texel_snapped`, the rippled smears under a palm and all |
//! | `PRIMITIVE_OPT_NEAR_RAW_SHADOW=1` | the near shadow picture read as before: one bilinear compare at the Hard step and Soft's lookups a fifth of a texel apart (`NEAR_LEAST_SPREAD`) -- the stepped edges across the models |
//!
//! The last three change nothing about how the game draws -- they are the
//! three settings the frame is most sensitive to, made reachable without a
//! menu. The question "is this pass paying for pixels or for triangles?"
//! is answered by halving the pixels and reading the stage line, and then
//! by halving the triangles and reading it again.
//!
//! ## What the device has already answered
//!
//! Fifty-five seconds a mode, restarted between them, the last `[F3]` line
//! taken:
//!
//! ```text
//! mode                fps  frame avg/p95/p99   gpu     solid   tris
//! stock                54  18.7/19.8/20.4 ms   14.99   14.40   255k/340k
//! PRIMITIVE_OPT_LOD=4  54  18.6/19.5/19.9 ms   14.78   14.19   230k/309k
//! OPT_RESOLUTION=50    66  15.2/15.9/16.2 ms   11.80   11.16   255k/340k
//! OPT_DEPTH_DISCARD=1  54  18.5/19.7/20.3 ms   14.81   14.20   255k/340k
//! OPT_DEPTH_PREPASS=1  47  21.4/22.1/22.4 ms   17.61   17.04   255k/340k
//! OPT_TRILINEAR=1      53  18.7/19.9/20.6 ms   15.00   14.37   255k/340k
//! LOD=4 + RES=30       74  13.5/14.6/15.0 ms    8.88    8.14   230k/309k
//! ```
//!
//! Four of those switches have done their job and are gone:
//!
//! * **Trilinear costs nothing** -- 14.37 against 14.40, inside the noise --
//!   so it is what the game does now and the switch only turns it off.
//! * **The depth prepass loses on the phone too**, 17.04 against 14.40,
//!   the same way it lost on a desktop. Taken out; see the rejected note
//!   beside the main pass in `renderer.rs`.
//! * **Not storing the depth buffer is free and harmless** -- 14.20
//!   against 14.40, which is noise -- so the frame just does it, and the
//!   branch is gone.
//! * **The frame is not purely triangle-bound after all.** Half the
//!   resolution is a quarter of the pixels and took the solid pass down
//!   22%, at the same 255k triangles. So roughly a fifth to a quarter of
//!   the pass is fill, and the rest is geometry.
//!
//! ## The second round, and where the frame actually goes
//!
//! ```text
//! mode                   fps  gpu      solid   tris        detail
//! stock                   55  14.682   14.078  255k/340k   247/162/32
//! OPT_VIEW=8              58  13.739   13.168  151k/194k   155/42/0
//! OPT_VIEW=8 + OPT_LOD=4  59  13.543   12.955  126k/163k   69/128/0
//! OPT_LOD=4               56  14.421   13.817  230k/309k   69/180/192
//! PRIMITIVE_SPECKS=1      65  10.820    5.873  255k/340k   247/162/32
//! OPT_MIP_BIAS=-0.5       55  14.688   14.116  255k/340k   247/162/32
//! ```
//!
//! **Shading is 58% of the solid pass.** The speck hunt replaces this
//! fragment shader with one flat colour a face -- no fetch, no light, no
//! fog -- and the pass falls from 14.08 ms to 5.87 at the same 255
//! thousand triangles. Meanwhile *halving* the triangles (the render
//! distance at 8: 255k to 151k) buys 0.9 ms. So geometry is about 5.9 ms
//! and per-fragment work about 8.2, and every lever this module started
//! with was pulling on the smaller half.
//!
//! The mip bias costs nothing measurable (14.116 against 14.078), so the
//! sharpening is free and the only question left about it is what it looks
//! like.
//!
//! ## Where the 8.2 ms is: four ablations
//!
//! `PRIMITIVE_SPECKS` is the ceiling and says nothing about the parts. So
//! each part of the fragment shader has a switch that takes it away, and
//! each is a constant compiled into the shader rather than a uniform, so
//! an unset build is the shader that was there before:
//!
//! | variable | what stops being computed |
//! |---|---|
//! | `PRIMITIVE_OPT_NO_TEXTURE=1` | the atlas fetch; a flat albedo instead |
//! | `PRIMITIVE_OPT_NO_MOTTLE=1` | the per-block hash *and* the screen derivative that fades it |
//! | `PRIMITIVE_OPT_NO_LIGHT=1` | the beam, the fill, the floor, the occlusion |
//! | `PRIMITIVE_OPT_NO_FOG=1` | the fog ramp and the aerial perspective |
//!
//! Each makes the picture wrong on purpose; they are instruments. The four
//! should roughly add up to the gap between a stock run and the speck
//! hunt, and where they do not is itself the answer -- the remainder is
//! the tint, the greenness and the interpolation of ten varyings, none of
//! which can be switched off without changing what is drawn.
//!
//! **And what they came back as.** Same world, same seat, 45 s a mode:
//!
//! ```text
//! mode                 solid    against stock
//! stock                14.104
//! OPT_NO_MOTTLE=1      12.236   -1.87
//! OPT_NO_TEXTURE=1     11.921   -2.18
//! OPT_NO_LIGHT=1       11.474   -2.63
//! OPT_NO_FOG=1         13.045   -1.06
//! OPT_DEPTH16=1        13.798   -0.31
//! SPECKS=1              5.796   -8.31
//! SPECKS + RES=50       6.340
//! ```
//!
//! Three things fell out of that, and they set what happens next.
//!
//! **The parts add up.** 1.87 + 2.18 + 2.63 + 1.06 is 7.74 of the 8.31 the
//! speck hunt takes away. Nothing large is hiding, the work is spread, and
//! there is no single change that wins the pass back -- it comes off a
//! piece at a time.
//!
//! **There is no overdraw to speak of.** With the fragment shader reduced
//! to a flat colour, a quarter of the pixels cost 6.34 ms against the full
//! frame's 5.80 -- which is to say the difference is noise and the 5.8 ms
//! is geometry, not fill. So the near-to-far order and the facing rule are
//! doing their job and nothing is to be won by sorting harder.
//!
//! **`shader f16: not offered by this adapter`**, so half precision is not
//! a lever on this device at all. Closed.
//!
//! ## What is being done about it
//!
//! The blocks' own shade is now a setting (`block_shade`), off by default
//! on Android and on everywhere else -- 1.87 ms for a five per cent wobble
//! in a block's colour is worth it on a desktop that pays 0.07 for it and
//! not on a phone that pays 13% of its solid pass.
//!
//! ## Where it stopped, and why
//!
//! With the shade off by default, the device's stock build:
//!
//! ```text
//! mode                 fps  gpu      solid
//! stock                 60  12.731   12.191
//! OPT_CHEAP_LIGHT=1     62  12.370   11.815
//! OPT_NO_LIGHT=1        63  12.190   11.654
//! OPT_TRILINEAR=0       60  12.749   12.207
//! ```
//!
//! Over the whole of this work the solid pass went 14.10 to 12.19 ms and
//! the frame 18.7 to 16.7, which is 53 fps to 60.
//!
//! **Cheap light is within noise of no light** (11.82 against 11.65), so
//! what the light costs is arithmetic and not the interpolation of the
//! values it reads. That was the question `CHEAP_LIGHT` was built to
//! answer, and the answer closes the file on packing ten `@location`s into
//! six: it would be 104 edits in the shader for a ceiling that is now
//! fractions of a millisecond.
//!
//! **And the light is no longer worth folding either.** The whole of it is
//! 0.54 ms now where it was 2.63 -- because `SKIP_LIGHT` used to be
//! measured with the blocks' shade *on*, and what it was really taking
//! away was the screen-space derivative that fed the shade's fade. Turn
//! the shade off, as a phone now does, and the light is a rounding error.
//! One setting collected most of what four ablations had been pointing at.
//!
//! **Trilinear filtering is free**, finally and for the third time: 12.207
//! against 12.191.
//!
//! So the fragment shader is done. What is left of the pass is the atlas
//! fetch and about 5.8 ms of geometry, and the geometry is the next
//! subject rather than this one.
//!
//! And one did not do its job: `PRIMITIVE_OPT_LOD=4` took 10% of the
//! triangles away where a coarse chunk sheds 56% of its own
//! (`lod::CELL`). `lod_bands_repro` reproduces the device's frame to
//! within a third of a per cent and says where the rest went: **a frame is
//! not the world.** The fog cull takes the far ring and the frustum takes
//! five sixths of what is left, and what survives is weighted towards the
//! near chunks -- which are the ones no coarsening may touch. In-view solid
//! triangles at that seat:
//!
//! ```text
//!                     lod 10      lod 4
//! render distance 12  339_339    258_846   -24%
//! render distance  8  185_891    149_785
//! ```
//!
//! So the ceiling on moving the bands in is about a quarter, not four
//! fifths, and the render distance is the stronger of the two levers --
//! which is why `PRIMITIVE_OPT_VIEW` now exists beside it. The device
//! measured less than a quarter, so the `[F3]` line also carries
//! `detail=fine/coarse/coarser` now: a setting that reached the mesher and
//! one that did not looked identical from outside the phone.
//!
//! ## Read once
//!
//! Every value is behind a `OnceLock`. A switch read per frame is an
//! environment lookup per frame, and on Android the environment is a
//! lock; read once, a switch costs an atomic load. It also means a
//! switch cannot change under a running pipeline, which is what the
//! pipelines built from them assume.

use std::sync::OnceLock;

/// **Where the game's switches live in the environment**: `PRIMITIVE_`
/// and then the rest of the name, with the engine's own `BAD_` spelling
/// read after it (`bad_engine_render::switch`, plan section 2m). Every
/// switch below keeps the name it has had in scripts, env files on devices
/// and this repository's notes; `BAD_OPT_LOD=4` now means what
/// `PRIMITIVE_OPT_LOD=4` does, and where both are set the game's wins.
///
/// Handed to every engine module that reads a switch (`capture`), rather
/// than set once for the process, for the reason the engine gives: a
/// switch is read once and remembered, and a prefix that arrived late would
/// be a run that silently read the wrong variable.
pub const ENV: bad_engine_render::switch::Env = bad_engine_render::switch::Env::with_prefix(PREFIX);

const PREFIX: &str = "PRIMITIVE_";

/// The rest of a switch's name, after the game's prefix. The names in this
/// file are written whole so that the one people search for is the one
/// they find; this is where the prefix comes back off them.
fn rest(name: &str) -> &str {
    name.strip_prefix(PREFIX).unwrap_or_else(|| panic!("{name} is not one of the game's switches"))
}

/// A switch's value, under its whole name. See [`ENV`].
fn var(name: &str) -> Option<String> {
    ENV.var(rest(name))
}

/// Every switch this module reads, by the name after `PRIMITIVE_OPT_`: what
/// the developer console's `opt` knows, and what it answers "needs a
/// restart" for by name rather than "no such switch".
pub const NAMES: &[&str] = &[
    "ANISO", "BLOCK_SHADE", "BLOCK_SHINE", "CHEAP_LIGHT", "CLOUDS", "CLOUD_SCALE", "CLOUD_TEMPORAL", "CROWN_INSIDES", "CUTOUT_PREPASS", "DEPTH16", "DRIFT_LIT",
    "ENTITY_WATCH", "GRADE", "GROUND", "HAZE", "HOLLOW_ROCK", "LOD", "MIP_BIAS", "NEAR_SPARE", "NO_FOG", "NO_LIGHT",
    "NO_MOTTLE", "NO_TEXTURE", "OWN_FIGURE_NEAR", "READOUT_EVERY_FRAME", "RESOLUTION", "SEASONS",
    "SECTION_CULL", "SHADOW_PATCHES", "SHELL_SHADOWS", "SMOOTH_LEAF_SHADOW", "SNOWED_TURF", "SUN", "SUN_CURSOR", "SUN_FORCE", "SUN_SPARE", "TRILINEAR",
    "TURF_LIPS", "TWIGS", "VIEW", "WATER", "WATER_LOOK",
];

/// **The switches that can change while the game runs**, from the
/// developer console (`opt <name> <value>`).
///
/// Only those that are read where a change can still take effect: on every
/// frame (the readout, the two shadow-picture watches, the grade and the
/// haze), or when the settings are applied, which the console does again
/// after a switch (the anisotropy and the resolution). Every other switch is
/// compiled into a shader, decides how a mesh is built, or sizes a buffer at
/// startup -- changing it under a running game would give a picture that is
/// half one and half the other, which is the one thing a measurement must
/// never be. Those stay read once (`OnceLock`), and `opt` says so by name.
///
/// `VIEW` and `LOD` are not here although they could be: they override
/// settings, and the console has the settings themselves (`view`, `lod`).
pub const LIVE: &[&str] = &["ANISO", "RESOLUTION", "HAZE", "READOUT_EVERY_FRAME", "ENTITY_WATCH", "OWN_FIGURE_NEAR", "GRADE", "SHADOW_PATCHES", "SHELL_SHADOWS"];

/// What the console set, over what the environment said. Empty -- the case
/// in every run nobody typed `opt` in -- costs a switch one atomic load.
static LIVE_VALUES: std::sync::Mutex<Vec<(&'static str, String)>> = std::sync::Mutex::new(Vec::new());
static ANY_LIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// What the console set `name` to, if it set it.
pub fn live(name: &str) -> Option<String> {
    if !ANY_LIVE.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    let values = LIVE_VALUES.lock().unwrap_or_else(|e| e.into_inner());
    values.iter().find(|(n, _)| *n == name).map(|(_, v)| v.clone())
}

/// Every switch the console has set, for `opt` with no arguments.
pub fn live_values() -> Vec<(&'static str, String)> {
    LIVE_VALUES.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn live_number<T: std::str::FromStr>(name: &str) -> Option<T> {
    live(name)?.trim().parse().ok()
}

fn live_flag(name: &str) -> Option<bool> {
    let value = live(name)?;
    Some(!matches!(value.trim().to_ascii_lowercase().as_str(), "0" | "false" | "off" | "no" | ""))
}

/// Sets `name` (one of [`LIVE`]) to `value`, or back to what the run started
/// with (`None`). A value the switch cannot read is refused, rather than
/// stored and silently ignored.
pub fn set_live(name: &str, value: Option<&str>) -> Result<(), String> {
    let Some(&name) = LIVE.iter().find(|n| **n == name) else {
        return Err(format!("PRIMITIVE_OPT_{name} cannot change while the game runs"));
    };
    if let Some(value) = value {
        let number = matches!(name, "ANISO" | "RESOLUTION" | "HAZE");
        if number && value.trim().parse::<f32>().is_err() {
            return Err(format!("PRIMITIVE_OPT_{name} takes a number, not '{value}'"));
        }
    }
    let mut values = LIVE_VALUES.lock().unwrap_or_else(|e| e.into_inner());
    values.retain(|(n, _)| *n != name);
    if let Some(value) = value {
        values.push((name, value.trim().to_owned()));
    }
    ANY_LIVE.store(!values.is_empty(), std::sync::atomic::Ordering::Relaxed);
    Ok(())
}

/// Whether a switch is on, given what it is when nobody sets it
/// (`Env::flag_or`: anything but `0`, `false`, `off`, `no` and the empty
/// string is on).
///
/// **The default is a parameter because a switch that wins becomes the
/// game.** Trilinear filtering was measured on a device, cost nothing and
/// is now what the sampler does -- and the comparison that decided it has
/// to stay available, or the next device cannot re-take it.
/// `PRIMITIVE_OPT_TRILINEAR=0` is the whole reason for the argument.
fn flag_or(name: &str, default: bool) -> bool {
    ENV.flag_or(rest(name), default)
}

/// A number from the environment, or `None` where the variable is absent
/// or is not a number. **Not a panic and not a default**: a typo in a
/// file on a phone would otherwise either kill the game at startup or
/// silently measure the wrong thing, and neither is readable from a
/// logcat line. It is said out loud instead, as an `[opt]` line.
fn number<T: std::str::FromStr>(name: &str) -> Option<T> {
    ENV.number("opt", rest(name))
}

/// **Minification filters, magnification stays nearest.** On unless the
/// environment says otherwise, which is what `PRIMITIVE_OPT_TRILINEAR=0`
/// is for.
///
/// At anisotropy 1 the block sampler used to be `Nearest` in all three
/// modes -- magnification, minification and the choice of mip (see
/// `texture::build_sampler`). The magnification half of that is
/// deliberate and right: this is 16x16 pixel art and a linear filter
/// smears it. The other two halves were not a decision, they were what
/// fell out of building the sampler from one mode.
///
/// What they did to the picture is what the phone photographed: ground
/// running away from the camera sampled at one point from one mip level
/// chosen by the *longer* of the two derivatives, so a surface seen
/// edge-on read a level far coarser than it needed across its short axis,
/// with no blend between levels to hide where one ended. That is "мыльная
/// картинка".
///
/// **It is on because the device says it is free**: the solid pass came
/// out at 14.37 ms against 14.40 stock, which is noise on a run whose p99
/// moves by half a millisecond. Nothing a player stands next to changes
/// either, because a magnified fragment never reaches the minification
/// filter. The switch stays so the comparison can be taken again on
/// another device rather than believed.
///
/// wgpu only refuses mixed modes when anisotropy is above 1; above 1
/// every mode is already Linear and this changes nothing.
pub fn trilinear_minification() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_TRILINEAR", true))
}

/// **What the terrain's mip level is shifted by**, negative for sharper.
///
/// Compiled into the shader as a constant rather than handed over in the
/// globals, the way the lighting step is (see `lighting::specialise`): it
/// cannot change while the game runs, and a uniform read per fragment to
/// carry a number that is the same all run is a cost for nothing.
///
/// Zero is the shader's own text and no substitution happens at all.
///
/// **A dial, not a fix.** Half a level sharper is roughly what the
/// missing anisotropy costs a surface at 45 degrees; a whole level is
/// what it costs at a steeper angle, and past that a distant plain starts
/// to sparkle as the sampling falls under the texture's own spacing. The
/// point of putting it in the environment is that the right number is a
/// thing to look at on the device, not to derive.
pub fn mip_bias() -> f32 {
    static BIAS: OnceLock<f32> = OnceLock::new();
    *BIAS.get_or_init(|| {
        let bias: f32 = number("PRIMITIVE_OPT_MIP_BIAS").unwrap_or(0.0);
        // A bias outside this is not a sharpening, it is a different
        // texture; clamped rather than refused so a stray minus sign
        // cannot make the world read from a 1x1 mip.
        bias.clamp(-4.0, 4.0)
    })
}

/// The lines in `shader.wgsl` the switches replace, each written there
/// exactly as it is here.
///
/// **A table rather than a call per constant**, because the failure mode
/// is one line renamed in the shader and a substitution that then silently
/// does nothing: one list means one test
/// (`the_shader_still_carries_every_line_a_switch_replaces`) covers all of
/// them.
const SWITCH_LINES: [&str; 12] = [
    "const MIP_BIAS: f32 = 0.0;",
    "const SKIP_TEXTURE: bool = false;",
    "const SKIP_MOTTLE: bool = false;",
    "const SKIP_LIGHT: bool = false;",
    "const SKIP_FOG: bool = false;",
    "const DECAL_SCALE: f32 = 1.0;",
    "const CHEAP_LIGHT: bool = false;",
    "const GROUND_LOOK: bool = true;",
    GRADE_SWITCH,
    "const WATER_REFLECT: u32 = 2u;",
    "const TEXEL_SHADOWS: bool = true;",
    "const NEAR_LEAST_SPREAD: f32 = 0.5;",
];

/// The line the grade is switched off by, in each of the three shaders
/// that carry it (`shader.wgsl`, `sky.wgsl`, `particles.wgsl`).
const GRADE_SWITCH: &str = "const GRADE: bool = true;";

/// The line in `shader.wgsl` the bias replaces.
const MIP_BIAS_SWITCH: &str = SWITCH_LINES[0];

/// The terrain shader with [`mip_bias`] compiled into it.
///
/// Chained after `lighting::specialise` and `AtlasSplit::specialise`, and
/// like them it hands the source straight back when there is nothing to
/// change -- so a run without the switch compiles the file's own text.
pub fn specialise(source: std::borrow::Cow<'_, str>) -> std::borrow::Cow<'_, str> {
    let source = terrain_interpolation(source);
    let mut out = specialise_at(mip_bias(), source);
    // **The decal nudge goes with the depth format**, not with a switch of
    // its own: they are one decision, and a nudge scaled without the buffer
    // being made smaller would push every decal off its surface for
    // nothing.
    if depth16() {
        out = rewrite(out, SWITCH_LINES[5], "const DECAL_SCALE: f32 = 32.0;");
    }
    for (on, line, replacement) in [
        (no_texture(), SWITCH_LINES[1], "const SKIP_TEXTURE: bool = true;"),
        (no_light(), SWITCH_LINES[3], "const SKIP_LIGHT: bool = true;"),
        (no_fog(), SWITCH_LINES[4], "const SKIP_FOG: bool = true;"),
        (cheap_light(), SWITCH_LINES[6], "const CHEAP_LIGHT: bool = true;"),
        // **The player's own setting, in the same list as the
        // instruments.** It is the one line here that a settings file
        // decides rather than an environment variable, and it is
        // substituted the same way because the answer has to be a constant
        // in the shader either way. See `block_shade`.
        (!block_shade(), SWITCH_LINES[2], "const SKIP_MOTTLE: bool = true;"),
        // ...and the ground's variation, the second thing a player owns
        // here, for the same reason. See `ground_variation`.
        (!ground_variation(), SWITCH_LINES[7], "const GROUND_LOOK: bool = false;"),
        // The far casters' shadows read where the fragment is, not at its
        // texel's middle: the second half of `smooth_leaf_shadow`'s before.
        (smooth_leaf_shadow(), SWITCH_LINES[10], "const TEXEL_SHADOWS: bool = false;"),
    ] {
        if on {
            out = rewrite(out, line, replacement);
        }
    }
    // ...and the third, the water's reflections, which has four values
    // rather than two. See `water_reflections`; the file's own text is the
    // desktop's default, the screen's.
    out = near_shadow(out);
    out = water_step(out, water_reflections());
    // ...and the water as it shipped before it was a surface over a
    // volume, which is a piece of the shader rather than a line of it. See
    // `water_as_before`.
    if !water_look() {
        out = water_as_before(out);
    }
    graded(out)
}

/// **The terrain shader compiled for one reflection step**, whatever the
/// settings say: what `specialise` does with the player's step, and what a
/// tool photographing every step in one process does with each of them --
/// a tool cannot move the player's step without moving it under every other
/// test running beside it.
pub fn water_step(source: std::borrow::Cow<'_, str>, step: crate::engine::water::Reflections) -> std::borrow::Cow<'_, str> {
    if step == crate::engine::water::Reflections::Screen {
        return source;
    }
    rewrite(source, SWITCH_LINES[9], &format!("const WATER_REFLECT: u32 = {}u;", step.level()))
}

/// Metal may pick a different centroid after early depth testing changes
/// the MSAA coverage mask. Use a fixed UV evaluation point so a leaf's
/// alpha test sees the same texel in its depth and colour passes.
pub(crate) fn terrain_interpolation(source: std::borrow::Cow<'_, str>) -> std::borrow::Cow<'_, str> {
    if cfg!(target_os = "macos") {
        source.replace("@interpolate(perspective, centroid) uv:", "@interpolate(perspective, center) uv:").into()
    } else {
        source
    }
}

/// The first and the last line of the water lid in `shader.wgsl`, and the
/// one line of its alpha: what [`water_as_before`] swaps.
pub(crate) const WATER_LID_START: &str =
    "    // ---- the water lid: `engine::opt::water_as_before` swaps this for water_before.wgsl ----";
pub(crate) const WATER_LID_END: &str = "    // ---- end of the water lid ----";
const WATER_LID_ALPHA: &str = "    if (lid_alpha >= 0.0) { alpha = lid_alpha; } else if (in.translucent != 0u) {";
const WATER_BEFORE_ALPHA: &str = "    if (in.translucent != 0u) {";

/// **The terrain shader with the water lid as it shipped before**:
/// `PRIMITIVE_OPT_WATER_LOOK=0`, and the before of every picture and
/// timing of the water as it is (`water_repro::what_water_looks_like_from_its_bank`,
/// `what_the_water_costs`).
///
/// **A piece of text swapped, not a constant choosing a branch**, which
/// every other switch here is. A constant would have put both waters in
/// every build of the module, and the before would have been the old
/// arithmetic re-entered beside the new -- a reconstruction. This is the
/// shipped branch, character for character (`water_before.wgsl`), in the
/// place it was, and the stock shader carries one water.
pub fn water_as_before(source: std::borrow::Cow<'_, str>) -> std::borrow::Cow<'_, str> {
    let piece = include_str!("water_before.wgsl");
    let piece = &piece[piece.find("    if (WATER_REFLECT").expect("water_before.wgsl holds the branch")..];
    let start = source.find(WATER_LID_START).expect("shader.wgsl no longer marks where the water lid starts");
    let end = source.find(WATER_LID_END).expect("shader.wgsl no longer marks where the water lid ends") + WATER_LID_END.len();
    let after = source[end..].trim_start_matches(['\r', '\n']);
    let mut out = String::with_capacity(source.len());
    out.push_str(&source[..start]);
    out.push_str(piece);
    out.push_str(after);
    debug_assert!(out.contains(WATER_LID_ALPHA), "shader.wgsl no longer carries {WATER_LID_ALPHA:?}");
    std::borrow::Cow::Owned(out.replacen(WATER_LID_ALPHA, WATER_BEFORE_ALPHA, 1))
}

/// A shader that carries the shared grade, with [`grade`] compiled into it.
///
/// **Its own function and not a line in `specialise`**, because the sky and
/// the particles carry the grade too and none of the terrain's other
/// switches: `specialise` asserts its lines are present, and run over
/// `sky.wgsl` it would trip on the first ablation anybody set. The three
/// have to be switched together or the horizon shows -- a graded sky over
/// an ungraded fog is a line round the world.
pub fn graded(source: std::borrow::Cow<'_, str>) -> std::borrow::Cow<'_, str> {
    if grade() {
        return source;
    }
    rewrite(source, GRADE_SWITCH, "const GRADE: bool = false;")
}

/// The near shadow picture read with one compare at the Hard step and
/// Soft's fifth of a texel, when `PRIMITIVE_OPT_NEAR_RAW_SHADOW` asks
/// ([`near_raw_shadow`]): the stepped edges across the models, from the
/// same binary.
///
/// **A function of its own and not only a line of [`specialise`]**,
/// because the terrain's shadowed receivers (`ShadowMap::new`) take the
/// grade and nothing else of it -- and a block model is terrain. Left to
/// `specialise` alone, the switch put the deer's teeth back and left the
/// chest's and the table's straight, which is a before of half the report.
pub fn near_shadow(source: std::borrow::Cow<'_, str>) -> std::borrow::Cow<'_, str> {
    if !near_raw_shadow() {
        return source;
    }
    rewrite(source, SWITCH_LINES[11], "const NEAR_LEAST_SPREAD: f32 = 0.0;")
}

/// **Whether the world's colour goes through the grade** (`grade` in
/// shader.wgsl, `engine::grade`) and the fog takes its new colour
/// (`Fog::color`). On everywhere: it is the look, not a tier of it, and
/// what it costs is a couple of dozen arithmetic instructions at the end of
/// a fragment shader that already runs some hundreds -- see
/// `engine::grade` for the count and the reason it is not a pass.
///
/// `PRIMITIVE_OPT_GRADE=0` is the "before" of a before-and-after, from
/// one binary, on a desktop or a phone alike. **The fog goes with it**:
/// they were asked for in one sentence and they are judged in one picture.
pub fn grade() -> bool {
    match live_flag("GRADE").or(*GRADE_OVERRIDE.get_or_init(|| tristate("PRIMITIVE_OPT_GRADE"))) {
        Some(forced) => forced,
        None => GRADE.load(std::sync::atomic::Ordering::Relaxed),
    }
}

/// What `PRIMITIVE_OPT_GRADE` says, if it says anything.
static GRADE_OVERRIDE: OnceLock<Option<bool>> = OnceLock::new();

/// On unless something says otherwise. An atomic only so that
/// `grade_repro` can photograph both sides of it in one run; nothing in
/// the game moves it.
static GRADE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Turns the grade on or off for the tools. See `GRADE`.
#[cfg(test)]
pub(crate) fn set_grade(on: bool) {
    GRADE.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// One line of the shader swapped for another, borrowing until it has to
/// own. `debug_assert` rather than a silent pass, for the reason
/// `SWITCH_LINES` exists.
fn rewrite<'a>(
    source: std::borrow::Cow<'a, str>,
    line: &str,
    replacement: &str,
) -> std::borrow::Cow<'a, str> {
    debug_assert!(source.contains(line), "shader.wgsl no longer carries {line:?}");
    std::borrow::Cow::Owned(source.replacen(line, replacement, 1))
}

/// `specialise`, told the bias rather than reading it, so that a test can
/// compile the shader at a bias the process was not started with -- a
/// `OnceLock` cannot be set from inside a test run, and a substitution
/// nobody ever validates is a shader that fails to compile on a phone and
/// nowhere else.
fn specialise_at(bias: f32, source: std::borrow::Cow<'_, str>) -> std::borrow::Cow<'_, str> {
    if bias == 0.0 {
        return source;
    }
    debug_assert!(
        source.contains(MIP_BIAS_SWITCH),
        "shader.wgsl no longer carries {MIP_BIAS_SWITCH:?}"
    );
    // `{:?}` on an f32 always writes a decimal point, which WGSL needs to
    // read the literal as a float rather than an integer.
    std::borrow::Cow::Owned(source.replacen(
        MIP_BIAS_SWITCH,
        &format!("const MIP_BIAS: f32 = {bias:?};"),
        1,
    ))
}

/// The anisotropy the renderer should use, given what the settings say.
///
/// The setting wins unless the environment names a number, which is the
/// rule every switch here follows: a player who never sets one of these
/// gets their own settings, and a device under test gets the same build
/// asked two different questions.
pub fn anisotropy(setting: u16) -> u16 {
    static OVERRIDE: OnceLock<Option<u16>> = OnceLock::new();
    match live_number::<u16>("ANISO").or(*OVERRIDE.get_or_init(|| number("PRIMITIVE_OPT_ANISO"))) {
        Some(value) => value.clamp(1, 16),
        None => setting,
    }
}

/// The resolution scale the renderer should use, given what the settings
/// say. In per cent, so `PRIMITIVE_OPT_RESOLUTION=50` reads the way the
/// settings screen writes it.
///
/// **This is the measurement `lod.rs` is built on**, made reachable from a
/// phone: run the same seat at 100 and at 50 and compare the solid stage.
/// Half the scale is a quarter of the pixels; a pass that is paying for
/// pixels comes down by something near that, and a pass that is paying
/// for triangles barely moves.
pub fn resolution_scale(setting: Option<f32>) -> Option<f32> {
    static OVERRIDE: OnceLock<Option<f32>> = OnceLock::new();
    match live_number::<f32>("RESOLUTION").or(*OVERRIDE.get_or_init(|| number::<f32>("PRIMITIVE_OPT_RESOLUTION"))) {
        // The same range the settings slider has. A scale of zero is a
        // surface of no pixels, which is a validation error rather than a
        // fast frame.
        Some(percent) => Some((percent / 100.0).clamp(0.1, 1.0)),
        None => setting,
    }
}

/// How far out the coarse bands start, given what the settings say. In
/// chunks; zero is the simplification off.
///
/// **Measured, and smaller than it looks.** The default is ten chunks
/// inside a render distance of twelve, so only the outermost ring of the
/// world is coarsened at all -- which reads like a lever with most of its
/// travel unused. It is not: `lod_bands_repro` puts moving the line from
/// ten to four at -24% of the triangles in view, and an Adreno 710 at -10%
/// of them, because the near band a player is standing in is a third of
/// the frame and cannot be coarsened at any setting.
///
/// It is a setting and a slider already. It is here because reaching that
/// slider is a menu tap, and a phone cannot be driven.
pub fn lod_distance(setting: i32) -> i32 {
    static OVERRIDE: OnceLock<Option<i32>> = OnceLock::new();
    match *OVERRIDE.get_or_init(|| number("PRIMITIVE_OPT_LOD")) {
        // Not clamped here: `ClientSettings::sanitise` does it, right
        // after this, with the same bounds a settings file gets -- and a
        // second clamp with its own numbers is a second set of numbers to
        // drift.
        Some(chunks) => chunks,
        None => setting,
    }
}

/// How far out a see-through crown keeps its inside, in chunks, given the
/// line the game draws at (`lod::CROWN_INSIDES_CHUNKS`).
///
/// **The before of a before-and-after on one build**: `=1000` keeps every
/// see-through crown's inside to the edge of the world, which is the frame
/// the ULTRA step drew before the line. Read once, because the mesher asks
/// it of every chunk it dispatches.
pub fn crown_insides(line: i32) -> i32 {
    static OVERRIDE: OnceLock<Option<i32>> = OnceLock::new();
    OVERRIDE.get_or_init(|| number("PRIMITIVE_OPT_CROWN_INSIDES")).unwrap_or(line)
}

/// How far out, in chunks, the cut-out geometry is drawn with a depth
/// prepass: its alpha-tested depth first (`fs_cutout_depth`), then the
/// shading draw over it with `LessEqual` and no depth write, so a pixel of
/// canopy is shaded once rather than once per leaf face the discard let
/// through. `0` is no prepass, which is the frame before it.
///
/// A number rather than a flag because the trade changes with distance:
/// every triangle in the line is sent twice, and the far canopy is small
/// and mostly fails the depth test already, while the near one is where
/// the layers stack. See the cut-out pass in `renderer::render`.
pub fn cutout_prepass(default: i32) -> i32 {
    static OVERRIDE: OnceLock<Option<i32>> = OnceLock::new();
    OVERRIDE.get_or_init(|| number("PRIMITIVE_OPT_CUTOUT_PREPASS")).unwrap_or(default)
}

/// The render distance, in chunks, given what the settings say.
///
/// **The other way to send fewer triangles, and the device has to say
/// which is cheaper.** Coarsening keeps the world its own size and makes
/// the far half of it blockier; a shorter render distance keeps every
/// block where it is and stops the world sooner. They cost the player
/// different things -- one takes detail off the hills, the other takes the
/// hills away -- and they cost the GPU different things too: coarsening
/// only removes triangles, while a shorter distance removes triangles, the
/// chunks they live in, the memory that holds them and the fog they were
/// fading into.
///
/// So this is here beside `lod_distance` to be measured against it rather
/// than argued about. It is the same setting the RENDER DISTANCE row
/// moves, and `ClientSettings::sanitise` clamps it by the same rule.
pub fn view_distance(setting: i32) -> i32 {
    static OVERRIDE: OnceLock<Option<i32>> = OnceLock::new();
    match *OVERRIDE.get_or_init(|| number("PRIMITIVE_OPT_VIEW")) {
        Some(chunks) => chunks,
        None => setting,
    }
}

/// **The heat haze, forced** (`engine::haze`): `Some(strength)` draws the
/// ground's shimmer at that strength whatever the air, the hour and the
/// row say, and `Some(0.0)` never draws it at all.
///
/// The haze costs nothing until something is hot in view, and nothing is
/// hot in the benchmark world at the hour it was saved at -- so without
/// this the pass could be priced only by walking to a desert at noon,
/// which a phone cannot be made to do and a desktop run cannot repeat.
/// With it, a run at `=1` and a run at `=0` differ in exactly the haze
/// pass.
pub fn heat_haze() -> Option<f32> {
    static OVERRIDE: OnceLock<Option<f32>> = OnceLock::new();
    live_number::<f32>("HAZE")
        .or(*OVERRIDE.get_or_init(|| number::<f32>("PRIMITIVE_OPT_HAZE")))
        .map(|strength| strength.clamp(0.0, 1.0))
}

/// **Which cloud layer is drawn** (`engine::clouds`):
/// `PRIMITIVE_OPT_CLOUDS=volume` marches the volume and `=flat` draws the
/// deck, whatever the lighting step and the device would have chosen. The
/// volume is a pass of its own and the deck a few fetches inside the sky's,
/// so the one way to price the difference on a phone -- which is where the
/// choice was made for it -- is to force each on the same device and read
/// the `sky` stage twice.
pub fn clouds() -> Option<crate::engine::clouds::CloudPath> {
    use crate::engine::clouds::CloudPath;
    static OVERRIDE: OnceLock<Option<CloudPath>> = OnceLock::new();
    *OVERRIDE.get_or_init(|| {
        var("PRIMITIVE_OPT_CLOUDS").and_then(|value| match value.trim() {
            "volume" | "1" => Some(CloudPath::Volume),
            "flat" | "0" => Some(CloudPath::Flat),
            _ => None,
        })
    })
}

/// **How much smaller than the frame the cloud volume is marched**, each
/// way: `PRIMITIVE_OPT_CLOUD_SCALE=2` is a half, against
/// `clouds::march_scale_for` the lighting step. Read once: it sizes a texture.
pub fn cloud_scale() -> Option<u32> {
    static OVERRIDE: OnceLock<Option<u32>> = OnceLock::new();
    *OVERRIDE.get_or_init(|| {
        var("PRIMITIVE_OPT_CLOUD_SCALE").and_then(|value| value.trim().parse().ok()).filter(|n| (1..=8).contains(n))
    })
}

/// **Whether the cloud volume is gathered over frames** into a picture the
/// size of the frame (`clouds::CloudVolume::gathers`):
/// `PRIMITIVE_OPT_CLOUD_TEMPORAL=1` gathers it, `=0` stretches the small
/// picture as the default does. Read once: it sizes textures.
pub fn cloud_temporal() -> Option<bool> {
    static OVERRIDE: OnceLock<Option<bool>> = OnceLock::new();
    *OVERRIDE.get_or_init(|| {
        var("PRIMITIVE_OPT_CLOUD_TEMPORAL").and_then(|value| match value.trim() {
            "1" => Some(true),
            "0" => Some(false),
            _ => None,
        })
    })
}

/// **The sun's effects, at a step the environment names**
/// (`engine::sun_fx`): `PRIMITIVE_OPT_SUN=off|glare|flare|rays` overrules
/// the СОЛНЦЕ row. Each step adds exactly one thing to the one below it --
/// the glare's quad, the ghosts in the same draw, the shafts' pass -- so a
/// run at one step and a run at the next differ in exactly that.
pub fn sun_effects(setting: crate::engine::sun_fx::SunEffects) -> crate::engine::sun_fx::SunEffects {
    use crate::engine::sun_fx::SunEffects;
    static OVERRIDE: OnceLock<Option<SunEffects>> = OnceLock::new();
    let forced = OVERRIDE.get_or_init(|| {
        var("PRIMITIVE_OPT_SUN").and_then(|value| match value.trim() {
            "off" | "0" => Some(SunEffects::Off),
            "glare" | "1" => Some(SunEffects::Glare),
            "flare" | "2" => Some(SunEffects::Flare),
            "rays" | "3" => Some(SunEffects::Rays),
            _ => None,
        })
    });
    forced.unwrap_or(setting)
}

/// **A low sun straight ahead, whatever the hour** (`SunFx::forced`):
/// `PRIMITIVE_OPT_SUN_FORCE=1`. The effects cost nothing while the sun is
/// out of view, and in the bench world at the hour it was saved it is --
/// so, like `PRIMITIVE_OPT_HAZE`, this is what makes the passes priceable
/// at all without walking somewhere at sunset. It changes the picture on
/// purpose: an instrument, not a setting.
pub fn sun_force() -> bool {
    static OVERRIDE: OnceLock<bool> = OnceLock::new();
    *OVERRIDE.get_or_init(|| number::<u32>("PRIMITIVE_OPT_SUN_FORCE").is_some_and(|on| on != 0))
}

/// **The section cull**: the solid groups of a column drawn only over the
/// sections sight can reach from the eye's, and a column none of whose
/// sections it reaches not drawn at all. See `engine::sections` for why,
/// and the `[F3]` line's `tris=` for what it takes away.
///
/// **On by default only where the terrain is drawn with multi-draw**
/// (`multi_draw`: `MULTI_DRAW_INDIRECT` and `INDIRECT_FIRST_INSTANCE`,
/// see `renderer::multi_draw_features`). There a cut group is one more
/// entry in a buffer the pass hands over in one call, and the cull was
/// measured as a win: the solid pass 4.27 ms to 3.58 on a GTX 1050 Ti.
/// Without it -- GLES, the phones this game is played on first -- every
/// sub-draw is a `draw_indexed` of its own, a group cut to its window no
/// longer joins the group beside it, and the cull trades vertices for a
/// few hundred calls a frame at a price nobody has measured on a device.
/// Off there until somebody does: `PRIMITIVE_OPT_SECTION_CULL=1` turns it
/// on (and `=0` off) on any device, which is how the question gets asked.
pub fn section_cull(multi_draw: bool) -> bool {
    section_cull_given(section_cull_override(), multi_draw)
}

/// What the environment says about the section cull, if anything.
pub fn section_cull_override() -> Option<bool> {
    static OVERRIDE: OnceLock<Option<bool>> = OnceLock::new();
    *OVERRIDE.get_or_init(|| {
        var("PRIMITIVE_OPT_SECTION_CULL").map(|_| flag_or("PRIMITIVE_OPT_SECTION_CULL", false))
    })
}

/// `section_cull` with the environment passed in, so the default can be
/// tested without one.
pub fn section_cull_given(override_: Option<bool>, multi_draw: bool) -> bool {
    override_.unwrap_or(multi_draw)
}

/// **The F3 page built on every frame the stats are on**, as it was before
/// it was built only for its readers: `PRIMITIVE_OPT_READOUT_EVERY_FRAME=1`.
/// See `frame::readout::gather`.
pub fn readout_every_frame() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    live_flag("READOUT_EVERY_FRAME").unwrap_or_else(|| *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_READOUT_EVERY_FRAME", false)))
}

/// **Whether the shadow picture is retaken for animals that moved** rather
/// than for animals that are there: `PRIMITIVE_OPT_ENTITY_WATCH=0` is the
/// rule before. See the shadow plan in `renderer::render`.
pub fn entity_watch() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    live_flag("ENTITY_WATCH").unwrap_or_else(|| *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_ENTITY_WATCH", true)))
}

/// **Whether a shadow picture is retaken only where something changed in
/// it** (`shadow::Plan::patches`) -- a chunk's new mesh, an animal's step,
/// the player's own stride in the near one: `PRIMITIVE_OPT_SHADOW_PATCHES=0`
/// is the whole picture for any of them, as before.
pub fn shadow_patches() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    live_flag("SHADOW_PATCHES").unwrap_or_else(|| *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_SHADOW_PATCHES", true)))
}

/// **Whether the sun's next step is taken into a spare picture in pieces**
/// (`shadow::ShadowCache`, "The next step, taken ahead"), on the pictures
/// big enough for it to pay: `PRIMITIVE_OPT_SUN_SPARE=0` is the whole
/// picture retaken on the frame the sun steps, as before, and no spare
/// texture made. Read once: it decides whether a texture of a quarter of a
/// gigabyte exists, which a running game cannot be half of.
pub fn sun_spare() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_SUN_SPARE", true))
}

/// **Whether the near picture of the sun's next step is taken ahead too**,
/// into a spare of its own beside the main one's (`shadow::ShadowCache`,
/// "The near picture, taken ahead"): `PRIMITIVE_OPT_NEAR_SPARE=0` is the
/// near picture retaken whole on the frame the spare is swapped in, as the
/// main spare first had it, and no second near texture made. Its own
/// switch rather than a second meaning of `SUN_SPARE`, because the
/// before-and-after it was measured by is *the main spare without the near
/// one* against both -- from one binary, which `SUN_SPARE=0` cannot give.
/// Nothing without `SUN_SPARE`: the near spare is placed in the main
/// spare's axes and has nothing to be placed in otherwise. Read once, for
/// the reason `sun_spare` is.
pub fn near_spare() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_NEAR_SPARE", true))
}

/// **Whether a crown built as a shell casts as the solid it is drawn as**
/// (`renderer::ShadowPass`): `PRIMITIVE_OPT_SHELL_SHADOWS=0` cuts its leaves
/// out in the sun's picture as before, through its hollow inside.
pub fn shell_shadows() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    live_flag("SHELL_SHADOWS").unwrap_or_else(|| *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_SHELL_SHADOWS", true)))
}

/// **Whether the player's own figure retakes only the near shadow picture**
/// (`shadow::NearCache::figure_due`): `PRIMITIVE_OPT_OWN_FIGURE_NEAR=0` is
/// both pictures, as before.
pub fn own_figure_near() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    live_flag("OWN_FIGURE_NEAR").unwrap_or_else(|| *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_OWN_FIGURE_NEAR", true)))
}

/// **The near shadow picture's solid casters as they were before the rock
/// was closed**: `PRIMITIVE_OPT_HOLLOW_ROCK=1` draws only the faces turned
/// away from the sun into it, picked by direction group, as the main picture
/// still is drawn -- half its solid triangles, and the lines of sun along
/// every edge of a lit tunnel (`shadow::NEAR_SOLID_CASTER_CULL`). The
/// picture is wrong on purpose: it is the before of the `shadow` stage's
/// price, on a desktop and on a phone.
pub fn hollow_rock() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_HOLLOW_ROCK", false))
}

/// **Leaf shadows as they were before they were pixel art**:
/// `PRIMITIVE_OPT_SMOOTH_LEAF_SHADOW=1` fetches the casters' alpha filtered
/// from the half-size level in both pictures (`shadow::leaf_shadow_level`),
/// and reads a far caster's shadow where the fragment is rather than at the
/// middle of its texel (`texel_snapped` in `shader.wgsl`) -- the rippled
/// smears under a palm, from the same binary, on the ground and on the
/// `shadow` and `solid` stages.
pub fn smooth_leaf_shadow() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_SMOOTH_LEAF_SHADOW", false))
}

/// **The near shadow picture read as it was before a model's shadow edge
/// was a line**: `PRIMITIVE_OPT_NEAR_RAW_SHADOW=1` puts back the single
/// bilinear compare at the Hard step and Soft's fifth of a texel
/// (`NEAR_LEAST_SPREAD` in `shader.wgsl`) -- the teeth a near texel apart
/// along every diagonal edge on a chest, a table or a deer, from the same
/// binary, and the before of the three lookups the Hard step added.
pub fn near_raw_shadow() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_NEAR_RAW_SHADOW", false))
}

/// **Whether the turf and the crowns turn with the year** (`engine::year`):
/// `PRIMITIVE_OPT_SEASONS=0` draws summer's pictures in every month -- the
/// world as it was before, the "before" of what the year costs a mesh, in
/// the binary that has it.
pub fn seasons() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_SEASONS", true))
}

/// **Whether a crown in its bare months is crossed planes**
/// (`year::planes_of`). Off: a bare crown is a cube again, wearing a
/// thinned winter picture -- the dead leaves an oak keeps, a little under
/// half of them, withered brown, the twigs between (`draw_seasons.py`,
/// `WITHERED`). The planes were tried and the owner found the wood worse
/// for them ("ты говорил будет не квадрат а по итогу еще хуже стало"):
/// a cross in every cell of a crown repeats the crown's grid as rows of
/// little burrs. `PRIMITIVE_OPT_TWIGS=1` brings the planes back.
pub fn twigs() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_TWIGS", false))
}

/// **Whether a turf's side follows the year below its top**
/// (`year::Turn::Snowed`, `FaceLayers::is_turned_cut`):
/// `PRIMITIVE_OPT_SNOWED_TURF=0` draws a bank under snow with no cap over its
/// brow, and an autumn or winter cut with the summer's green strands hanging
/// from it -- the bank in the owner's photograph of the winter yard.
pub fn snowed_turf() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_SNOWED_TURF", true))
}

/// **Whether the snow a cell holds without its id saying so is lit as a
/// layer there would be** (`mesh::lit_as_a_block_face`):
/// `PRIMITIVE_OPT_DRIFT_LIT=0` lights it flat from its cell, no corner
/// occluded -- the pale square under every tuft by a rise that the owner saw
/// as "снег светлеет у кустов и травы", from the same binary.
pub fn drift_lit() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_DRIFT_LIT", true))
}

/// **Whether a cut of turf wears its mat as boxes** (`mesh::TurfLip`):
/// `PRIMITIVE_OPT_TURF_LIPS=1` puts back the sixteenth of turf standing proud
/// of every open cut and the one to three strands a texel thick hanging from
/// it -- the "before" of "убери пиксельные 3д бортики на блоках", from the
/// same binary.
///
/// Off since that request. From a player's eye a sixteenth is a pixel or
/// two, and along every bank, pit and step of a hillside what it drew was a
/// row of small cubes standing out of the edge of the block with teeth
/// hanging under it -- read as a fault of the block, not as sod. The cut
/// keeps everything painted on it: the band of humus and the strands
/// `cut_fringe` hangs in the shader, the year's and the snow's pictures, so
/// the brow is still a mat over a darker face, only flat.
pub fn turf_lips() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_TURF_LIPS", false))
}

/// **Whether water is drawn as a surface over a volume** (the water lid in
/// shader.wgsl): `PRIMITIVE_OPT_WATER_LOOK=0` draws it as it was before --
/// a sheet of tinted glass the sky barely touched, the same transparency
/// looked into and looked along, the "слишком прозрачная и светлая, а
/// отражения почти не видно" of the owner's report -- from the same binary,
/// so the two can be photographed and timed side by side on a device.
pub fn water_look() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_WATER_LOOK", true))
}

/// Whether the sun's rays walk through a `BlockCursor`:
/// `PRIMITIVE_OPT_SUN_CURSOR=0` is a map lookup a cell, as before.
pub fn sun_cursor() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_SUN_CURSOR", true))
}

/// **The atlas fetch, taken away.** Every terrain fragment gets
/// `FLAT_ALBEDO` and the shading runs on it unchanged.
///
/// What it prices is one `textureSample` from an array 804 layers deep,
/// with trilinear minification, over a bus a phone shares with everything
/// else. If this is most of the 8.2 ms the answer is about texture
/// residency -- a smaller atlas, fewer mip levels in flight, or blocks
/// that share pictures -- and not about arithmetic.
pub fn no_texture() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_NO_TEXTURE", false))
}

/// **The block-to-block shade, taken away** -- the hash in
/// `mottled_shade`, and with it the screen-space derivative in
/// `cell_footprint` that exists only to fade the hash out at range.
///
/// **Both halves, or the measurement would be half a measurement.** The
/// derivative is taken on every terrain fragment in the frame whether the
/// block wears a shade or not, because a derivative has to be taken in
/// uniform control flow; leaving it in would price the hash and not what
/// the feature costs.
///
/// shader.wgsl already records what this class of GPU thinks of a
/// per-pixel hash: two of them took a phone's terrain pass from 4.0 ms to
/// 7.1 where a desktop paid 0.07. It is one hash now. This says what that
/// one still costs.
pub fn no_mottle() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_NO_MOTTLE", false))
}

/// **The light, taken away**: the sun's beam, the sky fill, the ambient
/// floor, the ambient occlusion and the clamp over the lot. Every fragment
/// is lit at one.
///
/// Most of this is a handful of multiplies over values the vertex shader
/// already interpolated, so a large number here would be a surprise and a
/// useful one -- it would mean the cost is in the vector work rather than
/// in the fetch, which is exactly the case half precision (`f16`) is made
/// for.
pub fn no_light() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_NO_LIGHT", false))
}

/// **The distance haze, taken away**: the fog ramp and the aerial
/// perspective that greys the far ground before it.
///
/// The cheapest-looking of the four on paper -- a `mix` and a ratio -- and
/// the one that runs on literally every fragment with no bit to gate it.
/// If it prices high, the fix is real and easy: the ramp is a function of
/// `view_distance`, which is already a varying, so it can move to the
/// vertex shader for a quad small enough that the ramp is linear across
/// it.
pub fn no_fog() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_NO_FOG", false))
}

/// **The light's arithmetic taken away while its varyings stay.** See
/// `CHEAP_LIGHT` in shader.wgsl for what the pair of readings separates.
pub fn cheap_light() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_CHEAP_LIGHT", false))
}

/// **Whether blocks wear their own shade** -- the one thing in this module
/// the player owns rather than a person taking a measurement.
///
/// It is here, beside the instruments, because it has to be a constant in
/// the shader and this is where shader constants are decided. What makes
/// it different is that it is written as well as read: `ClientSettings`
/// hands it over at startup and again whenever the row moves, and
/// `GraphicsState::set_block_shade` rebuilds the pipelines around it the
/// way the lighting step does.
///
/// **Off by default on Android, on everywhere else**, and the number is
/// why: an Adreno 710 drew the solid pass in 12.24 ms without the shade
/// and 14.10 with it -- 1.87 ms, 13% of the pass, for a five per cent
/// wobble in the colour of a block. A desktop measured the same feature at
/// 0.07 ms. It is the clearest case in this repository of a thing that is
/// worth its price on one machine and not on another, which is the
/// definition of a quality setting.
///
/// `PRIMITIVE_OPT_NO_MOTTLE=1` still forces it off, so the ablation stays
/// available on a machine whose settings say otherwise, and
/// `PRIMITIVE_OPT_BLOCK_SHADE=1` forces it on, which is how a phone is
/// shown the picture its default takes away.
pub fn block_shade() -> bool {
    if no_mottle() {
        return false;
    }
    match *BLOCK_SHADE_OVERRIDE.get_or_init(|| tristate("PRIMITIVE_OPT_BLOCK_SHADE")) {
        Some(forced) => forced,
        None => BLOCK_SHADE.load(std::sync::atomic::Ordering::Relaxed),
    }
}

/// What `PRIMITIVE_OPT_BLOCK_SHADE` says, if it says anything.
///
/// **A switch that only turned something off was half a switch.** The
/// setting is off by default on a phone, so `PRIMITIVE_OPT_NO_MOTTLE`
/// there asks for what was already happening -- and there was no way at
/// all to ask for the other side, which is the comparison a device needs
/// to make. `=1` puts the shade back on a phone, `=0` takes it off a
/// desktop, and unset leaves the settings file in charge.
static BLOCK_SHADE_OVERRIDE: OnceLock<Option<bool>> = OnceLock::new();

/// A switch with three answers: on, off, and "nobody said"
/// (`Env::tristate`).
///
/// `flag_or` cannot express the third, because it takes the default *for*
/// the caller and so an unset variable and a variable set to the default
/// are the same thing to it. Here they are not: one means the settings
/// file decides and the other means it does not.
fn tristate(name: &str) -> Option<bool> {
    ENV.tristate(rest(name))
}

/// What the settings say, until they say otherwise.
///
/// **An atomic rather than a `OnceLock`**, because unlike every other
/// value in this module it can change while the game runs -- and a plain
/// `static mut` would be the same thing with none of the guarantees. The
/// ordering is `Relaxed` because the only reader is the pipeline build
/// that the same thread has just asked for.
static BLOCK_SHADE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(!cfg!(target_os = "android"));

/// Hands the setting over. Returns whether the shader would come out
/// different, so the caller knows whether the pipelines have to be built
/// again.
///
/// **What changed, and not what was stored.** With
/// `PRIMITIVE_OPT_BLOCK_SHADE` or `PRIMITIVE_OPT_NO_MOTTLE` set, the
/// settings file is overruled -- so a player opening the settings screen
/// during a measurement would otherwise rebuild nine pipelines to produce
/// exactly the shader that was already running.
pub fn set_block_shade(on: bool) -> bool {
    let before = block_shade();
    BLOCK_SHADE.store(on, std::sync::atomic::Ordering::Relaxed);
    block_shade() != before
}

/// **Whether the open ground wears its own variation** -- the lush and dry
/// patches, the clover and the thin turf of `ground_variation` in
/// shader.wgsl. The second thing in this module the player owns, and it
/// works exactly as `block_shade` does: the settings hand it over, it is a
/// constant compiled into the shader, and `GraphicsState::set_ground_
/// variation` rebuilds the pipelines when it moves.
///
/// `PRIMITIVE_OPT_GROUND=1` turns it on and `=0` off whatever the settings
/// say -- on a phone, where it is off until a device has priced it, that is
/// the only way to see and time it without a hand on the screen.
pub fn ground_variation() -> bool {
    match *GROUND_OVERRIDE.get_or_init(|| tristate("PRIMITIVE_OPT_GROUND")) {
        Some(forced) => forced,
        None => GROUND.load(std::sync::atomic::Ordering::Relaxed),
    }
}

/// What `PRIMITIVE_OPT_GROUND` says, if it says anything.
static GROUND_OVERRIDE: OnceLock<Option<bool>> = OnceLock::new();

/// What the settings say, until they say otherwise. See `BLOCK_SHADE`.
static GROUND: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(!cfg!(target_os = "android"));

/// Hands the setting over, and says whether the shader would come out
/// different. See `set_block_shade`.
pub fn set_ground_variation(on: bool) -> bool {
    let before = ground_variation();
    GROUND.store(on, std::sync::atomic::Ordering::Relaxed);
    ground_variation() != before
}

/// **What the water reflects** (`water::Reflections`) -- the third thing in
/// this module the player owns, handed over and compiled in the way
/// `ground_variation` is. `PRIMITIVE_OPT_WATER=off|sky|screen|full`
/// overrules the settings, so a step can be priced without a hand on the
/// menu -- and, unlike the row, it is not held to what a phone is offered:
/// it is an instrument, and pricing the step a phone is refused is how the
/// refusal is checked.
pub fn water_reflections() -> crate::engine::water::Reflections {
    use crate::engine::water::Reflections;
    let forced = WATER_OVERRIDE.get_or_init(|| {
        var("PRIMITIVE_OPT_WATER").and_then(|value| match value.trim() {
            "off" | "0" => Some(Reflections::Off),
            "sky" | "1" => Some(Reflections::Sky),
            "screen" | "2" => Some(Reflections::Screen),
            "full" | "world" | "3" => Some(Reflections::Full),
            _ => None,
        })
    });
    forced.unwrap_or_else(|| Reflections::ALL[WATER.load(std::sync::atomic::Ordering::Relaxed) as usize])
}

/// What `PRIMITIVE_OPT_WATER` says, if it says anything.
static WATER_OVERRIDE: OnceLock<Option<crate::engine::water::Reflections>> = OnceLock::new();

/// What the settings say, as a place in `Reflections::ALL`: the screen's
/// until a settings file is read, which is what the shader's own text says.
static WATER: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(2);

/// Hands the setting over, and says whether the shader would come out
/// different. See `set_block_shade`.
pub fn set_water_reflections(reflections: crate::engine::water::Reflections) -> bool {
    let before = water_reflections();
    WATER.store(reflections.level() as u8, std::sync::atomic::Ordering::Relaxed);
    water_reflections() != before
}

/// **How sharp the mirrored world is** (`reflection::MirrorResolution`), the
/// row РАЗРЕШЕНИЕ ОТРАЖЕНИЙ, held here as `water_reflections` is so that
/// `reflection::Targets::new` reads it without a new argument in every call.
/// `PRIMITIVE_OPT_MIRROR=quarter|half|full` (or the shrink, `4|2|1`)
/// overrules the settings -- an instrument, for pricing the mirror on a
/// device nobody can tap.
pub fn mirror_resolution() -> crate::engine::reflection::MirrorResolution {
    use crate::engine::reflection::MirrorResolution;
    let forced = MIRROR_OVERRIDE.get_or_init(|| {
        var("PRIMITIVE_OPT_MIRROR").and_then(|value| match value.trim() {
            "quarter" | "4" => Some(MirrorResolution::Quarter),
            "half" | "2" => Some(MirrorResolution::Half),
            "full" | "1" => Some(MirrorResolution::Full),
            _ => None,
        })
    });
    forced.unwrap_or_else(|| MirrorResolution::ALL[MIRROR.load(std::sync::atomic::Ordering::Relaxed) as usize])
}

/// What `PRIMITIVE_OPT_MIRROR` says, if it says anything.
static MIRROR_OVERRIDE: OnceLock<Option<crate::engine::reflection::MirrorResolution>> = OnceLock::new();

/// What the settings say, as a place in `MirrorResolution::ALL`: half until
/// a settings file is read, which is what the mirror always was.
static MIRROR: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(1);

/// Hands the setting over, and says whether the mirror's picture would come
/// out a different size.
pub fn set_mirror_resolution(resolution: crate::engine::reflection::MirrorResolution) -> bool {
    use crate::engine::reflection::MirrorResolution;
    let before = mirror_resolution();
    let at = MirrorResolution::ALL.iter().position(|r| *r == resolution).unwrap_or(1);
    MIRROR.store(at as u8, std::sync::atomic::Ordering::Relaxed);
    mirror_resolution() != before
}

/// **Whether ice and worked metal shine** (`engine::shine`), the row БЛЕСК
/// БЛОКОВ: the fifth thing in this module the player owns, handed over and
/// held the way `ground_variation` is. `PRIMITIVE_OPT_BLOCK_SHINE=1` turns it
/// on and `=0` off whatever the settings say -- an instrument, so the shine
/// can be priced on a machine whose settings say otherwise.
///
/// This is what was *asked for*; what is drawn is [`block_shine_drawn`].
pub fn block_shine() -> bool {
    match *SHINE_OVERRIDE.get_or_init(|| tristate("PRIMITIVE_OPT_BLOCK_SHINE")) {
        Some(forced) => forced,
        None => SHINE.load(std::sync::atomic::Ordering::Relaxed),
    }
}

/// **Whether the shine is drawn this frame**: asked for, and the water's
/// step one that copies the screen (`Reflections::reads_the_screen`) --
/// the shine marches that copy and has nothing to march without it. Not even
/// the switch can draw it below the Screen step: there is no picture.
pub fn block_shine_drawn() -> bool {
    block_shine() && water_reflections().reads_the_screen()
}

/// What `PRIMITIVE_OPT_BLOCK_SHINE` says, if it says anything.
static SHINE_OVERRIDE: OnceLock<Option<bool>> = OnceLock::new();

/// What the settings say, until they say otherwise: off, which is the
/// shader's own text (`shine::specialise`).
static SHINE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Hands the setting over, and says whether the shader would come out
/// different. See `set_block_shade`.
pub fn set_block_shine(on: bool) -> bool {
    let before = block_shine_drawn();
    SHINE.store(on, std::sync::atomic::Ordering::Relaxed);
    block_shine_drawn() != before
}

/// **A 16-bit depth buffer in place of the 32-bit float one.**
///
/// Colour and depth are 8 bytes a pixel of tile memory on a tile-based
/// GPU; at two bytes of depth they are 6, which is a third more pixels in
/// a bin and a third fewer bins for the geometry to be sorted into and
/// re-read for. That is a saving on the *geometry* half of the pass, which
/// the device puts at 5.9 ms, and on the bandwidth the whole frame shares.
///
/// **What it costs, said plainly.** Two things, and they are why this is a
/// switch:
///
/// * A decal's depth nudge is 9.5e-7 of clip depth and a 16-bit step is
///   about 1.5e-5, so the nudge is multiplied by `DECAL_SCALE` (see
///   shader.wgsl) and a decal then stands further off the surface it is
///   painted on -- visible at a grazing angle, if at all.
/// * The sun's shadow map is made from the same format, so it loses
///   precision too. The device this is for has shadows off (`shadow 0.000`
///   on its stage line), but a run with them on is not measuring the same
///   picture and the number would not be comparable.
///
/// `Depth24Plus` is not offered as a middle step because it is not one:
/// every implementation this runs on stores it in four bytes, so it saves
/// exactly nothing of what this is trying to save.
///
/// **Measured, and left off.** An Adreno 710 drew the solid pass in 13.80
/// ms against 14.10, so the third of the tile memory bought 0.31 ms --
/// two per cent of the pass, for a decal that stands off its surface and a
/// shadow map that loses half its bits. The switch stays because the
/// number is worth re-taking on a device with less tile memory, where the
/// same third is a larger share; the default stays as it was because on
/// this one it does not pay for what it costs.
pub fn depth16() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| flag_or("PRIMITIVE_OPT_DEPTH16", false))
}

/// The depth format the frame and every pipeline that draws into it use.
///
/// **One function, and every caller goes through it.** A pipeline built
/// for one format and a pass begun with another is a validation error at
/// the first frame -- loud, but loud on whichever machine ran it, and this
/// switch exists to be flipped on a phone. There is no second copy of the
/// answer to get wrong.
///
/// **`Depth24PlusStencil8`, for the selection outline's stencil**
/// (`engine::outline`): the line round the target's silhouette is the
/// target's visible pixels marked in the stencil and a band drawn where the
/// mark is not. It was `Depth32Float`, and the change costs nothing a player
/// can see or a frame can measure:
///
/// * **The same precision where the world is.** A standard depth range puts
///   everything past twice the near plane (a tenth of a block) in
///   `[0.5, 1)`, where a 32-bit float's step is 2^-24 -- the very step of
///   24-bit fixed point. The decals' nudge and the cracks' bias are counted
///   in that same step, so neither moved, and of the golden frames the
///   water, the slopes, the junctions and the prints came out byte for byte.
/// * **Less in the hand's slice, and not enough to see.** The hand and what
///   it holds are drawn into `[0, HAND_DEPTH_SLICE]` (a twentieth of the
///   range), where a float had far finer steps than fixed point's 840
///   thousand. The shadow-edge frames, which have a barrel in the hand,
///   changed in about 160 pixels each, all of them single pixels along the
///   seams between the barrel's own boxes (the most 44 levels) -- found by
///   the golden frames and looked at under a loupe, not visible at full size.
/// * **The same four bytes a sample**, in the tile on a phone and in memory
///   on a desktop; the stencil is cleared with the depth and discarded with
///   it.
///
/// Rejected: `Depth32FloatStencil8`, which keeps the float, but is a feature
/// GLES does not promise and is eight bytes a sample where it exists; and a
/// second, stencil-only attachment, which a render pass cannot have -- the
/// stencil is the depth attachment's aspect or nothing.
pub fn depth_format() -> wgpu::TextureFormat {
    if depth16() {
        wgpu::TextureFormat::Depth16Unorm
    } else {
        wgpu::TextureFormat::Depth24PlusStencil8
    }
}

/// One line for the log, so that a measurement taken from a device says
/// on its face which build it came from. Printed once at startup and only
/// when something is actually switched on -- a stock run stays silent.
pub fn announce() {
    let mut on: Vec<String> = Vec::new();
    // Named when it is *off*, which is the state nobody asked for: a line
    // that said "trilinear" on every stock run would be noise, and a run
    // with the filtering turned back off is exactly the one whose numbers
    // would otherwise be unexplainable a week later.
    if !trilinear_minification() {
        on.push("trilinear off".into());
    }
    if mip_bias() != 0.0 {
        on.push(format!("mip-bias {}", mip_bias()));
    }
    if anisotropy(1) != 1 {
        on.push(format!("aniso {}", anisotropy(1)));
    }
    if let Some(scale) = resolution_scale(None) {
        on.push(format!("resolution {:.0}%", scale * 100.0));
    }
    // A sentinel no settings file holds, so "the environment named a
    // number" and "the number happens to be the default" cannot be
    // confused in the log.
    if lod_distance(i32::MIN) != i32::MIN {
        on.push(format!("lod {} chunks", lod_distance(i32::MIN)));
    }
    if view_distance(i32::MIN) != i32::MIN {
        on.push(format!("view {} chunks", view_distance(i32::MIN)));
    }
    if cutout_prepass(i32::MIN) != i32::MIN {
        on.push(format!("cutout prepass {} chunks", cutout_prepass(i32::MIN)));
    }
    if let Some(strength) = heat_haze() {
        on.push(format!("haze {strength}"));
    }
    // Probed with a value no step equals the override of only when the
    // environment said something: `Off` comes back `Off` unless it chose.
    {
        use crate::engine::sun_fx::SunEffects;
        let named = sun_effects(SunEffects::Off);
        if named != SunEffects::Off || sun_effects(SunEffects::Rays) != SunEffects::Rays {
            on.push(format!("sun {named:?}").to_lowercase());
        }
    }
    if sun_force() {
        on.push("sun forced".into());
    }
    if let Some(path) = clouds() {
        on.push(format!("clouds {path:?}").to_lowercase());
    }
    if let Some(scale) = cloud_scale() {
        on.push(format!("clouds marched at 1/{scale}"));
    }
    if let Some(temporal) = cloud_temporal() {
        on.push(if temporal { "clouds gathered over frames" } else { "clouds stretched, not gathered" }.into());
    }
    if crown_insides(i32::MIN) != i32::MIN {
        on.push(format!("crown insides {} chunks", crown_insides(i32::MIN)));
    }
    for (set, name) in [
        (no_texture(), "no-texture"),
        (readout_every_frame(), "readout-every-frame"),
        (!entity_watch(), "no-entity-watch"),
        (!sun_cursor(), "no-sun-cursor"),
        (!seasons(), "no-seasons"),
        (twigs(), "twigs"),
        (!snowed_turf(), "no-snowed-turf"),
        (!drift_lit(), "drift-lit-flat"),
        (turf_lips(), "turf-lips"),
        (!own_figure_near(), "no-own-figure-near"),
        (!shadow_patches(), "no-shadow-patches"),
        (!shell_shadows(), "no-shell-shadows"),
        (!sun_spare(), "no-sun-spare"),
        (!near_spare(), "no-near-spare"),
        (hollow_rock(), "hollow-rock"),
        (smooth_leaf_shadow(), "smooth-leaf-shadow"),
        (near_raw_shadow(), "near-raw-shadow"),
        (!water_look(), "water as before"),
        (no_mottle(), "no-mottle"),
        (no_light(), "no-light"),
        (cheap_light(), "cheap-light"),
        (no_fog(), "no-fog"),
        // Named only when the environment chose: otherwise it follows the
        // device, and the renderer's "terrain draws" line says which.
        (section_cull_override() == Some(false), "section cull off"),
        (section_cull_override() == Some(true), "section cull on"),
        (depth16(), "depth16"),
        // Said either way, because on a desktop "off" is the unusual
        // state and on a phone "on" is -- and a reader of a measurement
        // needs whichever of the two this run was.
        (!block_shade(), "block-shade off"),
        (block_shade() && cfg!(target_os = "android"), "block-shade on"),
        // Said either way, for the reason the shade is.
        (!ground_variation(), "ground off"),
        (ground_variation() && cfg!(target_os = "android"), "ground on"),
        // Named only when off: on is every stock run.
        (!grade(), "grade off"),
        // Named only away from the desktop's step, as the grade is.
        (water_reflections() == crate::engine::water::Reflections::Off, "water reflections off"),
        (water_reflections() == crate::engine::water::Reflections::Sky, "water reflections sky"),
        (water_reflections() == crate::engine::water::Reflections::Full, "water reflections full"),
        // Named only away from half, which is every stock run's mirror.
        (mirror_resolution() == crate::engine::reflection::MirrorResolution::Quarter, "mirror quarter"),
        (mirror_resolution() == crate::engine::reflection::MirrorResolution::Full, "mirror full"),
        // Named when drawn: off is every stock run but ULTRA's.
        (block_shine_drawn(), "block shine"),
    ] {
        if set {
            on.push(name.into());
        }
    }
    if !on.is_empty() {
        println!("[opt] {}", on.join(", "));
    }
}

#[cfg(test)]
#[path = "opt_tests.rs"]
mod tests;

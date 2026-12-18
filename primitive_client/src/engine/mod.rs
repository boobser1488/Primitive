//! The engine: everything that talks to the GPU, and everything that
//! exists only to feed it.
//!
//! This layer knows about wgpu, vertices, texture arrays, matrices and
//! shaders. It knows nothing about players, inventories, servers or
//! menus -- what it draws arrives as plain geometry and plain
//! parameters, and it hands back nothing but a rendered frame.
//!
//! That boundary is the point of the split. A renderer that reaches into
//! game state ends up with a copy of the rules inside it, and the two
//! drift; here the rules live in [`crate::logic`] and the drawing lives
//! here, with a vertex buffer between them.
//!
//! ## What is in it
//!
//! | module     | what it owns                                          |
//! |------------|-------------------------------------------------------|
//! | `renderer` | the device, the pipelines, one frame                   |
//! | `texture`  | the block/glyph texture array and the face lookup      |
//! | `mesh`     | the vertex format, and turning a chunk into triangles   |
//! | `lod`      | the same chunk out of bigger blocks, when it is far away |
//! | `meadow`   | the turf's own low blades, as thick as the step allows  |
//! | `year`     | which picture the turf and the crowns wear on a day of the year |
//! | `sway`     | the wind in the grass and the leaves, in the shader      |
//! | `mesher`   | doing that on worker threads                            |
//! | `camera`   | view and projection                                     |
//! | `frustum`  | which chunks the camera can actually see                |
//! | `sections` | which sixteen-block sections of them sight can reach     |
//! | `sky`      | the time of day, and the colours that follow from it    |
//! | `shadow`   | the sun's shadow map, when the player has asked for one |
//! | `tracks`   | the prints in the ground, multiplying the ground they lie on |
//! | `lighting` | how much colour the light carries, step by step          |
//! | `opt`      | the frame-cost experiments, one environment switch each  |
//! | `font`     | the bitmap glyphs the UI layer draws with               |
//! | `capture`  | one frame of it, written to a PNG                        |
//!
//! ## What is Bad Engine's now
//!
//! `camera`, `frustum`, `sections`, `arena`, `gpu_timing`, `capture` and
//! `mod_pass` are `bad_engine_render`'s since Bad Engine step 5, and are
//! re-exported here under the names they always had, as are the atlas's
//! split (`texture::AtlasSplit`), [`instance_flags`] and `test_gpu`.
//! `haze` and `stars` followed at step 8a: their modules here are the
//! engine's re-exported, with the game's calendar (`stars::sky_frame` reads
//! the season) and the tests that hold the game's renderer and fires to
//! them. `sun_fx` followed at step 8b-1: the engine's module is
//! re-exported, and what is here is the game's table of what each of its
//! blocks lets the sun through and the constructor that hands the engine
//! this game's `sky.wgsl`. The sky's clock (`sky::Sky` holds a
//! `bad_engine_render::sky::SkyClock`) and the circle the sun and the moon
//! ride moved with it; the colours, the weather and the sky's WGSL did
//! not. Step 8b-2a took the renderer's vertex formats that are not the
//! terrain's (`bad_engine_render::vertex`, with `overlay.wgsl`), the images
//! a frame is drawn into (`bad_engine_render::targets`, with
//! `sky_blit.wgsl`), two of the device's optional features, and the
//! grade's arithmetic (`grade` here keeps the numbers' argument and reads
//! them off `shader.wgsl`). Step 8b-2b took the sky's shader
//! (`bad_engine_render::sky_shader`, `sky.wgsl` with a plain moon and no
//! grade: this game writes its moon and its grade in, `sky::wgsl`) and the
//! frame's uniform block (`bad_engine_render::globals::Globals`). Step
//! 8b-2c took the sun's shadow as numbers (`shadow` here re-exports
//! `bad_engine_render::shadow` and keeps the pictures, their caster
//! pipelines and the switches) and the terrain vertex's layout
//! (`bad_engine_render::vertex::TERRAIN_*`; `mesh::Vertex` and its bits stay
//! until step 9a). Step 8b-2c-ii took the fires' shadows' volume and
//! uniform (`lamp_shadow` here re-exports `bad_engine_render::lamp_shadow`
//! and keeps what each block is to the light, handed over as a classifier).
//! Step 8b-2d-i took the lighting step (`lighting`), the cloud volume
//! (`clouds`, its switches handed over as values) and the skins' array
//! (`bad_engine_render::skins`; `renderer::player_skin` reads this game's
//! files and hands the pictures over). Step 8b-2d-ii took the outline,
//! the shine's mechanism (its materials and table of pictures stay here),
//! the map's array (`map_paper::paper` lays this game's paper on it),
//! `DynamicMesh` and the item model's vertex. Step 8b-2d-ii-b took the
//! water's reflections with their row (`reflection` keeps this game's
//! `plane_for` over its fluid and the depth format filled in; `water` keeps
//! the water's colour) and the prints' decal pipeline (`tracks` keeps the
//! prints). The
//! renderer, the shaders, the pictures and every switch that names what
//! the game draws are still here (`docs/engine/bad_engine_plan.md`, step 5).
//!
//! ## The seams that went the other way, and the two that still do
//!
//! `renderer` used to import the vertex layouts of the hotbar, the remote
//! players and the first-person hand from [`crate::ui`], [`crate::net`]
//! and [`crate::logic`], each living beside the code that fills it. That
//! was argued for here once -- moving the structs would split each from
//! its only caller -- and it stopped being right when the renderer had to
//! leave the game (plan coupling **i**): a renderer that names the game's
//! `net` to learn the shape of what it draws cannot be a crate the game
//! depends on. Since step 8b-2a the figure's and the hand's vertices are
//! `bad_engine_render::vertex` (the hotbar's was already `bad_engine_ui`'s
//! `UiVertex`), re-exported where their builders always found them.
//!
//! Two upward references are left, both values rather than layouts, and
//! both go when the renderer's constructor moves: the hotbar buffer's
//! first size (`ui::hotbar::MAX_HOTBAR_VERTICES`, a starting capacity that
//! grows) and the list of pictures a figure can wear
//! (`player_model::SKIN_FILES` and the garments', read in `player_skin`).
//! Since 8b-2d-i the second is only a list `player_skin` reads before it
//! hands the pictures to `bad_engine_render::skins`; it stays beside the
//! renderer's constructor until that moves (8b-2d-iv).

pub use bad_engine_render::arena;
/// What a real world asks of the arena, measured without a GPU: the
/// engine's growth arithmetic over the game's own terrain. See the file.
#[cfg(test)]
mod arena_world_cost_tests;
pub mod breeze;
pub mod clouds;
pub use bad_engine_render::{camera, capture};
pub mod critters;
pub mod curvature;
pub mod pebble_art;
pub mod font;
pub mod fog;
pub mod grade;
pub mod haze;
pub use bad_engine_render::{frustum, gpu_timing, sections};
pub mod item_model;
pub mod lamp_shadow;
/// The lean-to's model held to its colliders, its aim and its light.
#[cfg(test)]
mod lean_to_tests;
pub mod lighting;
pub mod lod;
pub mod map_paper;
pub mod meadow;
// A Rust mod's full-screen pass over the frame. See `rustmod`.
pub use bad_engine_render::mod_pass;
pub mod mesh;
/// Every model held to the collider it is walked into as.
#[cfg(test)]
mod model_fit_tests;
pub mod mesher;
pub mod opt;
pub mod outline;
pub mod particles;
pub mod plant_model;
// What the water mirrors past one colour: the sky's picture, the screen's
// copy and the mirrored world. See the module.
pub mod reflection;
pub mod relief;
pub mod renderer;
pub mod shadow;
// Ice and worked metal mirroring the water's copy of the screen. See the
// module.
pub mod shine;
pub mod sway;
pub mod sky;
pub mod sun_fx;
// The moon's picture and the shader's arithmetic again, for the tests: the
// shader carries the picture packed (`sky::MOON_ROWS`, written into the
// engine's sky.wgsl), so nothing
// outside a test has to read it. See the module.
#[cfg(test)]
pub mod moon_face;
pub mod stars;
pub mod texture;
pub mod tracks;
pub mod water;
pub mod year;

/// **wgpu's flags for a build, less `DEBUG`** -- the engine's, and never to
/// be put back: see `bad_engine_render::device::instance_flags` for the
/// `OpSource` that `shader.wgsl` overflows.
pub use bad_engine_render::device::instance_flags;

/// One graphics device, shared by every test that needs one -- the
/// engine's, one per test binary. See `bad_engine_render::device::test_gpu`.
#[cfg(test)]
pub use bad_engine_render::device::test_gpu;

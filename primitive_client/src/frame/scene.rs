//! **The geometry that is rebuilt rather than streamed.**
//!
//! The animals, the dropped items, the other players, the set-down
//! things, the swinging chest lids, the particles and the player's own
//! arm: everything that *moves* every frame, regenerated from nothing
//! and uploaded again -- the arm and the other players on every frame,
//! the rest on a clock.
//!
//! **On a clock, not on every frame.** These were rebuilt every frame
//! when a frame was sixteen milliseconds; at the rates this now runs at
//! that is the same bobbing item rebuilt a thousand times a second, and
//! measurement put it at a fifth of the frame. A hundred and twenty times
//! a second is past what anyone can see -- see [`crate::DYNAMIC_REBUILD_HZ`].
//! A frame the render origin moved in is always a rebuild: the geometry
//! that exists was measured from somewhere else.
//!
//! The buffers themselves live in [`Dynamic`] and persist across frames,
//! on the CPU and on the card both. A fresh allocation per frame for
//! geometry that is the same size every frame is exactly the cost that
//! only shows up once the frame rate is high enough for it to matter.

use crate::engine::camera::Camera;
use crate::engine::renderer::{DynamicMesh, GraphicsState};
use crate::engine::sky::Sky;
use crate::engine::texture::FaceLayers;
use crate::engine::{self, item_model, mesh, particles as particle_pool};
use crate::logic::chunk_manager::ChunkManager;
use crate::logic::inventory::Inventory;
use crate::logic::{entities, hand as hand_mod, mining as mining_mod};
use crate::net::remote_players::{self, RemotePlayers};
use crate::ui::input;
use crate::ui::{chest_screen, death, inventory_screen, station_screen};
use crate::{bump_version, figures_rebuild_due, mark_urgent, shown_in_hand, MeshQueueSet};
use primitive_shared::lighting::LightMap;
use primitive_shared::types::ChunkPos;
use std::collections::{HashMap, VecDeque};

/// **How often the prints are rebuilt for their fade alone.** A quarter of a
/// second: a print fades over minutes, so a step a quarter of a second long
/// is a two-hundredth of its plainness -- under a level of the screen's.
const TRACK_FADE_STEP: std::time::Duration = std::time::Duration::from_millis(250);

/// **Every buffer the moving geometry is rebuilt into**, on the CPU and
/// on the card, kept from frame to frame.
///
/// Together in one type rather than nineteen locals threaded through the
/// frame: they are filled and uploaded as one step, they are all the same
/// kind of thing, and a rebuild that forgot one of them is a rebuild that
/// draws last frame's animals.
pub struct Dynamic {
    pub entity_mesh: DynamicMesh,
    pub particle_mesh: DynamicMesh,
    pub item_mesh: DynamicMesh,
    pub actor_mesh: DynamicMesh,
    /// The faces of what the crosshair is on, for the line round its
    /// silhouette (`engine::outline`).
    pub outline_mesh: DynamicMesh,
    /// The players' whole figures, for the shadow map only
    /// (`renderer::Scene::figure_shadow_mesh`).
    pub figure_shadow_mesh: DynamicMesh,
    /// Whether the figures in `figure_shadow_mesh` moved at their last
    /// build (`renderer::Scene::figures_moved`).
    pub figures_moved: bool,
    figure_watch: FigureWatch,
    /// The same for the player's own figure, the rest of the buffer
    /// (`renderer::Scene::own_figure_moved`).
    pub own_figure_moved: bool,
    own_figure_watch: FigureWatch,
    /// How far the player's own figure moved at its last build
    /// (`renderer::Scene::own_figure_shift`).
    pub own_figure_shift: f32,
    own_figure_shift_watch: FigureShift,
    /// Whether the player's own figure is in that buffer at all
    /// (`renderer::Scene::own_figure_casts`).
    pub own_figure_casts: bool,
    /// The same, for `entity_mesh` (`renderer::Scene::entities_moved`).
    pub entities_moved: bool,
    entity_watch: FigureWatch,
    /// Where the animals, the falling blocks and every figure stand, a box
    /// each (`renderer::Scene::mover_boxes`), and the player's own figure
    /// alone (`renderer::Scene::own_figure_boxes`).
    pub mover_boxes: Vec<[glam::Vec3; 2]>,
    pub own_figure_boxes: Vec<[glam::Vec3; 2]>,
    pub break_mesh: DynamicMesh,
    /// The prints in the ground (`engine::tracks`), in their own format.
    pub track_mesh: DynamicMesh,
    pub hand_mesh: DynamicMesh,
    /// The player's own arms (`OwnBody::build_hands_into`), drawn with the
    /// hand (`renderer::Scene::arms_mesh`).
    pub arms_mesh: DynamicMesh,
    /// What the body's right fist holds: a block or a model in the
    /// terrain's format, a tool in the dropped items'.
    pub own_held_mesh: DynamicMesh,
    pub own_item_mesh: DynamicMesh,
    /// The body's torso and legs again, as depth alone in the hand's slice
    /// (`renderer::Scene::own_trunk_mesh`).
    pub own_trunk_mesh: DynamicMesh,
    /// How many of `particle_mesh`'s indices go before the water. Kept
    /// with the mesh, because the mesh is not rebuilt every frame and the
    /// two have to describe the same buffer. See
    /// `Particles::behind_water_first`.
    pub particles_behind_water: u32,
    entity_vertices: Vec<mesh::Vertex>,
    entity_indices: Vec<u32>,
    /// Dropped items are sprites with a thickness rather than cubes, so
    /// they have their own vertex format and their own buffer. See
    /// `engine::item_model`.
    item_vertices: Vec<item_model::ItemVertex>,
    item_indices: Vec<u32>,
    particle_vertices: Vec<particle_pool::ParticleVertex>,
    particle_indices: Vec<u32>,
    actor_vertices: Vec<remote_players::ActorVertex>,
    actor_indices: Vec<u32>,
    outline_vertices: Vec<crate::engine::outline::OutlineVertex>,
    outline_indices: Vec<u32>,
    figure_shadow_vertices: Vec<remote_players::ActorVertex>,
    figure_shadow_indices: Vec<u32>,
    /// The cracks on the block being mined. Their own buffer because they
    /// are textured and blended, where the outline around the same block
    /// is flat geometry on the actor pipeline.
    break_vertices: Vec<mesh::Vertex>,
    break_indices: Vec<u32>,
    track_vertices: Vec<engine::tracks::TrackVertex>,
    track_indices: Vec<u32>,
    /// What the prints were last built from -- the set's generation and the
    /// origin -- and when, for the fade's own clock (`TRACK_FADE_STEP`).
    tracks_built: Option<(u64, glam::Vec3, std::time::Instant)>,
    /// The player's own arm. Its vertices are in view space rather than
    /// in the world -- see `logic::hand` -- which is why it is a buffer
    /// of its own rather than more geometry in the item one.
    hand_vertices: Vec<hand_mod::HandVertex>,
    hand_indices: Vec<u32>,
    own_hands: crate::logic::own_body::FirstPersonHands,
}

impl Dynamic {
    pub fn new(graphics: &GraphicsState) -> Self {
        Self {
            entity_mesh: graphics.new_dynamic_mesh(),
            particle_mesh: graphics.new_dynamic_mesh(),
            item_mesh: graphics.new_dynamic_mesh(),
            actor_mesh: graphics.new_dynamic_mesh(),
            outline_mesh: graphics.new_dynamic_mesh(),
            figure_shadow_mesh: graphics.new_dynamic_mesh(),
            figures_moved: false,
            figure_watch: FigureWatch::default(),
            own_figure_moved: false,
            own_figure_casts: false,
            own_figure_watch: FigureWatch::default(),
            own_figure_shift: 0.0,
            own_figure_shift_watch: FigureShift::default(),
            entities_moved: false,
            entity_watch: FigureWatch::default(),
            mover_boxes: Vec::new(),
            own_figure_boxes: Vec::new(),
            break_mesh: graphics.new_dynamic_mesh(),
            track_mesh: graphics.new_dynamic_mesh(),
            hand_mesh: graphics.new_dynamic_mesh(),
            arms_mesh: graphics.new_dynamic_mesh(),
            own_held_mesh: graphics.new_dynamic_mesh(),
            own_item_mesh: graphics.new_dynamic_mesh(),
            own_trunk_mesh: graphics.new_dynamic_mesh(),
            particles_behind_water: 0,
            entity_vertices: Vec::new(),
            entity_indices: Vec::new(),
            item_vertices: Vec::new(),
            item_indices: Vec::new(),
            particle_vertices: Vec::new(),
            particle_indices: Vec::new(),
            actor_vertices: Vec::new(),
            actor_indices: Vec::new(),
            outline_vertices: Vec::new(),
            outline_indices: Vec::new(),
            figure_shadow_vertices: Vec::new(),
            figure_shadow_indices: Vec::new(),
            break_vertices: Vec::new(),
            break_indices: Vec::new(),
            track_vertices: Vec::new(),
            track_indices: Vec::new(),
            tracks_built: None,
            hand_vertices: Vec::new(),
            hand_indices: Vec::new(),
            own_hands: Default::default(),
        }
    }
}

/// **Whether the players' figures moved since they were last built**, so the
/// sun's shadow picture -- which is kept, not taken every frame
/// (`shadow::ShadowCache`) -- is retaken for a figure as it is for an animal.
///
/// Compared, not inferred. "The player is walking" misses a head turned, a
/// swing of the arm, another player stepping; a byte comparison with the
/// last build catches all of them, and a figure that stands still costs no
/// picture at all. A few thousand vertices a frame: a copy and a compare of
/// some tens of kilobytes, against a shadow pass saved.
#[derive(Default)]
pub struct FigureWatch {
    before: Vec<u8>,
}

impl FigureWatch {
    /// Any vertex format: the animals' terrain vertices are watched the
    /// figures' way (`Dynamic::entities_moved`).
    pub fn moved<V: bytemuck::Pod>(&mut self, vertices: &[V]) -> bool {
        let now: &[u8] = bytemuck::cast_slice(vertices);
        if now == self.before.as_slice() {
            return false;
        }
        self.before.clear();
        self.before.extend_from_slice(now);
        true
    }
}

/// **How far a figure moved since it was last built**, in blocks: the most
/// any one of its corners moved. What the near shadow picture asks before it
/// follows the player's own figure on every frame (`NearCache::figure_due`).
///
/// [`FigureWatch`] says *whether*, and that was the whole question while the
/// figure's shadow was retaken on the clock's thirtieths whatever it did; it
/// cannot tell a breath (a few hundredths of a radian in the arms, a
/// millimetre a frame) from a stride or a swing, and those are the two the
/// throttle has to tell apart: "тень игрока двигается будто в 40 фпс".
///
/// Infinite when the figure is not the same figure -- a corner more or
/// fewer, a tool taken up -- since nothing short of a new picture is right.
#[derive(Default)]
pub struct FigureShift {
    corners: Vec<[f32; 3]>,
}

impl FigureShift {
    pub fn moved_by(&mut self, vertices: &[remote_players::ActorVertex]) -> f32 {
        let shift = if vertices.len() == self.corners.len() {
            vertices
                .iter()
                .zip(&self.corners)
                .map(|(now, before)| glam::Vec3::from(now.position).distance(glam::Vec3::from(*before)))
                .fold(0.0, f32::max)
        } else {
            f32::INFINITY
        };
        self.corners.clear();
        self.corners.extend(vertices.iter().map(|vertex| vertex.position));
        shift
    }
}

/// One frame of the moving geometry, and the lamp volume that lights it.
#[allow(clippy::too_many_arguments)]
pub fn build(
    rebuild_due: bool,
    since_rebuild: f32,
    render_origin: glam::Vec3,
    world_ready: bool,
    loading: Option<f32>,
    paused: bool,
    face_layers: &FaceLayers,
    light: &LightMap,
    camera: &Camera,
    sky: &Sky,
    inventory: &Inventory,
    input: &input::InputState,
    entities: &entities::Entities,
    remote_players: &RemotePlayers,
    // The player's own body, when it is to be drawn this frame
    // (`logic::own_body`); `None` for a camera that is not the player's.
    own_body: Option<&crate::logic::own_body::OwnBody>,
    particles: &particle_pool::Particles,
    critters: &engine::critters::Critters,
    breeze: &engine::breeze::Breeze,
    mining: &mining_mod::Mining,
    hand: &hand_mod::Hand,
    death: &death::DeathScreen,
    inventory_screen: &inventory_screen::InventoryScreen,
    chest_screen: &chest_screen::ChestScreen,
    station_screen: &station_screen::StationScreen,
    journal: &crate::ui::journal::Journal,
    // The developer console's `chunks`: the chunk borders drawn round the
    // eye (`mining::chunk_borders_into`).
    chunk_borders: bool,
    chunks: &mut ChunkManager,
    graphics: &mut GraphicsState,
    urgent: &mut VecDeque<ChunkPos>,
    dirty_set: &mut MeshQueueSet,
    chunk_versions: &mut HashMap<ChunkPos, u64>,
    dynamic: &mut Dynamic,
) {
    // Entities are drawn with the terrain pipeline, so
    // they get the same textures, lighting and fog as
    // the blocks they came from.
    // Written into buffers that persist between frames
    // rather than freshly allocated ones -- both on the
    // CPU and on the GPU. See `write_dynamic_mesh`.
    if rebuild_due {
    dynamic.entity_vertices.clear();
    dynamic.entity_indices.clear();
    dynamic.item_vertices.clear();
    dynamic.item_indices.clear();
    if !entities.is_empty() || !entities.falls.is_empty() {
        entities.build_meshes_into(
            render_origin,
            face_layers,
            light,
            Some(&graphics.textures),
            &mut dynamic.entity_vertices,
            &mut dynamic.entity_indices,
            &mut dynamic.item_vertices,
            &mut dynamic.item_indices,
        );
    }
    // ...and what other players are carrying, into the
    // same two buffers. A pick in somebody's hand is
    // the same sprite as a pick on the ground and wants
    // the same pass; the actor pipeline the *body* is
    // drawn with samples the player skin and cannot
    // reach the block atlas at all. See
    // `remote_players::build_held_items_into`.
    // ...and every thing set down by hand, lying where it
    // was put. Asked of the chunks rather than the entities:
    // it is a cell in the world, not a stack the server moves.
    entities::build_set_down_into(
        chunks.set_down_laid(),
        render_origin,
        face_layers,
        light,
        Some(&graphics.textures),
        &mut dynamic.entity_vertices,
        &mut dynamic.entity_indices,
        &mut dynamic.item_vertices,
        &mut dynamic.item_indices,
    );
    remote_players::build_held_items_into(
        remote_players,
        render_origin,
        face_layers,
        light,
        Some(&graphics.textures),
        &mut dynamic.entity_vertices,
        &mut dynamic.entity_indices,
        &mut dynamic.item_vertices,
        &mut dynamic.item_indices,
    );
    // (Not the player's own figure's: what its fists hold is drawn with its
    // arms, over the world, with the screen's -- see below.)
    // ...and the lid of every chest somebody has open, which
    // is here for the set-down items' reason and one more:
    // it *moves*. A lid swings for a third of a second
    // (`mesh::LID_SWING_SECONDS`), and a chunk meshed again
    // on every frame of that is forty rebuilds of sixteen
    // thousand cells to turn four boxes. It is drawn on this
    // clock, so it is stepped on this clock: the angle drawn
    // is the angle the swing has reached.
    for cell in chunks.advance_lids(since_rebuild) {
        // Rested shut: the mesh takes the lid back. Until
        // that mesh lands the frame goes on drawing it,
        // shut (`note_meshed_lids`); urgent all the same,
        // because it is a chest somebody is standing at.
        let pos = ChunkPos::from_world(cell.0, cell.2);
        bump_version(chunk_versions, pos);
        mark_urgent(urgent, dirty_set, pos);
    }
    for (cell, block, swing) in chunks.open_lids() {
        let corner = glam::DVec3::new(f64::from(cell.0), f64::from(cell.1), f64::from(cell.2));
        let (sky, block_light) = entities::sampled_light(corner, light);
        // ...on the chest where it stands, a lip's quarter down
        // (`geometry::standing_rest`), or the lid swings over a box a
        // quarter under it.
        let drop = primitive_shared::geometry::standing_rest(block, |dx, dy, dz| {
            chunks.block_at(cell.0 + dx, cell.1 + dy, cell.2 + dz).unwrap_or(primitive_shared::types::BLOCK_AIR)
        });
        let at = (corner - render_origin.as_dvec3()).as_vec3() - glam::Vec3::new(0.0, drop, 0.0);
        engine::mesh::chest_lid_block(
            [at.x, at.y, at.z],
            block,
            swing,
            face_layers,
            sky | (block_light << 4),
            &mut dynamic.entity_vertices,
            &mut dynamic.entity_indices,
        );
    }
    // ...and what is in every mortar and churn, and its pestle or dasher
    // (`logic::mortar`): the chunk draws the bowl and the tub, and the frame
    // what moves in them -- the lid's argument, and here the work goes on
    // for half a minute at a time.
    let worked: Vec<_> = chunks.mortars.drawn().collect();
    for (cell, ground, phase) in worked {
        let Some(block) = chunks.block_at(cell.0, cell.1, cell.2) else { continue };
        let corner = glam::DVec3::new(f64::from(cell.0), f64::from(cell.1), f64::from(cell.2));
        let (sky, block_light) = entities::sampled_light(corner + glam::DVec3::new(0.5, 0.5, 0.5), light);
        let at = (corner - render_origin.as_dvec3()).as_vec3();
        crate::logic::mortar::draw_moving(
            [at.x, at.y, at.z],
            block,
            (ground, phase, chunks.mortars.spin_at(cell)),
            face_layers,
            sky | (block_light << 4),
            &mut dynamic.entity_vertices,
            &mut dynamic.entity_indices,
        );
    }
    // ...and every spit's pole and the roast on it, turned as far as its
    // spring has come (`logic::spit`).
    let spits: Vec<_> = chunks.spits.drawn().collect();
    for (cell, sides, angle) in spits {
        let Some(block) = chunks.block_at(cell.0, cell.1, cell.2) else { continue };
        let corner = glam::DVec3::new(f64::from(cell.0), f64::from(cell.1), f64::from(cell.2));
        let (sky, block_light) = entities::sampled_light(corner + glam::DVec3::new(0.5, 0.5, 0.5), light);
        let at = (corner - render_origin.as_dvec3()).as_vec3();
        engine::mesh::spit_moving(
            [at.x, at.y, at.z],
            block,
            sides,
            angle,
            face_layers,
            sky | (block_light << 4),
            &mut dynamic.entity_vertices,
            &mut dynamic.entity_indices,
        );
    }
    dynamic.entities_moved = dynamic.entity_watch.moved(&dynamic.entity_vertices);
    graphics.write_dynamic_mesh(
        &mut dynamic.entity_mesh,
        &dynamic.entity_vertices,
        &dynamic.entity_indices,
    );

    // ...and every particle in the world, into a buffer
    // and a pass of its own.
    //
    // Not the entity buffer any more: a particle wears
    // one *texel* of a block rather than the whole
    // picture of it, and the terrain vertex has two bits
    // of texture coordinate. See `engine::particles`.
    //
    // Measured from the render origin like everything
    // else in the world. It used to be uploaded in world
    // coordinates, "because the shader uses `view_proj`
    // directly" -- and `view_proj` is built around the
    // origin, so every particle was drawn the player's
    // own position further on: blood seventy blocks up
    // in the sky. See `Particles::build_into`.
    dynamic.particle_vertices.clear();
    dynamic.particle_indices.clear();
    let (billboard_right, billboard_up) =
        engine::particles::billboard_axes(camera);
    particles.build_into(
        render_origin,
        billboard_right,
        billboard_up,
        face_layers,
        light,
        &mut dynamic.particle_vertices,
        &mut dynamic.particle_indices,
    );
    // Those with a water surface between them and the eye
    // go first and are drawn before the water. See
    // `Particles::behind_water_first`.
    dynamic.particles_behind_water =
        particles.behind_water_first(chunks, camera.position.as_vec3(), &mut dynamic.particle_indices);
    // The small life rides the same buffer and the same
    // pass: a wing is a soft quad like a flake of snow.
    critters.build_into(
        render_origin,
        camera.right_horizontal(),
        glam::Vec3::Y,
        face_layers,
        light,
        &mut dynamic.particle_vertices,
        &mut dynamic.particle_indices,
    );
    // ...and so does the wind, laid out along the particles'
    // own axes: a streak seen from above must not be a hairline.
    breeze.build_into(
        render_origin,
        billboard_right,
        billboard_up,
        face_layers,
        light,
        &mut dynamic.particle_vertices,
        &mut dynamic.particle_indices,
    );
    graphics.write_dynamic_mesh(
        &mut dynamic.particle_mesh,
        &dynamic.particle_vertices,
        &dynamic.particle_indices,
    );
    graphics.write_dynamic_mesh(&mut dynamic.item_mesh, &dynamic.item_vertices, &dynamic.item_indices);
    } // rebuild_due

    // The player's own hand, and what is in it -- **on every frame, off the
    // clock above.** It was on it, and past a hundred and twenty frames a
    // second that drew the hand on every other one: 72 pictures a second of a
    // blow at 144 (`hand::what_the_hand_does_frame_by_frame`), the one
    // moving thing on the screen the eye is always on, stepping while the
    // world behind it panned smoothly. Four dozen quads a frame. Hidden
    // behind anything that has taken over the screen:
    // a menu, a container, the death screen, or the
    // loading bar with no world behind it yet. An arm
    // waving over the inventory is worse than no arm.
    dynamic.hand_vertices.clear();
    dynamic.hand_indices.clear();
    let shown_in_hand = shown_in_hand(inventory.block_in(input.hotbar_slot));
    let hand_shown = world_ready
        && loading.is_none()
        && !paused
        && !death.is_open()
        && !inventory_screen.open
        && !chest_screen.is_open()
        && !station_screen.is_open()
        && !journal.is_open();
    // The body's own fist holds what is held while there is a body to hold
    // it, and the view model draws only the shield and the rod -- and none
    // of it once the look is down past the screen's arms, when the figure's
    // own arms hold all of it (`OwnBody::screen_hands`): one pair of arms.
    let screen_hands = own_body.is_none_or(|own_body| own_body.screen_hands());
    // The raised shield and the rod go as the figure's arms come in, which
    // hold their own (`OwnBody::figure_arms`): a shield in each.
    let view_model = own_body.is_none_or(|own_body| !own_body.figure_arms());
    hand.set_body_holds(own_body.is_some() && hand_shown);
    hand.build_into(
        hand_shown && view_model,
        shown_in_hand,
        face_layers,
        Some(&graphics.textures),
        // Lit by the cell the player's own head is in,
        // the same way a dropped item is lit by the cell
        // it lies in.
        entities::sampled_light(camera.position, light),
        // **The same clock the campfire runs on**, so a
        // torch in the hand and a fire in the ring are
        // in step. Read from the sky's own elapsed
        // seconds, which is what the shader animates the
        // hearth by -- a second clock here would drift
        // against it, and two fires flickering out of
        // step is exactly the sort of thing a player
        // sees without being able to say what is wrong.
        //
        // The *pictures* are the torch's own, and that
        // is not a change of mind about sharing: a
        // hearth's fire is drawn to fill a cell and a
        // torch's has to sit on four texels of fibre.
        // See `Textures::torch_flame_layer`.
        shown_in_hand
            .filter(|&block| primitive_shared::types::is_lit_torch(block))
            .map(|_| {
                let frames = crate::engine::texture::FLAME_FRAMES;
                let step = (sky.elapsed() * crate::engine::texture::FLAME_FPS)
                    as u32
                    % frames;
                graphics.textures.torch_flame_layer() + step
            }),
        &mut dynamic.hand_vertices,
        &mut dynamic.hand_indices,
    );
    graphics.write_dynamic_mesh(&mut dynamic.hand_mesh, &dynamic.hand_vertices, &dynamic.hand_indices);

    // Other players on every frame they are drawn, off the
    // clock above: see `figures_rebuild_due`. **The player's own
    // body counts as one of them**: it is placed under the eye,
    // and an eye that turns a hundred and forty times a second
    // over a body moved a hundred and twenty times would see its
    // own legs slide under it on every other frame.
    if figures_rebuild_due(rebuild_due, !remote_players.is_empty() || own_body.is_some()) {
    dynamic.actor_vertices.clear();
    dynamic.actor_indices.clear();
    remote_players::build_actor_mesh_into(
        remote_players,
        // Every dead player's body in the loaded world is
        // drawn here too, in their own skin: see
        // `player_model::append_lying`.
        Some(chunks),
        render_origin,
        light,
        &mut dynamic.actor_vertices,
        &mut dynamic.actor_indices,
    );
    // The block outline and its cracks are untextured
    // lit triangles, which is exactly what the actor
    // pipeline already draws -- so they ride along in
    // the same buffer rather than needing a pass of
    // their own.
    // **What casts a shadow is the figures and only the figures**: everybody
    // built so far, copied before the outline and the cracks join them,
    // and the player's own body whole rather than the legs the eye sees
    // (`OwnBody::build_shadow_into`). Built only while there is a shadow
    // map to draw it into.
    dynamic.figure_shadow_vertices.clear();
    dynamic.figure_shadow_indices.clear();
    let casting = graphics.casts_shadows();
    let mut others = 0;
    if casting {
        dynamic.figure_shadow_vertices.extend_from_slice(&dynamic.actor_vertices);
        dynamic.figure_shadow_indices.extend_from_slice(&dynamic.actor_indices);
        others = dynamic.figure_shadow_vertices.len();
        if let Some(own_body) = own_body {
            own_body.build_shadow_into(render_origin, &mut dynamic.figure_shadow_vertices, &mut dynamic.figure_shadow_indices);
        }
    }
    // Everybody else, and the player's own figure, watched apart: the own
    // one breathes, and only the near shadow picture has to follow it
    // (`shadow::NearCache::figure_due`).
    let (everybody_else, own_figure) = dynamic.figure_shadow_vertices.split_at(others);
    dynamic.figures_moved = dynamic.figure_watch.moved(everybody_else);
    dynamic.own_figure_moved = dynamic.own_figure_watch.moved(own_figure);
    dynamic.own_figure_shift = dynamic.own_figure_shift_watch.moved_by(own_figure);
    dynamic.own_figure_casts = !own_figure.is_empty();
    // A box round each thing that moves, for the shadow pictures to retake
    // where it was and is rather than the whole of them
    // (`shadow::ShadowCache::movers`). A few thousand corners, on a frame
    // that has just copied them all.
    dynamic.mover_boxes.clear();
    crate::engine::shadow::caster_boxes(
        dynamic.entity_vertices.iter().map(|v| glam::Vec3::from(v.position)),
        &mut dynamic.mover_boxes,
    );
    crate::engine::shadow::caster_boxes(everybody_else.iter().map(|v| glam::Vec3::from(v.position)), &mut dynamic.mover_boxes);
    dynamic.own_figure_boxes.clear();
    crate::engine::shadow::caster_boxes(own_figure.iter().map(|v| glam::Vec3::from(v.position)), &mut dynamic.own_figure_boxes);
    dynamic.mover_boxes.extend_from_slice(&dynamic.own_figure_boxes);
    graphics.write_dynamic_mesh(&mut dynamic.figure_shadow_mesh, &dynamic.figure_shadow_vertices, &dynamic.figure_shadow_indices);
    // The lid as the frame is drawing it, so the outline goes round the lid
    // where it is. See `mining::model_faces`.
    let open_lid = mining.target().and_then(|cell| {
        chunks.open_lids().find(|&(at, _, _)| at == cell).map(|(_, _, swing)| swing)
    });
    mining.build_overlay_into(render_origin, open_lid, &mut dynamic.actor_vertices, &mut dynamic.actor_indices);
    dynamic.outline_vertices.clear();
    dynamic.outline_indices.clear();
    mining.build_outline_into(render_origin, open_lid, &mut dynamic.outline_vertices, &mut dynamic.outline_indices);
    graphics.write_dynamic_mesh(&mut dynamic.outline_mesh, &dynamic.outline_vertices, &dynamic.outline_indices);
    if chunk_borders {
        mining_mod::chunk_borders_into(camera.position, render_origin, &mut dynamic.actor_vertices, &mut dynamic.actor_indices);
    }
    // ...and the player's own torso and legs, in the same pass as
    // everybody else's: the same skin, the same light.
    // ...and its arms, with what the right hand holds in its fist, in
    // meshes of their own: drawn in the hand's slice of the depth range
    // (`OwnBody::build_hands_into`).
    // **...and the figure's own arms and what its fists hold, into the
    // same meshes**, at every look and whether the hand is shown or not --
    // they are the figure's: whatever is in the hands is drawn over the
    // world, so no hand goes into a wall (`OwnBody::build_arms_into`).
    // **...and the torso and legs once more, as depth alone in the hand's
    // slice** before the arms, so an arm is behind the chest where the chest
    // is in front of it (`renderer::own_trunk_depth_pipeline`).
    dynamic.own_hands.clear();
    if let Some(own_body) = own_body {
        own_body.build_into(render_origin, light, &mut dynamic.actor_vertices, &mut dynamic.actor_indices);
        own_body.build_into(render_origin, light, &mut dynamic.own_hands.trunk.0, &mut dynamic.own_hands.trunk.1);
        own_body.build_arms_into(render_origin, light, &mut dynamic.own_hands.arms.0, &mut dynamic.own_hands.arms.1);
        // ...and what of the trunk is in a wall, over it with the arms
        // rather than not at all (`OwnBody::build_buried_into`).
        own_body.build_buried_into(render_origin, light, &mut dynamic.own_hands.arms.0, &mut dynamic.own_hands.arms.1);
        own_body.build_held_into(
            render_origin,
            face_layers,
            light,
            Some(&graphics.textures),
            &mut dynamic.own_hands.held.0,
            &mut dynamic.own_hands.held.1,
            &mut dynamic.own_hands.items.0,
            &mut dynamic.own_hands.items.1,
        );
        if hand_shown && screen_hands {
            own_body.build_hands_into(
                render_origin,
                light,
                camera.view_to_world_about(render_origin),
                camera.fov_y_radians,
                hand.body_motion(shown_in_hand),
                shown_in_hand,
                face_layers,
                Some(&graphics.textures),
                &mut dynamic.own_hands,
            );
        }
    }
    graphics.write_dynamic_mesh(&mut dynamic.actor_mesh, &dynamic.actor_vertices, &dynamic.actor_indices);
    graphics.write_dynamic_mesh(&mut dynamic.arms_mesh, &dynamic.own_hands.arms.0, &dynamic.own_hands.arms.1);
    graphics.write_dynamic_mesh(&mut dynamic.own_held_mesh, &dynamic.own_hands.held.0, &dynamic.own_hands.held.1);
    graphics.write_dynamic_mesh(&mut dynamic.own_item_mesh, &dynamic.own_hands.items.0, &dynamic.own_hands.items.1);
    graphics.write_dynamic_mesh(&mut dynamic.own_trunk_mesh, &dynamic.own_hands.trunk.0, &dynamic.own_hands.trunk.1);

    dynamic.break_vertices.clear();
    dynamic.break_indices.clear();
    if let Some(stage) = mining.break_stage() {
        // The lid as the frame is drawing it, so the cracks
        // go on the lid where it is. See `mining::model_faces`.
        let lid = mining.target().and_then(|cell| {
            chunks.open_lids().find(|&(at, _, _)| at == cell).map(|(_, _, swing)| swing)
        });
        mining.build_break_mesh_into(
            render_origin,
            graphics.textures.break_layer(stage),
            face_layers,
            lid,
            &mut dynamic.break_vertices,
            &mut dynamic.break_indices,
        );
    }
    graphics.write_dynamic_mesh(
        &mut dynamic.break_mesh,
        &dynamic.break_vertices,
        &dynamic.break_indices,
    );
    } // figures_rebuild_due

    // **The prints in the ground**: rebuilt the frame one arrives or melts,
    // the frame the origin moves, and otherwise a few times a second for the
    // slow fade of all of them -- five hundred quads is a few microseconds,
    // but at a thousand frames a second a few microseconds is a habit.
    let tracks_now = (entities.tracks.generation(), render_origin);
    let tracks_due = match dynamic.tracks_built {
        None => true,
        Some((generation, origin, at)) => (generation, origin) != tracks_now || at.elapsed() >= TRACK_FADE_STEP,
    };
    if rebuild_due && tracks_due {
        dynamic.tracks_built = Some((tracks_now.0, tracks_now.1, std::time::Instant::now()));
        let eye = (camera.position.x, camera.position.z);
        let drawn = entities.tracks.drawn(eye);
        engine::tracks::build_into(
            &drawn,
            render_origin,
            |x, y, z| chunks.block_at(x, y, z),
            light,
            face_layers,
            entities.tracks.wrap(),
            &mut dynamic.track_vertices,
            &mut dynamic.track_indices,
        );
        graphics.write_dynamic_mesh(&mut dynamic.track_mesh, &dynamic.track_vertices, &dynamic.track_indices);
    }

    // The fires' shadows walk the blocks round the player,
    // read again only when the eye has walked out of the
    // middle of the last lot or a chunk under it has a new
    // mesh. See `engine::lamp_shadow`.
    if let Some(min) = graphics.lamp_volume_wanted(camera.position) {
        // The plants as the player asked for their shadows,
        // so the walk and the map agree about a crown.
        let volume = engine::lamp_shadow::Volume::gather_for(min, graphics.plant_shadows(), |gx, gz, y0, out| {
            match chunks.column(gx, gz) {
                Some(column) => {
                    for (dy, slot) in out.iter_mut().enumerate() {
                        *slot = column.block(y0 + dy as i32);
                    }
                }
                None => out.fill(primitive_shared::types::BLOCK_AIR),
            }
        });
        graphics.set_lamp_volume(volume);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "После смерти тени обновляются будто в 3 кадра в секунду." The
    /// shadow picture was retaken for moving animals and never for a
    /// moving player, so with no animal about the player's own shadow
    /// moved only when the sun stepped.
    #[test]
    fn a_figure_that_moves_is_told_from_one_that_stands() {
        let figure = |x: f32| remote_players::ActorVertex { position: [x, 64.0, 0.0], ..bytemuck::Zeroable::zeroed() };
        let mut watch = FigureWatch::default();
        assert!(watch.moved(&[figure(1.0)]), "the first figure is news");
        assert!(!watch.moved(&[figure(1.0)]), "a figure standing still must not retake the picture");
        assert!(watch.moved(&[figure(1.1)]), "a figure that stepped must retake it");
        assert!(watch.moved::<remote_players::ActorVertex>(&[]), "a figure gone must take its shadow with it");
        assert!(!watch.moved::<remote_players::ActorVertex>(&[]));
    }
}

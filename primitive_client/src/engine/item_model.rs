//! Turning a sprite into a solid: the shape a dropped item has.
//!
//! ## Why anything but a cube
//!
//! Everything lying in the world used to be drawn as a small spinning
//! cube of its own texture. For a block that is honest -- a dropped
//! cobblestone *is* a cube. For anything else it is a lie the eye
//! catches immediately: a handful of fibre or a twig is not a box, and a
//! sprite with transparent corners wrapped onto one comes out with those
//! corners drawn as whatever was behind them, because the pass entities
//! are drawn in cannot discard.
//!
//! So an item gets the shape its picture already describes. The texture
//! is read as a stencil: every texel that is not transparent becomes a
//! slab one texel across and `THICKNESS` deep, and the whole thing is
//! one thin plate with a silhouette cut out of it. The point is that
//! the artist draws one 16x16 picture and gets a three-dimensional
//! object out of it -- no second asset, no modelling, and a new item
//! is a new PNG.
//!
//! ## Not one box per texel
//!
//! A 16x16 sprite has 256 texels; a box each is 1,536 quads for one
//! dropped twig, rebuilt every frame because items bob and spin.
//!
//! Two things bring that down to a few dozen. The flat faces -- front
//! and back -- are merged into the largest rectangles that fit inside
//! the silhouette, which for a drawn sprite is a handful. And the rim is
//! only generated where the silhouette actually has an edge: a texel in
//! the middle of a solid area has no side to show, and runs of edge
//! along the same line are merged into one quad.
//!
//! The result is built once, at load, and only transformed per frame.
//!
//! ## ...and the things that are not pictures any more
//!
//! A tool, a pot, a loaf and an ingot are built of boxes now
//! (`logic::item_parts`, `assets/models/items/*.bbmodel`): a haft a
//! long squared stick, an axe's head a block across it with a lashing
//! round, a jug a ring of walls. They come out of this same type -- a
//! list of quads in the picture's own frame -- so every pose that was
//! tuned on the plate (the grip in the hand, the lay of a spear, the
//! drawn bow, the foot on the ground) holds the model without knowing it
//! is one. What is new is that a quad may wear a picture of its own
//! (`Quad::layer`): the haft the post's grain, the head the metal's.
//!
//! **Rejected: thickening the picture.** For a day every picture was a
//! depth map -- a jug turned about its upright, a haft as deep as it was
//! wide, a blade left a plate -- built by stacking texel columns. It cost
//! nothing to author and it was wrong in the way that matters: a sprite
//! swollen along its normal is still a sprite, its sides the stretched
//! colour of its outline, and seen from the edge an axe was a brown slab
//! with an orange rim and no head across it. The owner's verdict was
//! "не нужно утолщение, нужны полноценные 3D-модели", and a solid built
//! of parts is the only thing that has a side worth looking at. Items
//! with no file are still the one-texel plate below, which is honest for
//! a leaf, a feather or a scrap of hide.

use glam::{Mat4, Vec3};
use image::RgbaImage;

use crate::engine::mesh::pack_light;

/// How thick a sprite is once it has been given a third dimension, as a
/// fraction of its width.
///
/// One texel: enough to read as an object rather than as a decal,
/// little enough to still read as flat. Thicker and a dropped twig
/// looks like a plank of itself; thinner and it disappears edge-on.
///
/// Public because the flame on a held torch is drawn at the *middle* of
/// this slab and then slid toward the eye far enough to clear the front
/// of it -- see `hand::drawn_in_front_of_the_plate`, which reads this
/// through the transform rather than writing a number of its own. A
/// second copy of it there would be a copy that could drift, and the
/// drift would show as the fire and the fibre z-fighting through a
/// swing.
pub const THICKNESS: f32 = 1.0 / 16.0;

/// **Blocks to one unit of a spear's own frame**: whatever scale lays its
/// model `throwing::SPEAR_LENGTH` long, butt to point
/// (`ItemModel::diagonal_length`).
///
/// The one size of a spear, read by every place one is drawn -- the eye's
/// fist and a figure's (`player_model::eye_held_transform`), the corner view
/// model (`hand::SPEAR_BUTT`), the ground, the air and a trunk
/// (`entities::append_spear`). Everything else in the hand is sized by its
/// picture's texels (`EYE_ITEM_SCALE`), which is right for a knife beside an
/// axe and made a spear about one block long. Asked of the model rather than
/// written as a number, so that a head made longer in Blockbench shortens
/// the haft's texels and not the spear.
pub fn spear_scale(model: &ItemModel) -> f32 {
    primitive_shared::throwing::SPEAR_LENGTH / model.diagonal_length().max(1.0 / 16.0)
}

/// A texel counts as part of the shape at or above this alpha. The same
/// cutoff the shader uses, so what is modelled and what is drawn agree.
const ALPHA_CUTOFF: u8 = 128;

/// One vertex of an item model.
///
/// Its own format rather than the terrain's, because the terrain vertex
/// packs its texture coordinates into two bits -- block faces are mapped
/// corner to corner, so they only ever need zero and one. A sprite quad
/// covers some arbitrary rectangle of its texture and needs the real
/// numbers.
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ItemVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    /// Texture layer in the top half, the light word in the bottom --
    /// the same light word the terrain uses, so `shade` in the shader
    /// needs no second version.
    pub packed: u32,
}

impl ItemVertex {
    pub const ATTRS: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![
        0 => Float32x3,
        1 => Float32x2,
        2 => Uint32,
    ];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<ItemVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRS,
        }
    }
}

/// **A bow taken apart, so its string can be drawn back.**
///
/// A bow's picture is a stave and a string drawn together, the string the
/// straight diagonal from nock to nock. Given thickness whole, the string
/// is a plate of the stave: a bow brought up to the eye and drawn showed
/// the string still straight in the picture while the stave slid towards
/// the eye, and nothing on it said how far it was drawn. So the picture is
/// read twice: the stave alone (the string's texels left out of the
/// stencil), and one texel of the string, a box to be stretched from each
/// nock to wherever the fingers have it. The colours are the picture's own
/// -- the string box samples a string texel -- so nothing new is drawn and
/// no layer is spent.
///
/// **The string is found by colour, along the diagonal.** The two texels
/// in the middle of the diagonal are string on any bow drawn the way these
/// are (corner to corner, belly up and left); every texel of the diagonal
/// wearing one of their colours is string, and the first one beyond either
/// end that does not is the nock. Read by position alone, the composite
/// bow's horn tips -- which sit on the diagonal too -- would have been cut
/// off the stave.
#[derive(Debug, Clone, Default)]
pub struct BowParts {
    /// The stave, without the string.
    pub stave: ItemModel,
    /// One texel of the string, centred on [`BowParts::string_texel`].
    pub string: ItemModel,
    /// The middle of that texel, in the sprite's own space, and how wide a
    /// texel is there.
    pub string_texel: [f32; 2],
    pub texel: f32,
    /// Where the string is tied, upper (top right) and lower, in the
    /// sprite's own space.
    pub nocks: [[f32; 2]; 2],
    /// How far the back of the stave stands off the string, in sprite
    /// units, across the picture towards its upper left: where an arrow's
    /// point is at a full draw.
    pub belly: f32,
}

/// Which way, in a bow's picture, its string runs (bottom left to top
/// right) and which way its belly is from the string (to the upper left).
pub const BOW_STRING_AXIS: [f32; 2] = [std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2];
pub const BOW_BELLY_AXIS: [f32; 2] = [-std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2];

impl BowParts {
    /// The parts of a bow's picture, or `None` for a picture that has no
    /// string on its diagonal to take out.
    pub fn from_image(image: &RgbaImage) -> Option<BowParts> {
        let n = image.width() as usize;
        if n < 4 || image.height() as usize != n {
            return None;
        }
        let solid = |x: usize, y: usize| image.get_pixel(x as u32, y as u32).0[3] >= ALPHA_CUTOFF;
        let colour = |x: usize, y: usize| {
            let p = image.get_pixel(x as u32, y as u32).0;
            [p[0], p[1], p[2]]
        };
        // The diagonal, bottom left (x = 0) to top right: (x, n - 1 - x).
        let on = |x: usize| (x, n - 1 - x);
        let middle = [on(n / 2 - 1), on(n / 2)];
        if !middle.iter().all(|&(x, y)| solid(x, y)) {
            return None;
        }
        let strung: Vec<[u8; 3]> = middle.iter().map(|&(x, y)| colour(x, y)).collect();
        let is_string = |x: usize| {
            let (x, y) = on(x);
            solid(x, y) && strung.contains(&colour(x, y))
        };
        // Out from the middle both ways while the texels are string.
        let mut low = n / 2 - 1;
        while low > 0 && is_string(low - 1) {
            low -= 1;
        }
        let mut high = n / 2;
        while high + 1 < n && is_string(high + 1) {
            high += 1;
        }
        let centre = |x: usize, y: usize| [(x as f32 + 0.5) / n as f32 - 0.5, 0.5 - (y as f32 + 0.5) / n as f32];
        // The nock is the texel past the string's end, if the stave goes on
        // there, else the string's own last texel.
        let solid_on = |x: usize| x < n && {
            let (x, y) = on(x);
            solid(x, y)
        };
        let nock = |end: usize, beyond: Option<usize>| {
            let (x, y) = on(beyond.filter(|&x| solid_on(x)).unwrap_or(end));
            centre(x, y)
        };
        let nocks = [nock(high, Some(high + 1)), nock(low, low.checked_sub(1))];

        // **The string is a band as wide as one of the picture's own pixels,
        // not one texel of the diagonal.** The atlas holds every picture at
        // its own size (`texture::resize_to`, nearest), so a sixteen-texel
        // bow arrives at thirty-two with each pixel of its string a square of
        // four -- three diagonals, of which the cut took the middle one. The
        // other two stayed on the stave: a dotted line of the painted string
        // along the drawn bow, beside the string drawn back to the fingers --
        // "двойная тетива". A pixel of the picture is `n / 16` texels.
        let pixel = (n / 16).max(1);
        let mut stave = vec![false; n * n];
        let mut belly = 0.0f32;
        for y in 0..n {
            for x in 0..n {
                let off = (x + y) as isize - (n - 1) as isize;
                let cut = off.unsigned_abs() < pixel
                    && (low.saturating_sub(pixel)..=high + pixel).contains(&x)
                    && solid(x, y)
                    && strung.contains(&colour(x, y));
                if solid(x, y) && !cut {
                    stave[y * n + x] = true;
                    let c = centre(x, y);
                    belly = belly.max(c[0] * BOW_BELLY_AXIS[0] + c[1] * BOW_BELLY_AXIS[1]);
                }
            }
        }
        let mut one = vec![false; n * n];
        let (sx, sy) = on(n / 2 - 1);
        one[sy * n + sx] = true;
        Some(BowParts {
            stave: ItemModel::from_mask(&stave, n, n),
            string: ItemModel::from_mask(&one, n, n),
            string_texel: centre(sx, sy),
            texel: 1.0 / n as f32,
            nocks,
            belly,
        })
    }

    /// **The stave of a bow built of parts** (`logic::item_parts`), with the
    /// string tied where that model ties it (`PartsModel::string_ends`) and
    /// the belly measured off its boxes -- not off the picture the rest was
    /// cut from. The picture's nocks are the last string texels on its
    /// diagonal, and the model's limbs end past them and off the diagonal:
    /// a string drawn from the picture's nocks to the model's stave hung in
    /// the air a texel or two short of each tip ("тетива не касается лука").
    pub fn fit_model(&mut self, stave: ItemModel, nocks: Option<[[f32; 2]; 2]>) {
        if let Some(nocks) = nocks {
            self.nocks = nocks;
        }
        let along_belly = |c: &[f32; 3]| c[0] * BOW_BELLY_AXIS[0] + c[1] * BOW_BELLY_AXIS[1];
        let middle = self.string_middle();
        let from_string = along_belly(&[middle.x, middle.y, 0.0]);
        let belly = stave.quads.iter().flat_map(|q| q.corners.iter()).map(|c| along_belly(c) - from_string).fold(0.0f32, f32::max);
        if belly > 0.0 {
            self.belly = belly;
        }
        self.stave = stave;
    }

    /// The middle of the string at rest, in the sprite's own space.
    pub fn string_middle(&self) -> Vec3 {
        let [a, b] = self.nocks;
        Vec3::new((a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5, 0.0)
    }

    /// Where the string is held drawn back `pull` (sprite units) from rest.
    pub fn nock_point(&self, pull: f32) -> Vec3 {
        self.string_middle() - Vec3::new(BOW_BELLY_AXIS[0], BOW_BELLY_AXIS[1], 0.0) * pull
    }

    /// The bow drawn back `pull` sprite units, through `frame` (the
    /// sprite's own space to wherever it is drawn): the stave, the string
    /// in two lengths from the nocks to the fingers, and `arrow` -- its
    /// model, its layer, its length in sprite units and which face of the
    /// stave it lies against (+1 the picture's front, -1 its back) -- on
    /// the string, pointing past the stave.
    #[allow(clippy::too_many_arguments)]
    pub fn append_drawn(
        &self,
        frame: Mat4,
        pull: f32,
        layer: u32,
        arrow: Option<(&ItemModel, u32, f32, f32)>,
        sky: u8,
        block_light: u8,
        vertices: &mut Vec<ItemVertex>,
        indices: &mut Vec<u32>,
    ) {
        self.append_drawn_cord(frame, pull, layer, arrow, sky, block_light, 0.66, vertices, indices);
    }

    /// `append_drawn`, the string `cord` of a texel thick. Two thirds is a
    /// cord on a bow seen from a few blocks; the archer's own, a third of a
    /// block from the eye, wants less or it is a plank across the frame.
    #[allow(clippy::too_many_arguments)]
    pub fn append_drawn_cord(
        &self,
        frame: Mat4,
        pull: f32,
        layer: u32,
        arrow: Option<(&ItemModel, u32, f32, f32)>,
        sky: u8,
        block_light: u8,
        cord: f32,
        vertices: &mut Vec<ItemVertex>,
        indices: &mut Vec<u32>,
    ) {
        self.stave.append_transformed(vertices, indices, frame, layer, sky, block_light);
        let fingers = self.nock_point(pull);
        let q = Vec3::new(self.string_texel[0], self.string_texel[1], 0.0);
        for nock in self.nocks {
            let nock = Vec3::new(nock[0], nock[1], 0.0);
            let run = fingers - nock;
            let length = run.length();
            if length < 1e-4 {
                continue;
            }
            // One texel of string stretched over the run, two thirds of a
            // texel thick: a cord, not a second stave.
            let transform = frame
                * Mat4::from_translation((nock + fingers) * 0.5)
                * Mat4::from_rotation_z(run.y.atan2(run.x))
                * Mat4::from_scale(Vec3::new(length / self.texel, cord, cord))
                * Mat4::from_translation(-q);
            let first = vertices.len();
            self.string.append_transformed(vertices, indices, transform, layer, sky, block_light);
            // **Every corner of the cord reads the middle of its texel.**
            // Stretched ten times along and shrunk to two thirds across,
            // the cord's faces ask the sampler for a coarser level of the
            // picture, where the one string texel is averaged with the
            // empty ones beside it and falls under the alpha cut: the
            // string drew in dashes, gone entirely on somebody a few blocks
            // off -- "сломана тетива". One point of the picture has no
            // slope to pick a level by, so it is always the finest, and
            // always the string's own colour.
            let strung = &mut vertices[first..];
            let middle = strung.iter().take(4).fold([0.0f32; 2], |m, v| [m[0] + v.uv[0] * 0.25, m[1] + v.uv[1] * 0.25]);
            for vertex in strung {
                vertex.uv = middle;
            }
        }
        if let Some((model, arrow_layer, length, side)) = arrow {
            let (low, high) = model.drawn_box();
            let drawn = Vec3::new(high[0] - low[0], high[1] - low[1], 0.0);
            let drawn_length = drawn.length().max(1e-3);
            let towards = BOW_BELLY_AXIS[1].atan2(BOW_BELLY_AXIS[0]) - drawn.y.atan2(drawn.x);
            // **On the string at the nock, beside the stave at the grip.** The
            // nock is in the string, which is in the stave's own plane; past
            // the stave the shaft rests on the bow hand, a plate's thickness
            // to whichever face the caller's eye is. So the arrow leaves the
            // fingers exactly and leans out by that much over the draw.
            //
            // It was laid parallel to the stave and a plate and a half off it
            // all along its length, nock included: from the eye, a third of a
            // block off, the shaft stood a hand's width beside the string it
            // was meant to be on -- "стрела рисуется вне лука".
            let to_grip = (pull + self.belly).max(self.texel);
            let lean = side.signum() * THICKNESS.atan2(to_grip);
            let string_axis = Vec3::new(BOW_STRING_AXIS[0], BOW_STRING_AXIS[1], 0.0);
            let transform = frame
                * Mat4::from_translation(fingers)
                * Mat4::from_axis_angle(string_axis, lean)
                * Mat4::from_rotation_z(towards)
                * Mat4::from_scale(Vec3::splat(length / drawn_length))
                * Mat4::from_translation(-Vec3::new(low[0], low[1], 0.0));
            model.append_transformed(vertices, indices, transform, arrow_layer, sky, block_light);
        }
    }
}

/// One rectangle of the model, in the sprite's own space.
///
/// x and y run -0.5..0.5 across the sprite and z is ±`THICKNESS`/2.
///
/// **No face index.** Every quad used to carry one -- the terrain's
/// 0..5 -- and `append_transformed` wrote it into the light word for
/// the shader to turn into a normal. That is correct exactly once, at
/// the identity transform, and a dropped item spins: see the comment in
/// `append_transformed` for what a whole world of items lit by a
/// model-space normal looked like. The direction a rectangle points is
/// a fact about where its corners ended up, so it is worked out there
/// and nowhere else, and the winding below is the only thing that
/// decides it.
#[derive(Debug, Clone, Copy)]
pub struct Quad {
    pub corners: [[f32; 3]; 4],
    pub uv: [[f32; 2]; 4],
    /// The picture this quad wears, where it is not the item's own: a box of
    /// a parts model (`logic::item_parts`) wears its material's. `None` for
    /// every quad of a plate, which wears whatever layer it is drawn with.
    pub layer: Option<u32>,
}

/// A sprite with a thickness, or a model of parts in the sprite's frame.
/// Built once per texture at load.
#[derive(Debug, Clone, Default)]
pub struct ItemModel {
    pub quads: Vec<Quad>,
    /// Where the hand closes on it, in the sprite's own space -- the `grip`
    /// locator of its file. `None` for a plate, which is gripped by its
    /// drawing's diagonal (`player_model::held_sprite_transform`).
    pub grip: Option<[f32; 3]>,
    /// **Stands on its foot when it comes to rest**, rather than falling on
    /// its back as a plate does: a pot, a bowl, a loaf, an ingot -- a parts
    /// model whose boxes are in the group `upright` (`item_parts`). A jug
    /// laid on its back on the grass was a jug spilt.
    pub stands: bool,
}

impl ItemModel {
    /// How much of the picture the shape actually fills, as a fraction
    /// of the sprite's own width and height.
    ///
    /// **The frame is not the object.** A model's coordinates run
    /// -0.5..0.5 across the whole PNG, so scaling a model scales the
    /// *frame* -- and how much of that frame the drawing occupies is a
    /// decision the artist made about margins, not about how big the
    /// thing is. Native copper is a ten-by-seven lump in a sixteen
    /// square; a flint nodule is twelve by eleven; a handful of fibre
    /// fills the width. Held at one scale they come out three different
    /// sizes, and the largest of them was a slab across the corner of
    /// the screen.
    ///
    /// So anything that wants a *thing* of a given size divides by this.
    /// See `logic::hand::held_scale`, which is the caller that named it.
    ///
    /// `[0.0, 0.0]` for a model with no quads, which the texture loader
    /// refuses to keep -- a picture with no opaque texels is drawn as a
    /// cube instead.
    pub fn silhouette(&self) -> [f32; 2] {
        let (min, max) = self.drawn_box();
        [max[0] - min[0], max[1] - min[1]]
    }

    /// The lowest drawn texel, in the sprite's own space.
    ///
    /// Negative, and how negative is again the artist's margin rather
    /// than anything about the object: ash is drawn to the bottom edge
    /// of its tile and a pick head floats in the middle of its own. Any
    /// caller that has to make a thing *stand* on something has to know
    /// this, because standing the frame on the ground buries the one and
    /// hangs the other in mid-air. See `logic::entities`, which is
    /// where both were photographed.
    pub fn foot(&self) -> f32 {
        self.drawn_box().0[1]
    }

    /// The rectangle the drawing occupies inside the frame: minimum and
    /// maximum in x and y.
    ///
    /// Public because a spear is laid along it. `logic::hand` poses a
    /// held spear by two points in the frame and needs the drawing's
    /// own middle and its own length to do it -- `silhouette` gives the
    /// second and threw away the first, and a pose built on the
    /// *picture's* middle slides down its own axis by whatever margin
    /// the artist left in the corner.
    pub fn drawn_box(&self) -> ([f32; 2], [f32; 2]) {
        if self.quads.is_empty() {
            return ([0.0, 0.0], [0.0, 0.0]);
        }
        let mut min = [f32::MAX; 2];
        let mut max = [f32::MIN; 2];
        for quad in &self.quads {
            for corner in &quad.corners {
                for axis in 0..2 {
                    min[axis] = min[axis].min(corner[axis]);
                    max[axis] = max[axis].max(corner[axis]);
                }
            }
        }
        (min, max)
    }

    /// **How long the drawing is along its diagonal**, butt to point, in the
    /// sprite's own units: every corner measured along the line from the
    /// bottom left to the top right, the way every haft in the pack is drawn.
    ///
    /// Not the diagonal of `drawn_box`: a spear's head stands across its
    /// haft, and the box round a head as wide as two texels is a box a texel
    /// longer corner to corner than the spear is. Measured along the line,
    /// the width across it does not count.
    pub fn diagonal_length(&self) -> f32 {
        let along = |c: &[f32; 3]| (c[0] + c[1]) * std::f32::consts::FRAC_1_SQRT_2;
        let mut low = f32::MAX;
        let mut high = f32::MIN;
        for corner in self.quads.iter().flat_map(|q| q.corners.iter()) {
            low = low.min(along(corner));
            high = high.max(along(corner));
        }
        if high > low {
            high - low
        } else {
            0.0
        }
    }

    /// How far along its diagonal the drawing's top right end -- a spear's
    /// point -- is from the middle of the frame, in the sprite's own units.
    pub fn diagonal_tip(&self) -> f32 {
        self.quads
            .iter()
            .flat_map(|q| q.corners.iter())
            .map(|c| (c[0] + c[1]) * std::f32::consts::FRAC_1_SQRT_2)
            .fold(0.0, f32::max)
    }

    /// How many triangles one of these costs to draw.
    #[cfg(test)]
    pub fn triangles(&self) -> usize {
        self.quads.len() * 2
    }

    /// Reads a texture's alpha as a silhouette and gives it depth.
    pub fn from_image(image: &RgbaImage) -> Self {
        let width = image.width() as usize;
        let height = image.height() as usize;
        let solid: Vec<bool> = image
            .pixels()
            .map(|pixel| pixel.0[3] >= ALPHA_CUTOFF)
            .collect();
        Self::from_mask(&solid, width, height)
    }

    /// The same, from a bare mask. Split out because the interesting
    /// half has nothing to do with images and everything to do with
    /// rectangles, and that half is what wants testing.
    pub fn from_mask(solid: &[bool], width: usize, height: usize) -> Self {
        let mut quads = Vec::new();
        if width == 0 || height == 0 {
            return Self { quads, grip: None, stands: false };
        }
        let at = |x: usize, y: usize| solid[y * width + x];

        // ---- the two flat faces ----
        //
        // Greedy rectangles: take the first cell not yet covered, run
        // right while the row is still solid and uncovered, then down
        // while whole rows of that width are. The standard voxel greedy
        // sweep, in two dimensions.
        let mut covered = vec![false; solid.len()];
        for y0 in 0..height {
            for x0 in 0..width {
                if !at(x0, y0) || covered[y0 * width + x0] {
                    continue;
                }
                let mut x1 = x0;
                while x1 + 1 < width && at(x1 + 1, y0) && !covered[y0 * width + x1 + 1] {
                    x1 += 1;
                }
                let mut y1 = y0;
                'rows: while y1 + 1 < height {
                    for x in x0..=x1 {
                        if !at(x, y1 + 1) || covered[(y1 + 1) * width + x] {
                            break 'rows;
                        }
                    }
                    y1 += 1;
                }
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        covered[y * width + x] = true;
                    }
                }
                let rect = Rect { x0, y0, x1, y1 };
                quads.push(flat_face(rect, width, height, true));
                quads.push(flat_face(rect, width, height, false));
            }
        }

        // ---- the rim ----
        //
        // A side is needed exactly where a solid texel meets something
        // that is not one, edge of the picture included. Runs along the
        // same line become one quad, which is most of what keeps a
        // drawn sprite (all long smooth strokes) cheap.
        for (side, along_y) in [(Side::Left, true), (Side::Right, true), (Side::Top, false), (Side::Bottom, false)] {
            let (outer, inner) = if along_y { (width, height) } else { (height, width) };
            for a in 0..outer {
                let mut run: Option<usize> = None;
                for b in 0..=inner {
                    let exposed = b < inner && {
                        let (x, y) = if along_y { (a, b) } else { (b, a) };
                        at(x, y) && !neighbour_solid(&at, x, y, width, height, side)
                    };
                    match (exposed, run) {
                        (true, None) => run = Some(b),
                        (false, Some(start)) => {
                            let rect = if along_y {
                                Rect { x0: a, y0: start, x1: a, y1: b - 1 }
                            } else {
                                Rect { x0: start, y0: a, x1: b - 1, y1: a }
                            };
                            quads.push(rim_face(rect, width, height, side));
                            run = None;
                        }
                        _ => {}
                    }
                }
            }
        }

        Self { quads, grip: None, stands: false }
    }

    /// How far the model reaches behind the picture's plane, in the sprite's
    /// own units: what a thing laid on its back has under its middle.
    ///
    /// A plate has a thirty-second of a frame there and lay "on" the floor at
    /// its plane to within a hair. A loaf of boxes five texels deep laid the
    /// same way is half a loaf under the grass, so lying is lifted by this
    /// (`entities::lying_lift`). Laid flat, the picture's back is what faces
    /// down (`append_tipped` turns its front to the sky).
    pub fn back(&self) -> f32 {
        self.quads
            .iter()
            .flat_map(|quad| quad.corners.iter())
            .fold(0.0f32, |deepest, corner| deepest.max(-corner[2]))
    }

    /// Appends the model to a vertex list, moved, spun about the
    /// vertical axis and lit.
    ///
    /// The spin is what makes a flat plate readable: seen exactly
    /// edge-on it is a line, and an item that vanishes once a second
    /// would be worse than a cube.
    #[allow(clippy::too_many_arguments)]
    #[cfg_attr(not(test), allow(dead_code))] // `append_tipped` at rest is this
    pub fn append(
        &self,
        vertices: &mut Vec<ItemVertex>,
        indices: &mut Vec<u32>,
        centre: [f32; 3],
        scale: f32,
        yaw: f32,
        layer: u32,
        sky: u8,
        block_light: u8,
    ) {
        // The world's convention is the one that was here first: a
        // positive yaw turns the model the way `x cos - z sin` turns it,
        // which is a rotation about -Y in glam's reckoning. Spelt out
        // rather than left to be rediscovered, because getting it
        // backwards makes every dropped item spin the wrong way round
        // and nothing else at all.
        let transform = Mat4::from_translation(Vec3::from_array(centre))
            * Mat4::from_rotation_y(-yaw)
            * Mat4::from_scale(Vec3::splat(scale));
        self.append_transformed(vertices, indices, transform, layer, sky, block_light);
    }

    /// Part way between standing and lying, so a dropped thing falls
    /// over rather than switching.
    ///
    /// `tip` is 0 for upright and 1 for flat; everything between is a
    /// quarter turn scaled, which is what the eye reads as the object
    /// toppling. See `entities::tipped_over` for why it is not a
    /// boolean any more.
    #[allow(clippy::too_many_arguments)]
    pub fn append_tipped(
        &self,
        vertices: &mut Vec<ItemVertex>,
        indices: &mut Vec<u32>,
        centre: [f32; 3],
        scale: f32,
        yaw: f32,
        tip: f32,
        layer: u32,
        sky: u8,
        block_light: u8,
    ) {
        let transform = Mat4::from_translation(Vec3::from_array(centre))
            * Mat4::from_rotation_y(-yaw)
            * Mat4::from_rotation_x(-std::f32::consts::FRAC_PI_2 * tip.clamp(0.0, 1.0))
            * Mat4::from_scale(Vec3::splat(scale));
        self.append_transformed(vertices, indices, transform, layer, sky, block_light);
    }

    /// The same, under any transform at all.
    ///
    /// Split out for the view model. A tool held in the hand is pitched,
    /// rolled, pushed forward and swung, and none of that is expressible
    /// as "a scale and a yaw" -- while everything else about the two
    /// cases is identical: the same quads, the same texture, the same
    /// winding. A second copy of this loop next to the hand would be a
    /// second place for the next winding bug to be fixed in.
    pub fn append_transformed(
        &self,
        vertices: &mut Vec<ItemVertex>,
        indices: &mut Vec<u32>,
        transform: Mat4,
        layer: u32,
        sky: u8,
        block_light: u8,
    ) {
        for quad in &self.quads {
            let base = vertices.len() as u32;
            let corners = quad.corners.map(|corner| {
                transform.transform_point3(Vec3::from_array(corner))
            });
            // **The direction the rectangle points after the transform,
            // not the one it was cut with.** The shader turns whatever
            // goes in the light word into a normal and a lambert term,
            // and every quad used to carry the face it had in the
            // sprite's own space -- so the shading was welded to the
            // model. A dropped item spins, and every dropped item in the
            // world was therefore lit by *which side of the plate you
            // happened to be looking at* rather than by where it
            // pointed: the front plate a fixed 0.55 of the sun and the
            // back a fixed 0.35, for ever, however the thing turned. Two
            // identical nodules a pace apart came out different
            // brightnesses for no reason a player could see, and the one
            // facing the sun was as often as not the dark one. The same
            // fault as an animal whose shading does not change as it
            // turns, and it survived for the same reason: nothing
            // disappears, because this pass does not cull.
            //
            // Taken from the emitted geometry rather than by rotating an
            // index, for the reason the rack's winding bug taught:
            // arithmetic checked against its own arithmetic proves
            // nothing, and the corners are what the rasteriser reads.
            let face = nearest_face((corners[1] - corners[0]).cross(corners[2] - corners[1]));
            // Ambient occlusion 3 -- unoccluded. An item lying in the
            // world is surrounded by air by definition.
            let light = pack_light(sky, block_light, 3, face);
            for (position, uv) in corners.iter().zip(quad.uv.iter()) {
                vertices.push(ItemVertex {
                    position: position.to_array(),
                    uv: *uv,
                    packed: (quad.layer.unwrap_or(layer) << 16) | light,
                });
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
}

/// The face index whose normal is closest to `normal`.
///
/// Six directions is a coarse basis for a rotated quad, but it is the
/// one the light word can hold -- see `mesh::pack_light` -- and the
/// error it costs is a few percent of a lambert term on an object with
/// no shadow to compare against. Widening the vertex to carry a real
/// normal would cost twelve bytes per vertex to fix something nobody
/// can see.
///
/// Face order is the mesher's: 0 +Y, 1 -Y, 2 +X, 3 -X, 4 +Z, 5 -Z.
///
/// Lives here rather than in `logic::hand`, where it was written, so
/// that the two places a sprite model is turned into vertices snap to
/// the axes by the same rule. Two copies of this is how the last
/// face-normal bug in this file survived.
pub fn nearest_face(normal: Vec3) -> u8 {
    let [x, y, z] = normal.to_array();
    if y.abs() >= x.abs() && y.abs() >= z.abs() {
        if y >= 0.0 {
            0
        } else {
            1
        }
    } else if x.abs() >= z.abs() {
        if x >= 0.0 {
            2
        } else {
            3
        }
    } else if z >= 0.0 {
        4
    } else {
        5
    }
}

/// A run of texels, inclusive at both ends.
#[derive(Debug, Clone, Copy)]
struct Rect {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// Is the texel on the far side of this edge part of the shape?
///
/// Off the picture counts as empty, which is what puts a rim around a
/// sprite that runs to the edge of its tile.
fn neighbour_solid(
    at: &impl Fn(usize, usize) -> bool,
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    side: Side,
) -> bool {
    match side {
        Side::Left => x > 0 && at(x - 1, y),
        Side::Right => x + 1 < width && at(x + 1, y),
        Side::Top => y > 0 && at(x, y - 1),
        Side::Bottom => y + 1 < height && at(x, y + 1),
    }
}

/// Texel coordinates to the sprite's own space.
///
/// Image rows run downwards and the model's y runs up, so the vertical
/// axis is flipped here and nowhere else.
fn to_local(x: f32, y: f32, width: usize, height: usize) -> (f32, f32) {
    (x / width as f32 - 0.5, 0.5 - y / height as f32)
}

fn flat_face(rect: Rect, width: usize, height: usize, front: bool) -> Quad {
    let (u0, v0) = (
        rect.x0 as f32 / width as f32,
        rect.y0 as f32 / height as f32,
    );
    let (u1, v1) = (
        (rect.x1 + 1) as f32 / width as f32,
        (rect.y1 + 1) as f32 / height as f32,
    );
    let (x0, y0) = to_local(rect.x0 as f32, rect.y0 as f32, width, height);
    let (x1, y1) = to_local((rect.x1 + 1) as f32, (rect.y1 + 1) as f32, width, height);
    let z = if front { THICKNESS * 0.5 } else { -THICKNESS * 0.5 };

    // Wound so the visible side faces outwards on both plates: the
    // front one anticlockwise seen from +Z, the back one from -Z. The
    // winding is now the only statement either of them makes about
    // which way it points, so getting it backwards is a plate lit as
    // its own reverse.
    if front {
        Quad {
            corners: [[x0, y1, z], [x1, y1, z], [x1, y0, z], [x0, y0, z]],
            uv: [[u0, v1], [u1, v1], [u1, v0], [u0, v0]],
            layer: None,
        }
    } else {
        Quad {
            corners: [[x1, y1, z], [x0, y1, z], [x0, y0, z], [x1, y0, z]],
            uv: [[u1, v1], [u0, v1], [u0, v0], [u1, v0]],
            layer: None,
        }
    }
}

/// One strip of the rim, standing between the front and back plates.
fn rim_face(rect: Rect, width: usize, height: usize, side: Side) -> Quad {
    let (u0, v0) = (
        rect.x0 as f32 / width as f32,
        rect.y0 as f32 / height as f32,
    );
    let (u1, v1) = (
        (rect.x1 + 1) as f32 / width as f32,
        (rect.y1 + 1) as f32 / height as f32,
    );
    let (x0, y0) = to_local(rect.x0 as f32, rect.y0 as f32, width, height);
    let (x1, y1) = to_local((rect.x1 + 1) as f32, (rect.y1 + 1) as f32, width, height);
    let (front, back) = (THICKNESS * 0.5, -THICKNESS * 0.5);

    // The texture on a rim strip is the one texel it stands on, stretched
    // across the thickness. There is nothing else it could be: the
    // artist drew a picture, not a solid, and the edge of a stroke is
    // the colour of that stroke.
    //
    // **Each strip is wound to point out of the edge it stands on**:
    // left at -X, right at +X, top at +Y, bottom at -Y. The top and
    // bottom pair once read the other way round -- listed from back to
    // front, which puts the geometric normal at -Y on the strip that
    // stands on the top edge -- and every dropped sprite was lit with
    // its top edge facing the ground and its bottom edge facing the
    // sky. Nothing vanished, because the item pipeline does not cull,
    // so the mistake could only ever be seen as shading, which is
    // exactly the kind that survives. `turning_an_item_a_quarter_turn_    // changes_which_way_its_faces_point` pins all four by emission
    // order.
    match side {
        Side::Left => Quad {
            corners: [[x0, y1, back], [x0, y1, front], [x0, y0, front], [x0, y0, back]],
            uv: [[u0, v1], [u1, v1], [u1, v0], [u0, v0]],
            layer: None,
        },
        Side::Right => Quad {
            corners: [[x1, y1, front], [x1, y1, back], [x1, y0, back], [x1, y0, front]],
            uv: [[u0, v1], [u1, v1], [u1, v0], [u0, v0]],
            layer: None,
        },
        Side::Top => Quad {
            corners: [[x0, y0, front], [x1, y0, front], [x1, y0, back], [x0, y0, back]],
            uv: [[u0, v1], [u1, v1], [u1, v0], [u0, v0]],
            layer: None,
        },
        Side::Bottom => Quad {
            corners: [[x0, y1, back], [x1, y1, back], [x1, y1, front], [x0, y1, front]],
            uv: [[u0, v1], [u1, v1], [u1, v0], [u0, v0]],
            layer: None,
        },
    }
}

#[cfg(test)]
#[path = "item_model_tests.rs"]
mod tests;

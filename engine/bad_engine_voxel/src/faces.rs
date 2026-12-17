//! Cube face topology, tiling and ambient occlusion, independent of materials.

/// Which way each of the six faces of `faces()` looks: the axis and the
/// sign of its outward normal, in the same order. A face is a back face
/// from any eye on the other side of its plane along that axis, which is
/// all the renderer needs to leave a whole group of them out -- see
/// `renderer::solid_ranges_facing`. Kept as a table rather than read
/// out of `faces()` because it is consulted for every chunk of every
/// frame, and a test holds the two together.
pub const FACE_OUTWARD: [(usize, i32); 6] = [(1, 1), (1, -1), (0, 1), (0, -1), (2, 1), (2, -1)];

pub struct Face {
    pub corners: [[f32; 3]; 4],
    /// Offset to the cell this face looks into.
    pub neighbor: [i32; 3],
    /// Index of the axis the normal runs along (0 = x, 1 = y, 2 = z).
    pub normal_axis: usize,
}

/// Texture coordinates for one corner of one face.
///
/// **This used to be a single shared `FACE_UVS` array applied to every
/// face.** Because each face lists its corners in its own winding order,
/// the same four UVs landed on different corners per face -- so side
/// textures came out rotated 90 degrees and some were mirrored. With a
/// uniform stone texture nobody notices; with a grass side texture the
/// green strip ends up running vertically.
///
/// The rule: `v = 0` is the top of the image, so on any vertical face
/// `v` must follow `1 - y`. `u` must increase to the right *as seen from
/// outside the block*, which is a different world axis for each face:
///
/// | face | outside observer looks along | their right | u    | v     |
/// |------|------------------------------|-------------|------|-------|
/// | +Y   | -Y (down)                    | +X          | x    | z     |
/// | -Y   | +Y (up)                      | +X          | x    | 1 - z |
/// | +X   | -X                           | -Z          | 1 - z| 1 - y |
/// | -X   | +X                           | +Z          | z    | 1 - y |
/// | +Z   | -Z                           | +X          | x    | 1 - y |
/// | -Z   | +Z                           | -X          | 1 - x| 1 - y |
#[inline]
pub fn face_uv(face_index: usize, corner: [f32; 3]) -> [f32; 2] {
    let [x, y, z] = corner;
    match face_index {
        0 => [x, z],             // +Y top
        1 => [x, 1.0 - z],       // -Y bottom
        2 => [1.0 - z, 1.0 - y], // +X east
        3 => [z, 1.0 - y],       // -X west
        4 => [x, 1.0 - y],       // +Z south
        _ => [1.0 - x, 1.0 - y], // -Z north
    }
}

/// Which axis of the cube each half of `face_uv`'s answer reads, and
/// whether it reads it backwards.
///
/// `face_uv` is written as six literal expressions because that is the
/// clearest way to say what a block face's texture does. A *merged*
/// rectangle needs the same six answers scaled -- tile `w` times along
/// one axis and `h` along the other -- and scaling a literal is not
/// something a literal supports. This is the same table said in a form
/// arithmetic can use, and `face_uv_agrees_with_its_own_axis_table`
/// holds the two to each other.
pub const UV_SOURCE: [[(usize, bool); 2]; 6] = [
    [(0, false), (2, false)], // 0 +Y: [x, z]
    [(0, false), (2, true)],  // 1 -Y: [x, 1 - z]
    [(2, true), (1, true)],   // 2 +X: [1 - z, 1 - y]
    [(2, false), (1, true)],  // 3 -X: [z, 1 - y]
    [(0, false), (1, true)],  // 4 +Z: [x, 1 - y]
    [(0, true), (1, true)],   // 5 -Z: [1 - x, 1 - y]
];

/// `face_uv` for a quad that spans more than one cell.
///
/// `extent` is how many cells the quad covers along each axis; the one
/// along the face normal is never read, because a face's texture never
/// depends on the direction it faces. With every extent at one this
/// returns exactly what `face_uv` returns, which is the property the
/// tests pin.
#[inline]
pub fn spanning_uv(face_index: usize, corner: [f32; 3], extent: [f32; 3]) -> [f32; 2] {
    UV_SOURCE[face_index].map(|(axis, flipped)| {
        let along = if flipped { 1.0 - corner[axis] } else { corner[axis] };
        along * extent[axis]
    })
}

/// Turns a face's texture a quarter turn at a time.
///
/// **Why this is free.** A block face is mapped corner to corner, so the
/// four texture coordinates on it are the four corners of the unit
/// square -- and a quarter turn maps that set of four to itself. The
/// rotated coordinate is therefore still nothing but zeroes and ones,
/// which is exactly what the two bits in the vertex can hold. Nothing
/// grows, no second texture is needed, and the mesher was already
/// writing the corners out one at a time: *which* corner gets which
/// coordinate is a choice rather than a computation.
///
/// **Why bother.** A 16x16 texture stamped across a hillside is a grid,
/// and the eye picks a grid out from much further away than it picks out
/// any single texture -- so a cliff face reads as wallpaper long before
/// you can see what the wallpaper is of. Turning each face by a hash of
/// where it is breaks the repeat without touching the art.
///
/// Only for faces whose texture has no up: see `types::texture_turns`,
/// which is where that decision lives, because it is a property of the
/// block rather than of the mesher.
#[inline]
pub fn turned_uv(uv: [f32; 2], turn: u32) -> [f32; 2] {
    let [u, v] = uv;
    match turn & 3 {
        1 => [v, 1.0 - u],
        2 => [1.0 - u, 1.0 - v],
        3 => [1.0 - v, u],
        _ => uv,
    }
}

/// Face order must match `FACE_NORMALS` in shader.wgsl.
#[inline]
pub fn faces() -> [Face; 6] {
    [
        // 0: +Y top
        Face {
            corners: [
                [0.0, 1.0, 0.0],
                [0.0, 1.0, 1.0],
                [1.0, 1.0, 1.0],
                [1.0, 1.0, 0.0],
            ],
            neighbor: [0, 1, 0],
            normal_axis: 1,
        },
        // 1: -Y bottom
        Face {
            corners: [
                [0.0, 0.0, 1.0],
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 0.0, 1.0],
            ],
            neighbor: [0, -1, 0],
            normal_axis: 1,
        },
        // 2: +X east
        Face {
            corners: [
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [1.0, 1.0, 1.0],
                [1.0, 0.0, 1.0],
            ],
            neighbor: [1, 0, 0],
            normal_axis: 0,
        },
        // 3: -X west
        Face {
            corners: [
                [0.0, 0.0, 1.0],
                [0.0, 1.0, 1.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0],
            ],
            neighbor: [-1, 0, 0],
            normal_axis: 0,
        },
        // 4: +Z south
        Face {
            corners: [
                [1.0, 0.0, 1.0],
                [1.0, 1.0, 1.0],
                [0.0, 1.0, 1.0],
                [0.0, 0.0, 1.0],
            ],
            neighbor: [0, 0, 1],
            normal_axis: 2,
        },
        // 5: -Z north
        Face {
            corners: [
                [0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [1.0, 1.0, 0.0],
                [1.0, 0.0, 0.0],
            ],
            neighbor: [0, 0, -1],
            normal_axis: 2,
        },
    ]
}

/// Classic voxel ambient occlusion: 0 = fully occluded corner (darkest),
/// 3 = open (brightest).
#[inline]
pub fn vertex_ao(side1: bool, side2: bool, corner: bool) -> u8 {
    if side1 && side2 {
        // Both edges blocked: the corner cell can't be seen at all, so
        // there's no point sampling it.
        return 0;
    }
    3 - (side1 as u8 + side2 as u8 + corner as u8)
}

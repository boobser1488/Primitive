use super::*;

const GROUPS: [u32; 7] = [10, 20, 30, 40, 50, 60, 70];
const CHUNK: [f32; 3] = [32.0, 0.0, 48.0];
/// A chunk whose faces reach the whole height of the world -- which
/// is what the y test used to assume of every chunk, and what these
/// tests were written against.
const WHOLE_COLUMN: (f32, f32) = (0.0, primitive_shared::types::CHUNK_SIZE_Y as f32);

/// The flags a format reports when it can be drawn at these counts
/// and, for a colour format, resolved.
fn multisampled(counts: &[u32], resolve: bool) -> wgpu::TextureFormatFeatureFlags {
    use wgpu::TextureFormatFeatureFlags as F;
    let mut flags = F::empty();
    for &count in counts {
        flags |= match count {
            2 => F::MULTISAMPLE_X2,
            4 => F::MULTISAMPLE_X4,
            8 => F::MULTISAMPLE_X8,
            16 => F::MULTISAMPLE_X16,
            _ => F::empty(),
        };
    }
    if resolve {
        flags |= F::MULTISAMPLE_RESOLVE;
    }
    flags
}

/// **The buffer ceiling only ever goes up.** A card that offers
/// gigabytes gets them, so the terrain arena can double past the
/// 256 MB portability floor that killed a session at render
/// distance 24; a card that offers less than the floor keeps the
/// floor, because asking for less would make every other limit in
/// the frame smaller than the code assumes.
#[test]
fn the_buffer_ceiling_is_raised_to_the_card_and_never_lowered() {
    const DEFAULT: u64 = 256 << 20;
    assert_eq!(buffer_ceiling(4 << 30, DEFAULT), 4 << 30);
    assert_eq!(buffer_ceiling(128 << 20, DEFAULT), DEFAULT);
    assert_eq!(buffer_ceiling(DEFAULT, DEFAULT), DEFAULT);
}

#[test]
fn an_unsupported_sample_count_falls_back_to_the_largest_the_adapter_has_and_one_is_always_allowed() {
    // A card with 2 and 4 on both formats: 8 is asked for, 4 is
    // what it gets; 4 and 2 are given as asked.
    let both = multisampled(&[2, 4], true);
    assert_eq!(choose_sample_count(8, both, both, true), 4);
    assert_eq!(choose_sample_count(4, both, both, true), 4);
    assert_eq!(choose_sample_count(2, both, both, true), 2);
    assert_eq!(choose_sample_count(1, both, both, true), 1);
    // No multisampling at all: one, whatever was asked, and no
    // panic -- one sample needs no flag.
    let none = wgpu::TextureFormatFeatureFlags::empty();
    assert_eq!(choose_sample_count(8, none, none, true), 1);
    assert_eq!(choose_sample_count(1, none, none, true), 1);
    // A count the colour format has and the depth format lacks is
    // no use: the pass needs both attachments at the same count.
    let colour = multisampled(&[2, 4, 8], true);
    let depth = multisampled(&[4], false);
    assert_eq!(choose_sample_count(8, colour, depth, true), 4);
    // ...and a colour format that cannot be *resolved* from cannot
    // be multisampled at all, however many counts it renders at.
    let unresolvable = multisampled(&[2, 4, 8], false);
    assert_eq!(choose_sample_count(8, unresolvable, colour, true), 1);
    // Never up: a request of 3 is not rounded to 4 here, since the
    // setting already normalised it and 4 was not asked for.
    assert_eq!(choose_sample_count(3, both, both, true), 2);
    // Never past eight, even where the adapter offers sixteen.
    let wide = multisampled(&[2, 4, 8, 16], true);
    assert_eq!(choose_sample_count(16, wide, wide, true), 8);
    // Without the adapter-specific feature the flags are not to be
    // believed: the device creates textures at one and four only,
    // so 8 becomes 4 and 2 becomes 1 -- the crash the 1050 Ti had
    // at `msaa = 2`.
    assert_eq!(choose_sample_count(8, wide, wide, false), 4);
    assert_eq!(choose_sample_count(2, wide, wide, false), 1);
    assert_eq!(choose_sample_count(4, wide, wide, false), 4);
}

#[test]
fn leaves_built_solid_leave_nothing_in_the_cut_out_pass_and_see_through_ones_lose_nothing() {
    // A chunk's indices: solid to 100, leaves to 160 (no planes among
    // them), sprites to 190.
    let ranges = (100, 160, 160, 190);
    // Built solid -- past the player's line, or at "solid everywhere"
    // -- its leaves went out with the terrain, and the cut-out pass
    // gets the sprites only, or nothing once they are out of reach.
    assert_eq!(cutout_range(ranges, true, true), 160..190);
    assert!(cutout_range(ranges, true, false).is_empty(), "far solid leaves still reached the cut-out pass");
    // Built see-through, the leaves are all cut out, sprites or not:
    // what "see-through everywhere" drew for every chunk before the
    // setting existed, nearer than the old hidden line.
    assert_eq!(cutout_range(ranges, false, true), 100..190);
    assert_eq!(cutout_range(ranges, false, false), 100..160);
    // A chunk with no leaves and no sprites draws nothing either way.
    assert!(cutout_range((100, 100, 100, 100), false, true).is_empty());
}

#[test]
fn a_solid_chunk_still_cuts_out_its_bare_crowns_planes_near_and_far() {
    // Solid to 100, the cubes of its crowns to 140, the bare crowns'
    // planes to 160, sprites to 190.
    let ranges = (100, 140, 160, 190);
    // The cubes went with the terrain; the planes come here, with the
    // sprites inside the detail distance and on their own past it -- a
    // plane of twigs drawn solid is a grey-brown board, and a far winter
    // wood of them was the thing this is for.
    assert_eq!(cutout_range(ranges, true, true), 140..190);
    assert_eq!(cutout_range(ranges, true, false), 140..160, "a far solid chunk's bare crowns left the cut-out pass");
    // See-through, the whole leaf range is cut out as before.
    assert_eq!(cutout_range(ranges, false, false), 100..160);
}


/// The groups a chunk east of the camera keeps: everything but the
/// east-looking faces, and the pieces either side of the gap.
#[test]
fn a_face_the_camera_is_behind_is_not_sent() {
    // West of the chunk: +X (group 2, 30..40) is a back face.
    let ranges = solid_ranges_facing([10.0, 20.0, 50.0], CHUNK, &GROUPS, WHOLE_COLUMN, None);
    assert_eq!(ranges.iter().collect::<Vec<_>>(), vec![(0, 30), (40, 70)]);
    // East of it: -X (group 3, 40..50) instead.
    let ranges = solid_ranges_facing([90.0, 20.0, 50.0], CHUNK, &GROUPS, WHOLE_COLUMN, None);
    assert_eq!(ranges.iter().collect::<Vec<_>>(), vec![(0, 40), (50, 70)]);
    // South-west: +X and +Z both go.
    let ranges = solid_ranges_facing([10.0, 20.0, 10.0], CHUNK, &GROUPS, WHOLE_COLUMN, None);
    assert_eq!(ranges.iter().collect::<Vec<_>>(), vec![(0, 30), (40, 50), (60, 70)]);
}

/// Standing inside the chunk's column, every group is one draw --
/// and the far leaves join on to the end of it.
#[test]
fn standing_inside_the_chunk_sends_everything_as_one_draw() {
    let inside = [40.0, 20.0, 55.0];
    let ranges = solid_ranges_facing(inside, CHUNK, &GROUPS, WHOLE_COLUMN, None);
    assert_eq!(ranges.iter().collect::<Vec<_>>(), vec![(0, 70)]);
    let ranges = solid_ranges_facing(inside, CHUNK, &GROUPS, WHOLE_COLUMN, Some(95));
    assert_eq!(ranges.iter().collect::<Vec<_>>(), vec![(0, 95)]);
    // Above the world's ceiling the floors are back faces too. Asked
    // of the ceiling itself rather than of seventy, which was "above
    // the world" only while the world was sixty-four tall.
    let above = primitive_shared::types::CHUNK_SIZE_Y as f32 + 6.0;
    let ranges = solid_ranges_facing([40.0, above, 55.0], CHUNK, &GROUPS, WHOLE_COLUMN, None);
    assert_eq!(ranges.iter().collect::<Vec<_>>(), vec![(0, 20), (30, 70)]);
}

/// **A player on the surface is sent no floors at all.**
///
/// The y test used to be made against the chunk's whole column --
/// nought to sixty-four -- so it could only fire from above the sky
/// or below the bedrock, and every downward-looking face in the
/// world went out on every frame to be dropped by the rasteriser
/// for its winding. Ordinary ground is about an eighth of the
/// terrain's indices by that measure. Tested against the faces'
/// own planes, the group goes.
#[test]
fn the_floors_of_a_hillside_below_the_eye_are_not_sent() {
    // A chunk of ordinary ground: tops from y = 38 up, and the
    // highest overhang or cave ceiling in it at y = 44.
    let ground = (38.0, 44.0);
    // Standing on top of it. Group 1 (20..30) is the floors.
    let ranges = solid_ranges_facing([40.0, 46.0, 55.0], CHUNK, &GROUPS, ground, None);
    assert_eq!(ranges.iter().collect::<Vec<_>>(), vec![(0, 20), (30, 70)]);
    // Down in the cave under it, both vertical groups are in front
    // of the eye and the whole chunk is one draw again.
    let ranges = solid_ranges_facing([40.0, 41.0, 55.0], CHUNK, &GROUPS, ground, None);
    assert_eq!(ranges.iter().collect::<Vec<_>>(), vec![(0, 70)]);
    // ...and from below everything in it, the tops go instead.
    let ranges = solid_ranges_facing([40.0, 30.0, 55.0], CHUNK, &GROUPS, ground, None);
    assert_eq!(ranges.iter().collect::<Vec<_>>(), vec![(0, 10), (20, 70)]);
}

/// A chunk with no faces of a direction at all is never asked to
/// draw them, whatever the empty extent works out to.
///
/// The trap this guards: an extent left at zero reads as "the
/// floors of this chunk are all at y = 0", which is a claim about
/// where they are rather than a statement that there are none --
/// and it would have sent every floor in the world to a player
/// standing at the bottom of a mine. See `MeshBuffers::clear`.
#[test]
fn a_chunk_with_no_floors_says_so_rather_than_putting_them_at_zero() {
    let empty = crate::engine::mesh::MeshBuffers::default();
    for eye_y in [-10.0, 0.0, 20.0, 64.0, 200.0] {
        let ranges = solid_ranges_facing(
            [40.0, eye_y, 55.0],
            CHUNK,
            &[10, 10, 10, 20, 30, 40, 50],
            (empty.up_faces_from, empty.down_faces_to),
            None,
        );
        // Groups 0 and 1 are empty here; nothing may claim them.
        assert!(
            ranges.iter().all(|(from, _)| from >= 10 || from == 0),
            "eye at {eye_y} was sent an empty vertical group"
        );
    }
}

/// What is left out is exactly what the rasteriser would have
/// culled: a group is skipped only when every face in it is a back
/// face from this eye, from every plane it could lie on.
#[test]
fn nothing_the_rasteriser_would_keep_is_left_out() {
    use primitive_shared::types::{CHUNK_SIZE_X, CHUNK_SIZE_Y, CHUNK_SIZE_Z};
    let size = [CHUNK_SIZE_X as f32, CHUNK_SIZE_Y as f32, CHUNK_SIZE_Z as f32];
    let mut state = 0x9E37_79B9u32;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (state % 2000) as f32 / 10.0 - 60.0
    };
    for _ in 0..2000 {
        let eye = [next(), next(), next()];
        let ranges = solid_ranges_facing(eye, CHUNK, &GROUPS, WHOLE_COLUMN, None);
        for (face, (axis, sign)) in crate::engine::mesh::FACE_OUTWARD.iter().enumerate() {
            let (from, to) = (GROUPS[face], GROUPS[face + 1]);
            let sent = ranges.iter().any(|(a, b)| a <= from && to <= b);
            // Front-facing from *some* plane of this chunk?
            let planes = [CHUNK[*axis], CHUNK[*axis] + size[*axis]];
            let front_somewhere =
                planes.iter().any(|plane| (*sign as f32) * (eye[*axis] - plane) > 0.0);
            assert_eq!(
                sent, front_somewhere,
                "eye {eye:?}, face {face}: sent {sent}, could be seen {front_somewhere}"
            );
        }
    }
}

/// Empty groups never break a draw in two.
#[test]
fn an_empty_group_between_two_drawn_ones_does_not_split_the_draw() {
    let groups = [0, 0, 15, 15, 15, 40, 40];
    let ranges = solid_ranges_facing([40.0, 20.0, 55.0], CHUNK, &groups, WHOLE_COLUMN, Some(40));
    assert_eq!(ranges.iter().collect::<Vec<_>>(), vec![(0, 40)]);
}

/// **A star has to be wider than a pixel, or it crawls.**
///
/// The stars were moved on to cube faces precisely because indexing
/// them by `floor(dir * 90)` made slivers, and a sliver is a star
/// narrower than a pixel: it cannot hold still between two frames,
/// because which pixel it lands on is decided by where the camera
/// happens to be pointing. Nothing in the shader can notice that
/// happening again -- `STAR_GRID` is one number in a file with no
/// tests in it, and the comment above it claimed a size four times
/// what the arithmetic gives.
///
/// So the arithmetic is here, taken from the shader's own source so
/// it cannot drift from it, and the property is the mechanism
/// rather than a picture: *at the sizes people play at, the
/// smallest cell on a cube face is at least two pixels across.*
#[test]
fn every_star_is_wide_enough_to_hold_still() {
    let source = include_str!("sky.wgsl");
    let grid: f32 = source
        .split("const STAR_GRID: f32 = ")
        .nth(1)
        .and_then(|rest| rest.split(';').next())
        .and_then(|value| value.trim().parse().ok())
        .expect("sky.wgsl declares STAR_GRID");

    // The corner of a cube face, which is where a cell is smallest.
    // `star_cell` divides `dir.yz / |dir.x|` by the grid, so one
    // cell steps the projected coordinate by `1 / grid`; the angle
    // that step covers is `|d(normalize(1, u, v)) / du|`, which at
    // the corner (u = v = 1) is sqrt(2) / 3.
    let smallest_cell_radians = (2.0f32).sqrt() / 3.0 / grid;
    for (width, height, fov) in [(1920.0, 1080.0, 70.0f32), (2712.0, 1220.0, 70.0)] {
        let pixels_per_radian = (height / 2.0) / (fov.to_radians() / 2.0).tan();
        let star = smallest_cell_radians * pixels_per_radian;
        assert!(
            star >= 2.0,
            "at {width}x{height} and {fov} degrees a star is {star:.2} pixels across, \
             which is the sliver STAR_GRID exists to avoid"
        );
    }
}

#[test]
fn the_globals_struct_stays_uniform_buffer_aligned() {
    // A uniform buffer needs 16-byte alignment; getting this wrong
    // shows up as garbled lighting rather than a clean error.
    assert_eq!(std::mem::size_of::<Globals>() % 16, 0);
}

#[test]
fn a_healthy_player_gets_nothing_drawn_over_the_world() {
    // No crosshair, and no vignette on a full health: a frame round the
    // picture, or a mark in the middle of it, would be drawn always.
    assert!(overlay_vertices(None, 1.78, 0.0).is_empty());
}

#[test]
fn being_hurt_darkens_the_edges_and_only_the_edges() {
    let hurt = overlay_vertices(None, 1.78, 1.0);
    assert!(!hurt.is_empty(), "no vignette");
    assert!(hurt.len() <= MAX_OVERLAY_VERTICES, "the overlay outgrew its buffer");

    // Every part of it that is actually opaque has to be out at the
    // edge: a dark quad over the middle of the screen is a filter,
    // not a vignette.
    for vertex in hurt.iter().filter(|v| is_vignette(v) && v.color[3] > 0.2) {
        assert!(
            v_at_edge(vertex.position, 1.78),
            "something solid at {:?}",
            vertex.position
        );
    }
}

#[test]
fn the_darkness_comes_on_with_the_damage() {
    let darkest = |hurt: f32| {
        overlay_vertices(None, 1.78, hurt)
            .iter()
            .filter(|v| is_vignette(v))
            .map(|v| v.color[3])
            .fold(0.0f32, f32::max)
    };
    assert_eq!(darkest(0.0), 0.0, "a healthy player sees a vignette");
    assert!(darkest(0.5) > 0.0);
    assert!(darkest(1.0) > darkest(0.5), "it does not deepen");
    assert!(darkest(1.0) < 1.0, "it goes fully opaque");
    // Nonsense from a malformed health message must not draw a black
    // screen.
    assert_eq!(darkest(f32::NAN), 0.0);
    assert_eq!(darkest(-5.0), 0.0);
    assert!(darkest(5.0) <= darkest(1.0));
}

/// The vignette is the only red thing the overlay draws, so its colour
/// is what picks it out without counting vertices.
fn is_vignette(v: &OverlayVertex) -> bool {
    v.color[0] > 0.1 && v.color[1] < 0.05
}

/// Whether a point is out in the band the vignette is allowed to
/// cover, in the square space the overlay is authored in.
fn v_at_edge(position: [f32; 2], aspect: f32) -> bool {
    position[0].abs() >= aspect * 0.36 || position[1].abs() >= 0.36
}

#[test]
fn the_loading_screen_fits_the_buffer() {
    let empty = overlay_vertices(Some(0.0), 1.78, 0.0);
    let half = overlay_vertices(Some(0.5), 1.78, 0.0);
    let full = overlay_vertices(Some(1.0), 1.78, 0.0);
    assert!(empty.len() < half.len(), "an empty bar draws no fill quad");
    assert_eq!(half.len(), full.len());
    assert!(
        full.len() <= MAX_OVERLAY_VERTICES,
        "overlay must fit its preallocated buffer"
    );
}

#[test]
fn the_loading_bar_fill_grows_with_progress() {
    let right_edge = |p: f32| {
        overlay_vertices(Some(p), 1.78, 0.0)
            .iter()
            .map(|v| v.position[0])
            .fold(f32::MIN, f32::max)
    };
    // Compare the fill quad's extent at two progress values by
    // looking at the widest vertex inside the bar region.
    let quarter = overlay_vertices(Some(0.25), 1.78, 0.0);
    let three_quarters = overlay_vertices(Some(0.75), 1.78, 0.0);
    let fill_right = |v: &[OverlayVertex]| {
        v.iter()
            .filter(|vert| vert.color[1] > 0.7 && vert.color[0] < 0.6)
            .map(|vert| vert.position[0])
            .fold(f32::MIN, f32::max)
    };
    assert!(
        fill_right(&quarter) < fill_right(&three_quarters),
        "the bar must actually advance"
    );
    let _ = right_edge(1.0);
}

#[test]
fn progress_outside_zero_to_one_does_not_overflow_the_bar() {
    let clamped = overlay_vertices(Some(5.0), 1.78, 0.0);
    let full = overlay_vertices(Some(1.0), 1.78, 0.0);
    assert_eq!(clamped.len(), full.len());
}

/// The Adreno 710 case, where the bug was: a pass drawing at one
/// multisampled count must never resolve into an image made under
/// another. Walks the row the way a player steps it -- through every
/// pair of counts, both directions -- doing what `set_msaa` and
/// `acquire` do with the answers, and checks the frame after each step.
#[test]
fn an_image_resolved_into_at_one_sample_count_is_made_again_before_another_count_resolves_into_it() {
    for has_scene_target in [true, false] {
        let mut made = ResolvedUnder { scene: 1, swapchain: 1 };
        for count in [2, 4, 2, 8, 4, 1, 4, 4, 8, 2] {
            // `set_msaa`.
            if made.scene_is_stale(count) {
                made.scene = count;
            }
            // The next `acquire`.
            if made.swapchain_is_stale(count, has_scene_target) {
                made.swapchain = count;
            }
            if has_scene_target {
                assert_eq!(made.scene, count, "the scene target took {count}x resolves while made under another count");
            } else {
                assert_eq!(made.swapchain, count, "the swapchain took {count}x resolves while made under another count");
            }
        }
    }
    // The two steps the phone tore on, named, so a change that keeps the
    // walk green by some other route still has to answer for them.
    let at = |count| ResolvedUnder { scene: count, swapchain: count };
    assert!(at(2).scene_is_stale(4) && at(4).scene_is_stale(2));
    assert!(at(2).swapchain_is_stale(4, false) && at(4).swapchain_is_stale(2, false));
}

/// What the rule does not cost: a row applied without a change rebuilds
/// nothing, and with a scene target the window's swapchain -- which then
/// only ever takes the blit -- is left alone, since configuring it again
/// blinks the window.
#[test]
fn a_sample_count_that_did_not_change_rebuilds_nothing_and_a_blit_only_swapchain_is_never_rebuilt() {
    for count in [1, 2, 4, 8] {
        let made = ResolvedUnder { scene: count, swapchain: count };
        assert!(!made.scene_is_stale(count));
        assert!(!made.swapchain_is_stale(count, false));
        for other in [1, 2, 4, 8] {
            assert!(!made.swapchain_is_stale(other, true));
        }
    }
}

/// **The terrain shader's source never rides in its SPIR-V**, in any build:
/// naga 0.19 writes it as one `OpSource`, whose length is sixteen bits of
/// words (262,123 bytes of text), and `shader.wgsl` has passed that -- a
/// debug build with wgpu's `DEBUG` flag lost the device on the GTX 1050 Ti
/// compiling any pipeline over it. See `engine::instance_flags`.
#[test]
fn the_terrain_shader_never_rides_in_its_own_spirv() {
    assert!(
        !crate::engine::instance_flags().contains(wgpu::InstanceFlags::DEBUG),
        "wgpu's DEBUG flag is back: it puts the WGSL into one OpSource instruction"
    );
}

//! Heat haze: Bad Engine's since step 8a (`bad_engine_render::haze`), the
//! pass, its shader and the arithmetic of a column of hot air, re-exported
//! here under the name it always had. What the game decides -- which fires
//! are hot and how hot (`campfire::Flame::heat`), how hot the ground is
//! from the air the server reports -- is said at its call site in
//! `lib.rs`, which hands the engine numbers.
//!
//! The two tests below stayed because what they hold is the game's: the
//! order of its renderer's passes, and the size of its biggest fire.

pub use bad_engine_render::haze::*;

#[cfg(test)]
mod tests {
    use super::*;

    /// **No particle is drawn after the haze clears the depth buffer.** The
    /// glass pass the haze opens starts with a cleared depth, and the
    /// particles used to be drawn into it -- every puff of smoke and every
    /// spark behind a wall or under a roof showed through it ("рисует
    /// частицы, которых не видно"). The pass order is the mechanism, so the
    /// pass order is what is held: the particles' draw comes before the
    /// haze's pass begins, in `Renderer::render`.
    #[test]
    fn the_particles_are_drawn_before_the_haze_breaks_the_pass_and_clears_the_depth() {
        let source = include_str!("renderer.rs");
        let draws: Vec<usize> =
            source.match_indices("pass.draw_indexed(particles_behind_water..particles.index_count").map(|(at, _)| at).collect();
        let haze_pass = source.find("label: Some(\"heat haze and glass pass\")").expect("the haze's pass");
        assert_eq!(draws.len(), 1, "the particles after the water are drawn in {} places", draws.len());
        assert!(draws[0] < haze_pass, "the particles are drawn after the haze clears the depth buffer");
    }

    /// **Never more than a pixel and a half, at 1080 lines**, over the
    /// biggest fire there is, at arm's length: four pixels was "слишком
    /// сильное".
    #[test]
    fn the_hottest_fire_moves_a_picture_no_more_than_a_pixel_and_a_half() {
        let roaring = primitive_shared::campfire::Flame::Roaring.heat();
        let pixels = PLUME_SHIFT * roaring * plume_strength(1.0) * 1080.0;
        assert!(pixels <= 1.6, "a roaring fire bends the picture {pixels} pixels");
        let small = PLUME_SHIFT * primitive_shared::campfire::Flame::Kindling.heat() * 1080.0;
        assert!(small < pixels * 0.5, "a small flame shimmers as much as a roaring one");
    }
}

use super::*;

/// The phone the resolution arithmetic was written for, in the
/// orientation it is held in (1220x2712).
const PHONE: Size = Size {
    width: 1220,
    height: 2712,
};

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

#[test]
fn a_frame_drawn_at_seven_tenths_of_a_phone_has_about_half_the_pixels() {
    let drawn = render_size(PHONE, 0.7);
    let window = PHONE.width as f32 * PHONE.height as f32;
    let frame = drawn.width as f32 * drawn.height as f32;
    // 0.7 each way is 0.49 of the area: this is the whole reason
    // the setting exists, and the arithmetic is worth pinning
    // because "seven tenths" reads like seven tenths of the cost.
    assert!(
        (frame / window - 0.49).abs() < 0.01,
        "{}x{} is {:.3} of the window's pixels",
        drawn.width,
        drawn.height,
        frame / window,
    );
}

#[test]
fn a_full_scale_frame_is_the_window_itself_and_not_a_rounding_of_it() {
    // Every desktop runs this path, and an odd-sized window rounded
    // down to an even one would be a desktop quietly losing a row
    // of pixels to a setting it never turned on.
    for window in [Size::new(1921, 1081), Size::new(1280, 720), Size::new(3, 7)] {
        assert_eq!(render_size(window, 1.0), window.non_zero());
    }
}

#[test]
fn a_window_dragged_to_nothing_still_asks_for_a_frame_the_gpu_will_accept() {
    // A zero-sized swapchain is a validation error on every
    // backend, and a window being dragged shut reports zeroes.
    for scale in [0.6, 0.75, 1.0] {
        for window in [Size::new(0, 0), Size::new(1, 1), Size::new(2, 1)] {
            let drawn = render_size(window, scale);
            assert!(drawn.width >= 1 && drawn.height >= 1, "{drawn:?} at {scale}");
        }
    }
}

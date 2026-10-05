use super::*;
use crate::platform::Size;
use crate::settings::RESOLUTION_SCALES;

/// The phone this was written for, in the orientation it is held in.
const PHONE: Size = Size {
    width: 1220,
    height: 2712,
};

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
fn a_scaled_frame_keeps_the_shape_of_the_window_to_within_a_pixel_in_a_thousand() {
    // The interface is hit-tested against the window's aspect and
    // drawn into this one. They are not the same number -- an
    // integer size cannot be -- and the distance between them is
    // the distance between where a button is drawn and where it is
    // pressed.
    for scale in crate::settings::RESOLUTION_SCALES {
        for window in [PHONE, Size::new(2712, 1220), Size::new(1920, 1080), Size::new(1080, 2400)] {
            let drawn = render_size(window, scale);
            let want = window.width as f64 / window.height as f64;
            let got = drawn.width as f64 / drawn.height as f64;
            assert!(
                (got / want - 1.0).abs() < 0.001,
                "{}x{} at {scale} came out {}x{}: aspect {got:.5} against {want:.5}",
                window.width,
                window.height,
                drawn.width,
                drawn.height,
            );
        }
    }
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

#[test]
fn a_phone_that_starts_before_it_has_a_window_still_scales_the_window_it_gets() {
    // Android hands the surface over after the game has started,
    // so the size at construction is a placeholder -- one pixel,
    // or the last orientation's. Resolving AUTO once, at that
    // moment, answered it for the placeholder and never asked
    // again: the frame stayed at full resolution on the one
    // platform the setting exists for, and nothing said so.
    assert_eq!(scale_for(None, Size::new(1, 1)), 1.0, "a placeholder asks for everything");
    assert_eq!(scale_for(None, PHONE), 0.7, "the window it actually got");
    // Rotated, it is still 3.3 Mpx and still 0.7.
    assert_eq!(scale_for(None, Size::new(2712, 1220)), 0.7);
    // A player who chose a share keeps it through all of that.
    for window in [Size::new(1, 1), PHONE, Size::new(1280, 720)] {
        assert_eq!(scale_for(Some(0.85), window), 0.85);
    }
}

#[test]
fn a_frame_drawn_at_full_size_is_never_copied_through_a_texture_of_its_own() {
    // The desktop's path, and the promise the setting makes to a
    // player who never opens the row: at 100% the frame is drawn
    // into the swapchain and nothing else happens to it.
    for window in [PHONE, Size::new(1920, 1080), Size::new(1280, 720), Size::new(0, 0)] {
        let frame = render_size(window, 1.0);
        assert!(
            !scene_target_needed(frame, window),
            "{window:?} at full size asked for a copy",
        );
    }
    // ...and every step below it does need one, or the scaling
    // would silently do nothing.
    for scale in RESOLUTION_SCALES.iter().filter(|scale| **scale < 1.0) {
        assert!(scene_target_needed(render_size(PHONE, *scale), PHONE), "at {scale}");
    }
}

#[test]
fn a_scaled_frame_is_never_larger_than_the_window_it_is_shown_in() {
    // Upwards is a different feature (supersampling), and arriving
    // at it by accident on a phone would be the opposite of what
    // this setting is for.
    for scale in crate::settings::RESOLUTION_SCALES {
        let drawn = render_size(PHONE, scale);
        assert!(
            drawn.width <= PHONE.width && drawn.height <= PHONE.height,
            "{drawn:?} at {scale} is bigger than the window",
        );
    }
}

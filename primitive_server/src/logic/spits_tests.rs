use super::*;

#[test]
fn a_spit_nobody_put_anything_on_is_not_roasted() {
    let mut spits = Spits::new();
    assert!(!spits.roast((0, 0, 0), 0, 1.0, 10.0));
    assert_eq!(spits.sides((0, 0, 0)), [0.0; 4]);
}

#[test]
fn the_heat_is_told_once_a_second_and_not_every_tick() {
    let mut spits = Spits::new();
    spits.start((1, 2, 3));
    let told = (0..40).filter(|_| spits.roast((1, 2, 3), 0, 1.0, 0.05)).count();
    assert_eq!(told, 2, "two seconds of ticks were told {told} times");
    assert!(spits.sides((1, 2, 3))[0] > 1.9);
}

#[test]
fn a_side_at_the_heat_that_chars_it_is_told_as_full() {
    let p = 0;
    let charred = primitive_shared::spit::PIECES[p].charred();
    assert_eq!(told(p, &[charred * 2.0, charred / 2.0, 0.0, charred]), [255, 128, 0, 255]);
}

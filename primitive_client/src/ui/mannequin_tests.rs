use super::*;
use primitive_shared::types::{BLOCK_BANDAGE, BLOCK_SPLINT, BLOCK_STONE};

fn boxes() -> [Rect; 3] {
    [
        Rect::new(-0.9, -0.2, -0.6, 0.25),
        Rect::new(0.0, 0.0, 0.3, 0.447),
        Rect::new(-2.0, -1.0, 1.0, 1.0),
    ]
}

#[test]
fn every_part_is_clicked_where_it_is_drawn_and_nowhere_else() {
    for bounds in boxes() {
        for part in Part::ALL {
            let r = part_rect(bounds, part);
            assert!(r.width() > 0.0 && r.height() > 0.0, "{part:?} has no area");
            assert!(
                r.x0 >= bounds.x0 && r.x1 <= bounds.x1 && r.y0 >= bounds.y0 && r.y1 <= bounds.y1,
                "{part:?} hangs out of the figure"
            );
            // The middle and every corner, a hair inside.
            let e = 1e-4;
            for point in [
                (r.centre_x(), r.centre_y()),
                (r.x0 + e, r.y0 + e),
                (r.x1 - e, r.y0 + e),
                (r.x0 + e, r.y1 - e),
                (r.x1 - e, r.y1 - e),
            ] {
                assert_eq!(part_at(bounds, point), Some(part), "{part:?} misses itself at {point:?}");
            }
            // ...and a hair outside is not this part.
            for point in [(r.x0 - e, r.centre_y()), (r.centre_x(), r.y1 + e)] {
                assert_ne!(part_at(bounds, point), Some(part), "{part:?} answers past its edge");
            }
        }
        for (n, a) in Part::ALL.iter().enumerate() {
            for b in &Part::ALL[n + 1..] {
                let (ra, rb) = (part_rect(bounds, *a), part_rect(bounds, *b));
                let overlaps = ra.x0 < rb.x1 && ra.x1 > rb.x0 && ra.y0 < rb.y1 && ra.y1 > rb.y0;
                assert!(!overlaps, "{a:?} and {b:?} share a patch of the figure");
            }
        }
        // The gap between the head and the body is nobody's.
        let neck = (bounds.x0 + bounds.width() * 0.5, bounds.y0 + bounds.height() * 0.785);
        assert_eq!(part_at(bounds, neck), None, "the neck is somebody's");
    }
}

#[test]
fn every_part_has_a_name_of_its_own_in_every_language() {
    for &language in Language::ALL {
        let names: Vec<&str> = Part::ALL.iter().map(|&p| language.text(part_name(p))).collect();
        for (n, name) in names.iter().enumerate() {
            assert!(!name.is_empty());
            assert!(!names[n + 1..].contains(name), "{language:?}: two parts are both {name}");
        }
    }
}

#[test]
fn a_wound_says_what_to_do_about_it() {
    let english = Language::English;
    let say = |msg| english.text(msg);
    let mut body = Injuries::default();
    assert!(lines(Part::LeftArm, &body, english)[1].0.contains(say(Msg::NoWounds)));

    body.inflict(Part::LeftArm, Kind::Cut, 0.8);
    let open = lines(Part::LeftArm, &body, english);
    assert!(open[1].0.contains(say(Msg::WoundBleeding)), "{open:?}");
    assert_eq!(open[1].1, note_bad(), "an open cut was not drawn as a thing to act on");

    body.treat(Part::LeftArm, BLOCK_BANDAGE).expect("fits");
    let dressed = lines(Part::LeftArm, &body, english);
    assert!(dressed[1].0.contains(say(Msg::WoundBandaged)), "{dressed:?}");

    body.inflict(Part::LeftLeg, Kind::Fracture, 1.0);
    body.inflict(Part::LeftLeg, Kind::Bruise, 0.2);
    let leg = lines(Part::LeftLeg, &body, english);
    assert!(leg[1].0.contains(say(Msg::WoundNeedsSplint)), "the worst wound was not first: {leg:?}");
    assert!(leg[2].0.contains(say(Msg::WoundHealsAlone)));
}

#[test]
fn a_worse_wound_is_drawn_stronger_and_a_mending_one_fades() {
    let distance = |c: [f32; 4]| {
        (0..3).map(|i| (c[i] - WHOLE[i]).powi(2)).sum::<f32>().sqrt()
    };
    let cut = |severity| {
        let mut body = Injuries::default();
        body.inflict(Part::Torso, Kind::Cut, severity);
        body
    };
    assert_eq!(fill(&Injuries::default(), Part::Torso), WHOLE);
    assert!(distance(fill(&cut(0.9), Part::Torso)) > distance(fill(&cut(0.2), Part::Torso)));
    // A dressed wound is not the colour of the open one.
    let mut dressed = cut(0.9);
    dressed.treat(Part::Torso, BLOCK_BANDAGE).expect("fits");
    assert_ne!(fill(&dressed, Part::Torso), fill(&cut(0.9), Part::Torso));
}

#[test]
fn a_new_wound_is_said_once_and_its_mending_once() {
    let whole = Injuries::default();
    let mut bleeding = whole;
    bleeding.inflict(Part::RightArm, Kind::Cut, 0.8);
    assert_eq!(notice(&whole, &bleeding), Some(Msg::NoticeBleeding));
    assert_eq!(notice(&bleeding, &bleeding), None, "a bleed was announced twice");

    let mut dressed = bleeding;
    dressed.treat(Part::RightArm, BLOCK_BANDAGE).expect("fits");
    assert_eq!(notice(&bleeding, &dressed), Some(Msg::NoticeBleedingStopped));

    let mut broken = whole;
    broken.inflict(Part::LeftLeg, Kind::Fracture, 1.0);
    assert_eq!(notice(&whole, &broken), Some(Msg::NoticeBoneBroken));
    let mut set = broken;
    set.treat(Part::LeftLeg, BLOCK_SPLINT).expect("fits");
    assert_eq!(notice(&broken, &set), None, "setting a leg was news");
    assert_eq!(notice(&set, &whole), Some(Msg::NoticeBoneKnit));

    // The worse of two things at once.
    let mut mauled = whole;
    mauled.inflict(Part::LeftArm, Kind::Fracture, 1.0);
    mauled.inflict(Part::LeftArm, Kind::Cut, 1.0);
    assert_eq!(notice(&whole, &mauled), Some(Msg::NoticeBleeding));
}

#[test]
fn a_dressing_in_hand_lights_the_parts_it_would_help_and_a_stone_lights_none() {
    use crate::engine::texture::FontAtlas;
    let bounds = Rect::new(0.0, 0.0, 0.3, 0.447);
    let mut body = Injuries::default();
    body.inflict(Part::LeftArm, Kind::Cut, 0.8);
    let edges = |holding| {
        let mut p = Painter::new(FontAtlas::for_test());
        draw(&mut p, bounds, &body, None, holding);
        p.into_vertices()
            .iter()
            .filter(|v| v.tint == WOULD_HELP)
            .count()
    };
    assert!(edges(Some(BLOCK_BANDAGE)) > 0, "a bandage over a cut arm lit nothing");
    assert_eq!(edges(Some(BLOCK_SPLINT)), 0, "a splint lit a cut arm");
    assert_eq!(edges(Some(BLOCK_STONE)), 0, "a stone lit the body");
    assert_eq!(edges(None), 0);
}

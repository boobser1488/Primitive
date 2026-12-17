use super::*;

fn layers() -> FaceLayers {
    FaceLayers::empty_for_test()
}

/// Where these view-space points land on a 16:9 frame through the
/// hand's own projection (`renderer::HAND_FOV_Y`): the smallest and
/// largest corner in normalised device coordinates, x right, y up.
fn on_screen(points: impl Iterator<Item = Vec3>) -> (glam::Vec2, glam::Vec2) {
    let projection = Mat4::perspective_rh(70f32.to_radians(), 16.0 / 9.0, 0.01, 4.0);
    points.fold((glam::Vec2::splat(f32::MAX), glam::Vec2::splat(f32::MIN)), |(low, high), p| {
        let ndc = projection.project_point3(p).truncate();
        (low.min(ndc), high.max(ndc))
    })
}

/// A box on the screen, smallest corner and largest.
type ScreenBox = (glam::Vec2, glam::Vec2);

/// The axe at rest in the hand, the lit torch's stick and head put
/// through `torch`, and the middle of its fire, on the screen: what
/// `a_torch_in_the_hand_takes_no_more_of_the_frame_than_an_axe` measures.
fn axe_and_torch(torch: Mat4) -> (ScreenBox, ScreenBox, glam::Vec2) {
    use primitive_shared::types::{BLOCK_STONE_AXE, BLOCK_TORCH_LIT};
    let group = Hand::new().group();
    let bytes = crate::embedded::texture("tools/stone_axe.png").expect("the axe is in this build");
    let axe = crate::engine::item_model::ItemModel::from_image(&image::load_from_memory(bytes).expect("a PNG").to_rgba8());
    let (mut drawn, mut drawn_indices) = (Vec::new(), Vec::new());
    axe.append_transformed(&mut drawn, &mut drawn_indices, held_transform(group, BLOCK_STONE_AXE, &axe), 0, 15, 0);
    let axe_box = on_screen(drawn.iter().map(|v| Vec3::from_array(v.position)));
    let layers = layers();
    let (mut model, mut model_indices) = (Vec::new(), Vec::new());
    assert!(crate::engine::mesh::carried_model(BLOCK_TORCH_LIT, &layers, &mut model, &mut model_indices));
    let placed: Vec<Vec3> = model.iter().map(|v| torch.transform_point3(Vec3::from_array(v.position))).collect();
    let first = layers.flame(0);
    // The stick and the head: the fire is cards whose corners are mostly
    // the empty margin of the drawing, so it is measured by its middle.
    let torch_box = on_screen(
        model
            .iter()
            .zip(placed.iter())
            .filter(|(v, _)| !(first..first + crate::engine::texture::ANIMATED_LAYERS).contains(&v.tex_layer()))
            .map(|(_, p)| *p),
    );
    let fire: Vec<glam::Vec2> = model
        .iter()
        .zip(placed.iter())
        .filter(|(v, _)| (first..first + crate::engine::texture::ANIMATED_LAYERS).contains(&v.tex_layer()))
        .map(|(_, p)| on_screen(std::iter::once(*p)).0)
        .collect();
    let fire = fire.iter().copied().sum::<glam::Vec2>() / fire.len() as f32;
    (axe_box, torch_box, fire)
}

#[test]
fn a_torch_in_the_hand_takes_no_more_of_the_frame_than_an_axe() {
    // **The report**: held as its model through the icon's size and
    // slide, the torch covered half the frame -- photographed by
    // `what_torches_look_like`, the fire filled the upper right from
    // near the crosshair to the edge. So, measured on screen at rest:
    // the torch stands no taller and reaches no further in than the axe
    // it sits beside in the hotbar, and its fire is up and to the right
    // of the middle, not on the crosshair.
    let (axe, torch, fire) = axe_and_torch(torch_model_transform(Hand::new().group()));
    let height = |b: ScreenBox| b.1.y - b.0.y;
    assert!(
        height(torch) <= height(axe) * 1.05,
        "the torch stands {:.2} of the frame tall against the axe's {:.2}",
        height(torch) / 2.0,
        height(axe) / 2.0
    );
    assert!(torch.0.x >= axe.0.x - 0.02, "the torch reaches in to {:.2}, past the axe's {:.2}", torch.0.x, axe.0.x);
    assert!(fire.x > 0.25 && fire.y > -0.1, "the fire sits at {fire:?}, not up and to the right");
    assert!(fire.x < 0.95 && fire.y < 0.95, "the fire is off the frame at {fire:?}");
}

#[test]
#[ignore = "a tool: prints where a torch held at other scales and slides lands, against the axe"]
fn where_a_held_torch_lands_at_each_size() {
    let group = Hand::new().group();
    for scale in [0.5f32, 0.55, 0.6, 0.65, 0.7, ITEM_SCALE * 1.15] {
        for slide in [0.0f32, 0.1, 0.2, 0.3] {
            let transform = item_transform(group, scale)
                * Mat4::from_translation(Vec3::new(0.0, slide, 0.0))
                * Mat4::from_translation(Vec3::splat(-0.5));
            let (axe, torch, fire) = axe_and_torch(transform);
            println!("scale {scale:.3} slide {slide:.2}: torch {torch:?} axe {axe:?} fire {fire:?}");
        }
    }
}

/// A shirt is the same colour in the hand as it is in the pack.
///
/// **Twelve garments share four greyscale pictures**, and the only
/// thing that tells leather from bronze from iron is a tint
/// multiplied in when they are drawn (`types::garment_tint`). The
/// pack and the hotbar did that; the hand passed white. So a bronze
/// cuirass was bronze in the pack and raw grey in the hand -- the
/// player's own words were "у брони текстура в инвентаре и в руке
/// разная".
///
/// Asserted against `hotbar::icon_tint`, which is the pack's own
/// answer, rather than against a colour written down here: a test
/// carrying its own copy of the number would go green while the two
/// screens drifted apart.
#[test]
fn every_frame_of_the_fire_covers_the_whole_head_of_the_torch() {
    // **The fault this replaces was three attempts of guessing.**
    // The flame was a billboard sized and placed by hand against a
    // sprite whose size and place come from a matrix, and every
    // setting that swallowed the wad's tip hung the fire's base out
    // past the stick while every setting that did not left the wad
    // showing round the edges. It is one rectangle laid on another
    // now -- see `flame_tile_on_sprite` -- and that is a thing a
    // test can check exactly.
    //
    // Six frames of different heights and widths, so the tallest
    // covering the head says nothing about the shortest. Every
    // drawn texel of the head, against every frame.
    let picture = |name: &str| {
        let bytes = crate::embedded::texture(name).expect("a picture this build ships");
        image::load_from_memory(bytes).expect("a PNG").to_rgba8()
    };
    let torch = picture("tools/torch_lit.png");
    let tile = flame_tile_on_sprite();
    let scale = [
        (tile[2] - tile[0]) / RESOLUTION,
        (tile[3] - tile[1]) / RESOLUTION,
    ];
    for frame in 0..crate::engine::texture::FLAME_FRAMES {
        let fire = picture(&format!("effects/torch_flame.{frame}.png"));
        let mut bare = Vec::new();
        for y in 0..WAD_FACE[3] as u32 {
            for x in 0..torch.width() {
                if torch.get_pixel(x, y).0[3] < 16 {
                    continue;
                }
                // **Its corners, not its middle.** A texel whose
                // centre lands on fire can still have three
                // quarters of itself outside it, and three quarters
                // of a texel of glowing fibre beside a flame is
                // exactly what a player sees and calls an edge.
                // Inset a tenth so the check is about the texel and
                // not about which side of a boundary a float lands
                // on.
                let covered = |dx: f32, dy: f32| {
                    let fx = (x as f32 + dx - tile[0]) / scale[0];
                    let fy = (y as f32 + dy - tile[1]) / scale[1];
                    (0.0..RESOLUTION).contains(&fx)
                        && (0.0..RESOLUTION).contains(&fy)
                        && fire.get_pixel(fx as u32, fy as u32).0[3] >= 16
                };
                if !(covered(0.1, 0.1)
                    && covered(0.9, 0.1)
                    && covered(0.1, 0.9)
                    && covered(0.9, 0.9))
                {
                    bare.push((x, y));
                }
            }
        }
        assert!(
            bare.is_empty(),
            "frame {frame} of the fire leaves {} texels of the torch's head showing: {bare:?}",
            bare.len()
        );
    }
}


/// The fire is drawn **where the middle of the torch is**, and it
/// still wins the depth test against it.
///
/// Two claims, and they pull against each other, which is why they
/// are measured together at thirteen points of one blow.
///
/// *Where.* The player's report was that the fire is not on the
/// torch. It was a plate's thickness proud of the sprite's front
/// face, along the plate's own normal -- and the torch is held
/// turned by `ITEM_YAW`, so most of that offset was **sideways on
/// screen**. The fix is to build the quad at the plate's mid-depth,
/// where the wad it covers actually is, and then buy the depth
/// clearance along the one direction a perspective projection
/// cannot see: the ray from the eye. So every corner of the fire
/// must still lie on the ray through the corner of the *midplane*
/// quad, exactly, at every phase of the blow. That is what pins the
/// fire to the head however the swing turns it.
///
/// *In front.* The pipeline writes depth and tests it with `Less`
/// (see `hand_pipeline`), and the sprite is a cutout, so a fire at
/// the mid-plane with no clearance is a fire hidden behind the
/// opaque wad it is drawn to cover. Measured along the rays through
/// its own corners, against the plate's front plane -- which is the
/// comparison the depth buffer will make, rather than a distance
/// along some other axis that happens to be positive.
///
/// The winding is checked from the quad's **corners** rather than
/// from a stored face index, exactly as `push_quad` takes it: the
/// hand is pitched, rolled and swung, and a quad that still called
/// itself "+Z" after that would be describing a direction it no
/// longer points in.
#[test]
fn the_fire_is_drawn_where_the_middle_of_the_torch_is() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping the held-flame test");
        return;
    };
    // A texture manager is what carries the item models, and a
    // torch with no model is drawn as a cube with no flame at all --
    // which is why the two builds below are compared rather than
    // one of them being trusted.
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let Ok(textures) =
        crate::engine::texture::TextureManager::load(device, queue, assets, 4)
    else {
        println!("no textures on this machine; skipping the held-flame test");
        return;
    };
    let layers = textures.face_layers();
    let torch = primitive_shared::types::ALL_BLOCK_IDS
        .iter()
        .find(|(_, name)| *name == "torch_lit")
        .map(|&(id, _)| id)
        .expect("a lit torch is a block this build knows");

    for step in 0..=12 {
        let phase = step as f32 / 12.0;
        let mut hand = Hand::new();
        hand.strike(None);
        hand.update(phase * SWING_SECONDS, false, 0.0, true, None);

        // **The icon's way of holding a torch**, which `carried_models:
        // false` keeps for a before-and-after: held as a model the fire
        // is boxes on the head (`mesh::torch_head`), and
        // `a_torch_s_fire_stands_on_its_head_wherever_it_is_drawn` holds
        // that one.
        let build = |flame: Option<u32>| {
            let (mut vertices, mut indices) = (Vec::new(), Vec::new());
            hand.build_into_as(
                true,
                Some(torch),
                &layers,
                Some(&textures),
                (15, 15),
                flame,
                false,
                &mut vertices,
                &mut indices,
            );
            vertices
        };
        let plate = build(None);
        let lit = build(Some(textures.torch_flame_layer()));
        assert_eq!(
            lit.len(),
            plate.len() + 4,
            "the flame is one quad, appended last -- at phase {phase} it was not",
        );

        let corner = |v: &HandVertex| Vec3::from_array(v.position);
        let fire: Vec<Vec3> = lit[plate.len()..].iter().map(corner).collect();
        let normal = (fire[1] - fire[0]).cross(fire[2] - fire[1]).normalize();
        let middle = (fire[0] + fire[1] + fire[2] + fire[3]) / 4.0;
        // The eye is the origin of this space and looks down -z, so
        // the way back to it from the fire is `-middle`. A normal
        // pointing the other way would mean the quad is wound
        // inside out, and "in front along the normal" would then be
        // "behind" -- the pipeline culls nothing, so nothing else
        // would say so.
        assert!(
            normal.dot(-middle.normalize()) > 0.0,
            "at phase {phase} the flame is wound away from the eye",
        );

        // The same quad the fire is built from, before it was slid
        // along the rays: the middle of the plate, in the torch's
        // own space and through the torch's own matrix.
        let model = textures.item_model(torch).expect("a torch has a sprite");
        let transform = held_transform(hand.group(), torch, model);
        let tile = flame_tile_on_sprite();
        let at = |x: f32, y: f32| {
            transform.transform_point3(Vec3::new(
                x / RESOLUTION - 0.5,
                0.5 - y / RESOLUTION,
                0.0,
            ))
        };
        let midplane = [
            at(tile[0], tile[3]),
            at(tile[2], tile[3]),
            at(tile[2], tile[1]),
            at(tile[0], tile[1]),
        ];
        for (drawn, wanted) in fire.iter().zip(midplane.iter()) {
            // Same direction from the eye is the same pixel on
            // screen, whatever the projection does after it.
            // **The chord between the two directions, not the angle
            // between them.** `acos` of a dot product that is one
            // ulp under one comes out at 0.02 degrees in `f32` --
            // the derivative of `acos` is infinite there -- so an
            // angle in degrees cannot express "these are the same
            // ray" at all. The chord is the same number for small
            // angles and is computed by subtracting two numbers of
            // the same size, which is where floating point is at
            // its best rather than its worst.
            //
            // A ten-thousandth is a fiftieth of a pixel at the far
            // corner of a 1920-wide frame.
            let apart = (drawn.normalize() - wanted.normalize()).length();
            assert!(
                apart < 1e-4,
                "at phase {phase} a corner of the fire is drawn {apart} \
                 off the middle of the torch",
            );
            assert!(
                drawn.length() < wanted.length(),
                "at phase {phase} the fire was not brought forward at all",
            );
        }

        // ...and along each of those rays it clears the plate's own
        // front face, which is the plane the depth buffer will
        // compare it against.
        let front = transform.transform_point3(Vec3::new(
            0.0,
            0.0,
            crate::engine::item_model::THICKNESS / 2.0,
        ));
        let face_normal = transform.transform_vector3(Vec3::Z).normalize();
        for (drawn, wanted) in fire.iter().zip(midplane.iter()) {
            let ray = wanted.normalize();
            // Where this ray pierces the plate's front face.
            let along = face_normal.dot(ray);
            assert!(
                along.abs() > 0.2,
                "at phase {phase} the plate is edge-on ({along}); \
                 the clearance below means nothing there"
            );
            let hits_face = face_normal.dot(front) / along;
            assert!(
                drawn.length() < hits_face,
                "at phase {phase} the fire is {:.4} behind the fibre it is drawn on",
                drawn.length() - hits_face,
            );
        }
    }
}

#[test]
fn a_garment_is_the_same_colour_in_the_hand_as_it_is_in_the_pack() {
    use primitive_shared::types::{BLOCK_BRONZE_CUIRASS, BLOCK_LEATHER_TUNIC};

    for garment in [BLOCK_LEATHER_TUNIC, BLOCK_BRONZE_CUIRASS] {
        let wanted = crate::ui::hotbar::icon_tint(garment, [1.0; 4]);
        let drawn = build(&Hand::new(), true, Some(garment));
        assert!(!drawn.is_empty(), "nothing was drawn for {garment}");
        for vertex in &drawn {
            // The bare arm draws in its own colour and samples
            // nothing, so only the textured quads are the garment.
            if vertex.tint == [1.0; 4] || vertex.tint == wanted {
                continue;
            }
            panic!(
                "{garment} is drawn in the hand as {:?} and in the pack as {wanted:?}",
                vertex.tint,
            );
        }
        if garment == BLOCK_BRONZE_CUIRASS {
            assert!(
                drawn.iter().any(|v| v.tint == wanted),
                "the bronze tint never reached the hand at all",
            );
        }
    }
}

/// Anything the hand builds, as a list of positions.
fn build(hand: &Hand, shown: bool, held: Option<BlockId>) -> Vec<HandVertex> {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    hand.build_into(
        shown,
        held,
        &layers(),
        // No texture manager in a test: every block is a cube, which
        // is the path that does not need one.
        None,
        (15, 0),
        None,
        &mut vertices,
        &mut indices,
    );
    assert_eq!(indices.len(), vertices.len() / 4 * 6, "indices do not match the quads");
    vertices
}

#[test]
fn a_closed_screen_means_no_hand() {
    // The one case where drawing anything at all is a bug: an arm
    // over the inventory, or over the death screen, is worse than no
    // arm at all.
    assert!(build(&Hand::new(), false, Some(1)).is_empty());
}

#[test]
fn an_empty_hand_is_not_drawn() {
    // **The arm exists to hold something.** On its own it is a wedge
    // of flat colour across the corner of the screen with nothing on
    // it to read, and it was there for every minute a player spent
    // carrying nothing -- which is most of the early game.
    assert!(
        build(&Hand::new(), true, None).is_empty(),
        "an empty hand drew a bare forearm"
    );
    // ...and holding something draws the thing. Only the thing:
    // there is no arm any more, and that is deliberate -- see the
    // note in `build_into`.
    let holding = build(&Hand::new(), true, Some(1));
    assert!(!holding.is_empty(), "holding something drew nothing at all");
}

#[test]
fn the_hand_stays_in_front_of_the_eye_and_out_of_the_middle() {
    // View space: -z is forward. Geometry behind the eye is
    // geometry the projection turns inside out, and geometry across
    // the crosshair covers what the player is aiming at.
    for swinging in [false, true] {
        let mut hand = Hand::new();
        if swinging {
            hand.strike(None);
            hand.update(SWING_SECONDS * IMPACT, false, 0.0, true, None);
        }
        let vertices = build(&hand, true, Some(1));
        assert!(!vertices.is_empty());
        for v in &vertices {
            let [x, y, z] = v.position;
            assert!(z < -0.01, "a corner at z={z} is level with or behind the eye");
            assert!(z > -2.0, "a corner at z={z} is further away than the hand can be");
            assert!(x > 0.0, "a corner at x={x} crossed to the left of the screen");
            assert!(y < 0.35, "a corner at y={y} is above the middle of the frame");
            assert!((-2.0..2.0).contains(&y), "a corner at y={y} is nowhere near the frame");
        }
    }
}

#[test]
fn the_hand_actually_lands_in_the_lower_right_of_the_frame() {
    // Every one of the constants above is a number somebody picked,
    // and the failure they invite is not a crash: it is a hand that
    // is perfectly well formed and entirely off the side of the
    // screen, which no other test here would notice. So this one
    // does what the GPU does -- the renderer's own hand projection,
    // see `HAND_FOV_Y` and `hand_view_proj` -- and looks at where
    // the corners come out.
    let projection = Mat4::perspective_rh(70f32.to_radians(), 16.0 / 9.0, 0.01, 4.0);
    // Only the holding case: an empty hand draws nothing at all
    // now, and "nothing is on screen" is the other test's business.
    for held in [Some(1)] {
        let vertices = build(&Hand::new(), true, held);
        let mut on_screen = 0;
        for v in &vertices {
            let ndc = projection.project_point3(Vec3::from_array(v.position));
            assert!(
                (0.0..=1.0).contains(&ndc.z),
                "a corner at depth {} is outside the hand's own near and far planes",
                ndc.z
            );
            if ndc.x.abs() > 1.0 || ndc.y.abs() > 1.0 {
                continue; // off the edge, which most of the forearm is
            }
            on_screen += 1;
            assert!(
                ndc.x > -0.05,
                "a visible corner at x={} has crossed to the left half of the screen",
                ndc.x
            );
            assert!(
                ndc.y < 0.45,
                "a visible corner at y={} is up in the top of the frame",
                ndc.y
            );
        }
        assert!(
            on_screen * 4 > vertices.len(),
            "only {on_screen} of {} corners are on screen at all",
            vertices.len()
        );
    }
}

#[test]
fn only_a_tool_is_held_across_the_corner_of_the_frame() {
    // **The bug this is written against.** The pose was picked by
    // asking whether a picture has a cut-out model, which every
    // item, every cross-shaped plant and every flat-lying stone
    // answers yes to -- so a lump of native copper was held in the
    // grip of a flint axe, at the scale of one. It came out as an
    // opaque plate of ore across the bottom-right corner of the
    // screen, an eighth of the whole frame (11.6% measured below),
    // magnified to fifty-six screen pixels a texel. The player's word for it was "a big
    // tilted plane in a green-brown-grey check, right up against
    // the camera".
    //
    // Measured the way the frame measures it: the shipped picture,
    // the real model cut from it, `held_scale`, `item_transform`
    // and the renderer's own hand projection (`HAND_FOV_Y`). A
    // number that only agreed with the arithmetic above it would
    // have passed while the plate was on screen.
    use crate::engine::item_model::ItemModel;

    let projection = Mat4::perspective_rh(70f32.to_radians(), 16.0 / 9.0, 0.01, 4.0);
    let load = |texture: &str, name: &str| {
        let bytes = crate::embedded::texture(texture).expect("a picture this build ships");
        let sprite = image::load_from_memory(bytes).expect("a PNG").to_rgba8();
        let block = primitive_shared::types::ALL_BLOCK_IDS
            .iter()
            .find(|(_, other)| *other == name)
            .map(|&(id, _)| id)
            .expect("a block this build knows");
        (ItemModel::from_image(&sprite), block)
    };
    // How much of the frame the held thing's bounding box covers,
    // counting only what is inside it: a haft running off the
    // bottom edge is not screen the player has lost.
    let covered = |model: &ItemModel, scale: f32| -> f32 {
        let mut scratch = Vec::new();
        let mut scratch_indices = Vec::new();
        model.append_transformed(
            &mut scratch,
            &mut scratch_indices,
            item_transform(Mat4::IDENTITY, scale),
            0,
            15,
            0,
        );
        let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
        for vertex in &scratch {
            let ndc = projection.project_point3(Vec3::from_array(vertex.position));
            low[0] = low[0].min(ndc.x);
            low[1] = low[1].min(ndc.y);
            high[0] = high[0].max(ndc.x);
            high[1] = high[1].max(ndc.y);
        }
        let width = (high[0].min(1.0) - low[0].max(-1.0)).max(0.0);
        let height = (high[1].min(1.0) - low[1].max(-1.0)).max(0.0);
        width * height / 4.0
    };

    // First: the measurement can see the fault. Native copper held
    // at the tool scale -- which is exactly what shipped -- takes an
    // eighth of the frame. If this ever stops being true the bound
    // below is measuring the wrong thing.
    let (copper, copper_id) = load("metal/native_copper.png", "native_copper");
    let as_shipped = covered(&copper, ITEM_SCALE);
    println!("as shipped, copper covered {:.1}% of the frame", as_shipped * 100.0);
    assert!(
        as_shipped > 0.10,
        "the fault this test exists for measures only {:.0}% of the frame",
        as_shipped * 100.0
    );

    // A material is a thing held up in the fingers. The four of them
    // measure between one and a half and four percent; six is the
    // room that leaves for a picture drawn a little differently,
    // and it is a third of what the fault above measures.
    for (texture, name) in [
        ("metal/native_copper.png", "native_copper"),
        ("tools/flint.png", "flint"),
        ("plants/stick.png", "stick"),
        ("plants/fiber.png", "fiber"),
    ] {
        let (model, block) = load(texture, name);
        let share = covered(&model, held_scale(block, &model));
        println!("{name} covers {:.1}% of the frame", share * 100.0);
        assert!(
            share < 0.06,
            "{name} covers {:.0}% of the frame: it is being held like a tool",
            share * 100.0
        );
    }
    assert!(
        held_scale(copper_id, &copper) < ITEM_SCALE,
        "a lump of ore is still sized like an axe"
    );

    // ...and a torch is not, however far through its life it is.
    //
    // **The size of a thing in the hand must not change when it
    // catches fire.** `held_scale` asks `durability.is_some()` to
    // mean "this is a thing you swing", and a lit torch spends that
    // field on seconds of fibre -- so lighting one used to make it
    // three times bigger, and the game read as swapping one object
    // for another at the moment of the strike. Photographed, then
    // fixed, then written down here so it cannot come back.
    let torches: Vec<f32> = ["torch", "torch_lit", "torch_spent"]
        .iter()
        .map(|name| {
            let (model, block) = load(&format!("tools/{name}.png"), name);
            held_scale(block, &model)
        })
        .collect();
    assert!(
        torches.iter().all(|&scale| scale == torches[0]),
        "a torch changes size as it burns: {torches:?}"
    );

    // ...and a tool is still held at the scale it was tuned at.
    // Shrinking everything is the cheapest way to pass the bound
    // above, and it would undo the one pose in this game that was
    // settled by looking at it. Note that a share cannot say this:
    // the flint knife is a small thin sprite and covers six percent
    // even at full tool scale, which is nearer a lump than an axe.
    for (texture, name) in [
        ("tools/stone_axe.png", "stone_axe"),
        ("tools/stone_pickaxe.png", "stone_pickaxe"),
        ("tools/flint_knife.png", "flint_knife"),
    ] {
        let (model, block) = load(texture, name);
        assert_eq!(
            held_scale(block, &model),
            ITEM_SCALE,
            "{name} is no longer held the way a tool is held"
        );
    }
}

#[test]
fn a_material_is_the_same_size_in_the_hand_however_its_picture_was_drawn() {
    // **The frame is not the object.** A model's coordinates run
    // across the whole PNG, so scaling one scales the artist's
    // margins along with the drawing: native copper fills ten
    // texels of sixteen, fibre fills all sixteen. Sized by the
    // frame they come out nearly two to one; sized by the
    // silhouette -- which is what `held_scale` does -- they are the
    // same thing in the hand.
    use crate::engine::item_model::ItemModel;

    let mut widths = Vec::new();
    for (texture, name) in [
        ("metal/native_copper.png", "native_copper"),
        ("tools/flint.png", "flint"),
        ("plants/fiber.png", "fiber"),
    ] {
        let bytes = crate::embedded::texture(texture).expect("a picture this build ships");
        let sprite = image::load_from_memory(bytes).expect("a PNG").to_rgba8();
        let model = ItemModel::from_image(&sprite);
        let block = primitive_shared::types::ALL_BLOCK_IDS
            .iter()
            .find(|(_, other)| *other == name)
            .map(|&(id, _)| id)
            .expect("a block this build knows");
        let [w, h] = model.silhouette();
        widths.push(w.max(h) * held_scale(block, &model));
    }
    let low = widths.iter().copied().fold(f32::MAX, f32::min);
    let high = widths.iter().copied().fold(f32::MIN, f32::max);
    assert!(
        high - low < 1e-4,
        "carried materials come out {low:.3} to {high:.3} wide: the margins are deciding"
    );
}

/// The one thing the picture has to be for the pose above to be
/// legal to build: a shaft from one corner of the tile to the
/// other, with the head at the top-right end.
///
/// **`spear_transform` lays the drawing along its own bounding
/// diagonal**, so a spear redrawn upright, or flipped, or with the
/// point at the bottom, would come out held by the head with the
/// butt towards the animal -- a fault nothing else here could
/// notice, because every quad would still be exactly where the
/// arithmetic put it. This is the assumption written down where a
/// redrawn sprite trips over it.
#[test]
fn a_spear_is_drawn_corner_to_corner_with_its_head_at_the_top() {
    let bytes = crate::embedded::texture("tools/flint_spear.png")
        .expect("a picture this build ships");
    let sprite = image::load_from_memory(bytes).expect("a PNG").to_rgba8();
    let (w, h) = (sprite.width(), sprite.height());
    let drawn = |x: u32, y: u32| sprite.get_pixel(x, y).0[3] >= 128;

    // Corner to corner: something is drawn in the bottom-left
    // quarter of the tile and something in the top-right one.
    let corner = |x0: u32, y0: u32| {
        (y0..y0 + h / 4).any(|y| (x0..x0 + w / 4).any(|x| drawn(x, y)))
    };
    assert!(corner(0, h - h / 4), "nothing is drawn at the butt end of the tile");
    assert!(corner(w - w / 4, 0), "nothing is drawn at the point end of the tile");

    // ...and the top-right end is the fat one, which is what says
    // the head is there and not at the other end.
    let count = |x0: u32, y0: u32| {
        (y0..y0 + h / 3)
            .flat_map(|y| (x0..x0 + w / 3).map(move |x| (x, y)))
            .filter(|&(x, y)| drawn(x, y))
            .count()
    };
    let head = count(w - w / 3, 0);
    let butt = count(0, h - h / 3);
    assert!(
        head > butt,
        "the butt end of the spear ({butt} texels) is drawn fatter than the head ({head}): \
         the pose would hold it backwards"
    );
}

/// **A drawn bow is upright beside the line of sight, its string comes
/// back towards the eye with the draw, and the arrow on it points away
/// to just right of the crosshair** -- in the right hand, where everything
/// else held is ("лук со стрелой должны быть справа"). It was the picture square to the
/// eye, a bow seen from beside the archer, its painted string straight
/// whatever the draw.
#[test]
fn a_drawn_bow_stands_by_the_crosshair_with_its_string_back_to_the_eye_and_its_arrow_pointing_away() {
    use primitive_shared::arms::BLOCK_BOW;
    let projection = Mat4::perspective_rh(70f32.to_radians(), 16.0 / 9.0, 0.01, 4.0);
    let bytes = crate::embedded::texture("arms/bow.png").expect("a picture this build ships");
    let image = image::load_from_memory(bytes).expect("a PNG").to_rgba8();
    let model = crate::engine::item_model::ItemModel::from_image(&image);
    let parts = crate::engine::item_model::BowParts::from_image(&image).expect("a bow with a string");
    let mut hand = Hand::new();
    let fingers = |hand: &Hand| {
        let frame = hand.bow_transform(Mat4::IDENTITY, BLOCK_BOW, &model, Some(&parts));
        let [upper, lower] = parts.nocks;
        let nock = |n: [f32; 2]| frame.transform_point3(Vec3::new(n[0], n[1], 0.0));
        let pull = hand.draw * BOW_PULL;
        let at = frame.transform_point3(parts.nock_point(pull));
        let [bx, by] = crate::engine::item_model::BOW_BELLY_AXIS;
        let point = frame.transform_point3(parts.nock_point(pull) + Vec3::new(bx, by, 0.0) * arrow_on_string(&parts));
        (nock(upper), nock(lower), at, point)
    };
    for _ in 0..30 {
        hand.set_arms(Some(0.1), None, 1.0 / 60.0);
    }
    let (_, _, early, _) = fingers(&hand);
    for _ in 0..30 {
        hand.set_arms(Some(1.0), None, 1.0 / 60.0);
    }
    let (upper, lower, full, point) = fingers(&hand);
    assert!(upper.y - lower.y > 0.4, "the bow is not upright: nocks at {upper} and {lower}");
    assert!(full.z > early.z + 0.15, "a full draw brought the string from {early} only to {full}");
    assert!(full.z > upper.z + 0.15, "the string at {full} is not back past the nocks at {upper}");
    let (fingers_on_screen, point_on_screen) = (projection.project_point3(full), projection.project_point3(point));
    assert!(point.z < full.z - 0.3, "the arrow points from {full} to {point}, not away");
    assert!(point_on_screen.x > 0.0 && point_on_screen.x < 0.6, "the arrow's point is drawn at {point_on_screen}");
    assert!(point_on_screen.y < 0.0 && point_on_screen.y > -0.5, "the arrow's point is drawn at {point_on_screen}");
    assert!(fingers_on_screen.y < point_on_screen.y, "the arrow runs down towards the eye from {point_on_screen} to {fingers_on_screen}");
    // **Along the line of sight**, so it is drawn pointing at the
    // crosshair: it was turned a third of a right angle off it.
    let shot = (point - full).normalize();
    assert!(shot.z < -0.999, "the arrow on the string points {shot}, not down the line of sight");
}

/// **A drawn bow fits the frame at every stage of the draw and keeps off
/// the crosshair**: both tips, the grip and the fingers on the screen in
/// a square-ish window and a wide one, and nothing of it within a tenth of
/// the frame's width of the middle. The hand has its own projection
/// (`HAND_FOV_Y`), so the world's field of view -- 70 or 90 -- does not
/// move it.
#[test]
fn a_drawn_bow_fits_the_frame_at_every_stage_and_leaves_the_crosshair_clear() {
    use primitive_shared::arms::BLOCK_BOW;
    let bytes = crate::embedded::texture("arms/bow.png").expect("a picture this build ships");
    let image = image::load_from_memory(bytes).expect("a PNG").to_rgba8();
    let model = crate::engine::item_model::ItemModel::from_image(&image);
    let parts = crate::engine::item_model::BowParts::from_image(&image).expect("a bow with a string");
    for aspect in [4.0 / 3.0, 16.0 / 9.0] {
        let projection = Mat4::perspective_rh(70f32.to_radians(), aspect, 0.01, 4.0);
        for draw in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let mut hand = Hand::new();
            for _ in 0..30 {
                hand.set_arms(Some(draw), None, 1.0 / 60.0);
            }
            let frame = hand.bow_transform(Mat4::IDENTITY, BLOCK_BOW, &model, Some(&parts));
            let pull = hand.draw * BOW_PULL;
            let [bx, by] = crate::engine::item_model::BOW_BELLY_AXIS;
            let grip = parts.string_middle() + Vec3::new(bx, by, 0.0) * parts.belly;
            let points = [
                Vec3::new(parts.nocks[0][0], parts.nocks[0][1], 0.0),
                Vec3::new(parts.nocks[1][0], parts.nocks[1][1], 0.0),
                grip,
                parts.nock_point(pull),
            ];
            for p in points {
                let s = projection.project_point3(frame.transform_point3(p));
                assert!(s.x.abs() < 0.97 && s.y.abs() < 0.97, "at {aspect} and a draw of {draw}, {p} is drawn at {s}, off the frame");
                assert!(s.x > 0.1, "at {aspect} and a draw of {draw}, {p} is drawn at {s}, over the crosshair or left of it");
            }
        }
    }
}

/// **A held rod points forward and up, and its line hangs from the tip.**
/// "удочка повёрнута не так как надо": it stood up the right edge of the
/// frame, and the line painted beside its tip ran up out of the frame.
/// Measured through the hand's own projection, as the spear is.
#[test]
fn a_held_rod_points_forward_and_up_with_its_line_hanging_from_the_tip() {
    use primitive_shared::types::BLOCK_FISHING_ROD;
    let projection = Mat4::perspective_rh(70f32.to_radians(), 16.0 / 9.0, 0.01, 4.0);
    let bytes = crate::embedded::texture("tools/fishing_rod.png").expect("a picture this build ships");
    let model = crate::engine::item_model::ItemModel::from_image(&image::load_from_memory(bytes).expect("a PNG").to_rgba8());
    let transform = held_transform(Mat4::IDENTITY, BLOCK_FISHING_ROD, &model);
    // Texels of the picture: the butt at column 1 row 14, the tip of the
    // rod at 13, 2, and the line hanging from it down column 14.
    let texel = |x: f32, y: f32| transform.transform_point3(Vec3::new((x + 0.5) / 16.0 - 0.5, 0.5 - (y + 0.5) / 16.0, 0.0));
    let screen = |p: Vec3| projection.project_point3(p);
    let (butt, tip, line) = (texel(1.0, 14.0), texel(13.0, 2.0), texel(14.0, 11.0));
    assert!(tip.z < butt.z - 1.0, "the tip is not away from the eye: butt {butt}, tip {tip}");
    assert!(tip.y > butt.y + 0.8, "the rod does not go up: butt {butt}, tip {tip}");
    let (on_screen, low) = (screen(tip), screen(butt));
    assert!(on_screen.x > 0.0 && on_screen.x < 0.6 && on_screen.y > 0.0 && on_screen.y < 0.8, "the tip is drawn at {on_screen}");
    assert!(low.y < -1.0 || low.x > 1.0, "the butt is in the frame at {low}, where no hand holds it");
    assert!(screen(line).y < on_screen.y - 0.1, "the line runs from the tip at {on_screen} up to {}", screen(line));
    // "повёрнута слишком влево": the tip out to the right of the
    // crosshair, and the line hanging straight down from it, not swung
    // out to the left -- measured in pixels, so across is widened by the
    // frame's shape.
    assert!(on_screen.x > 0.25, "the tip is drawn at {on_screen}, over the crosshair");
    let (top, bottom) = (screen(texel(14.0, 3.0)), screen(texel(14.0, 10.0)));
    let (across, down) = ((bottom.x - top.x) * 16.0 / 9.0, top.y - bottom.y);
    assert!(across.abs() < 0.25 * down, "the line hangs {across} across for {down} down");
}

/// **A held rod is its model, its line hanging straight down from its tip.**
/// "Модель удочки видна только при взгляде вниз, иначе плоская текстура": the
/// rod had no model -- in every fist it was its icon given a texel of
/// thickness (`item_model`), and the screen's fist rolls that plate's face to
/// the eye (`laid_along`'s `hang_down`), so from level to the hand-over it was
/// a picture of a rod with its line painted on. Only the figure's fist under
/// a look past forty degrees showed it from its edge, a stack of thick steps
/// that read as something solid. It is built of boxes now
/// (`assets/models/items/fishing_rod.bbmodel`), and every fist and the ground
/// draw whatever `TextureManager::item_model` holds -- which is the model for
/// any row that has one.
///
/// Held as the screen's fist holds it, through the hand's own projection:
/// the model's line runs down the screen from under the tip, not out across
/// it, and the tip is out to the right of the crosshair where the plate's
/// was.
#[test]
fn a_held_rod_is_its_model_with_its_line_hanging_straight_down_from_the_tip() {
    use primitive_shared::types::BLOCK_FISHING_ROD;
    let parts = crate::logic::models::item("fishing_rod").expect("the rod is built of parts, not cut from its picture");
    let model = parts.build(|_| Some(1), |_| true).expect("every picture the rod wears has a layer");
    let transform = held_transform(Mat4::IDENTITY, BLOCK_FISHING_ROD, &model);
    let projection = Mat4::perspective_rh(70f32.to_radians(), 16.0 / 9.0, 0.01, 4.0);
    let screen = |part: &str, top: bool| {
        let part = parts.boxes.iter().find(|b| b.name == part).unwrap_or_else(|| panic!("the rod has no \"{part}\""));
        let x = (part.from[0] + part.to[0]) * 0.5;
        let y = if top { part.to[1] } else { part.from[1] };
        projection.project_point3(transform.transform_point3(part.transform.transform_point3(Vec3::new(x, y, 8.0))))
    };
    let tip = screen("tip", true);
    assert!(tip.x > 0.25 && tip.x < 0.6 && tip.y > 0.0 && tip.y < 0.8, "the rod's tip is drawn at {tip}");
    let (top, bottom) = (screen("line", true), screen("line", false));
    let (across, down) = ((bottom.x - top.x) * 16.0 / 9.0, top.y - bottom.y);
    assert!(down > 0.2, "the line runs {down} down the screen from {top}");
    assert!(across.abs() < 0.25 * down, "the line hangs {across} across for {down} down");
}

/// A spear is held **down the line of sight**, and a tool is not.
///
/// The player's report was that the spear "looks like a stick" --
/// which is exactly what a two-metre shaft posed by the flint axe's
/// grip is: a plank lying across the bottom-right of the frame at
/// one depth. So the property is measured as depth: the two ends of
/// a spear are the better part of a metre apart *along the view
/// axis*, where an axe's plate is nearly flat to the screen.
///
/// Measured through the renderer's own hand projection
/// (`HAND_FOV_Y`, 70 degrees, 16:9) and the shipped picture, so it
/// is the frame's own arithmetic and not a second copy of it.
#[test]
fn a_spear_is_held_down_the_line_of_sight() {
    use crate::engine::item_model::ItemModel;

    let projection = Mat4::perspective_rh(70f32.to_radians(), 16.0 / 9.0, 0.01, 4.0);
    let load = |texture: &str, name: &str| {
        let bytes = crate::embedded::texture(texture).expect("a picture this build ships");
        let sprite = image::load_from_memory(bytes).expect("a PNG").to_rgba8();
        let block = primitive_shared::types::ALL_BLOCK_IDS
            .iter()
            .find(|(_, other)| *other == name)
            .map(|&(id, _)| id)
            .expect("a block this build knows");
        (ItemModel::from_image(&sprite), block)
    };
    let corners = |model: &ItemModel, block| {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        model.append_transformed(
            &mut vertices,
            &mut indices,
            held_transform(Mat4::IDENTITY, block, model),
            0,
            15,
            0,
        );
        vertices
            .iter()
            .map(|v| Vec3::from_array(v.position))
            .collect::<Vec<_>>()
    };

    let (spear, spear_id) = load("tools/flint_spear.png", "flint_spear");
    assert!(
        primitive_shared::types::is_weapon(spear_id),
        "the spear stopped being the thing this pose is chosen by"
    );
    let held = corners(&spear, spear_id);
    let depth = |points: &[Vec3]| {
        let near = points.iter().map(|p| p.z).fold(f32::MIN, f32::max);
        let far = points.iter().map(|p| p.z).fold(f32::MAX, f32::min);
        near - far
    };
    let (axe, axe_id) = load("tools/stone_axe.png", "stone_axe");
    let axe_held = corners(&axe, axe_id);
    println!(
        "spear spans {:.2} of depth, the axe {:.2}",
        depth(&held),
        depth(&axe_held)
    );
    assert!(
        depth(&held) > 3.0 * depth(&axe_held),
        "the spear lies as flat to the screen as an axe does: {:.2} against {:.2}",
        depth(&held),
        depth(&axe_held),
    );

    // Where the two ends land in the frame. The point is the end
    // that is furthest from the eye -- that is what "pointing away"
    // means -- and it has to be up near the crosshair without
    // covering it; the butt has to be down in the corner where a
    // near hand is.
    let point = held
        .iter()
        .copied()
        .fold(held[0], |best, p| if p.z < best.z { p } else { best });
    let butt = held
        .iter()
        .copied()
        .fold(held[0], |best, p| if p.z > best.z { p } else { best });
    let ndc = |p: Vec3| projection.project_point3(p);
    let (point_at, butt_at) = (ndc(point), ndc(butt));
    println!("point lands at {point_at}, butt at {butt_at}");
    assert!(
        point_at.x > 0.12 && point_at.x < 0.55,
        "the point of the spear lands at x={}: over the crosshair, or off the side",
        point_at.x
    );
    assert!(
        point_at.y > -0.05 && point_at.y < 0.35,
        "the point of the spear lands at y={}: not the little above centre it was posed for",
        point_at.y
    );
    assert!(
        butt_at.x > point_at.x && butt_at.y < point_at.y,
        "the butt of the spear is not below and outside its point: {butt_at} against {point_at}",
    );

    // ...and nothing of it crosses the crosshair, which is the
    // constraint every held thing in this file is under.
    for corner in &held {
        let at = ndc(*corner);
        assert!(
            at.x > 0.06,
            "a corner of the spear is drawn at x={}, over what is being aimed at",
            at.x,
        );
    }
}

/// The flat of the picture is turned as far towards the eye as a
/// shaft pointing away allows -- and that roll is *computed*, not
/// chosen.
///
/// **A sprite is a plate one texel thick.** Rolled the wrong way
/// about a shaft that already points down the line of sight it is
/// seen edge-on, which is a spear drawn as a hairline or as nothing
/// at all. There is exactly one best roll and it moves whenever
/// either end of the shaft moves, so it cannot be a number in the
/// file; this checks the derivation against thirty-two rolls of the
/// same plate.
#[test]
fn the_flat_of_the_spear_is_turned_as_far_towards_the_eye_as_the_shaft_allows() {
    use crate::engine::item_model::ItemModel;

    let bytes = crate::embedded::texture("tools/flint_spear.png").expect("a shipped picture");
    let sprite = image::load_from_memory(bytes).expect("a PNG").to_rgba8();
    let model = ItemModel::from_image(&sprite);
    let spear = primitive_shared::types::ALL_BLOCK_IDS
        .iter()
        .find(|(_, name)| *name == "flint_spear")
        .map(|&(id, _)| id)
        .expect("a block this build knows");

    let transform = held_transform(Mat4::IDENTITY, spear, &model);
    // The plate's own normal, carried through the same matrix the
    // quads go through.
    let normal = transform.transform_vector3(Vec3::Z).normalize();
    let along = spear_shaft();
    let middle = (SPEAR_BUTT + SPEAR_POINT) * 0.5;
    let to_eye = -middle.normalize();
    let shown = normal.dot(to_eye).abs();
    assert!(
        (normal.dot(along)).abs() < 1e-3,
        "the plate is not square to its own shaft: the picture would be sheared",
    );
    for step in 0..32 {
        let roll = step as f32 / 32.0 * std::f32::consts::TAU;
        let turned = glam::Quat::from_axis_angle(along, roll) * normal;
        assert!(
            turned.dot(to_eye).abs() <= shown + 1e-3,
            "rolling the spear by {roll:.2} shows {:.3} of the plate where the pose shows {shown:.3}",
            turned.dot(to_eye).abs(),
        );
    }
    println!("the plate faces the eye at {shown:.3} of full");
}

/// A blow with a spear is a **thrust**: every corner of it moves by
/// the same vector, and that vector is along the shaft.
///
/// Two claims, and the second is what makes it a thrust rather than
/// a lunge sideways. The first is what makes it not a swing: a
/// swing is a rotation about a shoulder, so the head of a pick
/// travels much further than its haft, and if the spear ever picked
/// up the arc again this is what would see it. Checked against a
/// pick at the same phases, which is where the contrast comes from.
#[test]
fn a_spear_is_thrust_along_its_own_shaft_and_never_swung() {
    use crate::engine::item_model::ItemModel;

    let load = |texture: &str, name: &str| {
        let bytes = crate::embedded::texture(texture).expect("a picture this build ships");
        let sprite = image::load_from_memory(bytes).expect("a PNG").to_rgba8();
        let block = primitive_shared::types::ALL_BLOCK_IDS
            .iter()
            .find(|(_, other)| *other == name)
            .map(|&(id, _)| id)
            .expect("a block this build knows");
        (ItemModel::from_image(&sprite), block)
    };
    let corners = |hand: &Hand, model: &ItemModel, block| {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        model.append_transformed(
            &mut vertices,
            &mut indices,
            held_transform(hand.pose(block), block, model),
            0,
            15,
            0,
        );
        vertices
            .iter()
            .map(|v| Vec3::from_array(v.position))
            .collect::<Vec<_>>()
    };

    let (spear, spear_id) = load("tools/flint_spear.png", "flint_spear");
    let (pick, pick_id) = load("tools/stone_pickaxe.png", "stone_pickaxe");
    let rest = corners(&Hand::new(), &spear, spear_id);
    let pick_rest = corners(&Hand::new(), &pick, pick_id);
    let along = spear_shaft();

    let mut furthest: f32 = 0.0;
    let mut drawn_back: f32 = 0.0;
    // Twenty-one points of the blow **and the moment it lands**,
    // which is not one of them: the reach is only exact at
    // `LUNGE_HIT`, and a sweep that steps over it measures the
    // curve either side and reports the thrust short.
    let phases = (0..=20)
        .map(|step| step as f32 / 20.0)
        .chain(std::iter::once(LUNGE_HIT));
    for phase in phases {
        // Held at the phase rather than advanced to it: `update`
        // clamps one step to a tenth of a second so a stall cannot
        // throw the arm through a whole blow, which means a single
        // step can never reach the end of one either. See
        // `Hand::freeze`.
        let mut hand = Hand::new();
        hand.freeze(phase);

        let moved: Vec<Vec3> = corners(&hand, &spear, spear_id)
            .iter()
            .zip(rest.iter())
            .map(|(now, was)| *now - *was)
            .collect();
        let first = moved[0];
        for travelled in &moved {
            assert!(
                (*travelled - first).length() < 1e-5,
                "at phase {phase} the spear turned as well as travelled: {travelled} against {first}",
            );
        }
        assert!(
            first.cross(along).length() < 1e-5,
            "at phase {phase} the spear travelled {first}, which is not along its own shaft",
        );
        let reach = first.dot(along);
        furthest = furthest.max(reach);
        drawn_back = drawn_back.min(reach);

        // ...while the pick, at the same phase, is still swinging:
        // its head and its haft do not travel together.
        let pick_moved: Vec<Vec3> = corners(&hand, &pick, pick_id)
            .iter()
            .zip(pick_rest.iter())
            .map(|(now, was)| *now - *was)
            .collect();
        if phase > 0.05 && phase < 0.95 {
            let spread = pick_moved
                .iter()
                .map(|step| (*step - pick_moved[0]).length())
                .fold(0.0, f32::max);
            assert!(
                spread > 1e-3,
                "at phase {phase} the pick moved as one piece: it stopped swinging",
            );
        }
    }
    println!("the spear reached {furthest:.3} out and {drawn_back:.3} back");
    assert!(
        (furthest - LUNGE_REACH).abs() < 1e-3,
        "the thrust reached {furthest} where {LUNGE_REACH} was asked for",
    );
    assert!(
        drawn_back < -0.01,
        "the point was never drawn back before the blow: it is a jab with no load",
    );
}

/// The cut end of the haft is never in the frame, at any moment of
/// a blow.
///
/// **Photographed, and it is the reason `SPEAR_BUTT` is where it
/// is.** There is no arm in this game's view model -- the tool is
/// the whole of it (see `build_into`) -- so a haft that ends inside
/// the frame ends in nothing: a stump of wood hanging in mid-air
/// over the landscape. At rest that never happened, because the
/// butt sat on the corner; a thrust moves the near end through a
/// third of its own depth and the whole of that is travel towards
/// the shaft's vanishing point, so the end came up into the middle
/// of the right-hand side of the screen at full extension.
///
/// Measured in the vertical only, and that is deliberate: the
/// hand's field of view is 70 degrees *vertically* whatever the
/// window's shape (`HAND_FOV_Y`), so "below the bottom edge" is the
/// one claim that holds on an ultrawide as well as on a phone.
#[test]
fn the_cut_end_of_the_haft_never_comes_into_the_frame() {
    use crate::engine::item_model::ItemModel;

    let bytes = crate::embedded::texture("tools/flint_spear.png").expect("a shipped picture");
    let sprite = image::load_from_memory(bytes).expect("a PNG").to_rgba8();
    let model = ItemModel::from_image(&sprite);
    let spear = primitive_shared::types::ALL_BLOCK_IDS
        .iter()
        .find(|(_, name)| *name == "flint_spear")
        .map(|&(id, _)| id)
        .expect("a block this build knows");

    // The vertical half-angle of the hand's projection. A point is
    // below the bottom edge when its height over the eye is less
    // than -tan(35 degrees) times its distance down the view axis.
    let edge = (70f32 / 2.0).to_radians().tan();
    for step in 0..=24 {
        let phase = step as f32 / 24.0;
        let mut hand = Hand::new();
        hand.freeze(phase);
        let transform = held_transform(hand.pose(spear), spear, &model);
        // Where the drawing's own butt corner ended up, and every
        // quad corner within a hand's breadth of it: the end cap
        // and the last of the rim, which is what a player would see
        // as a stump.
        let (low, _) = model.drawn_box();
        let end = transform.transform_point3(Vec3::new(low[0], low[1], 0.0));
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        model.append_transformed(&mut vertices, &mut indices, transform, 0, 15, 0);
        let mut checked = 0;
        for vertex in &vertices {
            let at = Vec3::from_array(vertex.position);
            if (at - end).length() > 0.15 {
                continue;
            }
            checked += 1;
            assert!(
                at.y < -edge * (-at.z),
                "at phase {phase} the end of the haft is drawn at {at}, inside the frame",
            );
        }
        assert!(checked > 0, "the butt of the spear was not found at phase {phase}");
    }
}

/// The thrust leaves rest, loads, drives and settles -- in that
/// order, and it is over when the swing is.
#[test]
fn the_thrust_loads_before_it_drives_and_comes_back_slowly() {
    assert_eq!(lunge_curve(0.0), 0.0);
    assert_eq!(lunge_curve(1.0), 0.0);
    assert!(
        lunge_curve(LUNGE_COCK) < -0.2,
        "the point is not drawn back at all before the blow",
    );
    assert!(
        (lunge_curve(LUNGE_HIT) - 1.0).abs() < 1e-6,
        "the blow does not land at full extension",
    );
    // Half way through, the strike is over and most of the recovery
    // is still to come -- the same asymmetry a swing has.
    assert!(
        lunge_curve(0.5) > 0.7,
        "the spear is home before the blow has been seen",
    );
    assert!(
        lunge_curve(0.85) < 0.15,
        "the recovery is as slow as a stir",
    );
}

/// **A mouthful the server let through goes to the mouth and comes
/// back, in the time a mouthful takes on everybody else's screen**; a
/// block set down is a short reach; a blow is not a gesture.
#[test]
fn eating_brings_the_hand_to_the_mouth_and_back_in_the_time_a_mouthful_takes() {
    let rest = Hand::new().group().transform_point3(ITEM_CENTRE);
    let at = |action: Action, seconds: f32| {
        let mut hand = Hand::new();
        hand.gesture(action);
        let mut left = seconds;
        while left > 0.0 {
            let step = left.min(0.05);
            hand.update(step, false, 0.0, true, None);
            left -= step;
        }
        hand.group().transform_point3(ITEM_CENTRE)
    };
    let eating = at(Action::Eat, crate::logic::player_model::EAT_SECONDS * 0.5);
    assert!(eating.y > rest.y + 0.12 && eating.x < rest.x - 0.2, "the food went to {eating} from {rest}");
    let done = at(Action::Eat, crate::logic::player_model::EAT_SECONDS + 0.05);
    assert!((done - rest).length() < 1e-5, "the hand stayed at the mouth");
    let placing = at(Action::Place, crate::logic::player_model::PLACE_SECONDS * 0.5);
    assert!(placing.z < rest.z - 0.05, "setting a block down did not reach");
    assert!((at(Action::Strike, 0.1) - rest).length() < 1e-5, "a blow was acted out twice");
}

#[test]
fn a_swing_leaves_rest_and_comes_back_to_it() {
    let mut hand = Hand::new();
    assert_eq!(hand.swing(), 0.0, "an idle hand is already swinging");
    hand.strike(None);
    // Through the blow in small steps, watching that it actually
    // travels and that it is over when it says it is.
    let mut peak: f32 = 0.0;
    for _ in 0..40 {
        hand.update(blow_seconds(None) / 20.0, false, 0.0, true, None);
        peak = peak.max(hand.swing());
    }
    assert!(peak > 0.9, "the arm barely moved: peak {peak}");
    assert_eq!(hand.swing(), 0.0, "the arm never came back to rest");
}

#[test]
fn a_heavier_head_takes_longer_to_swing_and_lands_later_in_its_own_blow() {
    use primitive_shared::types::{
        BLOCK_FLINT_KNIFE, BLOCK_IRON_PICKAXE, BLOCK_STONE_AXE,
    };
    // The ladder as a player climbs it: a knapped flake is mostly
    // haft, a ground stone head is a lump of rock, and a cast iron
    // one is what a smith finally spends the ore on. The order is
    // the whole claim -- see `heft`.
    let fist = heft(None);
    let flake = heft(Some(BLOCK_FLINT_KNIFE));
    let stone = heft(Some(BLOCK_STONE_AXE));
    let iron = heft(Some(BLOCK_IRON_PICKAXE));
    assert_eq!(fist, 0.0, "an empty hand weighs {fist}");
    assert!(
        fist < flake && flake < stone && stone < iron,
        "the ladder came out {fist} {flake} {stone} {iron}"
    );
    assert!(iron <= 1.0, "the heaviest head is off the scale at {iron}");

    // ...and the digging rhythm follows it.
    assert!(dig_seconds(Some(BLOCK_IRON_PICKAXE)) > dig_seconds(Some(BLOCK_FLINT_KNIFE)));
    assert!(dig_seconds(Some(BLOCK_IRON_PICKAXE)) > dig_seconds(None));
    // The wind-up and the recovery both grow in *seconds* with what is
    // swung, which is the shape of a heavy swing: slow up, and a long time
    // settling afterwards -- and the wind-up is the server's own
    // (`combat::windup_seconds`), so the head comes down when the blow is
    // taken. A stick is quick and a log slow.
    let windup = |held| blow_seconds(held) * impact_at(held);
    let recovery = |held| blow_seconds(held) * (1.0 - impact_at(held));
    let (stick, log) = (Some(primitive_shared::types::BLOCK_STICK), Some(primitive_shared::types::BLOCK_LOG));
    for held in [None, stick, log, Some(BLOCK_FLINT_KNIFE), Some(BLOCK_STONE_AXE)] {
        assert!((windup(held) - primitive_shared::combat::windup_seconds(held)).abs() < 1e-5, "{held:?} comes down off the server's wind-up");
    }
    assert!(windup(log) > windup(stick) && windup(stick) > windup(Some(BLOCK_FLINT_KNIFE)), "a log came up as fast as a stick");
    assert!(recovery(log) > recovery(stick), "the log came home as fast as a stick");
}

#[test]
fn a_blow_lands_exactly_once_and_when_the_arm_is_down() {
    use primitive_shared::types::BLOCK_IRON_PICKAXE;
    // What the camera's recoil is played off. Landing twice is a
    // double kick per swing; landing at the click is the view
    // flinching before the tool arrives.
    let iron = Some(BLOCK_IRON_PICKAXE);
    let mut hand = Hand::new();
    hand.strike(iron);
    let step = 1.0 / 240.0;
    let mut landings = Vec::new();
    let mut elapsed = 0.0;
    for _ in 0..400 {
        hand.update(step, false, 0.0, true, iron);
        elapsed += step;
        if let Some(heft) = hand.take_landed() {
            landings.push((elapsed, heft));
        }
    }
    assert_eq!(landings.len(), 1, "a blow landed {} times", landings.len());
    let (at, weight) = landings[0];
    let wanted = blow_seconds(iron) * impact_at(iron);
    assert!(
        (at - wanted).abs() <= step * 2.0,
        "the blow landed at {at}s against an arm that is down at {wanted}s"
    );
    assert_eq!(weight, heft(iron), "the blow forgot what struck it");
    assert!(hand.take_landed().is_none(), "one blow was taken twice");
}

#[test]
fn a_blow_that_landed_during_a_stall_is_still_reported() {
    // A dropped frame is the one time a player actually notices the
    // view not flinching, so a landing swallowed by a long `dt`
    // would be the bug this is for.
    // A step is clamped to a tenth of a second, so the stall that crosses
    // the head's arrival is the third.
    let mut hand = Hand::new();
    hand.strike(None);
    hand.update(1.0, false, 0.0, true, None);
    hand.update(1.0, false, 0.0, true, None);
    assert!(hand.take_landed().is_none(), "a fist came down before its wind-up was over");
    hand.update(1.0, false, 0.0, true, None);
    assert!(hand.take_landed().is_some(), "the stall swallowed the blow");
}

#[test]
fn the_blow_lands_early_and_recovers_late() {
    // The whole difference between a strike and a wave. Half way
    // through the animation the arm should already be most of the
    // way home from an impact that happened near the start.
    assert!(swing_curve(IMPACT, IMPACT) > 0.99, "the blow does not land at the impact");
    assert!(
        swing_curve(IMPACT * 0.5, IMPACT) > 0.6,
        "the strike is too slow to leave rest"
    );
    let third_home = IMPACT + (1.0 - IMPACT) / 3.0;
    assert!(
        swing_curve(third_home, IMPACT) < 0.6,
        "the recovery is as fast as the strike, which reads as a pendulum"
    );
    assert_eq!(swing_curve(0.0, IMPACT), 0.0);
    assert_eq!(swing_curve(1.0, IMPACT), 0.0);
}

#[test]
fn holding_the_button_keeps_the_arm_going() {
    let mut hand = Hand::new();
    let mut moved = 0;
    for _ in 0..60 {
        hand.update(SWING_SECONDS / 20.0, true, 0.0, true, None);
        if hand.swing() > 0.05 {
            moved += 1;
        }
    }
    assert!(
        moved > 40,
        "digging left the arm at rest for most of {} frames",
        60
    );
}

#[test]
fn the_bob_only_answers_to_footfalls() {
    let mut still = Hand::new();
    let mut walking = Hand::new();
    let mut falling = Hand::new();
    for _ in 0..60 {
        still.update(1.0 / 60.0, false, 0.0, true, None);
        walking.update(1.0 / 60.0, false, 4.3, true, None);
        falling.update(1.0 / 60.0, false, 4.3, false, None);
    }
    assert_eq!(still.bob_offset(), Vec3::ZERO, "a standing player bobs");
    assert_eq!(falling.bob_offset(), Vec3::ZERO, "a falling player bobs");
    assert!(
        walking.bob_offset().length() > 0.0,
        "a walking player does not"
    );
    assert!(
        walking.bob_offset().length() < 0.05,
        "the bob is far larger than the hand"
    );
}

#[test]
fn a_stall_cannot_throw_the_arm_through_a_whole_blow() {
    let mut hand = Hand::new();
    hand.strike(None);
    hand.update(10.0, false, 0.0, true, None);
    assert!(hand.swing() > 0.0, "one long frame skipped the entire swing");
}

#[test]
fn a_thrust_on_screen_lasts_exactly_as_long_as_the_spear_is_refused_for() {
    // The player's request, as a property: the spear at rest again is
    // the spear ready again. Stepped a sixtieth at a time the way a
    // frame steps it, and measured to within one step.
    use primitive_shared::types::{BLOCK_FLINT_SPEAR, BLOCK_STONE_PICKAXE};
    let spear = Some(BLOCK_FLINT_SPEAR);
    let refused_for = primitive_shared::combat::swing_seconds(spear);
    assert_eq!(refused_for, 1.0, "a thrust is not the second the player asked for");

    let mut hand = Hand::new();
    hand.strike(spear);
    let step = 1.0 / 60.0;
    let mut lasted = 0.0;
    while hand.swing.is_some() {
        hand.update(step, false, 0.0, true, None);
        lasted += step;
        assert!(lasted < 5.0, "the thrust never ended");
    }
    assert!(
        (lasted - refused_for).abs() <= step + 1e-4,
        "the thrust lasted {lasted}s against a {refused_for}s cooldown"
    );
    // ...and so is every blow: a pick's is its rate, and its blows at a
    // block within a third again of it, which is all the weight of its head
    // is worth.
    let pick = Some(BLOCK_STONE_PICKAXE);
    assert_eq!(blow_seconds(pick), primitive_shared::combat::swing_seconds(pick));
    assert!(
        dig_seconds(pick) > blow_seconds(pick) && dig_seconds(pick) < blow_seconds(pick) * (1.0 + HEFT_SLOWS) + 1e-6,
        "a stone pick works at {}s a blow against its swing's {}s",
        dig_seconds(pick),
        blow_seconds(pick)
    );
}

#[test]
fn a_thrust_lands_when_its_point_is_furthest_out() {
    use primitive_shared::types::BLOCK_FLINT_SPEAR;
    let spear = Some(BLOCK_FLINT_SPEAR);
    let hit = impact_seconds(spear);
    let mut hand = Hand::new();
    hand.strike(spear);
    // In steps, because one step is clamped to a tenth of a second.
    for _ in 0..50 {
        hand.update(hit / 50.0, false, 0.0, true, None);
    }
    assert!(
        (hand.lunge() - 1.0).abs() < 1e-3,
        "the blow is sent at {} of full extension, not at the point's furthest",
        hand.lunge()
    );
    // ...and a punch lands off its own wind-up, a quarter of a second.
    let punch = impact_seconds(None);
    assert!(punch > 0.2 && punch < 0.3, "a punch lands {punch}s after the click");
}

#[test]
fn a_click_during_a_thrust_starts_nothing_and_queues_nothing() {
    use primitive_shared::types::BLOCK_FLINT_SPEAR;
    let spear = Some(BLOCK_FLINT_SPEAR);
    let start = Instant::now();
    let at = |seconds: f32| start + Duration::from_secs_f32(seconds);
    let mut strikes = Strikes::default();

    assert_eq!(
        strikes.frame(at(0.0), true, spear),
        Beat { starts: true, lands: false },
        "the click did not start a thrust, or landed it before the point was out"
    );
    // The button held -- which is a click every frame -- all through it.
    let hit = impact_seconds(spear);
    let (mut landed, mut t) = (0, 0.0);
    while t < 0.95 {
        t += 1.0 / 60.0;
        let beat = strikes.frame(at(t), true, spear);
        assert!(!beat.starts, "a second thrust started {t}s into the first");
        if beat.lands {
            landed += 1;
            assert!(
                (t - hit).abs() <= 1.0 / 60.0 + 1e-4,
                "the thrust landed at {t}s, and its point was out at {hit}s"
            );
        }
    }
    assert_eq!(landed, 1, "one thrust landed {landed} times");
    // Let go before the second was up: nothing had been waiting.
    assert_eq!(strikes.frame(at(1.2), false, spear), Beat::default(), "a click from inside the thrust was queued");
    // ...and the next click is a thrust at once.
    assert!(strikes.frame(at(1.3), true, spear).starts, "a spear ready again did not thrust");
}

#[test]
fn a_punch_lands_off_its_wind_up_and_a_spear_put_away_mid_thrust_lands_nothing() {
    use primitive_shared::types::BLOCK_FLINT_SPEAR;
    let start = Instant::now();
    let at = |seconds: f32| start + Duration::from_secs_f32(seconds);

    // "Удар срабатывает в конце замаха, а не в момент нажатия."
    let mut fist = Strikes::default();
    assert_eq!(fist.frame(at(0.0), true, None), Beat { starts: true, lands: false });
    assert!(fist.winding(Beat { starts: true, lands: false }, None), "the server is not told a punch is drawn back");
    let lands = impact_seconds(None);
    assert_eq!(fist.frame(at(lands - 0.02), false, None), Beat::default(), "the punch landed before it came down");
    assert_eq!(fist.frame(at(lands + 0.001), false, None), Beat { starts: false, lands: true });

    let spear = Some(BLOCK_FLINT_SPEAR);
    let mut strikes = Strikes::default();
    assert!(strikes.frame(at(0.0), true, spear).starts);
    assert_eq!(
        strikes.frame(at(0.2), true, None),
        Beat::default(),
        "a bare hand swapped in mid-thrust punched before a fist's rate allowed"
    );
    assert_eq!(
        strikes.frame(at(0.5), false, spear),
        Beat::default(),
        "a thrust abandoned by spinning the wheel still landed"
    );
}

#[test]
fn winding_names_the_face_it_points_at() {
    assert_eq!(nearest_face(Vec3::Y), 0);
    assert_eq!(nearest_face(-Vec3::Y), 1);
    assert_eq!(nearest_face(Vec3::X), 2);
    assert_eq!(nearest_face(-Vec3::X), 3);
    assert_eq!(nearest_face(Vec3::Z), 4);
    assert_eq!(nearest_face(-Vec3::Z), 5);
    // A cube rotated off the axes still has to answer.
    assert_eq!(nearest_face(Vec3::new(0.9, 0.3, 0.2)), 2);
}

#[test]
fn the_forearm_samples_nothing() {
    // The arm has no texture, and a layer index that got as far as
    // the sampler would draw grass on it.
    for v in build(&Hand::new(), true, None) {
        assert_eq!(v.packed >> 16, UNTEXTURED, "the arm asked for a texture");
    }
}

#[test]
fn the_vertex_is_the_size_the_pipeline_expects() {
    assert_eq!(std::mem::size_of::<HandVertex>(), 40);
}

/// **The report**: "у предметов нету 3д модели только блок или
/// текстура". A barrel was held as the sprite cut from its icon, and a
/// table -- with no icon -- as a cube of planks. Held, each is the model
/// the world stands it as: every quad of `mesh::carried_model` and
/// nothing else, and neither the cube's six faces nor a plate.
#[test]
fn a_block_with_a_model_of_its_own_is_held_as_that_model() {
    use primitive_shared::types::{BLOCK_BARREL, BLOCK_BED, BLOCK_JUG, BLOCK_TABLE};
    for block in [BLOCK_BARREL, BLOCK_JUG, BLOCK_TABLE, BLOCK_BED] {
        let (mut model, mut model_indices) = (Vec::new(), Vec::new());
        assert!(crate::engine::mesh::carried_model(block, &layers(), &mut model, &mut model_indices));
        let held = build(&Hand::new(), true, Some(block));
        assert_eq!(
            held.len(),
            model.len(),
            "{} is held as {} corners where its model has {}",
            primitive_shared::types::block_name(block),
            held.len(),
            model.len()
        );
        assert!(held.len() > 24, "a model of one box is a cube");
    }
    // ...and a block that is a cube in the world is still one in the hand.
    assert_eq!(build(&Hand::new(), true, Some(primitive_shared::types::BLOCK_STONE)).len(), 24);
}

#[test]
fn a_rod_goes_back_as_far_as_the_throw_is_wound_and_whips_forward_past_level_and_home() {
    let rod = primitive_shared::types::BLOCK_FISHING_ROD;
    let mut hand = Hand::new();
    let tip = |hand: &Hand| hand.pose(rod).transform_point3(ITEM_CENTRE);
    let rest = tip(&hand);
    // Half a wind-up is half as far back as a whole one: the arm is the
    // gauge.
    for _ in 0..60 {
        hand.wind_rod(Some(0.5), 1.0 / 60.0);
    }
    let half = hand.rod_pitch();
    for _ in 0..60 {
        hand.wind_rod(Some(1.0), 1.0 / 60.0);
    }
    let full = hand.rod_pitch();
    assert!((full - ROD_WIND_PITCH).abs() < 0.01, "a full wind-up is {full}, not {ROD_WIND_PITCH}");
    assert!((half - full / 2.0).abs() < 0.02, "half a wind-up drew the rod back {half} of {full}");
    assert!(tip(&hand).y > rest.y + 0.05, "a rod drawn back did not go up over the shoulder");
    // Let go: it starts from where it was, goes past level, and comes
    // home when the throw is over.
    hand.cast_rod();
    assert!((hand.rod_pitch() - full).abs() < 1e-4, "the throw jumped the rod from {full} to {}", hand.rod_pitch());
    let mut furthest = f32::MAX;
    let mut t = 0.0;
    while t < ROD_WHIP_SECONDS + 0.1 {
        hand.update(1.0 / 60.0, false, 0.0, true, None);
        hand.wind_rod(None, 1.0 / 60.0);
        furthest = furthest.min(hand.rod_pitch());
        t += 1.0 / 60.0;
    }
    assert!(furthest < -0.3, "the throw never carried the rod past level (at most {furthest})");
    assert!(hand.rod_pitch().abs() < 1e-4, "the rod did not come home after the throw");
    assert!((tip(&hand) - rest).length() < 1e-4, "the hand is not where it started");
    // ...and nothing else in the hand turns with a rod's wind-up.
    let mut wound = Hand::new();
    wound.wind_rod(Some(1.0), 1.0);
    let stone = primitive_shared::types::BLOCK_STONE;
    assert_eq!(wound.pose(stone), Hand::new().pose(stone), "a stone in hand was drawn back like a rod");
}

/// A float in `phase`, `since` seconds into it.
fn float_in(phase: crate::logic::fishing::Phase, since: f32, strain: f32, run: f32) -> crate::logic::fishing::Float {
    crate::logic::fishing::Float {
        at: (0, 20, 0),
        slot: 0,
        fish_before: 0,
        age: since,
        phase,
        strain,
        liveliness: 0.5,
        since,
        run,
    }
}

#[test]
fn the_rod_in_the_hand_trembles_nods_strikes_and_bows_with_the_line() {
    use crate::logic::fishing::Phase;
    let rod = primitive_shared::types::BLOCK_FISHING_ROD;
    let tip = |hand: &Hand| hand.pose(rod).transform_point3(ITEM_CENTRE);
    let rest = tip(&Hand::new());
    let mut hand = Hand::new();
    // The tremble is small and never still: it moves the tip, and less
    // than anything that means "strike".
    let mut widest: f32 = 0.0;
    let mut t = 0.0;
    while t < 1.0 {
        hand.feel_line(Some(&float_in(Phase::Nibbling, t, 0.0, 0.0)));
        widest = widest.max(hand.line_pitch().abs());
        t += 1.0 / 60.0;
    }
    assert!(widest > 0.004 && widest < 0.03, "the tremble turned the rod {widest}");
    // The dip nods the tip down, and the take further.
    hand.feel_line(Some(&float_in(Phase::Dipping, 0.5, 0.0, 0.0)));
    let dip = hand.line_pitch();
    hand.feel_line(Some(&float_in(Phase::Taking, 0.5, 0.0, 0.0)));
    let take = hand.line_pitch();
    assert!(dip < -widest && take < dip, "the tip did not go down with the float: dip {dip}, take {take}");
    assert!(tip(&hand).y < rest.y, "the take did not pull the tip towards the water");
    // A strike jerks it up, and it comes back.
    hand.feel_line(None);
    hand.strike_rod();
    let mut highest: f32 = 0.0;
    for _ in 0..40 {
        hand.update(1.0 / 60.0, false, 0.0, true, Some(rod));
        highest = highest.max(hand.line_pitch());
    }
    assert!(highest > 0.3, "the strike lifted the rod {highest}");
    assert!(hand.line_pitch().abs() < 1e-4, "the rod did not come back down after the strike");
    // Playing a fish: raised, and the harder the strain the further the
    // tip is hauled back down -- the rod bowing -- and a run pulls it aside.
    hand.feel_line(Some(&float_in(Phase::Fighting, 0.0, 0.1, 0.0)));
    let slack = hand.line_pitch();
    hand.feel_line(Some(&float_in(Phase::Fighting, 0.0, 0.9, 0.0)));
    let taut = hand.line_pitch();
    assert!(slack > 0.2, "a fish on and the rod not raised: {slack}");
    assert!(taut < slack - 0.15, "the strain did not bow the rod: {slack} slack, {taut} taut");
    hand.feel_line(Some(&float_in(Phase::Fighting, 1.0, 0.5, 1.0)));
    assert!(hand.line_sway().abs() > 0.05, "a running fish did not pull the rod aside");
    // Nothing but a rod feels the line.
    let stone = primitive_shared::types::BLOCK_STONE;
    assert_eq!(hand.pose(stone), Hand::new().pose(stone), "a stone in hand bowed to a fish");
}

/// How far a pose of the hand is turned from another, in degrees.
fn turned(a: Mat4, b: Mat4) -> f32 {
    let q = glam::Quat::from_mat3(&glam::Mat3::from_mat4(a * b.inverse()));
    (2.0 * q.w.abs().clamp(0.0, 1.0).acos()).to_degrees()
}

/// **The player's own hand at work, frame by frame**: how far from rest
/// the pick is turned at the most, the most it turns in one frame, how
/// many pictures of it a second are drawn -- `HAND_ON_THE_CLOCK=1` asks how
/// many the old rule drew, when the hand's buffer was built on
/// `dynamic_rebuild_due` -- and what one 200 ms frame does.
///
/// ```text
/// cargo test -p primitive_client --lib \
///     what_the_hand_does_frame_by_frame -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a measurement"]
fn what_the_hand_does_frame_by_frame() {
    use primitive_shared::types::{BLOCK_IRON_PICKAXE, BLOCK_STONE_PICKAXE};
    for held in [BLOCK_STONE_PICKAXE, BLOCK_IRON_PICKAXE] {
        for fps in [60.0f32, 144.0] {
            let rest = Hand::new().pose(held);
            let mut hand = Hand::new();
            let (mut most, mut jump, mut pictures, mut frames) = (0.0f32, 0.0f32, 0u32, 0u32);
            let mut last = rest;
            let gate = Instant::now();
            let mut last_rebuild = None;
            let mut shown = None;
            for index in 0..(fps as u32 * 3) {
                hand.update(1.0 / fps, true, 0.0, true, Some(held));
                let pose = hand.pose(held);
                most = most.max(turned(pose, rest));
                jump = jump.max(turned(pose, last));
                last = pose;
                let now = gate + Duration::from_secs_f32(index as f32 / fps);
                let on_the_clock = std::env::var("HAND_ON_THE_CLOCK").is_ok();
                if !on_the_clock || crate::dynamic_rebuild_due(false, false, last_rebuild, now) {
                    last_rebuild = Some(now);
                    pictures += u32::from(shown != Some(pose));
                    shown = Some(pose);
                }
                frames += 1;
            }
            // ...and one frame of a fifth of a second in the middle of a blow.
            let before = hand.pose(held);
            hand.update(0.2, true, 0.0, true, Some(held));
            let stall = turned(hand.pose(held), before);
            println!(
                "[hand] {held} at {fps} fps: turned at most {most:.1} degrees from rest, at most {jump:.1} in a frame, {:.0} pictures a second of {fps}, a 200 ms frame turns it {stall:.1}",
                pictures as f32 / (frames as f32 / fps)
            );
        }
    }
}

/// **The arrow leaves the string at the nock.** It was laid parallel to
/// the stave a plate and a half off its plane all along, nock included:
/// from the eye, a third of a block away, the shaft stood a hand's width
/// beside the string it was meant to be on -- "стрела рисуется вне лука".
#[test]
fn a_drawn_arrow_is_on_the_string_at_the_fingers() {
    use primitive_shared::arms::BLOCK_BOW;
    let image = image::load_from_memory(crate::embedded::texture("arms/bow.png").expect("shipped")).expect("a PNG").to_rgba8();
    let model = crate::engine::item_model::ItemModel::from_image(&image);
    let parts = crate::engine::item_model::BowParts::from_image(&image).expect("a bow with a string");
    let arrow_image =
        image::load_from_memory(crate::embedded::texture("arms/flint_arrow.png").expect("shipped")).expect("a PNG").to_rgba8();
    let arrow = crate::engine::item_model::ItemModel::from_image(&arrow_image);
    for draw in [0.3, 0.6, 1.0] {
        let mut hand = Hand::new();
        for _ in 0..30 {
            hand.set_arms(Some(draw), None, 1.0 / 60.0);
        }
        let frame = hand.bow_transform(Mat4::IDENTITY, BLOCK_BOW, &model, Some(&parts));
        let pull = hand.draw * BOW_PULL;
        let fingers = frame.transform_point3(parts.nock_point(pull));
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        parts.append_drawn(frame, pull, 0, Some((&arrow, 1, arrow_on_string(&parts), 1.0)), 15, 0, &mut vertices, &mut indices);
        let skip = parts.stave.quads.len() * 4 + 2 * parts.string.quads.len() * 4;
        let nearest = vertices[skip..]
            .iter()
            .map(|v| (Vec3::from_array(v.position) - fingers).length())
            .fold(f32::MAX, f32::min);
        assert!(nearest < 0.03, "at a draw of {draw} the arrow is {nearest} from the fingers on the string");
    }
}

/// **With the body holding it, the view model does not draw it as well.**
/// The tool in the body's fist and the old picture in the corner of the
/// frame were two of it ("старую руку из угла экрана убрать"). The fishing
/// rod stays the view model's: its line and float hang from that tip.
#[test]
fn what_the_body_holds_is_not_drawn_again_in_the_corner_of_the_frame() {
    use primitive_shared::types::{BLOCK_FISHING_ROD, BLOCK_STONE_AXE};
    let layers = crate::engine::texture::FaceLayers::empty_for_test();
    let drawn = |hand: &Hand, held| {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        hand.build_into(true, Some(held), &layers, None, (15, 0), None, &mut vertices, &mut indices);
        vertices.len()
    };
    let hand = Hand::new();
    assert!(drawn(&hand, BLOCK_STONE_AXE) > 0, "the view model drew no axe without a body: the test is testing nothing");
    hand.set_body_holds(true);
    assert_eq!(drawn(&hand, BLOCK_STONE_AXE), 0, "the axe the body holds was drawn in the corner too");
    assert!(drawn(&hand, BLOCK_FISHING_ROD) > 0, "the rod, which the body does not hold, was not drawn");
}

/// **The arms come up for work and go down after it** ("руки в покое
/// должны быть опущены"): nothing to do, they are let down; a blow lifts
/// them within a few frames; a few seconds after the last blow ends they
/// are down again.
#[test]
fn the_arms_come_up_for_a_blow_and_go_down_after_it() {
    let axe = Some(primitive_shared::types::BLOCK_STONE_AXE);
    let mut hand = Hand::new();
    let frame = 1.0 / 60.0;
    for _ in 0..60 {
        hand.update(frame, false, 0.0, true, axe);
    }
    assert!(hand.body_motion(axe).ready < 0.01, "standing idle the arms are up at {}", hand.body_motion(axe).ready);
    hand.strike(axe);
    for _ in 0..12 {
        hand.update(frame, false, 0.0, true, axe);
    }
    assert!(hand.body_motion(axe).ready > 0.8, "a fifth of a second into a blow the arms are only {} up", hand.body_motion(axe).ready);
    for _ in 0..150 {
        hand.update(frame, false, 0.0, true, axe);
    }
    assert!(hand.body_motion(axe).ready < 0.05, "three seconds after a blow the arms are still {} up", hand.body_motion(axe).ready);
}

/// **A blow knows what it met**: aimed at a trunk when the head arrives, it
/// is a chop that bit (and the view is told, once); swung at air, nothing
/// is told and the arm carries through.
#[test]
fn a_chop_that_meets_a_trunk_is_told_once_and_one_into_air_is_not() {
    use primitive_shared::blocks::Work;
    let axe = Some(primitive_shared::types::BLOCK_STONE_AXE);
    let frame = 1.0 / 60.0;
    for (aim, bites) in [(Some(Work::Wood), true), (None, false)] {
        let mut hand = Hand::new();
        hand.aim(aim);
        hand.strike(axe);
        let mut told = 0;
        let mut met = None;
        for _ in 0..40 {
            hand.update(frame, false, 0.0, true, axe);
            told += usize::from(hand.take_chop().is_some());
            if let Some(stroke) = hand.body_motion(axe).stroke.filter(|s| s.phase > s.impact) {
                met = Some(stroke.target);
            }
        }
        assert_eq!(told, usize::from(bites), "aimed at {aim:?}, the view was told of {told} chops");
        assert_eq!(met, Some(aim), "aimed at {aim:?}, the blow met {met:?}");
    }
}

/// **A bow held at full draw shakes, and only once it has been held a
/// while**: a second at full draw is steady, the longest hold shakes the
/// fist by about `BOW_SHIVER`, and the shake moves from frame to frame
/// rather than sitting the bow somewhere else.
#[test]
fn a_full_draw_held_long_shakes_the_bow_and_a_short_one_does_not() {
    let mut hand = Hand::new();
    let dt = 1.0 / 60.0;
    for _ in 0..50 {
        hand.set_arms(Some(1.0), None, dt);
    }
    assert_eq!(hand.bow_shiver(), Vec3::ZERO, "most of a second at full draw already shook");
    let mut seen = Vec::new();
    for _ in 0..(5.0 / dt) as usize {
        hand.set_arms(Some(1.0), None, dt);
        seen.push(hand.bow_shiver());
    }
    let late = &seen[seen.len() - 30..];
    let widest = late.iter().map(|s| s.length()).fold(0.0f32, f32::max);
    assert!(widest > BOW_SHIVER * 0.5 && widest <= BOW_SHIVER * 1.3, "the longest hold shook the fist {widest}");
    let moved = late.windows(2).map(|w| (w[1] - w[0]).length()).fold(0.0f32, f32::max);
    assert!(moved > BOW_SHIVER * 0.2, "the fist sat still off its place: a tilt, not a tremble");
    // A half draw is not a held draw.
    let mut half = Hand::new();
    for _ in 0..600 {
        half.set_arms(Some(0.5), None, dt);
    }
    assert_eq!(half.bow_shiver(), Vec3::ZERO, "a bow held half drawn shook");
}

/// **A loosed bow jumps forward and comes back**: the kick is whole the
/// frame the string goes, falls every frame after, and is gone by the time
/// the bow is let down -- the body's bow is handed it (`BodyBow::kick`).
#[test]
fn a_loosed_bow_jumps_forward_and_settles() {
    let mut hand = Hand::new();
    let dt = 1.0 / 60.0;
    for _ in 0..60 {
        hand.set_arms(Some(1.0), None, dt);
    }
    assert_eq!(hand.bow_kick(), 0.0, "a bow kicked before it was loosed");
    hand.loose();
    let bow = primitive_shared::arms::BLOCK_BOW;
    assert_eq!(hand.body_motion(Some(bow)).bow.map(|b| b.kick), Some(1.0), "the body's bow was not told of the shot");
    let mut last = 1.0;
    for _ in 0..20 {
        hand.set_arms(None, None, dt);
        let kick = hand.bow_kick();
        assert!(kick < last || kick == 0.0, "the kick grew back: {last} then {kick}");
        last = kick;
    }
    assert_eq!(hand.bow_kick(), 0.0, "a third of a second on, the bow was still jumping");
}

#[test]
fn drawing_again_during_recoil_shows_the_new_arrow_immediately() {
    use primitive_shared::arms::{BLOCK_BOW, BLOCK_FLINT_ARROW};
    let mut hand = Hand::new();
    let dt = 1.0 / 60.0;
    hand.set_arms(Some(1.0), None, dt);
    hand.loose();
    hand.set_arms(None, None, dt);
    assert!(hand.bow_kick() > 0.0);
    hand.nock(Some(BLOCK_FLINT_ARROW));
    hand.set_arms(Some(0.25), None, dt);
    let bow = hand.body_motion(Some(BLOCK_BOW)).bow.unwrap();
    assert_eq!(bow.arrow, Some(BLOCK_FLINT_ARROW));
    assert_eq!(bow.draw, 0.25);
    assert_eq!(bow.kick, 0.0);
}

#[test]
fn lowering_a_shield_frees_the_left_hand_on_the_first_draw_frame() {
    use primitive_shared::arms::{BLOCK_BOW, BLOCK_WOODEN_SHIELD};
    let mut hand = super::Hand::new();
    let dt = 1.0 / 60.0;
    hand.set_arms(None, Some(BLOCK_WOODEN_SHIELD), dt);
    assert!(hand.body_motion(Some(BLOCK_BOW)).shield);
    hand.set_arms(Some(0.1), None, dt);
    let motion = hand.body_motion(Some(BLOCK_BOW));
    assert!(!motion.shield && motion.bow.is_some());
}

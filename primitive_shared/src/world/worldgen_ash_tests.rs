use super::tests::chunk_in;
use super::*;

#[test]
fn a_dead_forest_has_ash_in_it_and_a_live_one_does_not() {
    // What makes a dead forest read as a *burnt* one rather than as
    // a wood somebody forgot to put leaves on.
    let gen = WorldGen::new(7);
    // Six chunks rather than the first one: ash lies in drifts (see
    // `ashy`), and a single dead-forest chunk can honestly fall
    // between two of them -- which is the drifting doing its job
    // and not the ash being missing.
    let dead = super::tests::chunks_in(&gen, Biome::DeadForest, 6);
    assert!(!dead.is_empty(), "no dead forest anywhere");
    let ash: usize = dead.iter().map(|c| super::tests::count_of(c, BLOCK_ASH)).sum();
    assert!(ash > 0, "a burnt wood with no ash in it");

    for biome in [Biome::Forest, Biome::Plains, Biome::Taiga] {
        let Some(chunk) = chunk_in(&gen, biome) else {
            continue;
        };
        assert_eq!(
            super::tests::count_of(&chunk, BLOCK_ASH),
            0,
            "ash in a {} that never burned",
            biome.name()
        );
    }
}

#[test]
fn it_lies_in_drifts_rather_than_speckle() {
    // A per-column coin flip would give grey noise, which reads as a
    // dirty texture. The patches have to be big enough to walk
    // across: a run of ash along a line should be tens of columns,
    // not ones.
    let gen = WorldGen::new(1234);
    let mut runs = 0;
    let mut ashy = 0;
    let mut was = false;
    for gx in -2000..2000 {
        let is = gen.ashy(gx, 77);
        ashy += is as i32;
        runs += (is && !was) as i32;
        was = is;
    }
    assert!(ashy > 200, "the field is ash nowhere: {ashy} of 4000");
    assert!(runs > 0);
    assert!(
        ashy / runs.max(1) > 10,
        "runs average {} columns -- that is speckle",
        ashy / runs.max(1)
    );
}

#[test]
fn trees_still_stand_in_it() {
    // The ash is *because* of the wood. A rule that kept trees off
    // it would leave the burnt forest as bare ground with a tree
    // line drawn round every drift.
    let gen = WorldGen::new(7);
    let dead = chunk_in(&gen, Biome::DeadForest).expect("no dead forest anywhere");
    let logs = super::tests::count_of(&dead, BLOCK_LOG);
    assert!(logs > 0, "a burnt wood with no wood in it");
}

#[test]
fn ash_lies_on_the_ground_rather_than_being_it() {
    use crate::types::{can_grow_on, is_collidable, is_flat, BLOCK_DIRT};
    // What changed: ash is a coating now, in the cell above the
    // earth rather than instead of it. So it needs a floor under it
    // like any other flat thing...
    assert!(is_flat(BLOCK_ASH));
    assert!(can_grow_on(BLOCK_ASH, BLOCK_DIRT));
    // ...it is walked through rather than stood on...
    assert!(!is_collidable(BLOCK_ASH));
    // ...and nothing lies on it, because it is not a floor. A stick
    // on ash would be a stick on a coating of powder, hanging over
    // whatever the powder is on.
    assert!(!can_grow_on(BLOCK_STICK, BLOCK_ASH));
    assert!(!can_grow_on(BLOCK_PEBBLE, BLOCK_ASH));
    assert!(!can_grow_on(BLOCK_TALL_GRASS, BLOCK_ASH));
}

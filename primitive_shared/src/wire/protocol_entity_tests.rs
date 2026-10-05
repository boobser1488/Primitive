use super::*;
use crate::types::BLOCK_SAND;

#[test]
fn a_body_on_the_stakes_reaches_the_client_where_it_happened() {
    let message = ServerMessage::Staked { at: (12.5, 64.5, -3.25) };
    let bytes = bincode::serialize(&message).unwrap();
    match bincode::deserialize(&bytes).unwrap() {
        ServerMessage::Staked { at } => assert_eq!(at, (12.5, 64.5, -3.25)),
        other => panic!("wrong message: {other:?}"),
    }
    // Appended last, so no message that shipped before it changed tag.
    let caught = bincode::serialize(&ServerMessage::Caught { species: crate::animals::Species::Deer, size: 1 }).unwrap();
    let tag = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    assert_eq!(tag(&bytes), tag(&caught) + 1, "Staked is not the message after Caught");
}

#[test]
fn entity_snapshots_survive_a_round_trip() {
    let states = vec![EntityState {
        id: 7,
        kind: EntityKind::FallingBlock { block: BLOCK_SAND },
        x: 1.5,
        y: 40.25,
        z: -3.5,
    }];
    let message = ServerMessage::Entities { tick: 99, states };
    let bytes = bincode::serialize(&message).unwrap();
    let decoded: ServerMessage = bincode::deserialize(&bytes).unwrap();

    match decoded {
        ServerMessage::Entities { tick, states } => {
            assert_eq!(tick, 99);
            assert_eq!(states.len(), 1);
            assert_eq!(states[0].id, 7);
            assert_eq!(states[0].kind, EntityKind::FallingBlock { block: BLOCK_SAND });
            assert_eq!(states[0].y, 40.25);
        }
        other => panic!("wrong message: {other:?}"),
    }
}

#[test]
fn two_simulations_counting_from_one_still_never_issue_the_same_id() {
    // The whole point of the source bits. Both counters run over
    // the same range, which is what they did in the world where a
    // falling block and an animal shared a row in the client's
    // entity table.
    for ordinal in 1..1000u64 {
        let block = entity_id(EntitySource::FallingBlock, ordinal);
        let item = entity_id(EntitySource::Item, ordinal);
        let animal = entity_id(EntitySource::Animal, ordinal);
        assert_ne!(block, item);
        assert_ne!(block, animal);
        assert_ne!(item, animal);
    }
}

#[test]
fn an_entity_id_says_which_simulation_made_it() {
    assert_eq!(
        entity_source(entity_id(EntitySource::FallingBlock, 42)),
        Some(EntitySource::FallingBlock)
    );
    assert_eq!(
        entity_source(entity_id(EntitySource::Animal, 42)),
        Some(EntitySource::Animal)
    );
    // A bare count is nobody's -- which is what every id in a save
    // or a log from before the sources existed looks like.
    assert_eq!(entity_source(42), None);
}

#[test]
fn a_source_never_swallows_the_count_it_was_given() {
    // The ordinal has to survive the packing, or two entities from
    // one simulation would collide instead -- the same bug moved
    // rather than fixed.
    let mut seen = std::collections::HashSet::new();
    for ordinal in 1..10_000u64 {
        assert!(
            seen.insert(entity_id(EntitySource::Item, ordinal)),
            "ordinal {ordinal} reused an id"
        );
    }
}

use super::*;
use primitive_shared::trail::Trail;
use primitive_shared::types::BLOCK_STONE;

const SPAWN: (f32, f32, f32) = (0.5, 40.0, 0.5);

#[test]
fn a_name_always_resolves_to_the_same_uuid() {
    // The whole point: a returning player finds their own pack.
    assert_eq!(Uuid::of_name("shamkhan"), Uuid::of_name("shamkhan"));
    assert_eq!(Uuid::of_name("Shamkhan"), Uuid::of_name("shamkhan"));
    assert_ne!(Uuid::of_name("shamkhan"), Uuid::of_name("shamkhan2"));
    assert_ne!(Uuid::of_name(""), Uuid::of_name("a"));
}

/// **A name's UUID is not FNV any more, and a world filed under FNV loads
/// onto the new one** (the audit's A1 note): the old and the new differ for
/// every name, and a profile saved under the old one is found by the new
/// one and written back so.
#[test]
fn a_profile_filed_under_the_old_hash_is_found_under_the_new_and_saved_so() {
    assert_ne!(Uuid::of_name("keeper"), Uuid::legacy_of_name("keeper"));
    let dir = scratch("legacy-uuid");
    let mut profiles = Profiles::new();
    let joined = profiles.restore("keeper", SPAWN, 20.0);
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_STONE, 5);
    profiles.store(joined.uuid, inventory, (3.0, 30.0, 4.0), 0.0, 0.0, 20.0, 20.0, 0, StoredBody::default());
    // Re-filed by hand under the old hash, as a world saved before it was.
    let mut profile = profiles.by_uuid.remove(&joined.uuid).expect("stored");
    profile.uuid = Uuid::legacy_of_name("keeper");
    profiles.by_uuid.insert(profile.uuid, profile);
    profiles.dirty = true;
    profiles.save(&dir).expect("save");

    let mut reloaded = Profiles::new();
    reloaded.load(&dir).expect("load");
    assert!(reloaded.get(Uuid::legacy_of_name("keeper")).is_none(), "still filed under the old hash");
    assert_eq!(reloaded.restore("keeper", SPAWN, 20.0).inventory.count(BLOCK_STONE), 5, "the pack was lost in the move");
    assert_eq!(reloaded.save(&dir).expect("save"), Some(1), "the move was not written back");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_uuid_is_printed_in_the_usual_shape() {
    let text = Uuid::of_name("player").to_string();
    assert_eq!(text.len(), 36, "{text}");
    let groups: Vec<&str> = text.split('-').collect();
    assert_eq!(
        groups.iter().map(|g| g.len()).collect::<Vec<_>>(),
        vec![8, 4, 4, 4, 12],
        "{text}"
    );
    assert!(text.chars().all(|c| c.is_ascii_hexdigit() || c == '-'));
    // Version 5 (a name, hashed by more than FNV), RFC 4122 variant.
    assert!(groups[2].starts_with('5'), "{text}");
    assert!(
        matches!(groups[3].chars().next(), Some('8'..='9' | 'a' | 'b')),
        "{text}"
    );
}

#[test]
fn a_first_visit_starts_at_spawn_with_nothing() {
    let mut profiles = Profiles::new();
    let restored = profiles.restore("newcomer", SPAWN, 20.0);
    assert!(!restored.returning);
    assert_eq!(restored.position, primitive_shared::geometry::wide(SPAWN));
    assert!(restored.inventory.is_empty());
    assert_eq!(restored.health, 20.0);
}

#[test]
fn coming_back_returns_the_pack_and_the_place_of_exit() {
    let mut profiles = Profiles::new();
    let first = profiles.restore("miner", SPAWN, 20.0);

    let mut inventory = Inventory::new();
    inventory.add(BLOCK_STONE, 40);
    profiles.store(first.uuid, inventory, (100.0, 33.0, -50.0), 1.5, -0.2, 12.0, 20.0, 3, StoredBody::default());

    let again = profiles.restore("miner", SPAWN, 20.0);
    assert!(again.returning);
    assert_eq!(again.uuid, first.uuid);
    assert_eq!(again.position, (100.0, 33.0, -50.0));
    assert_eq!(again.inventory.count(BLOCK_STONE), 40);
    assert_eq!(again.health, 12.0);
    assert_eq!(again.selected_slot, 3);
    assert_eq!(again.yaw, 1.5);
}

#[test]
fn logging_out_dead_is_not_a_way_to_stay_dead() {
    let mut profiles = Profiles::new();
    let first = profiles.restore("unlucky", SPAWN, 20.0);
    profiles.store(first.uuid, Inventory::new(), (5.0, 5.0, 5.0), 0.0, 0.0, 0.0, 20.0, 0, StoredBody::default());
    let again = profiles.restore("unlucky", SPAWN, 20.0);
    assert_eq!(again.health, 20.0, "a stored corpse came back as a corpse");
}

#[test]
fn a_player_who_quit_on_the_death_screen_comes_back_at_spawn_and_not_beside_their_pack() {
    let mut profiles = Profiles::new();
    let first = profiles.restore("drowned", SPAWN, 20.0);
    // Died on the sea floor a long way out, and quit rather than
    // pressing respawn. Their pack is lying there.
    let died_at = (900.0, 12.0, -700.0);
    profiles.store(first.uuid, Inventory::new(), died_at, 0.0, 0.0, 0.0, 20.0, 0, StoredBody::default());
    let again = profiles.restore("drowned", SPAWN, 20.0);
    assert!(again.returning);
    assert_eq!(again.health, 20.0);
    assert_eq!(again.position, primitive_shared::geometry::wide(SPAWN), "quitting on the death screen respawned the player where they died");
}

#[test]
fn a_player_saved_down_with_a_full_pack_is_told_where_their_body_lies() {
    // The server crashed while they were on the ground: the last
    // autosave has no health in it and everything still in the pack.
    let mut profiles = Profiles::new();
    let first = profiles.restore("crashed", SPAWN, 20.0);
    let mut pack = Inventory::new();
    pack.add(BLOCK_STONE, 12);
    let lay_at = (300.5, 40.0, -120.5);
    profiles.store(first.uuid, pack, lay_at, 0.0, 0.0, 0.0, 20.0, 0, StoredBody::default());
    let again = profiles.restore("crashed", SPAWN, 20.0);
    assert_eq!(again.died_at, Some(lay_at), "a death the crash interrupted was not handed back to be finished");
    assert_eq!(again.position, primitive_shared::geometry::wide(SPAWN));
    // ...and a living player has no body to leave.
    profiles.store(first.uuid, Inventory::new(), lay_at, 0.0, 0.0, 12.0, 20.0, 0, StoredBody::default());
    assert_eq!(profiles.restore("crashed", SPAWN, 20.0).died_at, None);
}

#[test]
fn a_nonsense_place_of_exit_falls_back_to_spawn() {
    // The file is on a disk a user can edit, and a position inside
    // rock or outside the world is a death rather than a nuisance.
    let mut profiles = Profiles::new();
    let first = profiles.restore("wanderer", SPAWN, 20.0);
    for bad in [
        (0.0, f64::NAN, 0.0),
        (0.0, -5.0, 0.0),
        (0.0, 1e9, 0.0),
        (f64::INFINITY, 20.0, 0.0),
    ] {
        profiles.store(first.uuid, Inventory::new(), bad, 0.0, 0.0, 20.0, 20.0, 0, StoredBody::default());
        let again = profiles.restore("wanderer", SPAWN, 20.0);
        assert_eq!(again.position, primitive_shared::geometry::wide(SPAWN), "{bad:?} was believed");
    }
}

#[test]
fn a_player_who_logged_out_holding_a_jug_of_grain_comes_back_holding_one() {
    use primitive_shared::inventory::{filled_jug, jug_contents};
    use primitive_shared::types::BLOCK_GRAIN;
    // **The profile format did not have to move for this.**
    // A jug's contents ride in `inventory::Stack::damage` -- the
    // field `VERSION_WITHOUT_WEAR` was introduced to add -- so the
    // store already carries them, and a profile written before jugs
    // held anything reads back as a jug holding nothing, which is
    // the truth about it. Losing a profile is losing everything a
    // player was carrying, and a fourth field on `Stack` would have
    // meant another frozen shape in this file.
    //
    // **What this asserts is that the reader for the version the
    // jug shipped in still exists**, not that the format has stood
    // still. It has moved once since -- tiredness went into
    // `StoredBody` at version 6 -- and that is exactly the change
    // this guard is here to make somebody think about: a new
    // version is fine, a new version *without* the old reader
    // beside it is a world of empty jugs.
    assert_eq!(
        VERSION_WITHOUT_TIREDNESS, 5,
        "the reader for the version the jug shipped in has gone"
    );

    let dir = std::env::temp_dir().join(format!(
        "primitive-profiles-jug-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);

    let mut profiles = Profiles::new();
    let joined = profiles.restore("potter", SPAWN, 20.0);
    let mut inventory = Inventory::new();
    inventory.put_in_slot(4, filled_jug(BLOCK_GRAIN, 13));
    profiles.store(
        joined.uuid,
        inventory,
        primitive_shared::geometry::wide(SPAWN),
        0.0,
        0.0,
        20.0,
        20.0,
        0,
        StoredBody::default(),
    );
    assert_eq!(profiles.save(&dir).expect("save"), Some(1));

    let mut reloaded = Profiles::new();
    assert_eq!(reloaded.load(&dir).expect("load"), 1);
    let restored = reloaded.restore("potter", SPAWN, 20.0);
    assert_eq!(
        jug_contents(&restored.inventory.slots()[4].unwrap()),
        Some((BLOCK_GRAIN, 13)),
        "the grain did not survive the logout"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn profiles_survive_a_round_trip_through_a_file() {
    let dir = std::env::temp_dir().join(format!(
        "primitive-profiles-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);

    let mut profiles = Profiles::new();
    let joined = profiles.restore("saver", SPAWN, 20.0);
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_STONE, 7);
    profiles.store(joined.uuid, inventory, (12.0, 30.0, 34.0), 0.0, 0.0, 9.0, 20.0, 2, StoredBody::default());
    assert_eq!(profiles.save(&dir).expect("save"), Some(1));
    // Nothing changed since: the file is not rewritten.
    assert_eq!(profiles.save(&dir).expect("save"), None);

    let mut reloaded = Profiles::new();
    assert_eq!(reloaded.load(&dir).expect("load"), 1);
    let restored = reloaded.restore("saver", SPAWN, 20.0);
    assert_eq!(restored.uuid, joined.uuid);
    assert_eq!(restored.inventory.count(BLOCK_STONE), 7);
    assert_eq!(restored.position, (12.0, 30.0, 34.0));
    assert_eq!(restored.health, 9.0);

    let _ = std::fs::remove_dir_all(&dir);
}

/// A scratch directory of this test's own, removed on the way in and
/// on the way out. Never a real world: `saves/` belongs to whoever
/// is playing.
fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("primitive-profiles-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[test]
fn a_first_visit_that_did_nothing_is_forgotten_and_one_that_did_something_is_kept() {
    let mut profiles = Profiles::new();
    let near = (f64::from(SPAWN.0) + 1.0, f64::from(SPAWN.1), f64::from(SPAWN.2));
    let idle = profiles.restore("idle", SPAWN, 20.0);
    profiles.store(idle.uuid, Inventory::new(), near, 0.0, 0.0, 20.0, 20.0, 0, StoredBody::default());
    assert!(profiles.forget_if_idle(idle.uuid, SPAWN));
    assert!(profiles.get(idle.uuid).is_none());

    // Carrying something.
    let carrier = profiles.restore("carrier", SPAWN, 20.0);
    let mut pack = Inventory::new();
    pack.add(BLOCK_STONE, 1);
    profiles.store(carrier.uuid, pack, near, 0.0, 0.0, 20.0, 20.0, 0, StoredBody::default());
    // Gone a long way.
    let walker = profiles.restore("walker", SPAWN, 20.0);
    let far = (near.0 + 200.0, near.1, near.2);
    profiles.store(walker.uuid, Inventory::new(), far, 0.0, 0.0, 20.0, 20.0, 0, StoredBody::default());
    // Back a second time.
    let regular = profiles.restore("regular", SPAWN, 20.0);
    profiles.restore("regular", SPAWN, 20.0);
    profiles.store(regular.uuid, Inventory::new(), near, 0.0, 0.0, 20.0, 20.0, 0, StoredBody::default());
    for (name, uuid) in [("carrier", carrier.uuid), ("walker", walker.uuid), ("regular", regular.uuid)] {
        assert!(!profiles.forget_if_idle(uuid, SPAWN), "{name} was forgotten");
        assert!(profiles.get(uuid).is_some());
    }
}

#[test]
fn nobody_is_an_operator_until_someone_says_so() {
    let mut profiles = Profiles::new();
    let joined = profiles.restore("alice", SPAWN, 20.0);
    assert!(!profiles.is_operator(joined.uuid));

    assert_eq!(
        profiles.set_operator("alice", true),
        OperatorChange::Changed {
            username: "alice".to_string()
        }
    );
    // Immediately, without a save, a reload, or a reconnect: this is
    // the lookup a chat command does on the very next line typed.
    assert!(profiles.is_operator(joined.uuid));
}

#[test]
fn opping_an_operator_says_so_instead_of_pretending_to_work() {
    let mut profiles = Profiles::new();
    profiles.restore("alice", SPAWN, 20.0);
    profiles.set_operator("alice", true);
    assert_eq!(
        profiles.set_operator("alice", true),
        OperatorChange::Unchanged {
            username: "alice".to_string()
        }
    );
    // ...and the same the other way, for someone who never was one.
    profiles.restore("bob", SPAWN, 20.0);
    assert_eq!(
        profiles.set_operator("bob", false),
        OperatorChange::Unchanged {
            username: "bob".to_string()
        }
    );
}

#[test]
fn an_offline_player_can_be_promoted_but_a_nonexistent_one_cannot() {
    let mut profiles = Profiles::new();
    // "Offline" is the normal state of a profile: nothing here knows
    // or cares whether anyone is connected.
    let joined = profiles.restore("absent", SPAWN, 20.0);
    assert_eq!(
        profiles.set_operator("ABSENT", true),
        OperatorChange::Changed {
            username: "absent".to_string()
        },
        "a name is matched the way a UUID is derived: case-blind"
    );
    assert!(profiles.is_operator(joined.uuid));

    // A typo must not become a standing invitation for whoever
    // guesses it.
    assert_eq!(
        profiles.set_operator("abesnt", true),
        OperatorChange::NoSuchPlayer
    );
    assert!(!profiles.is_operator(Uuid::of_name("abesnt")));
}

#[test]
fn being_an_operator_survives_a_restart() {
    let dir = scratch("ops");
    let mut profiles = Profiles::new();
    let alice = profiles.restore("alice", SPAWN, 20.0);
    let bob = profiles.restore("bob", SPAWN, 20.0);
    assert!(matches!(
        profiles.set_operator("alice", true),
        OperatorChange::Changed { .. }
    ));
    assert_eq!(profiles.save(&dir).expect("save"), Some(2));

    let mut reloaded = Profiles::new();
    assert_eq!(reloaded.load(&dir).expect("load"), 2);
    assert!(reloaded.is_operator(alice.uuid), "alice lost her keys");
    assert!(!reloaded.is_operator(bob.uuid), "bob was handed keys");

    // ...and so does losing it.
    assert!(matches!(
        reloaded.set_operator("alice", false),
        OperatorChange::Changed { .. }
    ));
    assert_eq!(reloaded.save(&dir).expect("save"), Some(2));
    let mut again = Profiles::new();
    again.load(&dir).expect("load");
    assert!(!again.is_operator(alice.uuid));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn granting_operator_marks_the_store_for_saving_and_refusing_does_not() {
    let dir = scratch("ops-dirty");
    let mut profiles = Profiles::new();
    profiles.restore("alice", SPAWN, 20.0);
    profiles.save(&dir).expect("save");

    // A refusal and a no-op must not cost a rewrite of the file.
    profiles.set_operator("nobody", true);
    profiles.set_operator("alice", false);
    assert_eq!(profiles.save(&dir).expect("save"), None);

    profiles.set_operator("alice", true);
    assert_eq!(profiles.save(&dir).expect("save"), Some(1));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_world_saved_before_operators_existed_still_loads() {
    // The reason `players.bin` has a version 2 at all. bincode does
    // not name its fields, so a version-1 file read as a version-2
    // one would shear every profile after the first; the migration
    // is what keeps a fortnight of somebody's mining in the world.
    let dir = scratch("v1");
    std::fs::create_dir_all(&dir).expect("mkdir");

    // The old shape, built by hand: what the last build actually
    // wrote, two numbers a slot.
    let mut slots: Vec<Option<StackV3>> = (0..primitive_shared::inventory::SLOTS)
        .map(|_| None)
        .collect();
    slots[0] = Some(StackV3 {
        block: BLOCK_STONE,
        count: 33,
    });
    let inventory = InventoryV3 { slots };
    let old = SaveFileV1 {
        version: VERSION_WITHOUT_OPERATORS,
        profiles: vec![
            ProfileV1 {
                uuid: Uuid::of_name("veteran"),
                username: "veteran".to_string(),
                inventory,
                position: (7.0, 30.0, -9.0),
                yaw: 0.5,
                pitch: -0.25,
                health: 11.0,
                selected_slot: 4,
                joins: 12,
            },
            ProfileV1 {
                uuid: Uuid::of_name("second"),
                username: "second".to_string(),
                inventory: InventoryV3 {
                    slots: (0..primitive_shared::inventory::SLOTS).map(|_| None).collect(),
                },
                position: (1.0, 20.0, 2.0),
                yaw: 0.0,
                pitch: 0.0,
                health: 20.0,
                selected_slot: 0,
                joins: 1,
            },
        ],
    };
    std::fs::write(
        Profiles::path(&dir),
        bincode::serialize(&old).expect("serialize v1"),
    )
    .expect("write");

    let mut profiles = Profiles::new();
    assert_eq!(profiles.load(&dir).expect("load"), 2);
    let restored = profiles.restore("veteran", SPAWN, 20.0);
    assert_eq!(restored.position, (7.0, 30.0, -9.0));
    assert_eq!(restored.inventory.count(BLOCK_STONE), 33);
    assert_eq!(restored.health, 11.0);
    // The second profile is the one that would be shredded if the
    // bytes were read with the wrong struct.
    let second = profiles
        .get(Uuid::of_name("second"))
        .expect("the second profile survived");
    assert_eq!(second.username, "second");
    assert_eq!(second.joins, 1);
    // An upgrade hands nobody the keys.
    assert!(!profiles.is_operator(Uuid::of_name("veteran")));
    assert!(!profiles.is_operator(Uuid::of_name("second")));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_players_file_written_by_the_released_1_4_0_loads_byte_for_byte() {
    // **Bytes, not the frozen struct.** Every other migration test here
    // writes its file with the `ProfileVn` it is then read back with, so
    // a copy frozen in the wrong shape would agree with itself and pass.
    // This is the file 1.4.0 -- the last release, `v1.4.0` -- wrote,
    // laid out by hand the way bincode 1 lays out its `Profile`: the
    // version, a length, and per player a u128, a string, forty slots of
    // `Option<(u16, u32)>`, three f32 of position, yaw, pitch, health, the
    // hotbar slot, a u64 of joins and the operator flag. Two players, so
    // a shape one byte off shears the second.
    let dir = scratch("released-1.4.0");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let mut bytes = Vec::new();
    bytes.extend(2u32.to_le_bytes());
    bytes.extend(2u64.to_le_bytes());
    for (name, stone, position, health, operator) in
        [("builder", 17u32, (40.5f32, 23.0f32, -12.5f32), 13.5f32, true), ("second", 0, (1.0, 21.0, 2.0), 20.0, false)]
    {
        // Filed as 1.4.0 filed it, under the old hash, which is moved to
        // the new one as it loads (`Uuid::legacy_of_name`): every lookup
        // below is by the new one.
        bytes.extend(Uuid::legacy_of_name(name).0.to_le_bytes());
        bytes.extend((name.len() as u64).to_le_bytes());
        bytes.extend(name.as_bytes());
        bytes.extend(40u64.to_le_bytes());
        for slot in 0..40 {
            if slot == 3 && stone > 0 {
                bytes.push(1);
                bytes.extend(BLOCK_STONE.to_le_bytes());
                bytes.extend(stone.to_le_bytes());
            } else {
                bytes.push(0);
            }
        }
        for value in [position.0, position.1, position.2, 0.25, -0.5, health] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.push(3);
        bytes.extend(9u64.to_le_bytes());
        bytes.push(u8::from(operator));
    }
    std::fs::write(Profiles::path(&dir), &bytes).expect("write");

    let mut profiles = Profiles::new();
    assert_eq!(profiles.load(&dir).expect("a 1.4.0 players file did not load"), 2);
    assert!(!profiles.is_unreadable());
    assert!(profiles.is_operator(Uuid::of_name("builder")), "an operator of 1.4.0 lost the keys");
    let restored = profiles.restore("builder", SPAWN, 20.0);
    assert_eq!(restored.position, (40.5, 23.0, -12.5));
    assert_eq!(restored.health, 13.5);
    assert_eq!(restored.inventory.count(BLOCK_STONE), 17, "the 1.4.0 pack came back without its stone");
    assert!(restored.died_at.is_none());
    let second = profiles.get(Uuid::of_name("second")).expect("the second 1.4.0 profile was sheared");
    assert_eq!((second.username.as_str(), second.joins, second.health), ("second", 9, 20.0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_a_player_has_held_and_where_their_bags_lie_survive_a_restart() {
    let dir = scratch("discovery");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let mut profiles = Profiles::new();
    let joined = profiles.restore("wayfarer", SPAWN, 20.0);
    let mut held = Discovered::new();
    held.note(BLOCK_STONE);
    profiles.remember(joined.uuid, &held, &[(12, 40, -3), (-600, 71, 90)], &Trail::default());
    profiles.save(&dir).expect("save");

    let mut after = Profiles::new();
    assert_eq!(after.load(&dir).expect("load"), 1);
    let restored = after.restore("wayfarer", SPAWN, 20.0);
    assert!(restored.discovered.has_held(BLOCK_STONE), "the book was forgotten");
    assert_eq!(restored.bags, vec![(12, 40, -3), (-600, 71, 90)], "the way back was forgotten");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_walk_and_the_marks_on_it_survive_a_restart_and_a_death() {
    // **The one thing a map is.** A trail that a restart wiped would be
    // an evening's walking gone; one that a *death* wiped would make
    // the map a thing you dare not carry, which is the opposite of
    // what it is for. The hide itself is in the pack and does go with
    // the body -- that is the item's price, and it is not this.
    let dir = scratch("trail");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let mut walked = Trail::default();
    let mut pack = Inventory::new();
    pack.add(primitive_shared::types::BLOCK_MAP, 1);
    walked.walk(400, -250, &pack);
    walked.mark((404, 70, -248), primitive_shared::trail::MarkKind::Cairn, &pack);
    walked.name_mark((404, 70, -248), "the ford");

    let mut profiles = Profiles::new();
    let joined = profiles.restore("wayfarer", SPAWN, 20.0);
    profiles.remember(joined.uuid, &Discovered::new(), &[], &walked);
    profiles.save(&dir).expect("save");

    let mut after = Profiles::new();
    assert_eq!(after.load(&dir).expect("load"), 1);
    let restored = after.restore("wayfarer", SPAWN, 20.0);
    assert!(restored.trail.knows(400, -250), "the walk was forgotten over a restart");
    assert!(!restored.trail.knows(400, 4000), "the map came back knowing somewhere nobody went");
    assert_eq!(restored.trail.marks().len(), 1);
    assert_eq!(restored.trail.marks()[0].name, "the ford", "the mark came back nameless");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn remembering_the_same_thing_twice_does_not_rewrite_the_file() {
    let dir = scratch("remember-twice");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let mut profiles = Profiles::new();
    let joined = profiles.restore("steady", SPAWN, 20.0);
    let held = Discovered::from_kinds([BLOCK_STONE]);
    profiles.remember(joined.uuid, &held, &[(1, 2, 3)], &Trail::default());
    assert!(profiles.save(&dir).expect("save").is_some());
    profiles.remember(joined.uuid, &held, &[(1, 2, 3)], &Trail::default());
    assert_eq!(profiles.save(&dir).expect("save"), None, "an unchanged memory was written again");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_version_seven_file_comes_back_with_its_pack_knowing_nothing() {
    let dir = scratch("v7");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_STONE, 9);
    let old = SaveFileV7 {
        version: VERSION_WITHOUT_DISCOVERY,
        profiles: vec![ProfileV7 {
            uuid: Uuid::of_name("elder"),
            username: "elder".to_string(),
            inventory,
            position: (3.0, 50.0, 4.0),
            yaw: 0.0,
            pitch: 0.0,
            health: 14.0,
            selected_slot: 2,
            joins: 5,
            operator: false,
            nourishment: 30.0,
            equipment: Equipment::new(),
            hydration: 20.0,
            body_c: 36.0,
            wetness: 0.0,
            fracture_for: 0.0,
            fatigue: 0.25,
        }],
    };
    std::fs::write(Profiles::path(&dir), bincode::serialize(&old).expect("serialize v7"))
        .expect("write");

    let mut profiles = Profiles::new();
    assert_eq!(profiles.load(&dir).expect("load"), 1);
    let restored = profiles.restore("elder", SPAWN, 20.0);
    assert_eq!(restored.inventory.count(BLOCK_STONE), 9, "the pack was sheared");
    assert_eq!(restored.health, 14.0);
    assert!(restored.discovered.is_empty());
    assert!(restored.bags.is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_illness_survives_a_reconnect_and_a_death_ends_it() {
    // **"Сделай сохранение отравления".** Quitting to the menu and
    // coming straight back was the cure: free, instant, and available
    // at the one moment being ill costs anything. Death is the other
    // half and is deliberate -- a countdown that outlived the person
    // who caught it is one nobody could wait out.
    let dir = scratch("illness");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let mut profiles = Profiles::new();
    let joined = profiles.restore("the thirsty", SPAWN, 20.0);
    let ill = StoredBody { sick_for: 72.0, ..StoredBody::default() };
    profiles.store(joined.uuid, Inventory::new(), primitive_shared::geometry::wide(SPAWN), 0.0, 0.0, 12.0, 30.0, 0, ill.clone());
    profiles.save(&dir).expect("save");

    let mut reloaded = Profiles::new();
    assert_eq!(reloaded.load(&dir).expect("load"), 1);
    let back = reloaded.restore("the thirsty", SPAWN, 20.0);
    assert_eq!(back.body.sick_for, 72.0, "the illness was cured by the main menu");

    // ...and the one who died of it is rebuilt well, like the body it
    // is: stored dead, restored at spawn with nothing.
    let dead = StoredBody { sick_for: 72.0, ..StoredBody::default() };
    reloaded.store(back.uuid, Inventory::new(), primitive_shared::geometry::wide(SPAWN), 0.0, 0.0, 0.0, 30.0, 0, dead);
    reloaded.save(&dir).expect("save");
    let mut again = Profiles::new();
    assert_eq!(again.load(&dir).expect("load"), 1);
    assert_eq!(again.restore("the thirsty", SPAWN, 20.0).body.sick_for, 0.0, "an illness outlived its host");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn injuries_survive_a_save_and_a_death_does_not_keep_them() {
    use primitive_shared::injury::{Kind, Part};
    use primitive_shared::types::BLOCK_BANDAGE;
    let dir = scratch("injuries");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let mut wounds = Injuries::default();
    wounds.inflict(Part::RightArm, Kind::Cut, 0.7);
    wounds.treat(Part::RightArm, BLOCK_BANDAGE).expect("a cut takes a bandage");
    wounds.inflict(Part::LeftLeg, Kind::Fracture, 0.4);

    let mut profiles = Profiles::new();
    let joined = profiles.restore("walking wounded", SPAWN, 20.0);
    let body = StoredBody {
        injuries: wounds,
        fatigue: 0.6,
        ..StoredBody::default()
    };
    profiles.store(joined.uuid, Inventory::new(), primitive_shared::geometry::wide(SPAWN), 0.0, 0.0, 12.0, 30.0, 0, body.clone());
    profiles.save(&dir).expect("save");

    let mut reloaded = Profiles::new();
    assert_eq!(reloaded.load(&dir).expect("load"), 1);
    let back = reloaded.restore("walking wounded", SPAWN, 20.0);
    assert_eq!(back.body.injuries, wounds, "the wounds did not survive the file");
    assert_eq!(back.body.fatigue, 0.6, "and neither did the tiredness");

    // ...and a player who logged out dead comes back whole.
    reloaded.store(joined.uuid, Inventory::new(), primitive_shared::geometry::wide(SPAWN), 0.0, 0.0, 0.0, 30.0, 0, body);
    assert!(reloaded.restore("walking wounded", SPAWN, 20.0).body.injuries.is_whole());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_version_eight_file_comes_back_with_its_broken_leg_set() {
    use primitive_shared::injury::{Kind, Part};
    let dir = scratch("v8");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let old = SaveFileV8 {
        version: VERSION_WITHOUT_INJURIES,
        profiles: vec![ProfileV8 {
            uuid: Uuid::of_name("limper"),
            username: "limper".to_string(),
            inventory: Inventory::new(),
            position: (3.0, 50.0, 4.0),
            yaw: 0.0,
            pitch: 0.0,
            health: 14.0,
            selected_slot: 0,
            joins: 2,
            operator: false,
            nourishment: 30.0,
            equipment: Equipment::new(),
            hydration: 20.0,
            body_c: 30.0,
            wetness: 0.0,
            fracture_for: primitive_shared::body::FRACTURE_SECONDS / 2.0,
            fatigue: 0.1,
            discovered: vec![BLOCK_STONE],
            bags: vec![(1, 2, 3)],
        }],
    };
    std::fs::write(Profiles::path(&dir), bincode::serialize(&old).expect("serialize v8"))
        .expect("write");

    let mut profiles = Profiles::new();
    assert_eq!(profiles.load(&dir).expect("load"), 1);
    let restored = profiles.restore("limper", SPAWN, 20.0);
    let leg = restored.body.injuries.wound(Part::LeftLeg, Kind::Fracture);
    assert!((leg.severity - 0.5).abs() < 1e-4, "half a break came back as {}", leg.severity);
    assert!(leg.is_dressed(), "a leg that was knitting came back unset");
    assert_eq!(restored.bags, vec![(1, 2, 3)], "the rest of the profile was sheared");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_from_a_newer_server_is_left_alone_rather_than_guessed_at() {
    let dir = scratch("v99");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let payload = SaveFile {
        version: SAVE_FORMAT_VERSION + 1,
        profiles: Vec::new(),
    };
    std::fs::write(
        Profiles::path(&dir),
        bincode::serialize(&payload).expect("serialize"),
    )
    .expect("write");

    let mut profiles = Profiles::new();
    assert_eq!(profiles.load(&dir).expect("load"), 0);
    assert!(profiles.is_empty());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_that_could_not_be_read_is_not_overwritten_by_the_next_save() {
    // "Left alone" has to survive the first player to join, and it did
    // not: the join marks the store dirty, and the autosave replaced a
    // file full of other people's packs with one holding a single empty
    // one. The newer-server case and the corrupt-file case both.
    for (name, bytes) in [
        (
            "v99-then-save",
            bincode::serialize(&SaveFile { version: SAVE_FORMAT_VERSION + 1, profiles: Vec::new() })
                .expect("serialize"),
        ),
        ("garbage-then-save", vec![7u8, 1, 2]),
    ] {
        let dir = scratch(name);
        std::fs::create_dir_all(&dir).expect("mkdir");
        std::fs::write(Profiles::path(&dir), &bytes).expect("write");

        let mut profiles = Profiles::new();
        let _ = profiles.load(&dir);
        profiles.join("newcomer", SPAWN, 20.0);
        let _ = profiles.save(&dir);

        assert_eq!(
            std::fs::read(Profiles::path(&dir)).expect("the file is gone"),
            bytes,
            "{name}: an unreadable players file was written over"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn a_missing_file_is_a_new_world_rather_than_an_error() {
    let mut profiles = Profiles::new();
    let dir = std::env::temp_dir().join("primitive-profiles-not-here");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(profiles.load(&dir).expect("load"), 0);
    assert!(profiles.is_empty());
}

/// **"Упал от изнеможения, вышел и зашёл -- появился на спавне."** A body
/// that left on the ground comes back on it: where it lay, on the clock it
/// left on, with the pack still on it -- through the file, as a restart
/// would read it. Not dead, so not at the spawn and not made whole.
#[test]
fn a_player_who_left_while_down_comes_back_down_where_they_lay() {
    use primitive_shared::downed::{Cause, Down};
    let dir = std::env::temp_dir().join(format!("primitive-profiles-down-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut profiles = Profiles::new();
    let first = profiles.restore("spent", SPAWN, 20.0);
    let mut down = Down::new(Cause::Hunger).expect("hunger downs a body");
    down.tick(10.0);
    let lay_at = (300.5, 41.0, -120.5);
    let mut pack = Inventory::new();
    pack.add(BLOCK_STONE, 5);
    let body = StoredBody { downed: Some((down, "starved".to_string())), fatigue: 0.9, ..StoredBody::default() };
    profiles.store(first.uuid, pack, lay_at, 0.0, 0.0, 0.0, 3.0, 0, body);
    profiles.save(&dir).expect("save");

    let mut reloaded = Profiles::new();
    reloaded.load(&dir).expect("load");
    let back = reloaded.restore("spent", SPAWN, 20.0);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(back.position, lay_at, "a body that left on the ground came back at the spawn");
    assert_eq!(back.body.downed, Some((down, "starved".to_string())), "the ground and its clock were lost");
    assert_eq!(back.health, 0.0, "a body on the ground came back with health it never had");
    assert_eq!(back.nourishment, 3.0, "a body on the ground was fed on the way back");
    assert_eq!(back.body.fatigue, 0.9);
    assert_eq!(back.inventory.count(BLOCK_STONE), 5, "the pack was taken off a body that is not dead");
    assert_eq!(back.died_at, None, "a body that is down was finished as a death");
}

/// A profile as format 14 wrote one, with a mind of every shape it could
/// hold: rolled traits, a creature and a block in the bestiary, and a recipe
/// half thought over. `name` and `stones` tell two of them apart.
fn a_version_fourteen_profile(name: &str, stones: u32) -> ProfileV14 {
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_STONE, stones);
    ProfileV14 {
        uuid: Uuid::of_name(name),
        username: name.to_string(),
        inventory,
        position: (10.5, 40.0, -3.5),
        yaw: 0.5,
        pitch: -0.25,
        health: 12.0,
        selected_slot: 2,
        joins: 7,
        operator: true,
        nourishment: 9.0,
        equipment: Equipment::new(),
        hydration: 8.0,
        body_c: primitive_shared::body::NEUTRAL_C,
        wetness: 0.0,
        sick_for: 0.0,
        injuries: Injuries::default(),
        fatigue: 0.3,
        discovered: vec![BLOCK_STONE],
        bags: vec![(1, 2, 3)],
        trail: Trail::default(),
        downed: None,
        mind: MindV14 {
            aptitudes: (true, vec![(3, [0.42, 0.1, 0.9, 12.0]), (7, [0.3, 0.05, 0.8, 0.0])]),
            bestiary: vec![(SubjectV14::Creature(0), 2), (SubjectV14::Block(BLOCK_STONE), 0)],
            pondering: Some((BLOCK_STONE, 0.4)),
        },
    }
}

/// **A world saved while players had traits and a bestiary comes back with
/// everything else they had, and the mind left behind.** Two players, so a
/// mind read one byte short or one byte long would shear the second one --
/// her pack, her place, her name -- and the test would say so.
#[test]
fn a_version_fourteen_file_comes_back_with_everything_and_its_mind_left_behind() {
    let dir = scratch("v14");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let old = vec![a_version_fourteen_profile("elder", 4), a_version_fourteen_profile("younger", 9)];
    let bytes = bincode::serialize(&SaveFileV14 { version: VERSION_WITH_A_MIND, profiles: old }).expect("serialize");
    std::fs::write(Profiles::path(&dir), bytes).expect("write");

    let mut profiles = Profiles::new();
    assert_eq!(profiles.load(&dir).expect("a version 14 file did not load"), 2);
    assert!(!profiles.is_unreadable());
    for (name, stones) in [("elder", 4), ("younger", 9)] {
        let back = profiles.restore(name, SPAWN, 20.0);
        assert_eq!(back.position, (10.5, 40.0, -3.5), "{name} came back somewhere else");
        assert_eq!(back.inventory.count(BLOCK_STONE), stones, "{name}'s pack came back changed");
        assert_eq!(back.bags, vec![(1, 2, 3)], "{name}'s bags were lost");
        assert_eq!(back.health, 12.0, "{name}'s health was read out of the mind");
        assert!(profiles.is_operator(Uuid::of_name(name)), "{name} lost the operator bit");
    }

    // ...and the next save is the new format, which a restart reads as it
    // was written.
    profiles.save(&dir).expect("save");
    let version: u32 = bincode::deserialize(&std::fs::read(Profiles::path(&dir)).expect("read")).expect("version");
    assert_eq!(version, SAVE_FORMAT_VERSION, "the profiles were written back in the old format");
    let mut again = Profiles::new();
    assert_eq!(again.load(&dir).expect("the new format did not load"), 2);
    assert_eq!(again.restore("younger", SPAWN, 20.0).inventory.count(BLOCK_STONE), 9);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_version_thirteen_file_comes_back_with_everything() {
    let dir = scratch("v13");
    std::fs::create_dir_all(&dir).expect("mkdir");
    let mut inventory = Inventory::new();
    inventory.add(BLOCK_STONE, 4);
    let old = ProfileV13 {
        uuid: Uuid::of_name("elder"),
        username: "elder".to_string(),
        inventory,
        position: (10.5, 40.0, -3.5),
        yaw: 0.5,
        pitch: -0.25,
        health: 12.0,
        selected_slot: 2,
        joins: 7,
        operator: true,
        nourishment: 9.0,
        equipment: Equipment::new(),
        hydration: 8.0,
        body_c: primitive_shared::body::NEUTRAL_C,
        wetness: 0.0,
        sick_for: 0.0,
        injuries: Injuries::default(),
        fatigue: 0.3,
        discovered: vec![BLOCK_STONE],
        bags: vec![(1, 2, 3)],
        trail: Trail::default(),
        downed: None,
    };
    let bytes = bincode::serialize(&SaveFileV13 { version: VERSION_WITHOUT_A_MIND, profiles: vec![old] }).expect("serialize");
    std::fs::write(Profiles::path(&dir), bytes).expect("write");

    let mut profiles = Profiles::new();
    assert_eq!(profiles.load(&dir).expect("a version 13 file did not load"), 1);
    let back = profiles.restore("elder", SPAWN, 20.0);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(back.position, (10.5, 40.0, -3.5));
    assert_eq!(back.inventory.count(BLOCK_STONE), 4);
    assert_eq!(back.bags, vec![(1, 2, 3)]);
    assert!(profiles.is_operator(Uuid::of_name("elder")));
}

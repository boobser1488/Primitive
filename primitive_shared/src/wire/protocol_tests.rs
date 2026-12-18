
/// **A tall chunk costs little on the wire, and comes back whole.**
///
/// The world went from sixty-four blocks tall to two hundred and
/// fifty-six, and sent raw a chunk went from 32 KB to 131 KB: four
/// times the bandwidth for every chunk streamed to every player, for
/// what is mostly more air and more stone. Run-length encoding is the
/// answer and this is the check on both halves of it -- that a real
/// generated chunk is small, and that nothing is lost getting there.
#[test]
fn a_tall_chunk_is_small_on_the_wire_and_arrives_intact() {
    let gen = crate::worldgen::WorldGen::new(1337);
    for cx in 0..6 {
        let chunk = gen.generate_chunk(crate::types::ChunkPos::new(cx, 2));
        let bytes = bincode::serialize(&chunk).unwrap();
        assert!(
            bytes.len() < 24 * 1024,
            "chunk {cx} is {} KB on the wire; raw it would be {} KB",
            bytes.len() / 1024,
            crate::types::CHUNK_VOLUME * 2 / 1024
        );
        let back: crate::types::Chunk = bincode::deserialize(&bytes).unwrap();
        assert_eq!(back.blocks, chunk.blocks, "chunk {cx} changed in transit");
        assert!(back.is_well_formed());
    }
}

/// A length prefix is a claim, and a claim about four billion cells
/// is refused before any memory is spent on it.
#[test]
fn a_chunk_claiming_more_cells_than_a_chunk_holds_is_refused() {
    let runs: Vec<(u32, crate::types::BlockId)> = vec![(u32::MAX, 1), (u32::MAX, 2)];
    let bytes = bincode::serialize(&(crate::types::ChunkPos::new(0, 0), runs)).unwrap();
    assert!(bincode::deserialize::<crate::types::Chunk>(&bytes).is_err());
}
use super::*;

#[test]
fn username_sanitising_is_defensive() {
    assert_eq!(sanitize_username("  Shamkhan \n"), "Shamkhan");
    // Nothing left is nothing, for the server to refuse -- not a name
    // everybody with nothing left would share.
    assert_eq!(sanitize_username(""), "");
    assert_eq!(sanitize_username("\u{0}\u{1}"), "");
    assert_eq!(sanitize_username(&"x".repeat(200)).len(), MAX_USERNAME_LEN);
}

#[test]
fn chat_is_length_capped() {
    assert!(sanitize_chat(&"y".repeat(1000)).len() <= MAX_CHAT_LEN);
}

#[test]
fn messages_roundtrip_through_bincode() {
    let msg = ServerMessage::Snapshot {
        tick: 7,
        states: vec![PlayerState {
            id: 1,
            x: 1.0,
            y: 2.0,
            z: 3.0,
            yaw: 0.5,
            pitch: -0.2,
            on_ground: true,
            outfit: Outfit::BARE,
            posture: Posture::Standing,
            limp: 0,
            limp_left: false,
            gesture: Gesture::default(),
            arms: 0, moved_at: 0, skin: 0, free_look: false,
        }],
    };
    let bytes = bincode::serialize(&msg).unwrap();
    let back: ServerMessage = bincode::deserialize(&bytes).unwrap();
    match back {
        ServerMessage::Snapshot { tick, states } => {
            assert_eq!(tick, 7);
            assert_eq!(states.len(), 1);
            assert_eq!(states[0].id, 1);
        }
        other => panic!("wrong variant: {other:?}"),
    }
}

#[test]
fn a_dressed_player_arrives_dressed_and_still_holding_it() {
    use crate::equipment::Slot;
    use crate::types::{
        BLOCK_IRON_HELM, BLOCK_LEATHER_BOOTS, BLOCK_STONE_PICKAXE, BLOCK_WOOL_TUNIC,
    };
    // Three materials at once, on purpose: the four slots are one
    // fixed-size array on the wire, so a slot written at the wrong
    // offset would be a player in boots on their head -- and a set
    // of one material could not tell that apart from a set arriving
    // correctly.
    let mut outfit = Outfit::BARE;
    outfit.worn[Slot::Head.index()] = BLOCK_IRON_HELM;
    outfit.worn[Slot::Chest.index()] = BLOCK_WOOL_TUNIC;
    outfit.worn[Slot::Feet.index()] = BLOCK_LEATHER_BOOTS;
    outfit.holding = BLOCK_STONE_PICKAXE;

    let message = ServerMessage::Snapshot {
        tick: 3,
        states: vec![PlayerState {
            id: 9,
            x: -12.5,
            y: 64.0,
            z: 8.25,
            yaw: 1.5,
            pitch: 0.25,
            on_ground: false,
            outfit,
            posture: Posture::Lying,
            limp: 0,
            limp_left: false,
            gesture: Gesture::default(),
            arms: 0, moved_at: 0, skin: 0, free_look: false,
        }],
    };
    let bytes = bincode::serialize(&message).unwrap();
    let ServerMessage::Snapshot { states, .. } =
        bincode::deserialize::<ServerMessage>(&bytes).unwrap()
    else {
        panic!("wrong variant");
    };
    let back = states[0].outfit;
    assert_eq!(back.worn_in(Slot::Head), BLOCK_IRON_HELM);
    assert_eq!(back.worn_in(Slot::Chest), BLOCK_WOOL_TUNIC);
    assert_eq!(back.worn_in(Slot::Legs), crate::types::BLOCK_AIR);
    assert_eq!(back.worn_in(Slot::Feet), BLOCK_LEATHER_BOOTS);
    assert_eq!(back.holding, BLOCK_STONE_PICKAXE);
    assert!(!back.is_bare());
    // ...and the fields after it are still themselves, which is the
    // half a positional encoding gets wrong quietly.
    assert_eq!(states[0].id, 9);
    assert_eq!(states[0].yaw, 1.5);
    assert!(!states[0].on_ground);
}

#[test]
fn dressing_a_player_costs_twenty_four_bytes_of_snapshot() {
    // The number the design argument in `Outfit` rests on. Twenty-four
    // bytes a tick is 480 B/s per visible player per recipient; a
    // length prefix on the worn set, or an `Option` tag per slot,
    // would be most of that again for nothing. If this ever changes,
    // the paragraph that justifies putting the outfit in the
    // snapshot at all has to change with it.
    //
    // **It was ten, for four garments and a held block.** The fifth
    // slot is the back (`equipment::Slot::Back`), which carries a
    // rucksack -- and a rucksack has to be in the snapshot for the
    // same reason a cuirass does: it is a thing other players see on
    // you, and a body on the ground is drawn wearing what it was
    // wearing. Two more bytes is the whole price.
    //
    // **Then twenty-four**: eleven worn positions and the hand -- the
    // hands and the shoulders, and the clothing under the first four
    // (`equipment::POSITIONS`). A shirt under a cuirass is seen by the
    // others as surely as the cuirass is: it shows at the sleeves.
    let bare = PlayerState {
        id: 1,
        x: 0.0,
        y: 0.0,
        z: 0.0,
        yaw: 0.0,
        pitch: 0.0,
        on_ground: true,
        outfit: Outfit::BARE,
        posture: Posture::Standing,
        limp: 0,
        limp_left: false,
        gesture: Gesture::default(),
        arms: 0, moved_at: 0, skin: 0, free_look: false,
    };
    let without = bincode::serialized_size(&(
        bare.id,
        bare.x,
        bare.y,
        bare.z,
        bare.yaw,
        bare.pitch,
        bare.on_ground,
        bare.posture,
        // `limp` is in the baseline, not in the outfit: it is a byte
        // of body language that arrived beside this one, and leaving
        // it out would charge the outfit for it.
        bare.limp,
        bare.limp_left,
        bare.gesture,
        // ...and so is `arms`, the shield up and the string drawn: a
        // byte of body language of its own, on the limp's terms.
        bare.arms,
        // ...and when the place was true and which skin: four bytes and
        // one beside the outfit, not in it (`moved_at`, `skin`).
        bare.moved_at,
        bare.skin,
        // ...and the free look, a byte of body language on the same terms.
        bare.free_look,
    ))
    .unwrap();
    let with = bincode::serialized_size(&bare).unwrap();
    assert_eq!(with - without, 24, "the outfit is {} bytes", with - without);
}

#[test]
fn a_players_gesture_rides_the_snapshot_in_three_bytes() {
    // The argument in `Gesture`: a flag for what lasts, the last thing
    // that happens once, and a count of those -- three bytes, per player,
    // per tick. A count that wrapped is still a change.
    let mut gesture = Gesture { digging: true, ..Gesture::default() };
    for _ in 0..300 {
        gesture.made(Action::Strike);
    }
    gesture.made(Action::Drink);
    let bytes = bincode::serialize(&gesture).unwrap();
    assert_eq!(bytes.len(), 3, "a gesture took {} bytes", bytes.len());
    // A byte from a newer build is nothing rather than a failed snapshot.
    assert_eq!(bincode::deserialize::<Action>(&[200]).unwrap(), Action::Nothing);

    let message = ServerMessage::Snapshot {
        tick: 11,
        states: vec![PlayerState {
            id: 4,
            x: 1.0,
            y: 2.0,
            z: 3.0,
            yaw: 0.25,
            pitch: 0.0,
            on_ground: true,
            outfit: Outfit::BARE,
            posture: Posture::Sitting,
            limp: 0,
            limp_left: false,
            gesture,
            arms: 0, moved_at: 0, skin: 0, free_look: false,
        }],
    };
    let ServerMessage::Snapshot { states, .. } =
        bincode::deserialize::<ServerMessage>(&bincode::serialize(&message).unwrap()).unwrap()
    else {
        panic!("wrong variant");
    };
    assert_eq!(states[0].gesture, gesture, "the gesture changed in transit");
    assert!(states[0].gesture.digging && states[0].gesture.last == Action::Drink);
    assert_eq!(states[0].posture, Posture::Sitting, "the field before it was disturbed");
}

#[test]
fn a_posture_costs_one_byte_and_survives_the_wire() {
    // The argument in `Posture` for serialising it through a `u8`: a
    // plain enum is a four-byte tag in bincode, per player, per tick.
    for posture in [Posture::Standing, Posture::Sitting, Posture::Lying] {
        let bytes = bincode::serialize(&posture).unwrap();
        assert_eq!(bytes.len(), 1, "{posture:?} took {} bytes", bytes.len());
        assert_eq!(bincode::deserialize::<Posture>(&bytes).unwrap(), posture);
    }
    // A byte from a newer build reads as standing rather than failing
    // the whole snapshot.
    assert_eq!(bincode::deserialize::<Posture>(&[9]).unwrap(), Posture::Standing);
}

#[test]
fn the_wire_carries_a_filled_jug_unchanged() {
    use crate::inventory::{filled_jug, jug_contents, Inventory};
    use crate::types::BLOCK_GRAIN;
    // A jug's contents ride in `Stack::damage` (see
    // `inventory::jug_contents`), which is a field the wire already
    // had -- so this needed no new bytes and no new shape. What it
    // *does* need is for the receiving end's `sanitize` to leave it
    // alone, and that is the half this catches: the client calls it
    // on every snapshot, and it used to clear the wear on anything
    // that cannot wear out.
    let mut inventory = Inventory::new();
    inventory.put_in_slot(2, filled_jug(BLOCK_GRAIN, 11));
    let message = ClientMessage::PourIntoJug { from: 0, jug: 2 };
    let bytes = bincode::serialize(&message).unwrap();
    assert!(matches!(
        bincode::deserialize::<ClientMessage>(&bytes).unwrap(),
        ClientMessage::PourIntoJug { from: 0, jug: 2 }
    ));

    let bytes = bincode::serialize(&ServerMessage::InventoryState {
        inventory: inventory.clone(),
    })
    .unwrap();
    let ServerMessage::InventoryState { mut inventory } =
        bincode::deserialize::<ServerMessage>(&bytes).unwrap()
    else {
        panic!("wrong variant");
    };
    inventory.sanitize();
    assert_eq!(
        jug_contents(&inventory.slots()[2].unwrap()),
        Some((BLOCK_GRAIN, 11))
    );
}

/// **Every message an honest client sends fits the server's cap with room
/// to spare** (`MAX_CLIENT_FRAME_BYTES`), each built at its own worst: the
/// longest the game lets it be, every character four bytes of UTF-8 where a
/// character can be. A variant that grows past half the cap fails here
/// before it fails as a server hanging up on a player.
#[test]
fn the_largest_honest_message_of_every_kind_fits_well_under_the_servers_cap() {
    use crate::form::{FormValue, MAX_ELEMENTS, MAX_ID_CHARS, MAX_INPUT_CHARS};
    use crate::rustmod::ModTag;
    let wide = |n: usize| "𝔄".repeat(n);
    let cap = MAX_CLIENT_FRAME_BYTES as usize;
    let largest = [
        // The server reads at most 2048 positions a batch; the client asks
        // for 512.
        (
            "RequestChunks",
            ClientMessage::RequestChunks(vec![crate::types::ChunkPos::new(-1_000_000, 1_000_000); 2048]),
        ),
        ("Chat", ClientMessage::Chat(wide(MAX_CHAT_LEN))),
        // Named through the chat line, so at most a chat line long.
        (
            "NameMark",
            ClientMessage::NameMark { global_x: 0, global_y: 0, global_z: 0, name: wide(MAX_CHAT_LEN) },
        ),
        // The server takes sixteen blows; four times that, for a client
        // that kept counting.
        ("StationRun", ClientMessage::StationRun { presses: vec![u32::MAX; 64] }),
        (
            "Login",
            ClientMessage::Login {
                username: wide(MAX_USERNAME_LEN),
                // Twice the longest password the server keeps.
                server_password: wide(256),
                device_key: "f".repeat(64),
                // Sixty-four mods, each with a long name and version.
                mods: (0..64)
                    .map(|i| ModTag { name: format!("{}{i}", "m".repeat(60)), version: "1".repeat(32) })
                    .collect(),
            },
        ),
        (
            "FormSubmit",
            ClientMessage::FormSubmit {
                id: wide(MAX_ID_CHARS),
                button: Some(u16::MAX),
                values: vec![FormValue::Text(wide(MAX_INPUT_CHARS)); MAX_ELEMENTS],
            },
        ),
    ];
    for (name, message) in largest {
        let size = crate::net::frame_message(&message).unwrap().len();
        assert!(size * 2 <= cap, "the largest honest {name} is {size} bytes, more than half the {cap} cap");
    }
    // A mod's message is the one with no size of its own: the client sends
    // one up to the line it refuses at (`rustmod::send`), and that line is
    // inside the cap.
    let channel = wide(16);
    let room = cap - channel.len() - 64;
    let at_the_line = ClientMessage::Mod { channel, bytes: vec![0; room] };
    let size = crate::net::frame_message(&at_the_line).unwrap().len() - 4;
    assert!(size <= cap, "a mod's message the client would send is {size} bytes, past the {cap} cap");
}

#[test]
fn a_name_cannot_hide_a_difference_in_characters_that_draw_nothing() {
    // Each of these reads as "owner" in chat and over a head.
    for disguised in [
        "ow\u{200B}ner",       // zero-width space
        "\u{200E}owner",       // left-to-right mark
        "own\u{2060}er",       // word joiner
        "owner\u{FEFF}",       // byte-order mark
        "o\u{00AD}wner",       // soft hyphen
        "owne\u{034F}r",       // combining grapheme joiner
        "owner\u{FE0F}",       // variation selector
        "\u{E0041}owner",      // a tag character
        "\u{202E}owner",       // right-to-left override
    ] {
        assert_eq!(sanitize_username(disguised), "owner", "{disguised:?}");
    }
    // Every kind of space is a plain one.
    assert_eq!(sanitize_username("old\u{00A0}oak"), "old oak");
    // ...and a name made only of the invisible is no name.
    assert_eq!(sanitize_username("\u{200B}\u{3164}\u{2800}"), "");
    // Letters of every alphabet the game's font draws are untouched.
    assert_eq!(sanitize_username("Шамхан"), "Шамхан");
}

/// **On a globe a thing is moved by its own row's ring** (`Wrap::near`):
/// a player at the east end of the equator's range and a block, a chunk and
/// a correction just over the date line in a row far to the north, whose
/// ring is a fraction of the equator's. Moved by the player's ring -- the
/// equator's -- each would land tens of thousands of blocks away; moved by
/// its own, it lands a stride east of the player.
#[test]
fn a_position_sent_from_across_the_seam_lands_beside_the_player_in_its_own_row() {
    use crate::wrap::{Row, Wrap};
    const LAP: i32 = 65_536;
    let wrap = Wrap::rings(LAP, -LAP / 2, 0);
    // Row 900 of a Small globe, about seventy-nine degrees north.
    let z = 900 * 16 + 3;
    let ring = wrap.ring(Row::of_block(z)).expect("a planet");
    assert!(ring < LAP / 4, "row 900 is {ring} round");
    // The player at the east end of row 900's range, as the client walked
    // it: two blocks short of the line.
    let west = wrap.west(Row::of_block(z));
    let player = f64::from(west + ring) - 2.0;
    // The server names everything in its range: three blocks over the line
    // is the range's west end plus one.
    let mut block = ServerMessage::BlockUpdate(BlockChange { global_x: west + 1, global_y: 70, global_z: z, block_id: 1 });
    block.unwrap_near(wrap, player);
    let ServerMessage::BlockUpdate(change) = block else { unreachable!() };
    assert_eq!(change.global_x, west + ring + 1, "the block landed at {} for a player at {player}", change.global_x);
    let mut told = ServerMessage::PositionCorrection { x: f64::from(west) + 0.5, y: 70.0, z: f64::from(z), reason: String::new() };
    told.unwrap_near(wrap, player);
    let ServerMessage::PositionCorrection { x, .. } = told else { unreachable!() };
    assert!((x - (player + 2.5)).abs() < 1e-9, "the correction landed at {x} for a player at {player}");
    // And the same block on the equator's row, for a player at the
    // equator's east end, moves by the equator's lap: the row is read.
    let mut equator = ServerMessage::BlockUpdate(BlockChange { global_x: west + 1, global_y: 70, global_z: 3, block_id: 1 });
    equator.unwrap_near(wrap, f64::from(west + LAP) - 2.0);
    let ServerMessage::BlockUpdate(change) = equator else { unreachable!() };
    assert_eq!(change.global_x, west + LAP + 1);
}

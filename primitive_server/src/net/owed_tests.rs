use super::*;
use primitive_shared::protocol::BlockChange;

fn health(current: f32) -> ServerMessage {
    ServerMessage::Health { current, max: 20.0 }
}

fn block(x: i32, block_id: u16) -> ServerMessage {
    ServerMessage::BlockUpdate(BlockChange { global_x: x, global_y: 5, global_z: 0, block_id })
}

/// **The newest word refused is the one owed**, and a newer one that got
/// through pays it: a health of 12 refused and then a health of 9 sent is
/// nothing owed, because 9 is what the client should be drawing.
#[test]
fn a_state_refused_is_owed_until_a_newer_one_of_its_kind_gets_through() {
    let mut owed = Owed::default();
    owed.refused(health(15.0));
    owed.refused(health(12.0));
    let kept = owed.take_kept();
    assert_eq!(kept.len(), 1, "two healths owed: {kept:?}");
    assert!(matches!(kept[0], (Slot::Health, ServerMessage::Health { current, .. }) if current == 12.0));

    owed.refused(health(12.0));
    owed.sent(&health(9.0));
    assert!(owed.is_empty(), "a newer health got through and the old one is still owed");
}

/// **Kinds do not pay for each other**: a breath that got through is not the
/// health that did not.
#[test]
fn a_state_of_another_kind_getting_through_pays_nothing() {
    let mut owed = Owed::default();
    owed.refused(health(4.0));
    owed.sent(&ServerMessage::Breath { fraction: 1.0 });
    assert!(owed.has_kept());
}

/// **An event is never owed.** A notice late answers a question nobody is
/// asking any more.
#[test]
fn an_event_refused_is_not_owed() {
    let mut owed = Owed::default();
    owed.refused(ServerMessage::Notice { what: primitive_shared::notice::Notice::TooMuchLyingAround });
    owed.refused(ServerMessage::Lightning { at: (0.0, 0.0, 0.0) });
    owed.refused(ServerMessage::Chat { from: None, username: String::new(), text: String::new() });
    assert!(owed.is_empty());
}

/// **A cell is owed by where it is, not by what was said about it**: the
/// world is read again when it is sent, so two lost changes to one cell are
/// one cell owed, and a change to it that got through pays it.
#[test]
fn a_cell_refused_is_owed_once_and_a_later_change_to_it_pays_it() {
    let mut owed = Owed::default();
    owed.refused(block(1, 3));
    owed.refused(block(1, 0));
    owed.refused(ServerMessage::BlockUpdates(vec![
        BlockChange { global_x: 2, global_y: 5, global_z: 0, block_id: 1 },
        BlockChange { global_x: 3, global_y: 5, global_z: 0, block_id: 1 },
    ]));
    owed.sent(&block(3, 7));
    assert_eq!(owed.take_cells(), vec![(1, 5, 0), (2, 5, 0)]);
    assert!(owed.is_empty());
}

/// **Breath spent is added up**, because the client takes each blow's out
/// of the tank it draws: two refused blows are owed as one of both.
#[test]
fn breath_spent_is_owed_as_the_sum_of_every_blow_refused() {
    let mut owed = Owed::default();
    owed.refused(ServerMessage::Exerted { spent: 2.0 });
    owed.refused(ServerMessage::Exerted { spent: 3.5 });
    // A third that got through is its own breath, not the two owed.
    owed.sent(&ServerMessage::Exerted { spent: 1.0 });
    let kept = owed.take_kept();
    assert!(matches!(kept[..], [(Slot::Exerted, ServerMessage::Exerted { spent })] if spent == 5.5), "{kept:?}");
}

/// **A walk is cells added**, and only a whole trail is all of it.
#[test]
fn a_trail_refused_is_owed_as_every_cell_of_it_until_a_whole_one_gets_through() {
    let mut owed = Owed::default();
    owed.refused(ServerMessage::Trail { cells: vec![(0, 0)], marks: Vec::new(), whole: false });
    owed.refused(ServerMessage::Trail { cells: vec![(0, 1)], marks: Vec::new(), whole: false });
    owed.sent(&ServerMessage::Trail { cells: vec![(0, 2)], marks: Vec::new(), whole: false });
    let kept = owed.take_kept();
    assert!(
        matches!(&kept[..], [(Slot::Trail, ServerMessage::Trail { cells, whole: false, .. })] if cells == &vec![(0, 0), (0, 1)]),
        "{kept:?}"
    );
    owed.put_back(kept);
    owed.sent(&ServerMessage::Trail { cells: Vec::new(), marks: Vec::new(), whole: true });
    assert!(owed.is_empty(), "a whole trail got through and steps are still owed");
}

/// **A container screen is one picture**: contents refused and then a
/// close refused is a screen that is shut, and must not be opened again.
#[test]
fn a_chest_closed_after_its_contents_were_refused_is_owed_shut() {
    let mut owed = Owed::default();
    owed.refused(ServerMessage::ChestState {
        global_x: 0,
        global_y: 0,
        global_z: 0,
        inventory: primitive_shared::inventory::Inventory::new(),
        kind: primitive_shared::protocol::ContainerKind::Chest,
        hearth: None,
        rack: None,
    });
    owed.refused(ServerMessage::ChestClosed);
    let kept = owed.take_kept();
    assert!(matches!(kept[..], [(Slot::Chest, ServerMessage::ChestClosed)]), "{kept:?}");
}

/// **A death is owed before the health that says nought**, and a respawn
/// after it replaces it: the slot is whether they are dead.
#[test]
fn the_last_of_a_death_and_a_respawn_is_the_one_owed_and_it_goes_first() {
    let mut owed = Owed::default();
    owed.refused(health(0.0));
    owed.refused(ServerMessage::Died { cause: "fell".to_string() });
    let kept = owed.take_kept();
    assert!(matches!(kept[..], [(Slot::Life, ServerMessage::Died { .. }), (Slot::Health, _)]), "{kept:?}");
    owed.put_back(kept);
    owed.refused(ServerMessage::Respawned { x: 0.0, y: 0.0, z: 0.0 });
    let kept = owed.take_kept();
    assert!(matches!(kept[0], (Slot::Life, ServerMessage::Respawned { .. })), "{kept:?}");
}

/// **What lies in a cell is owed by the cell**: two lids are two lids.
#[test]
fn a_lid_is_owed_by_its_chest_and_not_by_the_kind_of_message() {
    let mut owed = Owed::default();
    owed.refused(ServerMessage::ChestLid { x: 1, y: 0, z: 0, open: true });
    owed.refused(ServerMessage::ChestLid { x: 2, y: 0, z: 0, open: true });
    owed.refused(ServerMessage::ChestLid { x: 1, y: 0, z: 0, open: false });
    let kept = owed.take_kept();
    assert_eq!(kept.len(), 2);
    assert!(matches!(kept[0], (Slot::Lid((1, 0, 0)), ServerMessage::ChestLid { open: false, .. })));
}

/// **A window shut before it was ever seen is nothing to say**, and one
/// changed before it was seen is opened changed.
#[test]
fn a_window_refused_is_owed_with_what_happened_to_it_since() {
    use primitive_shared::form::FormElement;
    let mut owed = Owed::default();
    let open = |title: &str| ServerMessage::OpenForm { id: "login".to_string(), title: title.to_string(), elements: Vec::new() };
    owed.refused(open("Who are you"));
    owed.refused(ServerMessage::UpdateForm { id: "login".to_string(), elements: vec![FormElement::Text("wrong".to_string())] });
    let kept = owed.take_kept();
    assert!(
        matches!(&kept[..], [(Slot::Form, ServerMessage::OpenForm { elements, .. })] if elements.len() == 1),
        "{kept:?}"
    );
    owed.put_back(kept);
    owed.refused(ServerMessage::CloseForm { id: "login".to_string() });
    assert!(owed.is_empty(), "a window that was never seen is to be shut");
}

/// **A correction is owed as a fact, not as a place**: where to is read
/// when it is sent again (`resend_owed_correction`).
#[test]
fn a_correction_refused_is_owed_until_one_gets_through() {
    let mut owed = Owed::default();
    owed.refused(ServerMessage::PositionCorrection { x: 1.0, y: 2.0, z: 3.0, reason: "moved too fast".to_string() });
    assert!(!owed.is_empty());
    owed.sent(&ServerMessage::PositionCorrection { x: 0.0, y: 0.0, z: 0.0, reason: String::new() });
    assert!(owed.take_correction().is_none());
    owed.refused(ServerMessage::PositionCorrection { x: 1.0, y: 2.0, z: 3.0, reason: "moved too fast".to_string() });
    assert_eq!(owed.take_correction().as_deref(), Some("moved too fast"));
}

/// **The pack and the clothes are not kept here**: their own flags rebuild
/// them from the server's copy (`send_inventory`), and a second copy owed
/// here would be a stale pack sent after the real one.
#[test]
fn the_pack_refused_is_left_to_its_own_flag() {
    let mut owed = Owed::default();
    owed.refused(ServerMessage::InventoryState { inventory: primitive_shared::inventory::Inventory::new() });
    assert!(owed.is_empty());
}

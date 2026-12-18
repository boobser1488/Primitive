use super::*;

fn at(ip: &str) -> SocketAddr {
    SocketAddr::new(ip.parse().unwrap(), 7878)
}

#[test]
fn one_address_may_hold_only_so_many_connections_and_gets_them_back() {
    let door = Admission::new(100, 2);
    let home = at("192.0.2.10");
    assert!(door.admit(home, || 0).is_ok());
    assert!(door.admit(home, || 0).is_ok());
    assert!(matches!(door.admit(home, || 0), Err(AdmissionError::TooManyConnectionsFromIp)));
    assert!(door.admit(at("192.0.2.11"), || 0).is_ok(), "the neighbour was counted as the same machine");
    door.release(home);
    assert!(door.admit(home, || 0).is_ok(), "a slot given back was not free again");
}

/// **A /64 is one subscriber**: every address in it is theirs to connect
/// from, so they are counted together; and an IPv4 address written the IPv6
/// way is the same machine.
#[test]
fn an_ipv6_network_is_counted_as_one_and_a_mapped_ipv4_address_as_itself() {
    let door = Admission::new(100, 1);
    assert!(door.admit(at("2001:db8::1"), || 0).is_ok());
    assert!(matches!(door.admit(at("2001:db8::ffff"), || 0), Err(AdmissionError::TooManyConnectionsFromIp)));
    assert!(door.admit(at("192.0.2.5"), || 0).is_ok());
    assert!(matches!(door.admit(at("::ffff:192.0.2.5"), || 0), Err(AdmissionError::TooManyConnectionsFromIp)));
    assert_eq!(admission_key("::ffff:192.0.2.5".parse().unwrap()), "192.0.2.5".parse::<IpAddr>().unwrap());
}

/// **The door as a whole is counted**, and players already in are not:
/// a few hundred machines each inside their own limit cannot hold every
/// handshake open.
#[test]
fn too_many_at_the_door_are_turned_away_but_players_in_the_world_do_not_count() {
    let door = Admission::new(100, 8).with_max_pending(2);
    assert!(door.admit(at("192.0.2.1"), || 0).is_ok());
    assert!(door.admit(at("192.0.2.2"), || 0).is_ok());
    assert!(matches!(door.admit(at("192.0.2.3"), || 0), Err(AdmissionError::TooManyAtTheDoor)));
    // Both who knocked are now players: the door is empty again.
    assert!(door.admit(at("192.0.2.3"), || 2).is_ok());
}

#[test]
fn a_full_server_turns_everybody_away_first() {
    let door = Admission::new(4, 8);
    assert!(matches!(door.admit(at("192.0.2.1"), || 4), Err(AdmissionError::ServerFull)));
}

#[test]
fn a_chunk_s_subscribers_are_who_loaded_it_and_leaving_takes_them_off_every_one() {
    let subs = Subscriptions::<u64>::default();
    let (a, b) = (ChunkPos::new(0, 0), ChunkPos::new(1, 0));
    subs.subscribe(1, a);
    subs.subscribe(1, b);
    subs.subscribe(2, a);
    let mut on_a = subs.ids(a);
    on_a.sort_unstable();
    assert_eq!(on_a, vec![1, 2]);
    assert_eq!(subs.count(), 2);
    subs.unsubscribe_all(1, [a, b]);
    assert_eq!(subs.ids(a), vec![2]);
    assert!(subs.ids(b).is_empty());
    assert_eq!(subs.count(), 1, "a chunk nobody has was kept in the index");
    subs.unsubscribe(2, a);
    assert_eq!(subs.count(), 0);
}

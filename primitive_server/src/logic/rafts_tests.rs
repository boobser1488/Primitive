use super::*;

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "primitive_rafts_{}_{tag}_{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_raft_is_where_it_was_left_after_a_save_and_load() {
    let dir = TempDir::new("save");
    let mut rafts = Rafts::new();
    let mut left = Body::at_rest(12.25, 62.88, -40.5, 1.2);
    left.sail = true;
    left.sail_angle = -0.8;
    left.vx = 1.5;
    rafts.launch(left).expect("launch");
    assert!(rafts.is_dirty());
    assert_eq!(rafts.save(&dir.0).expect("save"), 1);

    let mut again = Rafts::new();
    assert_eq!(again.load(&dir.0).expect("load"), 1);
    let body = again.states().next().map(|s| (s.x as f32, s.y as f32, s.z as f32)).expect("a raft came back");
    assert_eq!(body, (12.25, 62.88, -40.5), "the raft moved while the world was closed");
    let back = again.rafts[0].body;
    assert_eq!(back.yaw, 1.2, "the raft came back pointing another way");
    assert!(back.sail, "the sail came back furled");
    assert_eq!(back.sail_angle, -0.8, "the yard came back braced somewhere else");
    assert_eq!(back.speed(), 0.0, "the raft came back already moving");
}

#[test]
fn a_world_saved_before_rafts_has_none_and_is_not_an_error() {
    let dir = TempDir::new("none");
    assert_eq!(Rafts::new().load(&dir.0).expect("no file is no rafts"), 0);
}

#[test]
fn a_world_saved_before_the_sail_had_an_angle_still_has_its_rafts() {
    // The one thing a save-format bump must not do: turn somebody's
    // rafts into an error message with the rafts still inside it. The
    // file is written by hand in the shape version one wrote, because
    // the struct that wrote it no longer exists.
    let dir = TempDir::new("v1");
    #[derive(Serialize)]
    struct OldSave {
        version: u32,
        rafts: Vec<BodyV1Out>,
    }
    #[derive(Serialize)]
    struct BodyV1Out {
        x: f32,
        y: f32,
        z: f32,
        yaw: f32,
        vx: f32,
        vz: f32,
        spin: f32,
        sail: bool,
    }
    let old = OldSave {
        version: 1,
        rafts: vec![
            BodyV1Out { x: 1.5, y: 62.0, z: -2.5, yaw: 0.75, vx: 0.0, vz: 0.0, spin: 0.0, sail: true },
            BodyV1Out { x: 40.0, y: 62.0, z: 8.0, yaw: 0.0, vx: 0.0, vz: 0.0, spin: 0.0, sail: false },
        ],
    };
    std::fs::create_dir_all(&dir.0).expect("dir");
    std::fs::write(Rafts::save_path(&dir.0), bincode::serialize(&old).expect("serialize")).expect("write");

    let mut rafts = Rafts::new();
    assert_eq!(rafts.load(&dir.0).expect("a version one file was refused"), 2);
    let first = rafts.rafts[0].body;
    assert_eq!((first.x, first.z, first.yaw), (1.5, -2.5, 0.75), "the raft came back somewhere else");
    assert!(first.sail, "the sail came back furled");
    assert_eq!(first.sail_angle, 0.0, "a yard nobody has touched came back braced round");
    // ...and what this build writes is read back as this build's.
    assert_eq!(rafts.save(&dir.0).expect("save"), 2);
    assert_eq!(Rafts::new().load(&dir.0).expect("load"), 2);
    // A version from the future is still a refusal rather than a guess.
    std::fs::write(Rafts::save_path(&dir.0), bincode::serialize(&SaveFile { version: 99, rafts: Vec::new() }).expect("serialize")).expect("write");
    assert!(Rafts::new().load(&dir.0).is_err(), "a file from a later build was read anyway");
}

#[test]
fn the_yard_is_braced_where_it_is_asked_and_never_through_its_own_mast() {
    let mut rafts = Rafts::new();
    let id = rafts.launch(Body::at_rest(0.0, 10.0, 0.0, 0.0)).expect("launch");
    assert_eq!(rafts.trim(id, 0.5), Some(0.5));
    assert_eq!(rafts.get(id).expect("raft").body.sail_angle, 0.5);
    // What the server answers is the clamped angle, so a client
    // predicting with an angle the mast refuses is told the real one
    // rather than being left to tremble against it.
    assert_eq!(rafts.trim(id, 99.0), Some(raft::SAIL_MAX_ANGLE));
    assert_eq!(rafts.trim(id, f32::NAN), Some(0.0));
    assert!(rafts.get(id).expect("raft").body.is_sane(), "a NaN off the wire reached the raft");
    assert_eq!(rafts.trim(id + 1, 0.2), None, "a raft that does not exist was trimmed");
}

#[test]
fn one_person_rows_a_raft_and_a_passengers_oars_move_nothing() {
    let mut rafts = Rafts::new();
    let id = rafts.launch(Body::at_rest(0.0, 10.0, 0.0, 0.0)).expect("launch");
    let now = Instant::now();
    assert!(rafts.take_oars(id, 1).is_ok());
    assert!(rafts.take_oars(id, 2).is_err(), "two people at one pair of oars");
    assert!(!rafts.row(id, 2, Oars { stroke: 1.0, turn: 0.0 }, now), "a passenger rowed");
    assert!(rafts.row(id, 1, Oars { stroke: 1.0, turn: 0.0 }, now));
    assert!(rafts.get(id).expect("raft").oars_at(now).pulling());
    assert_eq!(rafts.let_go(1), Some(id));
    assert!(!rafts.get(id).expect("raft").oars_at(now).pulling(), "the oars pull with nobody at them");
}

#[test]
fn oars_nobody_is_sending_stop_pulling() {
    let mut rafts = Rafts::new();
    let id = rafts.launch(Body::at_rest(0.0, 10.0, 0.0, 0.0)).expect("launch");
    let now = Instant::now();
    rafts.take_oars(id, 7).expect("oars");
    rafts.row(id, 7, Oars { stroke: 1.0, turn: 0.0 }, now);
    let later = now + OARS_TIMEOUT + Duration::from_millis(100);
    assert!(!rafts.get(id).expect("raft").oars_at(later).pulling(), "a ghost at the oars");
}

#[test]
fn a_raft_comes_apart_after_enough_blows_and_not_before() {
    let mut rafts = Rafts::new();
    let id = rafts.launch(Body::at_rest(5.0, 10.0, 5.0, 0.0)).expect("launch");
    for _ in 1..raft::HITS_TO_BREAK {
        assert_eq!(rafts.strike(id, 1), Struck::Hit);
    }
    assert!(matches!(rafts.strike(id, 1), Struck::Broke(body) if body.x == 5.0));
    assert!(rafts.is_empty());
    assert_eq!(rafts.strike(id, 1), Struck::Missed);
}

#[test]
fn a_raft_is_not_launched_on_top_of_another() {
    let mut rafts = Rafts::new();
    assert!(rafts.launch(Body::at_rest(0.0, 10.0, 0.0, 0.0)).is_some());
    assert!(rafts.launch(Body::at_rest(1.0, 10.0, 1.0, 0.0)).is_none());
    assert!(rafts.launch(Body::at_rest(6.0, 10.0, 0.0, 0.0)).is_some());
}

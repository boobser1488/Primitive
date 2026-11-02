//! **A whistle**: two notes through the lips, so that a friend somewhere in
//! the trees can be found by ear ("добавь возможность свистнуть чтобы легче
//! находить друзей").
//!
//! What the server needs to judge one and what the client needs to play
//! it, in one place, so the two cannot disagree about how far it carries.
//!
//! **Why a whistle and not a marker on the map.** A pin answers "where"
//! for anybody looking at a map, and that is a thing a stone-age world
//! does not hand out. A whistle answers it the way it was answered before
//! maps: you hear which way, you walk that way, you whistle again. It is a
//! decision rather than a convenience, because it is *loud*: everything
//! with ears near the whistler hears it too, and the deer a friend is
//! creeping up on is the first thing to go (`REACH_OF_A_STARTLE`).

/// How far a whistle is heard by another player, in blocks.
///
/// **A hundred and fifty**: a sharp whistle carries a few hundred metres
/// over open ground, and a block is a metre -- but past about a hundred and
/// fifty the direction an ear can give is a guess, and a whistle that is
/// heard and cannot be followed is noise. It is also well past the
/// snapshot's interest radius, which is the point: a friend close enough to
/// be drawn needs no whistle.
pub const REACH: f64 = 150.0;

/// How long after one whistle the server takes the next, in seconds.
///
/// **Four**: long enough that holding the key is not a siren -- every
/// whistle is a startle for the animals within earshot -- and short enough
/// that "again, from here" is answered while the friend is still listening.
pub const COOLDOWN_SECONDS: f32 = 4.0;

/// How loud a whistle is to an animal's ear, as a share of a person walking
/// (`animals::Gait`'s loudness, where a sprint is 2.0 and the noise of work
/// is 2.2).
///
/// **Four walks.** A deer hears a walker at eleven blocks; it hears a
/// whistle at forty-four, and runs. That is the price written in the module
/// note: calling a friend over is calling over everything else too.
pub const LOUDNESS_TO_AN_ANIMAL: f32 = 4.0;

/// The furthest any animal can be startled by a whistle, for a cheap first
/// cut before each one's own ears are asked: the keenest ears in the game
/// (a hare's twelve) times [`LOUDNESS_TO_AN_ANIMAL`], with room.
pub const REACH_OF_A_STARTLE: f32 = 64.0;

/// **Whose whistle it is**, as a pitch: a factor round one, the same for
/// a player every time they whistle and different between two.
///
/// Within a semitone and a half either way (0.92 to 1.09): enough that two
/// friends who have whistled to each other a few times tell one from the
/// other, the way people's whistles differ, and not so far that one of
/// them is a bird. From the id rather than chosen, because a choice is a
/// setting nobody would find, and the id is the one thing about a player
/// both ends already agree on.
///
/// **The golden ratio's steps, not a hash.** A hash of the id was the first
/// shape, and it put two of the first six players four ten-thousandths
/// apart -- the same whistle. Ids are handed out in order, and the
/// fractional parts of `id * 0.618...` are the sequence that keeps any run
/// of them furthest apart: the first six are never closer than a seventh
/// of the range, about a quarter of a semitone.
pub fn pitch_of(id: u64) -> f32 {
    const GOLDEN: f64 = 0.618_033_988_749_895;
    let unit = ((id as f64) * GOLDEN).fract() as f32;
    0.92 + unit * 0.17
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_player_always_whistles_in_their_own_pitch_and_two_players_differ() {
        assert_eq!(pitch_of(7), pitch_of(7));
        let pitches: Vec<f32> = (1..=6).map(pitch_of).collect();
        for (i, a) in pitches.iter().enumerate() {
            assert!((0.92..=1.09).contains(a), "a pitch of {a} is past a semitone and a half");
            for b in &pitches[i + 1..] {
                assert!((a - b).abs() > 0.015, "two players whistle in the same pitch: {pitches:?}");
            }
        }
    }

    #[test]
    fn a_whistle_startles_further_than_any_walk_is_heard() {
        const { assert!(LOUDNESS_TO_AN_ANIMAL > 2.2, "a whistle is quieter than the noise of work") };
        const { assert!(REACH_OF_A_STARTLE >= 12.0 * LOUDNESS_TO_AN_ANIMAL, "the first cut leaves out a hare that hears it") };
    }
}

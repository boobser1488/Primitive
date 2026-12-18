use super::*;

#[test]
fn a_run_made_only_of_presses_the_client_counts_is_never_refused() {
    // Every press a player could make, in every rhythm: a cheap
    // generator walked over a spread of gaps, including the ones that
    // straddle a sweep's edge and the ones under the floors.
    for game in [Game::Anvil, Game::Wheel, Game::Whet, Game::Saw] {
        let mut state = 0x1234_5678u32;
        for _ in 0..4000 {
            let mut presses: Vec<u32> = Vec::new();
            let mut at = 0u32;
            loop {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                at += state % 900;
                if at > game.run_ms() + 200 {
                    break;
                }
                if press_counts(game, presses.last().copied(), at) {
                    presses.push(at);
                }
            }
            let elapsed = presses.last().copied().unwrap_or(0);
            assert!(
                judge(game, 7, tolerance(None), &presses, elapsed).is_ok(),
                "{game:?}: the client would send {presses:?} and the server would throw it out"
            );
        }
    }
    // ...and the three presses that used to lose the bar are dropped.
    assert!(!press_counts(Game::Anvil, None, MIN_FIRST_MS - 1), "a press before the marker moved counted");
    let edge = Game::Anvil.step_ms();
    assert!(!press_counts(Game::Anvil, Some(edge - 20), edge + 20), "a double tap across a sweep's edge counted");
    assert!(press_counts(Game::Anvil, Some(edge - 200), edge + 200), "an honest next blow was dropped");
}

/// A run of presses that lands dead on every sweet spot, the way a
/// player who watched the marker would.
fn perfect(game: Game, seed: u32) -> Vec<u32> {
    (0..game.presses())
        .map(|step| {
            let want = target(seed, step);
            // The rising half of the sweep: phase = want / 2.
            let base = step as u32 * game.step_ms();
            base + (want / 2.0 * game.step_ms() as f32) as u32
        })
        .collect()
}

#[test]
fn a_run_struck_on_the_marker_is_a_fine_one_and_a_run_of_wild_blows_is_not() {
    for seed in [1u32, 7, 4242, 0xDEAD_BEEF] {
        let good = perfect(Game::Anvil, seed);
        let score = judge(Game::Anvil, seed, tolerance(None), &good, Game::Anvil.run_ms())
            .expect("a run on the marker was refused");
        assert!(score > 0.95, "a perfect run scored {score} on seed {seed}");
        assert_eq!(verdict(score), Verdict::Fine);

        // ...and the same run pushed a third of a sweep out of step.
        let late: Vec<u32> = good
            .iter()
            .enumerate()
            .map(|(step, &at)| {
                let base = step as u32 * Game::Anvil.step_ms();
                let end = base + Game::Anvil.step_ms() - 1;
                (at + Game::Anvil.step_ms() / 3).min(end)
            })
            .collect();
        let score = judge(Game::Anvil, seed, tolerance(None), &late, Game::Anvil.run_ms())
            .expect("a late run was refused rather than scored");
        assert!(score < 0.55, "blows a third of a sweep out still scored {score}");
    }
}

#[test]
fn a_better_hammer_forgives_a_blow_a_worse_one_does_not() {
    use crate::types::{BLOCK_BRONZE_HAMMER, BLOCK_IRON_HAMMER, BLOCK_STONE_HAMMER};
    let widths: Vec<f32> = [BLOCK_STONE_HAMMER, BLOCK_BRONZE_HAMMER, BLOCK_IRON_HAMMER]
        .into_iter()
        .map(|hammer| tolerance(Some(hammer)))
        .collect();
    assert!(widths[0] < widths[1] && widths[1] < widths[2], "the hammers do not climb: {widths:?}");
    // And the ladder is a ladder of *accuracy*, not of possibility: the
    // same blow scores better with a better head and is never impossible
    // with the worst.
    let seed = 99;
    let off = perfect(Game::Anvil, seed).iter().map(|&at| at + 90).collect::<Vec<_>>();
    let scores: Vec<f32> = widths
        .iter()
        .map(|&w| judge(Game::Anvil, seed, w, &off, Game::Anvil.run_ms()).expect("refused"))
        .collect();
    assert!(scores[0] < scores[2], "a better hammer did not help: {scores:?}");
}

#[test]
fn the_server_refuses_a_run_no_hand_could_have_made() {
    let seed = 5;
    let good = perfect(Game::Anvil, seed);
    let elapsed = Game::Anvil.run_ms();
    // One blow short is allowed and is worth less; one too many is not
    // a run at all.
    let short = judge(Game::Anvil, seed, 0.2, &good[..3], elapsed).expect("a short run was refused");
    let whole = judge(Game::Anvil, seed, 0.2, &good, elapsed).expect("a whole run was refused");
    assert!(short < whole, "three good blows scored as well as four: {short} vs {whole}");
    let mut extra = good.clone();
    extra.push(elapsed - 1);
    assert_eq!(judge(Game::Anvil, seed, 0.2, &extra, elapsed), Err(Refusal::Count));
    // ...and a run nobody pressed in at all is a spoiled one rather than
    // a refused one: the player walked away, and the bar is still spent.
    assert_eq!(judge(Game::Anvil, seed, 0.2, &[], elapsed), Ok(0.0));
    assert_eq!(verdict(0.0), Verdict::Ruined);
    // Struck before the marker moved.
    let mut early = good.clone();
    early[0] = MIN_FIRST_MS - 1;
    assert_eq!(judge(Game::Anvil, seed, 0.2, &early, elapsed), Err(Refusal::Early));
    // Four blows crammed into the first sweep: the window rule. The
    // first is fine and the second is in a sweep that has already been
    // scored, which is exactly the replay this stops.
    let crammed = vec![200, 400, 600, 800];
    assert_eq!(judge(Game::Anvil, seed, 0.2, &crammed, elapsed), Err(Refusal::OutOfTurn));
    // Presses cannot be *reordered* without leaving their windows --
    // the windows are disjoint and in order, so rule 2 already says it.
    // The order check inside `judge` stays anyway: it is two lines, and
    // it is what keeps the loop honest if the windows ever overlap.
    let step = Game::Anvil.step_ms();
    // A hand that cannot exist: two blows across a window boundary, a
    // millisecond apart.
    let rushed = vec![step - 1, step, 2 * step + 10, 3 * step + 10];
    assert_eq!(judge(Game::Anvil, seed, 0.2, &rushed, elapsed), Err(Refusal::Rushed));
    // ...and the clock: a whole run claimed before it could have happened.
    assert_eq!(judge(Game::Anvil, seed, 0.2, &good, 0), Err(Refusal::Ahead));
    // A run the server watched take its time is fine, and so is one that
    // took a little longer than the client said -- lag is not cheating.
    assert!(judge(Game::Anvil, seed, 0.2, &good, elapsed * 2).is_ok());
}

#[test]
fn the_marker_crosses_the_bar_and_comes_back_inside_one_press() {
    for game in [Game::Anvil, Game::Wheel, Game::Whet, Game::Saw] {
        let step = game.step_ms();
        assert!(marker_at(game, 0) < 0.01, "the marker does not start at the end of the bar");
        assert!(marker_at(game, step / 2) > 0.99, "the marker does not reach the far end");
        assert!(marker_at(game, step - 1) < 0.01, "the marker does not come back");
        // Never off the bar, at any moment of any run.
        for ms in 0..game.run_ms() {
            let at = marker_at(game, ms);
            assert!((0.0..=1.0).contains(&at), "the marker is at {at} after {ms} ms");
        }
        // ...and a sweet spot is always somewhere the marker actually
        // goes, clear of both ends.
        for step in 0..game.presses() {
            let target = target(0x5EED, step);
            assert!((0.2..0.9).contains(&target), "a sweet spot sits at {target}");
        }
    }
}

#[test]
fn a_spoiled_run_costs_material_and_never_costs_more_than_was_put_in() {
    for job in Job::ALL {
        for verdict in [Verdict::Fine, Verdict::Fair, Verdict::Ruined] {
            let out = outcome(job, verdict);
            for &(block, amount) in &out.back {
                let paid = job
                    .inputs()
                    .iter()
                    .find(|&&(input, _)| block_kind(input) == block_kind(block))
                    .map(|&(_, amount)| amount)
                    .unwrap_or(0);
                assert!(
                    amount <= paid,
                    "{job:?} hands back {amount} of {block} having taken {paid}"
                );
            }
        }
        // A fine run is never worse than a fair one, and a ruined one
        // never better: the whole promise of the screen.
        let fine = outcome(job, Verdict::Fine);
        let fair = outcome(job, Verdict::Fair);
        let ruined = outcome(job, Verdict::Ruined);
        let count = |o: &Outcome| o.made.map_or(0, |(_, n)| n);
        assert!(count(&fine) >= count(&fair), "{job:?} pays worse for a fine run");
        assert!(count(&fair) >= count(&ruined), "{job:?} pays better for a spoiled run");
        assert!(ruined.extra_wear >= fine.extra_wear, "{job:?} spares the hammer on a bad run");
    }
}

#[test]
fn a_fair_run_is_never_a_worse_deal_than_the_crafting_menu() {
    // The argument in `verdict`: a player who presses roughly in time
    // gets what the menu would have given them. Checked against the
    // rows those jobs shadow, so a change to either side shows here.
    use crate::types::{BLOCK_BRONZE_HELM, BLOCK_JUG_RAW, BLOCK_NAILS, BLOCK_VESSEL_RAW};
    let made = |job: Job| outcome(job, Verdict::Fair).made;
    assert_eq!(made(Job::Nails), Some((BLOCK_NAILS, 12)), "the kiln's own row gives a dozen");
    assert_eq!(made(Job::Helm), Some((BLOCK_BRONZE_HELM, 1)));
    assert_eq!(made(Job::Vessel), Some((BLOCK_VESSEL_RAW, 1)));
    assert_eq!(made(Job::Jug), Some((BLOCK_JUG_RAW, 1)));
    // ...and a run at the wheel costs exactly what the wheel's menu row
    // costs, so the game is about skill and not about price.
    let row = crate::crafting::RECIPES
        .iter()
        .find(|r| r.name == "thrown vessel")
        .expect("the wheel's vessel row is gone");
    assert_eq!(row.inputs, Job::Vessel.inputs());
}

#[test]
fn every_sawhorse_job_is_a_row_of_the_table_and_a_fair_cut_is_that_row() {
    for job in Job::ALL.into_iter().filter(|job| job.game() == Game::Saw) {
        let row = job.recipe().unwrap_or_else(|| panic!("{job:?} plays no row of the table"));
        assert_eq!(row.inputs, job.inputs(), "{job:?} costs something other than its row");
        assert_eq!(outcome(job, Verdict::Fair).made, Some(row.output), "{job:?} makes something other than its row");
        assert_eq!(crate::types::block_name(row.output.0), job.name(), "{job:?} is named for another piece");
    }
    // ...and nothing else pretends to be one.
    assert!(Job::Nails.recipe().is_none() && Job::Hone.recipe().is_none());
}

#[test]
fn a_blunt_saw_is_a_narrower_window_than_a_sharp_one_and_iron_is_wider_than_copper() {
    use crate::tools::{with_edge, BLUNTEST};
    use crate::types::{BLOCK_COPPER_SAW, BLOCK_IRON_SAW};
    let sharp = tolerance(Some(BLOCK_COPPER_SAW));
    let blunt = tolerance(Some(with_edge(BLOCK_COPPER_SAW, BLUNTEST)));
    assert!(blunt < sharp, "a blunt saw cuts as true as a sharp one: {blunt} vs {sharp}");
    assert!(tolerance(Some(BLOCK_IRON_SAW)) > sharp, "iron forgives no more than copper");
    assert!(is_saw(with_edge(BLOCK_IRON_SAW, 2)) && !is_saw(crate::types::BLOCK_IRON_HAMMER));
}

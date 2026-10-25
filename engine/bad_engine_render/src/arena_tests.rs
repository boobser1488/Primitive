use super::*;

/// **The arena stops at the device's largest buffer instead of
/// asking for one it cannot have.** This is the arithmetic behind
/// the crash in the module header: a full 167 MB arena doubling to
/// 320 against a 256 MB ceiling. Doubling is kept while it fits,
/// the ceiling is taken exactly when the double would overshoot it,
/// and once the buffer *is* the ceiling there is no growth left to
/// report -- which is the answer the caller turns into a refused
/// chunk rather than a panic.
#[test]
fn the_arena_grows_up_to_the_devices_largest_buffer_and_then_says_no() {
    // Ordinary growth, well under the ceiling: half again.
    assert_eq!(grown_capacity(64, 65, 4096), Some(96));
    // A mesh bigger than the double: take what it needs.
    assert_eq!(grown_capacity(64, 900, 4096), Some(900));
    // The double overshoots the ceiling, so the ceiling it is -- and
    // this is still growth, so the upload goes through.
    assert_eq!(grown_capacity(3000, 3001, 4096), Some(4096));
    // At the ceiling with room for the mesh nowhere: no growth, and
    // no request the driver would refuse.
    assert_eq!(grown_capacity(4096, 4097, 4096), None);
    // ...and a mesh larger than the whole ceiling is refused rather
    // than served a buffer it does not fit in.
    assert_eq!(grown_capacity(64, 9000, 4096), None);
}

/// **A buffer that has just grown is never more than a third empty.**
/// This is the property doubling did not have -- right after a
/// doubling half the buffer is unused, and on the benchmark world it
/// was 65 MB of the card's memory holding nothing (see
/// `grown_capacity`). Checked over every size a growth can be asked
/// for, so that a change to the factor that brings the waste back
/// fails here rather than in a measurement nobody reruns.
#[test]
fn a_buffer_that_has_just_grown_is_never_more_than_a_third_empty() {
    for old in [2u64, 3, 64, 1000, 1 << 21] {
        for extra in [1u64, 2, old / 3, old / 2, old, old * 3] {
            let needed = old + extra.max(1);
            let Some(wanted) = grown_capacity(old, needed, u64::MAX) else {
                panic!("no growth from {old} for {needed}");
            };
            assert!(wanted >= needed, "grew {old} to {wanted}, short of {needed}");
            assert!(
                (wanted - needed) * 3 <= wanted,
                "grew {old} to {wanted} for {needed}: {} unused",
                wanted - needed
            );
        }
    }
}


fn list(capacity: u64) -> FreeList {
    let mut free = FreeList::default();
    free.extend(0, capacity);
    free
}

#[test]
fn allocations_do_not_overlap() {
    let mut free = list(100);
    let a = free.alloc(30).unwrap();
    let b = free.alloc(30).unwrap();
    let c = free.alloc(40).unwrap();
    let mut spans = [(a, 30), (b, 30), (c, 40)];
    spans.sort();
    assert_eq!(spans, [(0, 30), (30, 30), (60, 40)]);
    assert_eq!(free.total_free(), 0);
    assert!(free.alloc(1).is_none(), "handed out space it did not have");
}

#[test]
fn freed_neighbours_merge_back_into_one_run() {
    // Without merging, an hour of walking leaves a few thousand
    // chunk-sized holes, none of which fits the next chunk, and the
    // buffer grows forever with most of it free.
    let mut free = list(300);
    let a = free.alloc(100).unwrap();
    let b = free.alloc(100).unwrap();
    let c = free.alloc(100).unwrap();
    assert_eq!(free.holes(), 0);

    free.free(a, 100);
    free.free(c, 100);
    assert_eq!(free.holes(), 2, "two separate holes with b still held");
    // Returning the middle one has to close both gaps at once.
    free.free(b, 100);
    assert_eq!(free.holes(), 1, "the three runs did not merge");
    assert_eq!(free.total_free(), 300);
    assert_eq!(free.alloc(300), Some(0), "the whole buffer is one run again");
}

#[test]
fn a_hole_is_reused_before_the_buffer_is_asked_to_grow() {
    let mut free = list(100);
    let a = free.alloc(40).unwrap();
    let _b = free.alloc(40).unwrap();
    free.free(a, 40);
    // First fit: the reopened hole at the front, not the tail.
    assert_eq!(free.alloc(40), Some(a));
}

#[test]
fn a_run_too_small_is_skipped_rather_than_split_wrongly() {
    let mut free = list(100);
    let a = free.alloc(10).unwrap();
    let b = free.alloc(50).unwrap();
    free.free(a, 10); // a ten-element hole at the front
    let big = free.alloc(30).unwrap();
    assert_ne!(big, a, "a 30 went into a hole of 10");
    assert_eq!(big, b + 50);
}

#[test]
fn nothing_is_allocated_for_an_empty_mesh() {
    // A sky chunk has no geometry, and it must not consume a run --
    // nor may freeing its zero-size block corrupt the list.
    let mut free = list(100);
    assert_eq!(free.alloc(0), Some(0));
    assert_eq!(free.total_free(), 100);
    free.free(0, 0);
    assert_eq!(free.holes(), 1);
    assert_eq!(free.total_free(), 100);
}

#[test]
fn growth_leaves_every_existing_offset_where_it_was() {
    // The reason growth copies rather than repacks: a `GpuMesh`
    // handed out earlier still points at its own geometry.
    let mut free = list(100);
    let a = free.alloc(60).unwrap();
    let b = free.alloc(40).unwrap();
    assert!(free.alloc(10).is_none());
    free.extend(100, 100); // the new tail after doubling
    let c = free.alloc(10).unwrap();
    assert_eq!((a, b), (0, 60), "existing allocations moved");
    assert_eq!(c, 100, "the new space is past the old end");
}

#[test]
fn a_long_session_of_churn_stays_bounded() {
    // The property that matters: allocate and free in the order a
    // player walking a straight line would, and the list must not
    // grind down into unusable dust.
    let mut free = list(10_000);
    let mut live: Vec<(u64, u64)> = Vec::new();
    for step in 0..2_000u64 {
        let size = 40 + step % 60;
        if let Some(start) = free.alloc(size) {
            live.push((start, size));
        }
        if live.len() > 50 {
            let (start, size) = live.remove(0);
            free.free(start, size);
        }
    }
    assert!(
        free.holes() < 64,
        "the free list fragmented into {} holes",
        free.holes()
    );
}

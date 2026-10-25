use super::*;

// Any three ids: the packing cares how many kinds a section holds, never
// which. The game's own blocks are in the game's half of these tests
// (`voxel/packed.rs` there), which also packs the chunks its generator
// makes.
const ROCK: BlockId = 3;
const TURF: BlockId = 1;

/// A tiny deterministic generator, so a test that goes red goes red
/// the same way twice.
struct Noise(u64);
impl Noise {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

fn sky(pos: ChunkPos) -> Chunk {
    Chunk {
        pos,
        blocks: vec![AIR; CHUNK_VOLUME],
    }
}

#[test]
fn a_section_of_one_block_keeps_no_cells_at_all() {
    // The whole of the saving above the ground: a chunk of sky is
    // sixteen headers and not one byte on the heap, where the flat
    // array was 131 KB of zeroes.
    let packed = PackedChunk::pack(&sky(ChunkPos::new(0, 0)));
    assert_eq!(packed.heap_bytes(), 0);

    let mut half = sky(ChunkPos::new(0, 0));
    for cell in half.blocks.iter_mut().take(CHUNK_VOLUME / 2) {
        *cell = ROCK;
    }
    assert_eq!(PackedChunk::pack(&half).heap_bytes(), 0, "stone below, sky above: still no cells");
}

#[test]
fn every_cell_reads_back_what_was_packed_in_every_form() {
    // Four sections' worth of each form, and a check that the form
    // really is the one meant -- a roundtrip that quietly packed
    // everything wide would pass and prove nothing.
    let mut chunk = sky(ChunkPos::new(-3, 7));
    let mut noise = Noise(0x9E37_79B9_7F4A_7C15);
    for (index, cell) in chunk.blocks.iter_mut().enumerate() {
        let kinds = match index / SECTION_CELLS {
            0..=3 => 1,    // uniform
            4..=7 => 11,   // nibbles
            8..=11 => 200, // bytes
            _ => 4000,     // wide
        };
        *cell = (noise.next() % kinds) as BlockId + 1;
    }
    let packed = PackedChunk::pack(&chunk);
    let forms: Vec<&str> = packed
        .sections
        .iter()
        .map(|s| match s {
            Blocks::Uniform(_) => "uniform",
            Blocks::Nibbles { .. } => "nibbles",
            Blocks::Bytes { .. } => "bytes",
            Blocks::Wide(_) => "wide",
        })
        .collect();
    assert_eq!(&forms[0..4], ["uniform"; 4]);
    assert_eq!(&forms[4..8], ["nibbles"; 4]);
    assert_eq!(&forms[8..12], ["bytes"; 4]);
    assert_eq!(&forms[12..16], ["wide"; 4]);

    for (index, &id) in chunk.blocks.iter().enumerate() {
        assert_eq!(packed.get_index(index), id, "cell {index}");
    }
    assert_eq!(packed.to_blocks(), chunk.blocks);
    assert_eq!(packed.unpack().pos, chunk.pos);
}

#[test]
fn writes_of_every_kind_land_and_disturb_nothing_else() {
    // Random writes against a flat mirror, through every transition
    // there is: uniform to nibbles, nibbles to bytes, bytes to wide,
    // and the repacks in between.
    let mut mirror = sky(ChunkPos::new(0, 0));
    for (index, cell) in mirror.blocks.iter_mut().enumerate() {
        if index < SECTION_CELLS * 4 {
            *cell = ROCK;
        }
    }
    let mut packed = PackedChunk::pack(&mirror);
    let mut noise = Noise(12345);
    for step in 0..60_000u64 {
        let index = (noise.next() % CHUNK_VOLUME as u64) as usize;
        // The alphabet widens as the test goes on, so every section
        // walks all the way up through the forms.
        let alphabet = 2 + step / 150;
        let id = (noise.next() % alphabet) as BlockId;
        mirror.blocks[index] = id;
        packed.set_index(index, id);
    }
    assert_eq!(packed.to_blocks(), mirror.blocks);
}

#[test]
fn a_seventeenth_kind_in_a_section_widens_it_without_losing_the_other_sixteen() {
    let mut chunk = sky(ChunkPos::new(0, 0));
    for (cell, id) in chunk.blocks.iter_mut().take(SECTION_CELLS).enumerate() {
        *id = (cell % 16) as BlockId + 1;
    }
    let mut packed = PackedChunk::pack(&chunk);
    assert!(matches!(packed.sections[0], Blocks::Nibbles { .. }));
    packed.set_index(100, 999);
    assert!(matches!(packed.sections[0], Blocks::Bytes { .. }));
    chunk.blocks[100] = 999;
    assert_eq!(packed.to_blocks(), chunk.blocks);
}

#[test]
fn a_palette_full_of_blocks_that_are_gone_is_compacted_rather_than_widened() {
    // A section dug through and rebuilt: sixteen kinds came and went,
    // two remain. Its palette is full, and the next new kind must not
    // turn a 2 KB section into a 4 KB one for blocks that do not exist.
    let mut packed = PackedChunk::pack(&sky(ChunkPos::new(0, 0)));
    for kind in 1..=15 {
        packed.set_index(7, kind);
    }
    packed.set_index(7, AIR);
    let before = packed.heap_bytes();
    packed.set_index(8, TURF);
    assert!(
        matches!(packed.sections[0], Blocks::Nibbles { .. }),
        "a section of two kinds went to {:?} bytes",
        packed.heap_bytes()
    );
    assert!(packed.heap_bytes() <= before);
    assert_eq!(packed.get_index(8), TURF);
    assert_eq!(packed.get_index(7), AIR);
}

#[test]
fn writing_what_a_uniform_section_already_holds_keeps_it_uniform() {
    let mut packed = PackedChunk::pack(&sky(ChunkPos::new(0, 0)));
    packed.set(3, 200, 9, AIR);
    assert_eq!(packed.heap_bytes(), 0);
}

#[test]
fn a_run_copied_out_is_the_same_as_reading_it_a_cell_at_a_time() {
    let mut chunk = sky(ChunkPos::new(0, 0));
    let mut noise = Noise(777);
    for (index, cell) in chunk.blocks.iter_mut().enumerate() {
        let kinds = [1, 3, 40, 3000][(index / SECTION_CELLS) % 4];
        *cell = (noise.next() % kinds) as BlockId;
    }
    let packed = PackedChunk::pack(&chunk);
    let mut row = [0 as BlockId; CHUNK_SIZE_X];
    for y in 0..CHUNK_SIZE_Y {
        for z in 0..CHUNK_SIZE_Z {
            for (x0, width) in [(0, 16), (0, 1), (15, 1), (5, 7)] {
                let start = Chunk::index(x0, y, z);
                packed.copy_run(start, &mut row[..width]);
                assert_eq!(&row[..width], &chunk.blocks[start..start + width], "y {y} z {z} x {x0}+{width}");
            }
        }
    }
}

#[test]
#[should_panic(expected = "check is_well_formed before packing")]
fn a_chunk_of_the_wrong_length_is_refused_rather_than_padded() {
    let _ = PackedChunk::pack(&Chunk {
        pos: ChunkPos::new(0, 0),
        blocks: vec![ROCK; CHUNK_VOLUME - 1],
    });
}

#[test]
fn a_sunlit_or_a_dark_section_of_light_is_one_byte() {
    let mut flat = vec![0x0Fu8; CHUNK_VOLUME];
    for cell in flat.iter_mut().take(SECTION_CELLS * 5) {
        *cell = 0;
    }
    let light = PackedLight::pack(&flat);
    assert_eq!(light.heap_bytes(), 0);
    assert_eq!(light.to_vec(), flat);
}

#[test]
fn light_is_made_dense_only_by_a_write_that_changes_something() {
    let mut light = PackedLight::pack(&vec![0x0F; CHUNK_VOLUME]);
    light.set(Chunk::index(1, 200, 1), 0x0F);
    assert_eq!(light.heap_bytes(), 0, "writing fifteen into the sky cost a section");
    light.set(Chunk::index(1, 200, 1), 0x3F);
    assert_eq!(light.heap_bytes(), SECTION_CELLS);
    assert_eq!(light.get(Chunk::index(1, 200, 1)), 0x3F);
    assert_eq!(light.get(Chunk::index(2, 200, 1)), 0x0F, "the rest of the section kept its value");
}

#[test]
fn a_light_section_says_it_is_uniform_only_while_every_cell_agrees() {
    let mut light = PackedLight::pack(&vec![0x0F; CHUNK_VOLUME]);
    assert_eq!(light.uniform_section(12), Some(0x0F));
    light.set(Chunk::index(0, 12 * SECTION_HEIGHT, 0), 0x0E);
    assert_eq!(light.uniform_section(12), None, "a section with two values called itself uniform");
    assert_eq!(light.uniform_section(11), Some(0x0F), "the write reached the section below");
}

#[test]
fn light_reads_back_cell_for_cell_and_run_for_run() {
    let mut flat = vec![0u8; CHUNK_VOLUME];
    let mut noise = Noise(4242);
    for (index, cell) in flat.iter_mut().enumerate() {
        if (index / SECTION_CELLS) % 2 == 1 {
            *cell = noise.next() as u8;
        }
    }
    let light = PackedLight::pack(&flat);
    for (index, &value) in flat.iter().enumerate() {
        assert_eq!(light.get(index), value);
    }
    let mut row = [0u8; CHUNK_SIZE_X];
    for y in (0..CHUNK_SIZE_Y).step_by(7) {
        let start = Chunk::index(0, y, 9);
        light.copy_run(start, &mut row);
        assert_eq!(&row[..], &flat[start..start + CHUNK_SIZE_X]);
    }
    assert_eq!(light.to_vec(), flat);
}

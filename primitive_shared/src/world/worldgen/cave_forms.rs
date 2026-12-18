//! What the water builds out of limestone besides the spikes.
//!
//! ## What was asked
//!
//! "В игре есть сталагмиты, но они редкие и не используются в игре. Сделай
//! новые виды модели и расположи их в пещерах и других местах." A cave of
//! the carbonates had a spike every few roof cells and nothing else, and
//! the spike gave a pebble. Now the same cave grows the six things a wet
//! limestone cave really has (`dripstone::Form`), a piece of any of them is
//! calcite the kiln burns to lime, and the water that builds them shows on
//! the surface too.
//!
//! ## Where, and how often
//!
//! **In the carbonates only, as the spikes are** (`dripstone::forms_in`): a
//! granite chamber stays bare, and that is still the information it was --
//! a player who finds straws and gours has found limestone under rain.
//!
//! **Damp, wet or dry.** A chamber is *damp* -- a region [`CHAMBER`] blocks
//! on a side where the water comes through faster along its joints -- one
//! time in [`DAMP_SHARE`] under a wet sky (`grow_dripstone`'s wetness: water
//! standing over the column, or rain), and half as often under a dry one.
//! The damp chamber is where the forms crowd: straws over a fifth of its
//! roof, a curtain along each crack, flowstone and gours over its floor and
//! now and then a massive column. A wet one has a scatter of each; a dry one
//! a few straws, a curtain here and there and a lobe of flowstone.
//!
//! It used to be damp only under a wet sky, and the first measurement said
//! why that was wrong: the tests' block of limestone country lies under a
//! dry sky, and the forms added an eighth to its dripstone -- the "rare"
//! the owner had asked to be rid of. Water finds a joint in dry country
//! too; it finds fewer.
//! Clustered rather than even, because an even scatter reads as wallpaper
//! and a damp chamber reads as a *place* -- the one in a cave system a
//! player remembers and comes back to with a basket.
//!
//! Rejected: **density by the humidity field alone**, every wet cave the
//! same. It made every limestone cave in the rainforest the damp chamber,
//! which is the wallpaper again at a larger scale.
//!
//! **And outside the caves**, each where the same chemistry happens in the
//! open:
//!
//! * **Sea grottoes** (`features`, `FeatureKind::SeaGrotto`): a chamber the
//!   waves cut into a cliff at the sea's own level, open to the sea and
//!   floored with it. Carved on rocky coasts of any rock -- and dressed
//!   with straws and curtains here only where the roof is a carbonate,
//!   which is how a grotto under limestone differs from one under granite.
//! * **Tufa springs** (`features`, `FeatureKind::TufaSpring`): a spring
//!   coming out of a limestone hillside lays the lime it carried down again
//!   as it spreads -- a stair of cream travertine pools stepping down the
//!   slope (`types::BLOCK_TRAVERTINE`), Pamukkale at the scale of a garden.
//! * **Bare karst** ([`WorldGen::raise_karst`]): where limestone is the
//!   ground itself, bare of soil, the rain has cut it into pinnacles and
//!   sharp ridges a block to three high, standing in lines along the
//!   joints. A field of them is a thing to pick a way across, not a meadow.
//! * **Icicles** are not here: they are the season's, grown and melted by
//!   the server (`icicles` there), because a chunk is generated once for
//!   every season.
//!
//! ## Old worlds
//!
//! **Only a planet grows any of it** (`WorldGen::cave_forms`), and
//! `PRIMITIVE_CAVE_FORMS=0` draws the planet as it was, to the block, for the
//! "before" of a picture -- `ranges::reworked`'s kind of hook, read once for
//! the life of the process so no chunk of one world is drawn both ways.
//!
//! A world on an older scale is drawn by the generator it was made with,
//! and this pass is not in it: a regional, Earth or landformed world's caves
//! grow exactly the spikes they grew yesterday.
//!
//! **A planet already on a disk gets them everywhere at once, and that is
//! not a seam.** A save is the player's edits and never the chunks
//! (`scale`'s module note): every chunk of a planet is regenerated from the
//! seed whenever it is needed, the walked chunks as much as the unwalked
//! ones, so there is no old chunk beside a new one for a border to run
//! between. What could clash is an edit, and an edit always wins its cell:
//! a tunnel a player dug is air in `edits.bin` and stays air whatever this
//! would have grown there. The one thing that can land in a player's way is
//! a pinnacle on a bare limestone outcrop where somebody built -- bare rock
//! on a slope, the ground people build on least -- or a grotto under a
//! cliff-top camp, which leaves two cells of roof. Both were weighed against
//! a fifth `Scale` for the planet, and a new scale is a new key in
//! `world.toml`, the server's settings and the handshake for a few blocks of
//! limestone: the precedent is the planet's own reworked relief
//! (`ranges::reworked`), which moved far more ground under every planet
//! than this does, the same way.
//!
//! ## Rejected
//!
//! * **More of the spikes, nothing else.** Denser is not more interesting:
//!   a chamber twice as full of cones is the same chamber.
//! * **Writing them into `grow_dripstone`.** One pass would have been
//!   tidier, and it would have changed the spikes of every planet chunk --
//!   the rolls the old pass makes are its own, and a pass of its own after
//!   it leaves them where they stood and only fills air they left.

use std::sync::OnceLock;

use noise::NoiseFn;

use super::{hash2, Chunk, ColumnCache, WorldGen, BEDROCK_TOP, SEA_LEVEL};
use crate::dripstone::{formed, forms_in, Form};
use crate::types::{
    block_kind, BlockId, BLOCK_AIR, BLOCK_DOLOMITE, BLOCK_LIMESTONE, BLOCK_STALACTITE, BLOCK_STALAGMITE, BLOCK_WATER,
    CHUNK_SIZE_X, CHUNK_SIZE_Z,
};

/// Whether a planet grows the forms, the grottoes, the springs and the
/// karst: true unless **`PRIMITIVE_CAVE_FORMS=0`**. See the module note.
pub(super) fn switched_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| !std::env::var("PRIMITIVE_CAVE_FORMS").is_ok_and(|v| v.trim() == "0"))
}

/// The side of a chamber, as a power of two: a region eight blocks on a
/// side and eight high. About the size of a room a cave opens into -- a
/// passage crosses several, and one damp one is a stretch of a passage.
pub(super) const CHAMBER: i32 = 3;

/// One chamber under a wet sky in this many is damp, and one in twice as
/// many under a dry one. See the module note.
pub(super) const DAMP_SHARE: u32 = 2;

/// `grow_dripstone`'s line for a wet sky, for its reason.
const WET_SKY: f64 = 0.15;

/// How far a floor's form looks up for its roof: a gour under the open sky
/// is a puddle on the surface. `grow_dripstone`'s reach.
const ROOF_REACH: i32 = 16;

/// How high over the sea a grotto's roof is dressed. A grotto is carved to
/// four over the water (`features`); six leaves a cliff's overhang room.
const GROTTO_ROOF: i32 = 6;

/// The chances of each form, out of 64 a cell, in a chamber of one wetness.
#[derive(Debug, Clone, Copy)]
struct Odds {
    /// A roof cell hung with straws.
    straws: u32,
    /// A roof cell on a crack's line hung with a curtain.
    curtain: u32,
    /// A roof cell over a floor of the same rock that a massive column
    /// joins to it.
    column: u32,
    /// A floor cell under flowstone.
    flowstone: u32,
    /// A floor cell holding a gour.
    rimstone: u32,
}

/// **Damp**: the roof a fifth straws, a crack a curtain in two cells of
/// three, a massive column in thirty-two roof cells over a floor -- several
/// to a chamber -- and the floor a sheet of flowstone and gours.
const DAMP: Odds = Odds { straws: 14, curtain: 40, column: 2, flowstone: 10, rimstone: 8 };
/// **Wet**: a scatter of each, and no massive column, which is the water
/// of a very long time in a very wet place.
const WET: Odds = Odds { straws: 5, curtain: 12, column: 0, flowstone: 3, rimstone: 2 };
/// **Dry**: a few straws, a curtain on a crack now and then, a lobe of
/// flowstone. Not nothing: a dry limestone cave has still been wet once.
const DRY: Odds = Odds { straws: 3, curtain: 8, column: 0, flowstone: 2, rimstone: 1 };

/// One gour in this many has pearls in it: the find inside the find.
const PEARLS_IN: u32 = 6;

impl WorldGen {
    /// Whether this world grows what this module grows. See the module note.
    pub(super) fn cave_forms(&self) -> bool {
        self.cave_forms
    }

    /// The same generator with the cave's forms switched on or off, so a test
    /// can ask one planet both ways. See the module note.
    #[cfg(test)]
    pub(super) fn with_cave_forms(mut self, on: bool) -> Self {
        self.cave_forms = on;
        self
    }

    /// Whether the chamber a cell is in is damp: one region in
    /// [`DAMP_SHARE`] under a wet sky and in twice that under a dry one,
    /// read off the world position so every chunk agrees. The dry country's
    /// damp chambers are some of the wet country's, so a chamber is never
    /// damp only because its sky is dry.
    pub(super) fn damp_chamber(&self, gx: i32, y: i32, gz: i32, wet: bool) -> bool {
        let (rx, ry, rz) = (self.wrap_x(gx) >> CHAMBER, y >> CHAMBER, gz >> CHAMBER);
        let share = if wet { DAMP_SHARE } else { DAMP_SHARE * 2 };
        hash2(rx.wrapping_mul(7919).wrapping_add(ry), rz, self.seed ^ 0xDA4B_C0DE).is_multiple_of(share)
    }

    /// **The forms past the spikes**, into the air `grow_dripstone` left. See
    /// the module note for where and how often.
    ///
    /// Column by column and never across a seam, as the spikes are: every
    /// roll is the world position's, and the one thing a form reads beyond
    /// its own cell -- the floor a massive column reaches down to -- is in
    /// its own column.
    pub(super) fn grow_cave_forms(&self, blocks: &mut [BlockId], origin_x: i32, origin_z: i32, columns: &ColumnCache) {
        if !self.cave_forms {
            return;
        }
        let at = |lx: i32, y: i32, lz: i32| Chunk::index(lx as usize, y as usize, lz as usize);
        let ceiling = (SEA_LEVEL + GROTTO_ROOF).min(self.top() - 2);
        for lz in 0..CHUNK_SIZE_Z as i32 {
            for lx in 0..CHUNK_SIZE_X as i32 {
                let (gx, gz) = (origin_x + lx, origin_z + lz);
                let column = columns.at(lx, lz);
                let under_water = column.water > column.height;
                let mut wet_sky: Option<bool> = None;
                for y in (BEDROCK_TOP + 1)..=ceiling {
                    if blocks[at(lx, y, lz)] != BLOCK_AIR {
                        continue;
                    }
                    let (above, below) = (blocks[at(lx, y + 1, lz)], blocks[at(lx, y - 1, lz)]);
                    let roof = forms_in(above);
                    let floor = forms_in(below);
                    if !roof && !floor {
                        continue;
                    }
                    // **Over the caves' ceiling, a sea grotto's roof and
                    // nothing else**: the scatter's line (`SEA_LEVEL - 4`)
                    // is where a cave is as often a hollow in a hillside,
                    // and the one hollow up there that is a cave is a roof
                    // of rock over the sea.
                    let grotto = y > SEA_LEVEL - 4;
                    if grotto && !(roof && over_the_sea(blocks, lx, y, lz)) {
                        continue;
                    }
                    let wet = grotto || under_water || *wet_sky.get_or_insert_with(|| self.humidity(gx, gz) > WET_SKY);
                    let odds = match (wet, self.damp_chamber(gx, y, gz, wet)) {
                        (_, true) => DAMP,
                        (true, false) => WET,
                        _ => DRY,
                    };
                    let roll = hash2(self.wrap_x(gx), gz.wrapping_mul(53).wrapping_add(y), self.seed ^ 0xCA7E_F0A3);
                    let pick = roll % 64;
                    if roof {
                        // A massive column, floor to roof: only down to a
                        // floor of the same water's rock, and only where
                        // there are two cells of air for its stone.
                        if pick < odds.column {
                            let mut floor_y = y - 1;
                            while floor_y > BEDROCK_TOP && y - floor_y <= 8 && blocks[at(lx, floor_y, lz)] == BLOCK_AIR {
                                floor_y -= 1;
                            }
                            if y - floor_y >= 3 && forms_in(blocks[at(lx, floor_y, lz)]) {
                                blocks[at(lx, y, lz)] = formed(BLOCK_STALACTITE, Form::Capital);
                                for shaft in floor_y + 1..y {
                                    blocks[at(lx, shaft, lz)] = formed(BLOCK_STALAGMITE, Form::Massive);
                                }
                                continue;
                            }
                        }
                        // **A curtain hangs along a crack**, a line through
                        // the chamber's region -- so a crack is a row of
                        // sheets that carry on cell to cell (`CURTAIN_X`'s
                        // ends), not a sheet here and there.
                        let (along_z, on_crack) = self.crack(gx, y, gz);
                        if on_crack && (roll >> 6) % 64 < odds.curtain {
                            blocks[at(lx, y, lz)] = formed(BLOCK_STALACTITE, Form::Curtain(along_z));
                            continue;
                        }
                        if pick >= odds.column && pick < odds.column + odds.straws {
                            blocks[at(lx, y, lz)] = formed(BLOCK_STALACTITE, Form::Straws);
                        }
                        continue;
                    }
                    // The floor's forms need a roof, for the spikes' reason.
                    if !roofed(blocks, lx, y, lz, self.top()) {
                        continue;
                    }
                    if pick < odds.flowstone {
                        blocks[at(lx, y, lz)] = formed(BLOCK_STALAGMITE, Form::Flowstone);
                    } else if pick < odds.flowstone + odds.rimstone {
                        let form = if (roll >> 8).is_multiple_of(PEARLS_IN) { Form::Pearls } else { Form::Rimstone };
                        blocks[at(lx, y, lz)] = formed(BLOCK_STALAGMITE, form);
                    }
                }
            }
        }
    }

    /// The crack through a chamber's roof: which way it runs, and whether
    /// this cell is on it. One crack a region, at a rolled offset.
    fn crack(&self, gx: i32, y: i32, gz: i32) -> (bool, bool) {
        let wx = self.wrap_x(gx);
        let (rx, ry, rz) = (wx >> CHAMBER, y >> CHAMBER, gz >> CHAMBER);
        let roll = hash2(rx.wrapping_mul(613).wrapping_add(ry), rz, self.seed ^ 0xC2AC_4ED0);
        let along_z = roll & 1 == 1;
        let line = ((roll >> 1) % (1 << CHAMBER)) as i32;
        let side = 1 << CHAMBER;
        // Along z, the crack is a line of constant x.
        let on = if along_z { wx.rem_euclid(side) == line } else { gz.rem_euclid(side) == line };
        (along_z, on)
    }

    /// **Pinnacles and ridges on bare limestone**: where the top of a column
    /// is the rock itself, with no soil on it, the rain has cut it into
    /// spires one to three blocks high standing in lines along the joints.
    ///
    /// **Along the joints, not scattered.** A ridged field ([`karst_ridge`])
    /// draws lines a dozen blocks apart, and a column on one stands up; off
    /// them a rare lone pinnacle. Scattered evenly, a hillside of them read
    /// as somebody's stack of blocks.
    ///
    /// Limestone and dolomite and not chalk or marble: chalk is too soft
    /// to stand in a spire, and marble's bare ground is a mountain's, which
    /// has its own relief. Never over water or under a tree: the cell over
    /// the top is air, or nothing stands.
    pub(super) fn raise_karst(&self, blocks: &mut [BlockId], origin_x: i32, origin_z: i32, columns: &ColumnCache) {
        if !self.cave_forms {
            return;
        }
        let at = |lx: i32, y: i32, lz: i32| Chunk::index(lx as usize, y as usize, lz as usize);
        for lz in 0..CHUNK_SIZE_Z as i32 {
            for lx in 0..CHUNK_SIZE_X as i32 {
                let column = columns.at(lx, lz);
                let top = column.height;
                if top <= SEA_LEVEL || top + 4 >= self.top() || column.water > top {
                    continue;
                }
                if !matches!(block_kind(blocks[at(lx, top, lz)]), BLOCK_LIMESTONE | BLOCK_DOLOMITE) {
                    continue;
                }
                let (gx, gz) = (origin_x + lx, origin_z + lz);
                let ridge = self.karst_ridge(gx, gz);
                let roll = hash2(self.wrap_x(gx), gz, self.seed ^ 0x4A25_7000);
                let high = if ridge > 0.86 && !roll.is_multiple_of(3) {
                    1 + ((ridge - 0.86) / 0.045) as i32 + (roll >> 8 & 1) as i32
                } else if roll.is_multiple_of(29) {
                    1 + (roll >> 8 & 1) as i32
                } else {
                    0
                };
                for y in top + 1..=top + high.min(3) {
                    if blocks[at(lx, y, lz)] != BLOCK_AIR {
                        break;
                    }
                    blocks[at(lx, y, lz)] = blocks[at(lx, top, lz)];
                }
            }
        }
    }

    /// The joints bare karst is cut along: 1 on a joint, falling away
    /// between them. A ridged Perlin field read on the planet's own columns.
    pub(super) fn karst_ridge(&self, gx: i32, gz: i32) -> f64 {
        let (x, z) = (f64::from(self.wrap_x(gx)) / 11.0 + 517.3, f64::from(gz) / 11.0 - 211.9);
        1.0 - self.detail_noise.get([x, z]).abs()
    }
}

/// Whether the air at `y` is a sea grotto's: water a few cells under it at
/// the sea's own level, and a roof three thick over it -- a cave, not the
/// underside of a ledge.
fn over_the_sea(blocks: &[BlockId], lx: i32, y: i32, lz: i32) -> bool {
    let at = |y: i32| Chunk::index(lx as usize, y as usize, lz as usize);
    let mut down = y - 1;
    while down > SEA_LEVEL - 3 && blocks[at(down)] == BLOCK_AIR {
        down -= 1;
    }
    let sea = blocks[at(down)] == BLOCK_WATER && (SEA_LEVEL - 2..=SEA_LEVEL).contains(&down);
    sea && (y + 1..=y + 3).all(|up| blocks[at(up)] != BLOCK_AIR && blocks[at(up)] != BLOCK_WATER)
}

/// Whether rock -- anything not air -- stands over the air at `y` within
/// [`ROOF_REACH`]. `grow_dripstone`'s question for a lone stalagmite.
fn roofed(blocks: &[BlockId], lx: i32, y: i32, lz: i32, top: i32) -> bool {
    let at = |y: i32| Chunk::index(lx as usize, y as usize, lz as usize);
    let mut up = y + 1;
    while up < top && up - y <= ROOF_REACH {
        if blocks[at(up)] != BLOCK_AIR {
            return forms_in(blocks[at(up)]) || super::is_rock(block_kind(blocks[at(up)]));
        }
        up += 1;
    }
    false
}

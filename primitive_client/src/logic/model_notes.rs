//! Why each shipped model is shaped the way it is.
//!
//! The models are files now (`assets/models`, read by `logic::models`),
//! and a `.bbmodel` has nowhere to say *why* an ear sits where it does.
//! These notes do, under the file and the box they are about -- so the next
//! person moving a box in Blockbench can read what it was put there for
//! before moving it back.
//!
//! A box's note is a `- **name**:` line, and
//! `every_box_a_note_is_about_is_in_its_file` keeps them honest: rename a
//! box in Blockbench and rename its note here.
//!
//! **Every model is voxels** (`logic::voxel_grid`): every box on the texel
//! grid of its model, a whole number of texels every way, and every face
//! wearing its picture one texel to a sixteenth. Notes that used to say "a
//! fifth of a sixteenth proud of the body, so the two do not fight" are gone
//! with the fifths: a box that must not share a plane with its neighbour
//! stands a whole texel off it, or meets it face to face with the two faces
//! pointing opposite ways, which is the only way two voxels can meet.
//!
//! **How the animals were redrawn**, in September 2026, after looking at how
//! voxel artists draw animals from a handful of cubes -- MagicaVoxel
//! collections, the Crossy Road cast, the "reducing the greebles" rules of
//! voxel character art. What they agree on, and what every model below is
//! held to:
//!
//! * **The silhouette first.** At thirty blocks an animal is a dozen pixels,
//!   and what a player recognises is the outline: so each species has two or
//!   three things that are its own and are drawn *big* -- a hare's ears, a
//!   boar's bristled back and tusks, a bear's hump, a fox's brush, an elk's
//!   palms and bell -- and everything else stays plain.
//! * **Heads a size up.** A head drawn to true scale is a lump at the front
//!   of a body; voxel animals carry theirs a little larger and a little
//!   forward, on a neck narrower than the head.
//! * **One texel of eye**, dark, and nothing else in the face but a nose.
//!   An eye two texels across is a hole (`tools/textures/voxel_eyes.py`).
//! * **Colour in patches, not noise**: the hide's own grain, a pale belly or
//!   tail, dark legs -- contrast the eye picks out at a distance.
//! * **Every limb its own box** set a texel inside the body's side, so it
//!   swings without its outer face sweeping through the body's.
//! * **A head narrower or wider than whatever it can nod into**, never the
//!   same width: a head the width of its neck, nodding, lays its sides in the
//!   neck's planes. Where a head has to be the body's width -- a rat's, a
//!   fish's -- it is a texel clear of the body on a thin neck, or it does not
//!   nod at all.
//!   Where a file does not keep these two -- and twenty-two of them did not,
//!   a wolf's leg as wide as its flank, a horse's neck as wide as its chest
//!   -- the moving part is drawn a fifth of a texel off the plane while it
//!   moves (`logic::animal_tucks`), which keeps the silhouette the file drew.
//! * **Odd widths sit on a grid half a texel off the middle.** A beak one
//!   texel wide cannot be centred on a head two wide; a bird, a rat and a
//!   fish are laid on half-sixteenths across (every x in their files is a
//!   half), so a head three wide carries a beak one wide in its middle.
//!
//! **...and redrawn again in October 2026, in the register of Vintage Story
//! and TerraFirmaCraft**, because "the animals are primitive cubes". The
//! rules above still hold; what changed is how many boxes a species is
//! allowed. Read off the Vintage Story wiki's renders of its bighorn and
//! mouflon sheep, its elk and its bears, and off the anatomy every model
//! below names in its own note:
//!
//! * **A body is a barrel, not a brick**: a trunk with a chest box in front
//!   of it, a rump behind, a belly under it and a ridge over the withers or
//!   the croup, each a texel narrower than the trunk -- so the outline is
//!   rounded at every end it is seen from.
//! * **A leg is the leg's own bones**: forearm, knee, cannon and hoof on a
//!   hoofed animal, thigh, hock, cannon and hoof behind; a carnivore's
//!   pastern and foot. Every box of a leg turns about the top of that leg
//!   (`Part::pivot`), so a stride moves the whole limb and nothing parts.
//! * **A hoof is the bottom of its picture**: the hoof's own box, its four
//!   sides cut from the last rows of the hoof picture (the `uv` in the
//!   file says where, `Part::cuts`). A leg that *was* the hoof picture, cut
//!   from wherever, wore the picture's dark rows as black bands at a
//!   different height on every face -- the sheep's "чёрная хрень на ногах".
//! * **Hair and wool are boxes of their own**: a mane in a crest and in
//!   strands falling down the neck, a tail as a dock with strands hung from
//!   it, a fleece as clumps standing proud of the body (`animal_model::FLEECE`).
//! * **Features are shapes**: curled horns in five boxes, antlers that
//!   branch, an elk's palm with points on its rim, tusks out of the jaw, ear
//!   tips, a bird's wing as an arm, coverts over it, a hand and its fingers.
//!
//! Triangles, standing (12 a box): sheep 528 (was 120), horse 576 (228),
//! deer 516 (180), elk 576 (204), boar 360 (168), wolf 360 (132), bear 312
//! (204); a herd of twenty sheep is about ten and a half thousand, which an
//! Adreno 710 draws in a quarter of a millisecond at the frame's own
//! measured cost a triangle (`CLAUDE.md`, where the frame goes).
//!
//! ## animals/boar.bbmodel
//!
//! The boar: wedge-headed, high in the shoulder, bristled along its back.
//!
//! It is built to stand a block at the shoulder, because that is what
//! `Species::Boar.height()` says -- a model taller than its collider is an
//! animal you cannot hit in the head.
//!
//! - **bristles**: The crest of bristles over the shoulders, the highest
//!   box of the boar, running back along the spine as a lower ridge.
//!
//! - **head**: The wedge, carried low and forward, with the brow ridge over
//!   it and the cheeks under it.
//!
//! - **snout**: The snout, its disc of a nose on the end.
//!
//! - **tusk left**: Up out of the lower jaw beside the snout, four tall: the
//!   tusks are the boar at ten metres.
//!
//! - **tail**: Short, with its tuft.
//!
//! ## animals/deer.bbmodel
//!
//! The deer: a red deer stag, long in the leg and the neck.
//!
//! **Proportions from the red deer**: nose to tail about two metres on a
//! shoulder a little over one, a neck carried up at about forty-five
//! degrees, a short pale tail on a pale rump, and antlers that branch: a brow
//! tine forward, a beam up and a fork at the crown.
//!
//! - **body**: The barrel, with the chest, a pale rump and belly, the withers
//!   and the loin each a texel inside it.
//!
//! - **neck**: The base of the neck, and the upper neck stepped up and
//!   forward of it, the throat under that.
//!
//! - **muzzle**: In front of the head and a texel under its top; the jaw
//!   under the head behind it.
//!
//! - **antler left beam**: Up out of the crown; the brow tine forward over
//!   the face, the fork out and the crown up from it, and a back tine. The
//!   top stays under 1.8 blocks, inside the collider's slack.
//!
//! - **hind leg left**: The thigh, the hock a texel behind it and the
//!   cannon under the hock -- the bend a deer stands on.
//!
//! ## animals/wolf.bbmodel
//!
//! The wolf: a narrow body on long legs, a ruff over the shoulders, a brush
//! carried low.
//!
//! - **ruff**: The thick fur of the neck and shoulders, wider than the body:
//!   the wolf's outline is heavy in front and light behind.
//!
//! - **cheek**: The fur standing out behind the eyes, wider than the skull.
//!
//! - **muzzle**: Long and narrow, the jaw a texel under it.
//!
//! - **ear left**: Upright and pointed: an ear, and a tip a texel narrower.
//!
//! - **tail**: Carried low, thickening to its brush and dark at the tip.
//!
//! ## animals/hare.bbmodel
//!
//! The hare: long ears, long hind feet flat on the ground, a white scut.
//!
//! - **haunch left**: The hind leg folded, over the long foot it sits on.
//!
//! - **ear left**: Long and upright, dark at the tip.
//!
//! ## animals/fish.bbmodel
//!
//! The fish: a body, a head with its eye, a forked tail on a stalk, a
//! dorsal fin in two steps, an anal fin, and the pectoral fins that paddle.
//! The cod, the trout, the pike and the herring are the same fish at their
//! own lengths, depths and snouts.
//!
//! ## animals/cod.bbmodel
//!
//! The cod: deep, with a second dorsal fin and the barbel under its chin.
//!
//! ## animals/zebra.bbmodel
//!
//! The zebra: a plains zebra, a striped horse a little under the deer at the
//! shoulder. **Proportions from the plains zebra**: shoulder 1.3 m on a body
//! of 2.2, a tail half a metre with a tuft, an upright mane.
//!
//! - **mane**: Standing up along the neck, as a zebra's does -- it does not
//!   fall to one side.
//!
//! - **head**: A horse's head in the horse's staircase: head, face, muzzle.
//!
//! - **tail tuft**: The black tuft at the end of the tail.
//!
//! ## animals/horse.bbmodel
//!
//! The horse: a dark bay with a blaze, the animal a person rides.
//!
//! **Rebuilt in October 2026** ("модель лошади переделай, её седло и прочее
//! выглядит странно"), from `tools/models/horse_model.py`'s numbers -- which is
//! where to change it from, since it writes this file, the stallion and the
//! tack together and keeps the three agreeing. What was wrong with the old
//! one was its outline: a barrel on four posts, a short neck, a head that
//! was one box with a lump on it. What a horse is at thirty blocks is the
//! neck rising out of the withers, the head hung off it nose-down, and legs
//! that bend at a knee in front and a hock behind.
//!
//! **Proportions from equine conformation**: the body as long as the horse
//! is high at the withers, the depth of the barrel a little under the leg
//! from the elbow to the ground, a cannon short against the forearm, the
//! poll level with the withers' top and the muzzle below the elbow's
//! height. The saddle sits on the barrel's top (`animal_model::saddle_top`)
//! and the barrel's top is where it always was, so a rider sits where they
//! sat.
//!
//! **Its head group nods about the root of the neck**, not each box about
//! its own top: the neck, its arch, the head and the muzzle turning each about
//! their own tops would come apart the moment the head went down to graze.
//! The whole head is carried a texel lower than it was first drawn, so the
//! ears' tips are the top of the hit box (`Species::half_extents`).
//!
//! - **body**: Eight across: a rider's shins hang either side of it
//!   (`a_rider_s_feet_hang_either_side_of_a_horse_and_not_through_it`), so
//!   the shoulders and the hips stand a texel out of it in front of and
//!   behind where the legs hang.
//!
//! - **chest**: The breast between the forelegs, under the neck's root and
//!   meeting it face to face: run up beside the neck it shared the neck's
//!   sides, two pictures in one plane.
//!
//! - **belly**: Starts behind the forelegs' tops, whose sides it would
//!   otherwise lie in.
//!
//! - **neck**: The root of the neck, deep, out of the chest and the withers.
//!
//! - **neck middle**: The arch, stepped up and forward, narrower than the
//!   root; the throat under the upper neck gives it its depth.
//!
//! - **mane**: The crest along the top of the neck in three boxes, and two
//!   falls of hair down its right side close under the crest -- a mane lies
//!   to one side, and hung half way down the neck it read as a black patch.
//!
//! - **head**: The poll and the forehead, the eye in its side; the round of
//!   the cheek under it (`jaw`); the long face in front, lower; the muzzle
//!   lower again and the lip under that: a head carried nose-down in a
//!   staircase of boxes, none of them turned.
//!
//! - **forelock**: The hair over the forehead between the ears, a texel in
//!   front of the browband that lies on the forehead under it.
//!
//! - **ear left**: Two texels tall, the inside of the ear on its front:
//!   three stood over the hit box.
//!
//! - **fore knee left**: The knee; under it the black points of a bay --
//!   cannon, fetlock a texel deeper behind, and the hoof a texel deeper in
//!   front, its toe.
//!
//! - **hind leg left**: The gaskin, a texel short of the barrel's back so its
//!   back is not in the barrel's; the hock under it stands a texel behind
//!   the cannon, the point of it.
//!
//! - **tail**: The dock, and strands of three lengths falling from it.
//!
//! ## animals/horse_stallion.bbmodel
//!
//! The wild herd's stallion: the mare, box for box, heavier where a stallion
//! is heavier -- the root of the neck and the chest a texel wider each side,
//! the crest a texel higher and the forelock longer. At forty blocks what a
//! player picks out is the outline, so the difference is a shape and not a
//! darker picture. Written with the mare by the same script, and
//! `a_stallion_is_the_mare_with_a_heavier_neck_and_mane` holds the rest of
//! it to hers.
//!
//! - **neck**: A texel wider each side: as wide as the barrel, and stopping
//!   where the barrel begins, so its sides meet the flanks' at an edge and
//!   not in a plane.
//!
//! - **neck middle**: The mare's width, a texel higher: grown out sideways
//!   it buried the mane's fall and met the reins in their plane.
//!
//! - **mane fall**: The fall at the root of the neck hangs a texel further
//!   out, on the wider neck.
//!
//! ## animals/horse_tack.bbmodel
//!
//! Everything a horse wears, in its own frame: the saddle on the barrel's top
//! with its centre over the middle of the horse, because the middle is where
//! the server puts the rider (`horse::RIDER_LIFT`). Written with the horse
//! by `tools/models/horse_model.py`, and `the_tack_lies_on_the_horse_it_was_laid_on`
//! says when a horse reshaped in Blockbench has left its saddle behind.
//!
//! **Every strap a whole number of texels, a texel proud of what it lies
//! on**, or meeting it face to face, the two faces pointing opposite ways.
//!
//! - **pad**: The pale fleece under the saddle, showing at the edges: without
//!   it a leather saddle on a bay horse is brown on brown. It stops at the
//!   croup's front, which stands a texel over the back -- laid against the
//!   body alone its top lay in the croup's, two pictures on one plane.
//!
//! - **seat**: Dipped between a low pommel in front and the cantle behind,
//!   which rises in two steps (`cantle rise`): the curve of a saddle in
//!   boxes, where the old one stood a post at each end.
//!
//! - **flap**: The saddle's skirt down each side, over the girth's buckle,
//!   the stirrup leather hung outside it.
//!
//! - **girth**: A strap a texel wide under the belly and up each side to its
//!   buckle under the flap. It was a slab ten texels by ten round the barrel.
//!
//! - **stirrup**: Two pairs, each an iron frame -- a tread and two bars --
//!   on its leather. In `saddle unridden` the irons hang against the
//!   horse's side: an empty saddle with its irons down is a horse waiting
//!   for somebody. In `saddle ridden` each is under a boot, where the
//!   rider's own model says the sole is (`player_model::rider_foot`), to the
//!   nearest texel -- and its leather goes down to it, where the old one
//!   hung beside the empty iron's place with the rider's foot two texels
//!   away.
//!
//! - **bag**: Behind the saddle, over the loins, where a pack animal carries
//!   its load and a rider's legs are not; hung against the hip and not
//!   through it.
//!
//! - **bag strap**: Over the croup, a texel proud of it rather than inside it.
//!
//! - **noseband**: A band round the nose, a cheekpiece up each side and the
//!   headpiece over the poll behind the ears, the browband across the
//!   forehead: what reads as "somebody's horse" across a field, the halter's
//!   whole job.
//!
//! - **rein**: From the bit rings at the corners of the mouth back along the
//!   neck and up to the rider's hands over the withers, a stair of short
//!   straps a texel outside the head and the neck.
//!
//! ## skeletons/deer.bbmodel
//!
//! What a carcass nobody came back for turns into, lying where the animal
//! fell -- and every other file in `skeletons/` is built the same way, so
//! this note is theirs too.
//!
//! **Bones, not the animal painted in bone.** The skeleton used to be cut
//! out of the living boxes: the head shrunk and called a skull, the legs
//! thinned, four planks down each flank for ribs. Shrinking a head does not
//! make a skull; it makes a smaller head. So the living model was measured --
//! how wide, deep and long the body, how long the head, the legs, whether
//! there are tusks or antlers or a tail -- and a skeleton built from those
//! numbers out of bone-sized pieces, every bone a texel thick (two on an
//! animal ten wide) and every gap a texel: the least daylight a voxel
//! skeleton can show, and two boxes that do not touch cannot share a plane.
//!
//! **On its side, the way the carcass lay**: legs out to +x, the right flank
//! to the sky, the skull toward -z -- the frame `fallen_pose` rolls the
//! living model into, so a carcass that rots does not turn over as it goes.
//! An earlier skeleton lay on its belly with its limbs splayed, and nothing
//! four-legged dies spread-eagled; a skeleton built standing and rolled shows
//! the edge of its ribcage and its legs stacked. So the bones are laid lying.
//!
//! **Files since October 2026, written out once from the code that measured
//! the living models.** What that cost is the derivation: a deer made bigger
//! in Blockbench keeps a skeleton of the old deer until this file is moved
//! with it. What it bought is a skeleton somebody can change in Blockbench.
//!
//! - **vertebra**: Separate, along the ground on the back side, the spinous
//!   process away from the belly.
//!
//! - **rib**: A post up from the spine and a post down to the ground at the
//!   breastbone, the middle ribs the tallest so the cage is a barrel and not a
//!   crate, with daylight between one rib and the next.
//!
//! - **rib arch**: Over the upper flank, joining a rib's two posts.
//!
//! - **pelvis**: A plate over the loins on a post beside the spine.
//!
//! - **upper foreleg**: Legs lie in parallel pairs, flat and out from the
//!   belly -- forelegs forward, hind legs back, by about a sixth of a right
//!   angle, the only boxes in any model turned (about the vertical): square
//!   to the body is a table's legs. The lower bone turns a quarter-radian
//!   further, the bend at the knee, and the knee is a gap that grows with the
//!   bend, or the two boxes cross at the inside corner.
//!
//! - **skull**: Built upright and lying as the body does, its socket open to
//!   the sky between brow and cheekbone, a narrower snout before it and the
//!   jaw open under it; antlers where they grew.
//!
//! ## animals/antelope.bbmodel
//!
//! The antelope: an impala, slender, pale-bellied, with lyre horns.
//! **Proportions from the impala**: about 0.8 m at the shoulder, slender
//! legs, the male's horns lyre-shaped and ringed.
//!
//! - **horn left**: Up out of the crown and swept back to its tip.
//!
//! - **tail**: Short and dark.
//!
//! ## animals/lion.bbmodel
//!
//! The lion: low and long, the mane round its head and down its chest.
//!
//! - **mane**: Round the head and behind the face, with the back of it over
//!   the shoulders and a beard under the chin -- the mane is the lion at a
//!   distance.
//!
//! - **tail**: Hanging off the rump in two boxes, its dark tuft at the end.
//!
//! ## animals/bear.bbmodel
//!
//! The bear: a brown bear, humped at the shoulder, its head low on long
//! forelegs.
//!
//! **Proportions from the brown bear**: the hump of the digging muscles
//! over the shoulders, paws broader than the legs over them (twenty-one
//! centimetres across), a short tail, and a dished face with a long snout.
//!
//! - **shoulders**: Wider and deeper than the body behind them: the front
//!   half of a bear is the bigger half.
//!
//! - **hump**: Over the shoulders, a ridge of darker hair along it.
//!
//! - **fore paw left**: Broader than the leg, reaching forward of it, and
//!   swinging from the shoulder with it (`Part::pivot`); its claws a box in
//!   front of it.
//!
//! - **cheek**: The fur of the face, wider than the skull.
//!
//! - **snout**: Long, and its nose a box on the end of it.
//!
//! ## animals/fowl.bbmodel
//!
//! The fowl: a grouse, with a red comb over its eye.
//!
//! **Feathers are boxes and pictures both**: the body's plumage is a picture
//! of feathers lying like tiles; the folded wing is the coverts along the
//! flank with the long quills crossed over the rump; the spread wing is the
//! arm, its coverts over it, the trailing edge, the hand and two fingers at
//! the tip. The tail is a dock with its feathers fanned behind it, which is
//! what fans further on a landing (`animal_model::TAIL_FAN`).
//!
//! - **wing left**: The arm of the spread wing, hinged at the body's side;
//!   the coverts a texel over it, nearer the shoulder.
//!
//! - **wingtip left**: The hand, and its fingers past it, front and back.
//!
//! - **folded wing left**: The wing on the ground: coverts, and the quills
//!   behind it.
//!
//! - **tail feathers**: Fanned wider than the tail they grow from.
//!
//! ## animals/gull.bbmodel
//!
//! The gull: white, grey-winged, the hand black, a long yellow bill.
//!
//! - **wing left**: Long -- a gull is two blocks across with its wings out;
//!   the black hand and its fingers at the end of the grey arm.
//!
//! - **folded quills left**: The black wingtips crossed over the tail on the
//!   ground, which is a gull standing.
//!
//! ## animals/sheep.bbmodel
//!
//! The sheep: a ram of a primitive breed, in a fleece grown out.
//!
//! **Proportions from the mouflon**, the wild sheep every primitive breed
//! comes from: shoulder about 0.9 m on a body a little longer than it is
//! tall, legs that are a third of the height, a short tail, and a ram's horns
//! "curved almost one full revolution". The fleece is the domestic part, and
//! it is what a player is looking for across a field.
//!
//! - **body**: The fleece's core, ten across and eight deep. Sheared, it is
//!   drawn two texels smaller across and up (`animal_model::cropped`), and
//!   every box called `fleece ...` goes with the shears.
//!
//! - **fleece back**: The coat standing a texel over the back, and the
//!   withers and loin a texel over that: the bumpy top line a sheep in full
//!   wool has and a shorn one does not.
//!
//! - **fleece side left**: Clumps on the flanks at three depths and two
//!   heights -- the outline seen from in front is the wool, not a box.
//!
//! - **foreleg left**: Cream hair, two wide, with its hoof as a box of its
//!   own under it. These were one box wearing the whole hoof picture, cut
//!   from a different row on every face: black bands at four heights down
//!   each leg, which is what the report called the black stuff on its legs.
//!
//! - **hock left**: The hind leg's joint, a texel behind the cannon: a sheep
//!   stands on the bend of its hind legs, and a straight post reads as a
//!   table.
//!
//! - **head**: Carried low and forward, cream hair with a one-texel eye; the
//!   face narrows to a muzzle and a pale nose in front of it.
//!
//! - **horn left**: Out of the crown behind the ear, back, down and forward
//!   under the ear to a point: one whorl in five boxes, the mouflon's curl.
//!
//! - **ear left**: Out sideways under the horn, as a sheep carries them.
//!
//! ## animals/fox.bbmodel
//!
//! The fox: red, black-legged, white at the throat, the cheeks and the tip
//! of its brush.
//!
//! - **tail brush**: The brush is wider than the fox's body and nearly as
//!   long -- the one thing a fox is known by in the dusk -- and its tip is
//!   white.
//!
//! - **cheek**: The white ruff behind the jaw, wider than the head.
//!
//! - **ear left**: Tall, its back dark.
//!
//! ## animals/elk.bbmodel
//!
//! The elk -- the European elk, which is a moose: humped, long-legged, the
//! muzzle overhanging, a bell under the throat and palms on its head.
//!
//! - **hump**: Over the shoulders, and a darker ridge of hair along it.
//!
//! - **muzzle**: Long and heavy, in front of the head and over the lip.
//!
//! - **bell**: The dewlap, hanging under the throat.
//!
//! - **antler left palm**: The flat of the antler, out from the beam, with
//!   its rim stepped up and three points along it -- the palm with the
//!   points is what a moose is known by, and a plain slab is a table.
//!
//! - **fore cannon left**: Dark from the knee down, as the legs of an elk
//!   are; the hoof a box of its own under it.
//!
//! ## animals/beaver.bbmodel
//!
//! The beaver: a broad low body, a flat scaled tail, orange incisors under
//! its nose, and webbed hind feet wider than its legs.
//!
//! ## animals/monkey.bbmodel
//!
//! The monkey: on all fours, its arms in two boxes and its hands dark, a
//! pink face, and its tail carried up in a question mark.
//!
//! ## animals/crab.bbmodel
//!
//! The crab: a shell wider than it is long, eyes on stalks, two claws each a
//! fist and a pincer, and the legs out at the sides on jointed feet.
//!
//! ## animals/duck.bbmodel
//!
//! The duck: a mallard drake, green-headed, a yellow bill, orange feet and
//! the blue of the speculum on its wing.
//!
//! - **beak**: Long and flat in front of the head.
//!
//! ## animals/rat.bbmodel
//!
//! The rat: head and body about the length of its tail, the tail bare and
//! pink, in two lengths so it droops to the ground behind.
//!
//! ## animals/frog.bbmodel
//!
//! **The frog: a flat body, a wide head, the eyes on top, and the hind legs
//! folded beside it** -- which are most of the animal.
//!
//! - **eye left**: On top of the head: the one part of a frog that shows over
//!   the water. In the ear's square, because a frog has no ears to wear it.
//!
//! - **haunch left**: Folded beside the body; the hop is the animation's
//!   (`animal_model`'s `hop`).
//!
//! - **muzzle**: A frog's snout is barely one, and it is here because every
//!   animal answers to the muzzle test.
//!
//! ## animals/squirrel.bbmodel
//!
//! The squirrel: a red squirrel, its brush curled up over its back and its
//! ears tufted.
//!
//! - **brush**: Up from the tail and over, curling forward at the top.
//!
//! - **ear left**: Small, a tuft of dark hair standing on it.
//!
//! ## animals/turtle.bbmodel
//!
//! The turtle: a domed shell with a ridge of plates along its top and a rim
//! over the tail, claws on the forelegs, and a head that goes in.
//!
//! ## animals/grass_snake.bbmodel
//!
//! **A snake is a head and a run of lengths** (`Gait::Coil`): two texels
//! square in section, laid in an S on the half-texel grid (every x a half),
//! each length a texel across from the one before. The wave that slides them
//! as it goes is the animation's. Every snake's lengths wear the hide's
//! middle columns on top and its middle rows down the sides, cut at the place
//! along the body each length is, so the pattern runs on with no seam
//! (`tools/textures/draw_wild_newcomers.py`).
//!
//! - **collar**: The two yellow patches behind the head, as a collar the
//!   head's width: the grass snake's whole mark, and what says "no venom".
//!
//! ## animals/adder.bbmodel
//!
//! **The adder: short and thick, with the zigzag down its back.**
//!
//! - **length 1**: The zigzag starts here, the hide's columns six to nine.
//!
//! ## animals/sand_viper.bbmodel
//!
//! **The sand viper: short, sand-coloured, with a horn over each eye.**
//!
//! - **horn left**: A texel over the eye, in the horn's square: what is left
//!   above the sand when the rest of it is under (`animal_model::BURIED`).
//!
//! ## animals/cobra.bbmodel
//!
//! **The cobra: long and plain lying down; reared, the hood.** The head and
//! the first length are `coil 0 unposed` and `coil 1 unposed` -- they leave
//! the line when it rears -- and the reared neck, the hood and the head on
//! top are `posed` (`Attitude::Warning`).
//!
//! - **hood**: Seven across and six tall, a texel behind the reared neck so
//!   its front faces the neck's back the other way round; it wears the
//!   spectacles on its back and the throat's bands on its front.
//!
//! - **reared head**: Up on the neck, facing whoever it is warning.
//!
//! ## animals/python.bbmodel
//!
//! **The python: three texels thick and over three blocks long, blotched.**
//! Every length is `unposed`; gripping (`Attitude::Gripping`) it is two coils
//! at a person's waist and chest, a length rising to them, and the head over
//! the top coil -- drawn round the python's middle, which the server puts
//! where the one it holds is standing.
//!
//! - **coil 1 front**: The lower coil, eleven texels inside: a person's width
//!   and a little more, so the coil is round them and not through them.
//!
//! - **gripping head**: Over the top coil, looking down at what it holds.
//!
//! ## animals/rat_snake.bbmodel
//!
//! **The rat snake: long, slim and dark, with two faint stripes**: the plain
//! fast one, told from the grass snake by having no collar.
//!
//! - **tail**: Narrowing to a texel, as every snake's tail does.
//!
//! ## animals/ostrich.bbmodel
//!
//! The ostrich: a black body of plumes on bare thick thighs, a long bare
//! neck and a small head.
//!
//! - **thigh left**: Bare and thick over the long shank, the foot's two toes
//!   forward under it.
//!
//! - **wing left**: The white plumes over the flank, and longer plumes
//!   hanging behind.
//!
//! - **tail**: A bunch of white plumes over the rump.
//!
//! ## furniture/bed_head.bbmodel
//!
//! The head half of a bed, written with its head toward -z and the seam
//! with the foot half at z sixteen.
//!
//! **Low, and long, and the ends tell you which is which.** A bed read as
//! a bed from across a room is posts, a headboard taller than the
//! footboard, a mattress between side rails, a pillow at one end and a
//! blanket over the rest. The blanket's top is at seven sixteenths, a
//! texel over the three-eighths the row collides at, so a player standing
//! on the bed stands on the blanket. The boxes that
//! cross into the foot half end exactly on the seam and leave that face
//! open when the foot is there (`furniture_block`): two ends pressed
//! together inside the bed are two faces nobody can see.
//!
//! - **post left**: Two posts, standing past the headboard.
//!
//! - **headboard**: The headboard between them, and the rail capping it --
//!   overhanging the posts by a texel, so no face of one lies in a plane of
//!   the other.
//!
//! - **side rail left**: The side rails, to the seam.
//!
//! - **slats**: Slats, and the mattress on them.
//!
//! - **pillow**: The pillow.
//!
//! - **blanket**: The blanket from half way down, a texel thick over the
//!   mattress and out over both sides, with a texel of it turned back at its
//!   edge; **the sides hang under its flat** and meet it face to face, so no
//!   two of its faces pointing one way lie in one plane (`model_overlap`).
//!
//! ## furniture/bed_foot.bbmodel
//!
//! ...and the foot half, from the seam at z zero to the footboard.
//!
//! - **post left**: Lower posts at the foot: a footboard is a board, not a second
//!   headboard, and the difference in height is what says which end the
//!   head goes at.
//!
//! - **side rail left**: Rails, slats and mattress from the seam.
//!
//! - **mattress**: **As wide as the posts stand apart, one to fifteen**, which
//!   is the player's own edit in Blockbench: the mattress rides over the
//!   rails rather than sitting between them, on the slats' top. The head
//!   half's mattress is as wide, so the two meet without a step at the seam.
//!
//! - **blanket**: The blanket, down over both sides and the end. As in the
//!   head half the sides hang under its flat; the end hangs between the posts,
//!   whose faces it would otherwise share (`model_overlap`).
//!
//! ## furniture/straw_bed_head.bbmodel
//!
//! The head half of a straw pallet, written as the bed's is: head toward
//! -z, the seam with the foot half at z sixteen.
//!
//! **Straw and nothing else, and lumpy.** A pallet read as a pallet from
//! across a hut is a long low body of loose grass with a thicker roll at
//! one end and stalks working out of its sides -- no frame, no boards, no
//! blanket, which is what separates it from the bed at a glance. It was a
//! one-cell heap: a mound, a smaller mound and two tufts, and a sleeper's
//! head and feet hung over both ends of it (see `types::is_bed`).
//!
//! The body stops at four sixteenths, the height its row collides at, and
//! the lumps on it rise a texel past that, so a body laid
//! on the collider sinks into the straw rather than floating over it. No
//! two boxes share a plane facing the same way -- the lumps stand on the
//! body, the stalks hang off its sides below its top.
//!
//! - **body**: The body of the pallet, to the seam.
//!
//! - **bolster**: The bolster: straw rolled thick at the head, which is the only thing
//!   that says which end is which.
//!
//! - **lump**: Lumps where the straw has settled unevenly.
//!
//! - **stalks left**: Stalks working loose out of both sides.
//!
//! ## furniture/straw_bed_foot.bbmodel
//!
//! ...and the foot half, from the seam at z zero to a frayed end lower than
//! the body.
//!
//! - **frayed end**: The foot end, where the straw thins out.
//!
//! ## furniture/lean_to.bbmodel
//!
//! A debris hut (`types::BLOCK_LEAN_TO`), all fifteen of its cells in one
//! file, written round its middle cell -- the anchor, 0..16 -- with its mouth
//! toward +z where a bed's foot is, so turned by `bed_quarters` as a bed is.
//! Three cells long (z -16..32), three wide (x -16..32), and a little under
//! two high; `lean_to` argues the size and the shapes that lost.
//!
//! **The shape is the manuals'**: a ridge pole propped in a fork at the mouth
//! and laid down to the ground behind, ribs leaned on it from both sides, the
//! leaves over the ribs, and a bed of them inside. A wedge, tall at the mouth
//! and running down to a tail, because the least roof over a lying body is
//! the one that follows it down to its feet.
//!
//! **Every piece of the thatch is one box turned about one axis** (`Swing`):
//! a course of leaves lies along the rib plane, turned about the length of
//! the hut, and the pole along the hut, turned about the width. A slope that
//! falls both ways at once -- down the side and down the ridge -- is two
//! turns, which a box of a block does not have; so the thatch is cut into
//! slices half a cell long, each laid at the pitch the ridge has in its
//! middle, and the steps between the slices are the heap of leaves getting
//! lower toward the tail.
//!
//! **The file was written out of arithmetic** -- `hut.py` in the change that
//! made it, not kept -- and the numbers that must agree with it are the
//! slices in `lean_to::SLICES`, the collider. Move a course here and
//! `a_lean_to_is_drawn_where_it_is_walked_into_whichever_way_it_faces` says
//! which points of it now stand outside what a body walks into, or which
//! wall of air is now too far from any leaf.
//!
//! **The `inside` group is the hollow under the thatch**, not a chest's
//! lining: the ribs, the lining of leaves between them, and the bed. It is
//! always drawn, in a third of the sky (`mesh::lean_to_block`), because it
//! is what anybody looking in at the mouth sees, and lit by the sky it was
//! a sunlit floor inside a heap of leaves.
//!
//! - **ridge pole**: Two sixteenths square, its top at twenty-one in the fork
//!   and on the ground at z -13: the tail. Bark on, as every stick in a camp
//!   is (`pole`).
//!
//! - **fork leg left**: The fork is two poles crossed over the ridge in the
//!   first ribs' plane, their tops four sixteenths out of the thatch -- the X
//!   that says "shelter" from across a clearing, and the one piece of the
//!   frame that shows from outside.
//!
//! - **rib 0 left**: Two sticks to a slice of thatch (one in the front slice,
//!   the fork being the other), leaned from the ground to the pole at the
//!   pole's own height where it touches, so the ribs shorten toward the tail
//!   as the pole comes down. **Every piece on the left a texel further toward
//!   the tail than its fellow on the right**: two sides' ends in one plane
//!   where they cross at the ridge are two faces fighting over one plane
//!   (`model_overlap`). It was a third of a sixteenth before the hut was laid
//!   on the texel grid; the hut's boxes are turned whole, and their sizes and
//!   written corners are whole texels now.
//!
//! - **lining 0 left**: A texel of leaves on the ribs: what is seen between
//!   them from inside, in the shade with them.
//!
//! - **thatch 0 left course 0**: The skirt, heaped at the foot of the ribs
//!   and laid first. Four courses a side, each lying further out than the
//!   one under it and over its top edge -- the way thatch is laid from the
//!   eaves up so the rain runs off the upper onto the lower -- and so each
//!   a step out of the slope: the depth the flat plates of the old tent did
//!   not have. Each course lies a texel over the one under it.
//!
//! - **thatch 0 left course 3**: The top course, past the ridge, meeting the
//!   other side's over it.
//!
//! - **holding stick 0 0 left**: Two sticks a side a slice thrown over the
//!   leaves to keep them in a wind, which every debris hut in a photograph
//!   has. Green boughs were the first thought; the one green picture in the
//!   atlas that is opaque is the branch roofing's, and its laths read as a
//!   window frame on a slope.
//!
//! - **ridge cap**: Leaves heaped along the top, following the pole, over the
//!   steps the slices make at the ridge.
//!
//! - **tail heap 5**: The last slice is under a sixteenth of ridge: a low
//!   heap over the butt of the pole.
//!
//! - **leaf bed**: Two sixteenths of leaves from the mouth to past the
//!   middle, the collider's bed (`lean_to::BED_TOP`), so a sleeper lies on
//!   what is drawn.
//!
//! - **leaf floor left**: The rest of the hollow's floor raked over, either side of
//!   the bed and not under it (`model_overlap`), so the grass
//!   under the hut does not show inside it.
//!
//! ## furniture/stool.bbmodel
//!
//! A three-legged stool: a board seat on three poles and one rung. Three
//! legs, because that is the stool its row describes ("three legs need a
//! floor") and because a three-legged stool stands on uneven ground, which
//! is the only ground a camp has. The seat's top is the half block the row
//! collides at, so a sitter's feet are on the seat.
//!
//! ## furniture/chair.bbmodel
//!
//! A chair, written with its front -- where a sitter's knees go -- toward
//! +z and its back at the low z, turned by `bed_quarters` exactly as the
//! bed is, so a chair facing south has its seat edge to the south and its
//! back to the north.
//!
//! **The seat is the stool's, at the half cell the row collides at**, so
//! a sitter's feet rest on the boards that are drawn. Four pole legs, the
//! back two carried on above the seat as the uprights of the back, two
//! board slats between them and a rail capping them at the top of the
//! cell. Three rungs low down, on the sides and the front,
//! which is what stops a four-legged thing reading as a table.
//!
//! The uprights are split at the seat rather than run through it: a pole
//! through a board would be two boxes sharing a volume, and a shared
//! volume is two faces fighting inside the seat wherever the camera
//! catches the seam.
//!
//! - **seat**: The seat.
//!
//! - **front leg left**: Legs under it: the front pair, and the back pair.
//!
//! - **upright left**: The back's uprights, standing on the seat over the back legs.
//!
//! - **slat low**: Two slats between them, and the rail over the top.
//!
//! - **rung left**: Rungs: both sides and the front.
//!
//! ## furniture/table.bbmodel
//!
//! A table: a board top at the six eighths its row collides at, four pole
//! legs, and an apron of boards under the top between them -- the apron is
//! what makes it a table and not a board on sticks.
//!
//! ## furniture/chest.bbmodel
//!
//! A chest, front toward -z, turned to face whoever put it down: walls of
//! boards between four iron corner posts, a lid overhanging the walls with a
//! low crown on top, an iron band across the front, two straps laid into the
//! crown and down over the lid's front, a hasp hanging off the lid, and a
//! handle each side.
//!
//! **Laid out on the texel grid by construction, not by clearance.** It was
//! boards with iron laid over them a quarter or four tenths of a sixteenth
//! proud -- which kept every iron face out of every board's plane and drew a
//! sliver of a texel round every edge of it. On the grid the iron *is* part of
//! the chest's shape: the corner posts stand where the walls' corners were,
//! the walls run between them a texel in, the straps are pieces of the crown
//! and the band stands a whole texel off the front.
//!
//! - **body front**: Boards (`chest`, the row's own side picture), four texels
//!   a board, so the seams run across the front at the height of real planks.
//!   **Four walls a sixteenth thick, not one box**, for "сундук внутри не
//!   полый": with the lid up the body was a solid block with boards painted
//!   on its top.
//!
//! - **floor**, **lining front** (group `inside`): The inside, lit as a shut
//!   space is (`mesh::in_the_dark`) and drawn only while the lid is off it: a
//!   texel inside the walls and stopping a texel under the rim, so the rim is
//!   wood and the inside is dark.
//!
//! - **lid**: A texel proud of the walls all round, level with the corner
//!   posts, so the seam between lid and walls is a shadowed line.
//!
//! - **corner front left**: The corner irons, two texels square, standing a
//!   texel proud of the walls either way and up to the lid.
//!
//! - **strap left**: A texel of iron laid into the crown between its boards,
//!   **not across the lid's underside** -- a lid stood open showed two iron
//!   bars across the inside of it -- and its front piece (`strap left front`)
//!   down over the lid's front edge.
//!
//! - **hasp**: The lock plate, hanging off the lid's front a texel before it,
//!   the only box at that plane in the middle of the front: that is what
//!   `the_mesher_puts_a_turned_chests_hasp_on_the_side_it_faces` looks for.
//!
//! **What was wrong with the one before**: its bands and straps stood a
//! quarter off *every* side at once, so a chest seen from a corner was a
//! cage of iron over a plank, and its boards were `Timber`'s, one seam
//! across the front -- the stool's seat stood on end.
//!
//! ## misc/stake.bbmodel
//!
//! A bundle of stakes stood in the ground (`types::BLOCK_STAKE`, upright):
//! one upright in the middle and four leaning out from it, a quarter of a
//! right angle and a little more, one to each side, each a pole of bark with
//! a point of pale cut wood (`timber`) in two steps. "у кола нету модели, и я
//! хотел шипы, а не одну палку": it was a single stick.
//!
//! - **north shaft**: Leaning by the file's own `rotation`, about x or z and
//!   never both (`mesh::Swing`), about the foot of the pole -- so the foot
//!   stays in the ground and the point goes out. Each spike's point and tip
//!   turn about the same foot as its shaft, or they would come off it.
//!   Short enough that a leaning point stays inside the cell: the stake is
//!   aimed at across its cell (`geometry::block_box_for_aim`), and a point
//!   outside it would be a spike nobody can hit.
//!
//! ## misc/stake_wall.bbmodel
//!
//! Three stakes driven into the wall to the north (-z), points out: one
//! tilted up from the middle, one to each side a little above and below --
//! turned about y, since a spike may only turn about one axis.
//!
//! ## workstations/workbench.bbmodel
//!
//! The joiner's bench (`types::BLOCK_WORKBENCH`), worked from -z. A thick top
//! at the twelve sixteenths the row collides at, four posts, stretchers and a
//! shelf low down -- and **the two things that make a bench a bench and not a
//! table**: a vice on the front edge and a plane lying on the top.
//!
//! - **vice jaw**: The vice's jaw hangs under the front edge, its back against the
//!   top's front face, and its screw stands out of it toward the joiner.
//!
//! - **plane**: A plane on the top, its iron standing out of the sole.
//!
//! ## workstations/sawhorse.bbmodel
//!
//! The sawhorse (`types::BLOCK_SAWHORSE`): a beam on two trestles, a board
//! lying across it and a saw standing in the cut. Worked from -z, the end of
//! the board a joiner stands at.
//!
//! - **crossbar left**: Between the legs of a trestle rather than across them,
//!   its top level with theirs, so the three meet face to face and share no
//!   face pointing one way (`model_overlap`); the beam sits on all three.
//!
//! - **saw blade**: Standing in the kerf at the near end of the board: what makes
//!   a trestle read as a sawhorse and not a low table.
//!
//! ## workstations/butcher_table.bbmodel
//!
//! The butcher's table (`types::BLOCK_BUTCHER_TABLE`, `butchery`): a
//! butcher's block -- a slab of wood half the cell deep on four legs a
//! quarter of the cell square, braced low on every side, its top the whole
//! cell up so a carcass laid on it lies in the cell above. Worked from -z,
//! where the cleaver comes down.
//!
//! **One cell, and that is the block's size and not a limit.** A butcher's
//! block is a square of end grain about as wide as a man's arm is long, and a
//! cell is a metre; a bench two cells long is a butcher's *shop*, which this
//! is not, and a station two cells long is one a hut has no room for.
//! "Massive" is in the depth of the wood, not the length of the table.
//!
//! - **slab**: Six sixteenths of timber under two of end grain: half the
//!   table is wood a blade comes down on. It was a hand-thick top on thin legs
//!   and was taken for a stool.
//!
//! - **top 0**: The end grain (`butcher_top`) is seven pieces, not one, so
//!   that four chop grooves a texel wide and two deep stand cut into it, their
//!   floors the slab: the grooves are in the wood, where they are seen from
//!   across a room, and not only painted on it. The pieces meet face to face
//!   and share no face pointing one way (`model_overlap`). It is the one
//!   material on the table that changes -- the mesher puts the bloodied
//!   pictures in its place (`mesh::butcher_table_block`).
//!
//! - **leg north west**: Four sixteenths square: a leg as thick as the top is
//!   deep, so the block stands like a block.
//!
//! - **cleaver blade**: In `loaded`, drawn only while a cleaver stands in the
//!   table (`butchery::CLEAVER_IN`). Edge down and tipped, the heel buried four
//!   sixteenths in the wood and the toe two -- the way a cleaver left by its
//!   own swing stands -- with its broad face toward the butcher.
//!
//! - **cleaver haft**: Turned with the blade about the same point, so it
//!   rises from the spine at the blade's angle and stands up off the top.
//!
//! ## workstations/honing_stone.bbmodel
//!
//! The honing stone (`types::BLOCK_HONING_STONE`): a slab of dressed stone on
//! a stump, a blade lying on it and a trough of water at its back corner.
//!
//! - **stump**: Bark, because it is a log stood on end: `pole`, as the mason's is.
//!
//! - **trough**: Clear of the stump and the slab's edge, in the corner the
//!   grinder does not stand in.
//!
//! ## workstations/mason_block.bbmodel
//!
//! A slab of dressed stone on a stump: a saddle quern and its rubber on the
//! slab, which is what grinds the grain (`crafting` "quern flour"), and a
//! mallet and a chisel beside them for the ashlar.
//!
//! - **stump**: Bark, because it is a log stood on end: `pole`.
//!
//! ## workstations/potters_wheel.bbmodel
//!
//! A kick wheel: a stone flywheel on the floor, a spindle, the wheel head
//! with a lump of clay being drawn up on it, and a seat behind it for the
//! potter, on the side away from the front.
//!
//! - **clay rim**: The wall of the pot being thrown, a step in from the lump.
//!
//! ## workstations/leather_bench.bbmodel
//!
//! A currier's bench: a table with a hide pinned over it and hanging down the
//! front, a knife and an awl on the hide, and a rolled skin on the shelf.
//!
//! - **hide flap**: The hide hangs over the front edge a texel in front of it,
//!   and its top meets the hide on the table without running over it.
//!
//! ## workstations/kiln.bbmodel
//!
//! An updraft kiln of daub, a metre of it: a course of stones the whole
//! cell under it, a belly a sixteenth in from the footing with its corners
//! taken off, then a shoulder and a dome each a sixteenth further in, and a
//! collar round the flue to the top of the cell. Squat because a kiln is a
//! chamber you fire pots in, not a chimney: wide at the belly where the fire
//! and the ware are.
//!
//! - **chamber**, **chamber fire**: the back of the stoke hole, x 6..10 and
//!   y 3..8 with the arch's crown a sixteenth higher in the middle -- exactly
//!   where `kiln_front.png` paints its hole, so the back wall shows the dark
//!   of the chamber cold and the fire alight. `bare` and `loaded`: drawn one
//!   or the other, never both.
//! - **coals**: a bed of embers on the sill, alight only.
//! - **flue**, **flue fire**: the floor seen down the collar, x and z 5..11,
//!   where `kiln_top.png` paints the flue's dark square.
//! - Every box but the footing wears `hearth`, the block's own row face by
//!   face (`mesh::furnace_block`); the footing wears `stone`.
//!
//! ## workstations/bloomery.bbmodel
//!
//! A bloomery's shaft: narrower than the kiln and straight up, a foot a
//! sixteenth in from a stone hearth the whole cell wide, the shaft a
//! sixteenth further in, and a rim a sixteenth thick round an open top three
//! sixteenths deep. Clay in courses (`bloomery_side.png`), on stones.
//!
//! - **tap**, **tap fire**: the back of the tap hole at the foot of the
//!   front, x 6..10 and y 2..7, where `bloomery_front.png` paints it.
//! - **slag**: what runs out of the tap while it burns, alight only.
//! - **charge**, **charge fire**: the ore and charcoal seen down the shaft.
//! - **tuyere**: the clay pipe the bellows blow through, let into the east
//!   side two sixteenths above the hearth and out to the edge of the cell.
//!
//! ## misc/drying_rack.bbmodel
//!
//! Draws a drying rack: the frame always, the skin if it has one (see `mesh::rack_block`).
//! Built to the player's photograph: two A-frames of rough poles crossed near
//! the top, and one long pole laid across both crotches.
//!
//! - **west pole a 1**: Each pole is eight pieces from its foot to its tip,
//!   each two texels up and one along from the one under it -- a box may not
//!   be rotated, so a leaning pole is a stair, which in voxels is what a
//!   leaning pole is.
//!
//!   **The model stays in its cell.** A frame taller than a block was allowed
//!   and was not taken: a rack under a roof would put its tips through the
//!   thatch, and the mesher's neighbour culling has already decided the cell
//!   above is not there.
//!
//! - **west pole b 1**: The second pole of an A-frame, the next two texels
//!   across from the first and stepping the other way: the two cross at the
//!   middle of the frame meeting face to face, lashed and never flush.
//!
//! - **ridge west**: The ridge pole, in two pieces end to end, lying in the V
//!   of both crossings, between the upper steps of the crossed poles. **This
//!   model used to be a frame with no protrusions at all**, because every tip
//!   and overhang of the old rectangle was reported as breakage; a tip over a
//!   crossing is what the photograph is.
//!
//! - **hide**: The skin hangs from the ridge between the two frames, its top inside the
//!   ridge so no slot of daylight shows along it.
//!
//!   Its big faces wear [`crate::engine::texture::EXTRA_STRETCHED_HIDE`]
//!   -- a picture *drawn for this slab*, margin, lace holes and all --
//!   and wear it uncropped, exactly the way an animal's face wears its
//!   eye. A crop of a coat tile is the right texture for a coat and the
//!   wrong one for the single face of this model a player actually looks
//!   at: it read as a sheet of cardboard.
//!
//!   **Strips of meat and fish are not drawn**, and that is the block and not
//!   the model: a rack's cell says only *that* something is on it
//!   (`types::RACK_LOADED`, the one spare bit), not what -- so a haunch
//!   drying on the frame is drawn as a skin. See `требования.txt`.
//!
//! Now drawn only for the rack of two by two as it is held, and for a lone
//! cell of it an old save still has; the hide frame that was this rack has a
//! model of its own, below.
//!
//! ## misc/hide_frame.bbmodel
//!
//! A skin laced into a standing frame of four poles, the way hides were
//! dried on the Plains and everywhere else a hide was worked: two uprights
//! planted in the ground, a cross pole lashed top and bottom, and the skin
//! taut in the middle on short cords run from holes round its edge to the
//! poles (see `mesh::rack_block`). Drawn once as a skin pegged out on the
//! ground, and a player found it "strange, like little pegs"; the frame is
//! what the photographs show.
//!
//! **One cell, not a cell and a half.** A frame taller than its cell was
//! allowed -- the palm and the rack of two by two stand out of theirs -- and
//! not taken: a block that draws into the cell above has to be collided and
//! placed against there too, and a hide frame is a thing to put down in a
//! row along a camp, not a structure.
//!
//! **Two texels deep, all of it** (7..9 of sixteen, inside the 6.75..9.25
//! `types::collision_depth` gives every facing): uprights and poles the full
//! depth, the skin in the back texel of it and the lacing in the front one,
//! so a lace meets the skin face to face and never shares a plane with it.
//!
//! - **west upright**: A leg as well as a side, planted at the floor. Cut in
//!   three -- a foot, this, and a head -- round its two lashings.
//!
//! - **top pole**: Between the uprights, and **bottom pole** the same, each
//!   meeting an upright's lashing end to end.
//!
//! - **west lashing top**: The cord bound round the corner where a pole meets
//!   an upright: a band of straw two texels tall in the upright itself, so it
//!   reads as a band without standing a sliver proud of the pole.
//!
//! - **hide**: Worn uncropped (`Material::StretchedHide`): its picture is drawn
//!   for a slab, laced margin and all. Six by seven, with room to every pole
//!   for the lacing to show in. **Cured, it is the same box in
//!   `stretched_leather`** (`Material::cured`, `types::HIDE_CURED`), so the
//!   only thing that changes as a skin dries is its colour.
//!
//! - **top lace 1**: The lacing, in the `loaded` group: a texel of cord from
//!   the skin's edge to the pole or the upright, square to both -- the zig-zag
//!   it was leaned a twelfth of a right angle to draw, turned half a texel,
//!   and the voxel lace is straight.
//!
//! - **loose lace top 1**: The lacing with no skin in it, in the `bare` group: tied to the
//!   poles and hanging. **The `bare` group exists for this**: a frame
//!   drawn as its loaded boxes less the skin was a frame of cords standing
//!   stiff in the air, laced to nothing.

#[cfg(test)]
mod tests {
    #[test]
    fn every_box_a_note_is_about_is_in_its_file() {
        let notes = include_str!("model_notes.rs");
        let mut file: Option<&str> = None;
        for line in notes.lines() {
            if let Some(name) = line.strip_prefix("//! ## ") {
                assert!(crate::embedded::model(name).is_some(), "the notes are about {name}, which is not a model");
                file = Some(name);
            } else if let Some(rest) = line.strip_prefix("//! - **") {
                let part = rest.split("**").next().unwrap();
                let file = file.expect("a note before any file");
                let text = crate::embedded::model(file).unwrap();
                assert!(text.contains(&format!("\"name\": \"{part}\"")) || text.contains(&format!("\"name\":\"{part}\"")), "{file} has no box called \"{part}\", and a note is about it");
            }
        }
        assert!(file.is_some(), "no notes were read");
    }
}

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
//!   An eye two texels across is a hole (`tools/voxel_eyes.py`).
//! * **Colour in patches, not noise**: the hide's own grain, a pale belly or
//!   tail, dark legs -- contrast the eye picks out at a distance.
//! * **Every limb its own box** set a texel inside the body's side, so it
//!   swings without its outer face sweeping through the body's.
//! * **A head narrower or wider than whatever it can nod into**, never the
//!   same width: a head the width of its neck, nodding, lays its sides in the
//!   neck's planes. Where a head has to be the body's width -- a rat's, a
//!   fish's -- it is a texel clear of the body on a thin neck, or it does not
//!   nod at all.
//! * **Odd widths sit on a grid half a texel off the middle.** A beak one
//!   texel wide cannot be centred on a head two wide; a bird, a rat and a
//!   fish are laid on half-sixteenths across (every x in their files is a
//!   half), so a head three wide carries a beak one wide in its middle.
//!
//! ## animals/boar.bbmodel
//!
//! The boar: heavy in front, low-headed, bristled along the back.
//!
//! It stands one block at the shoulder, because that is what
//! `Species::Boar.height()` says and the collider is built from the same
//! number -- a model taller than its collider is an animal you cannot hit
//! in the head.
//!
//! - **shoulders**: Wider and higher than the barrel behind it: a boar is
//!   all front, and the step down to the rump is what says so from the side.
//!
//! - **bristles**: A ridge of dark bristle two texels wide from the withers
//!   to the loins, standing a texel over the shoulders -- the crest a boar
//!   raises, and the top of its outline.
//!
//! - **head**: Carried low and forward, the way a boar carries it -- a head
//!   level with the back reads as a pig, and a head above it as a dog.
//!   **The base skin is the plain hide, not the eyed side view**: a head box
//!   has six faces and only two of them have an eye in them.
//!
//! - **tusk left**: Up out of the side of the snout, three texels tall: the
//!   pale hook is what says "boar" at ten metres.
//!
//! ## animals/deer.bbmodel
//!
//! The deer: long thin legs, a slender neck standing up, and antlers.
//!
//! - **neck**: Two texels across under a head four across: thin enough to
//!   read as a stalk, and a different width from the head so the two never
//!   lie in one plane when it nods.
//!
//! - **muzzle**: A narrower box in front of the head, bare skin all round and
//!   the nose on its end. Without it the front of a deer is the side of its
//!   head, eye and all.
//!
//! - **ear left**: Out to the side of the skull, low enough to leave room
//!   overhead for the antlers inside the third of a block of slack the
//!   collider allows over the shoulder.
//!
//! - **antler left beam**: **Antlers, in four boxes: a beam and a tine a
//!   side.** The fork is geometry rather than texture, because the fork is
//!   the silhouette: one spike a side is a goat. The tine runs out and forward
//!   off the top of the beam.
//!
//! ## animals/wolf.bbmodel
//!
//! The wolf: long legs under a narrow body, a long muzzle, ears up, and a
//! brush of a tail carried low.
//!
//! What makes it a wolf rather than a small deer is where the head is:
//! carried *level with the back* and pushed forward on a neck that slopes
//! rather than stands. A head above the shoulder is a deer, a head below it
//! is a boar, and a head in line with it is every dog that ever lived.
//!
//! - **muzzle**: The long one: four texels out of a head five long. It is the
//!   single line that separates the silhouette from a dog's -- or, at this
//!   scale, from a deer's.
//!
//! - **ear left**: Upright and three texels tall, which is the silhouette
//!   that says wolf at the distance one is usually first seen from.
//!
//! ## animals/hare.bbmodel
//!
//! The hare: small, and mostly ears and haunches.
//!
//! - **head**: A texel narrower than the body each side and as big as the
//!   rest of the animal allows: a small animal drawn in voxels is mostly head.
//!
//! - **muzzle**: Short and blunt, which is what a hare has.
//!
//! - **ear left**: The one part of a hare anybody could pick out of a field:
//!   four texels straight up. They stand above the collider, and that is
//!   allowed: see `a_model_is_the_size_of_the_animal_the_server_is_simulating`.
//!
//! - **haunch left**: Big, back and low, a texel outside the body each side:
//!   the only thing that makes a box read as something that bolts.
//!
//! ## animals/fish.bbmodel
//!
//! **A fish: a body, a head with a mouth on it, a tail and three fins**, three
//! texels across, on the half-texel grid so the mouth -- one texel -- is in
//! the middle of the face.
//!
//! **The head does not nod**: it is the body's width, and a head nodding into
//! a body of its own width lays its sides in the body's planes. A fish's head
//! does not move on its body anyway.
//!
//! `Species::Fish.height()` is its depth, fin to belly, and the collider the
//! server keeps inside the water is that box.
//!
//! - **tail**: A texel thin and taller than the body: the one silhouette that
//!   reads as a fish from the side through fog.
//!
//! ## animals/cod.bbmodel
//!
//! **A cod: the fish, heavier.** Five texels across, deep in the body for
//! its length, a broad head and a heavy jaw, and a tail as tall as the body.
//!
//! ## animals/zebra.bbmodel
//!
//! The zebra: a striped horse.
//!
//! **What makes it a horse rather than a big deer is the neck and what sits
//! on it**: a column of a neck instead of a stalk, a long head held out at
//! the top of it, a mane standing along the crest and a tail that hangs.
//! The stripes are the sheet's (`animals/zebra.png`).
//!
//! - **mane**: A crest of hair along the back of the neck, two texels over its
//!   top. Thin, because a mane a whole neck wide is a second neck.
//!
//! - **muzzle**: Long and dark: the black nose is the one part of a zebra that
//!   is not striped.
//!
//! - **tail**: Hanging, not held out: a horse's tail is a rope, a wolf's is a
//!   brush.
//!
//! ## animals/horse.bbmodel
//!
//! The horse: the zebra's skeleton, grown to the animal a person rides.
//!
//! **Withers at a block and a half, and legs half of it**: the belly is at
//! thirteen sixteenths and the back at twenty-three, so a horse is as much
//! daylight under it as body over it -- the one proportion that says "horse"
//! rather than "pony" before the head is seen. The saddle sits on the
//! barrel's top (`animal_model::saddle_top`), which is why the barrel runs
//! further behind the centre than in front of it.
//!
//! **Its head group nods about the root of the neck**, not each box about
//! its own top: the neck, the arch of it, the head and the muzzle turning
//! each about their own tops would come apart the moment the head went
//! down to graze.
//!
//! - **neck**: The base of the neck, deep, running into the chest.
//!
//! - **neck middle**: The arch: a second box of the same width stepped up
//!   and forward, meeting the first face to face -- a neck that curves, where
//!   the zebra's one box reads as a post.
//!
//! - **mane middle**: Behind the neck's arch, as `mane` is behind its base.
//!
//! - **head**: The skull, from the poll to the eyes. The long face is the
//!   muzzle, hung lower in front of it, so the two boxes together are a head
//!   carried nose-down without a box having to be turned.
//!
//! - **forelock**: The hair between the ears, on the crown.
//!
//! - **ear left**: Upright, the tips inside the three tenths of a block the
//!   collider allows over the shoulder.
//!
//! - **fore cannon left**: The black lower leg and hoof, swinging from the top
//!   of the forearm above it (its origin is that joint): swung about its own
//!   top it would turn at the knee while the forearm turned at the elbow.
//!
//! ## animals/antelope.bbmodel
//!
//! The antelope: small, slender, and known by two things -- the horns swept
//! back off its crown and the white belly it shows as it turns.
//!
//! - **horn left**: **Two boxes a side**, an upright root and a tip laid back
//!   along the skull, for the reason the deer's antlers are a beam and a tine:
//!   one straight spike a side is a goat. They wear `Skin::Horn`, not the
//!   deer's `Antler`.
//!
//! - **belly**: A slab of white under the body, narrower than it, so it shows
//!   below the flanks as a pale line rather than as a second body.
//!
//! - **ear left**: Out to the side more than up: an antelope's ears are wide
//!   and they are what turns toward you first.
//!
//! ## animals/lion.bbmodel
//!
//! The lion: a long low body, a heavy head, and the mane.
//!
//! **The mane is the whole animal at a distance**, so it is one box and a big
//! one: wider and taller than the head, round the neck and the back of the
//! skull. What it must not do is swallow the face. The head stands out of it
//! by its whole length, so the eye is in the open -- see
//! `a_lions_mane_is_round_its_head_and_behind_its_face`.
//!
//! - **muzzle**: Broad and blunt: a cat's face is short, and a long muzzle is
//!   a dog's.
//!
//! - **tail tuft**: The dark tuft at the end of the tail, the other thing that
//!   says lion rather than a big sandy dog.
//!
//! ## animals/bear.bbmodel
//!
//! The bear.
//!
//! **The silhouette is the warning.** A player once said the bear looked like
//! a capybara, and measured, it did: a barrel with a flat blunt face on stubby
//! legs. What says bear, in the order the eye takes it in across a clearing:
//!
//! * **the hump is the top of the animal**, over the forelegs, so the back
//!   slopes down to the tail: `shoulders` and `hump` stand over the forelegs,
//!   `body` is lower behind them, `neck` and `head` lower still in front;
//! * **a heavy head carried low**, its top under the line of the rump, with a
//!   short broad muzzle that plainly stands out of the face;
//! * **long thick forelegs under a deep chest** that hangs below the belly, on
//!   **paws** broader than the leg and reaching forward of it.
//!
//! The shape is held by
//! `a_bear_is_humped_at_the_shoulder_with_its_head_low_on_long_forelegs`.
//!
//! - **shoulders**: Over the forelegs, and bigger than the barrel every way:
//!   the chest hangs a texel below the belly, which is what a bear's front end
//!   does and a pig's does not.
//!
//! - **hump**: Over the shoulder blades: the highest point of the animal and
//!   the first thing over a rise.
//!
//! - **neck**: Short and thick, a texel narrower than the head each side.
//!
//! - **snout**: Short, broad and low on the face, standing out of it.
//!
//! - **ear left**: Small and round, at the back of the skull. A bear's ears are
//!   the one part of it that reads as friendly.
//!
//! - **fore paw left**: Broader than the leg by a texel outward and forward,
//!   swinging about the top of the leg (its joint) so the two stay one limb.
//!
//! - **tail**: A stub, and it is the whole tail a bear has.
//!
//! ## animals/fowl.bbmodel
//!
//! The ground bird: a round body, a head up on a neck, a fan of tail.
//!
//! **On the ground its wings are folded against its flanks; in the air it
//! has a second pair**, spread and beating (`Gait::Wing`; see `GULL` for why
//! a bird has one pair for the ground and one for the air). Short, rounded
//! wings about twice the body across, a game bird's rather than a gull's.
//!
//! - **neck**: A texel across under a head three across, so the head nods and
//!   pecks clear of the body.
//!
//! - **beak**: A bird's muzzle, one texel, in the middle of the face.
//!
//! - **tail**: Five texels across and three tall: the fan is what makes a
//!   grouse a grouse and not a small hen.
//!
//! - **wing left**: **Spread**: hinged at the body's flank -- the file's
//!   origin for the group, in half-sixteenths (`Gait::Wing`) -- the arm and
//!   the rounded hand.
//!
//! ## animals/gull.bbmodel
//!
//! **The gull**: white, grey-backed and black-tipped, on short pink legs.
//!
//! **Two pairs of wings.** Folded, a gull's wings lie along its back and cross
//! over its tail, and that grey back is what a bird on the sand looks like;
//! spread, they are more than twice its length. One pair of boxes cannot be
//! both, so there are two pairs, one drawn at a time (`Gait::Folded` on the
//! ground, `Gait::Wing` in the air) -- which pair is decided by whether the
//! bird is flying (`Motion::wings`), and what the spread pair then does by the
//! rise (`Motion::rise`).
//!
//! - **beak**: Long and yellow, a texel wide, three long: the gull at thirty
//!   blocks is a white shape with a yellow point.
//!
//! - **folded wingtips**: The black tips crossed over the tail, on the ground.
//!
//! - **wing left**: **Spread**: the grey arm and the black hand, twenty-seven
//!   texels from tip to tip.
//!
//! ## animals/sheep.bbmodel
//!
//! The sheep: a fleece with a face on one end.
//!
//! **The proportions are the animal.** A sheep is mostly *not* skeleton: what
//! a player sees is a block of wool with short dark legs under it and a small
//! dark head sticking out. So the body is drawn nearly as wide as it is long,
//! and the head is the only part not wearing `Fur`. A flock has to be
//! identifiable across a field at a glance.
//!
//! - **body**: The fleece. Sheared, it is drawn two texels smaller across and
//!   up (`animal_model::cropped`), which shows more leg.
//!
//! - **head**: Carried low and forward. Hide rather than fur: the face is the
//!   one dark part, and it is what makes the animal legible.
//!
//! - **ear left**: Out sideways rather than up: drawn upright they turn the
//!   animal into a hare.
//!
//! ## animals/fox.bbmodel
//!
//! **The fox: a small dog's body on long black legs, and a brush as long as
//! the body.** At the distance a fox is seen from -- the edge of the
//! firelight, a field away at dusk -- what tells it from a wolf is the colour
//! and the brush.
//!
//! - **tail**: Carried out behind, level, from a joint at the root of the
//!   rump, which the tip shares: the two swish as one piece.
//!
//! - **tail tip**: The white end of the brush, in the muzzle's cream.
//!
//! - **muzzle**: Long and narrow, cream with a black nose.
//!
//! - **ear left**: Tall and black-backed, the one part of a fox that shows over
//!   long grass.
//!
//! ## animals/elk.bbmodel
//!
//! **The elk: the tallest thing that walks, humped at the withers, with a
//! long drooping muzzle, a bell under the throat and palms on its head.**
//! Legs a block long and pale -- the dark body over pale stockings is what an
//! elk looks like standing in willow.
//!
//! - **hump**: Over the withers; the line of the back falls from it to the
//!   rump, which is the elk's outline and not the deer's.
//!
//! - **muzzle**: Most of the head, and hanging down: a deer's snout is a nose,
//!   an elk's is half its face.
//!
//! - **bell**: The flap of skin under the throat, hung from the head so it nods
//!   and turns with it.
//!
//! - **antler left tine**: **The palm**: a broad plate five texels out and
//!   seven long on top of the beam. Named `tine` so the skeleton keeps it as it
//!   keeps the deer's (`skeleton_parts`).
//!
//! ## animals/beaver.bbmodel
//!
//! **The beaver: a sack on short legs with a paddle behind it.**
//!
//! - **tail**: Flat, scaled and black, four texels across and seven long,
//!   hung off the rump on its own joint.
//!
//! - **muzzle**: Short and blunt, with the orange teeth on the front.
//!
//! ## animals/duck.bbmodel
//!
//! **The duck: a mallard drake** -- the green head, the white collar, the flat
//! bill.
//!
//! - **beak**: Flat and long, the silhouette that says duck and not grouse.
//!
//! - **neck**: Green, in the sheet's ear square, which a duck has no ears to
//!   wear and which carries no eye.
//!
//! - **wing left**: Spread in the air and folded on the water, the fowl's two
//!   pairs (`Gait::Wing`, `Gait::Folded`).
//!
//! ## animals/rat.bbmodel
//!
//! **The rat: a plump body, a pointed face, a bare tail as long as the body.**
//!
//! - **neck**: A texel of neck: the head is the body's width, and a head the
//!   body's width nodding against it lays its sides in the body's planes.
//!
//! - **tail**: A texel thick and five long, bare pink: the part of a rat a
//!   player sees disappearing under a chest.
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
//! **The squirrel: a small red body and a brush as big again, curled up over
//! its back**, and tufted ears. The brush is the animal at any distance -- a
//! red question mark going up a trunk.
//!
//! - **brush**: Up from the root of the tail, three texels square and three
//!   tall, so the silhouette from the side is an S and not a stick.
//!
//! - **brush tip**: Curled forward over the back, a texel above the body, so
//!   there is daylight between the two: a curl, not a hump.
//!
//! - **ear left**: Two texels tall with the tuft dark in the ear's square --
//!   the red squirrel's own mark.
//!
//! ## animals/turtle.bbmodel
//!
//! **The turtle: a plate of shell and a dome on it, on four stubby legs.**
//! Its head and its stub of a tail are `unposed`: they are what goes into
//! the shell (`Attitude::Hiding`), and the shell settles two texels over the
//! legs as it does (`animal_model::SHELL_SETTLE`), so a hidden turtle is a
//! stone with plates on it.
//!
//! - **body**: The lower plate, its plates drawn in the hide's square; the
//!   legs stand under it a texel in from its edge, so the settled shell
//!   covers them without a face in a plane with theirs.
//!
//! - **head**: Three texels every way, a size up for a turtle -- the
//!   skeleton's skull has to fit inside two fifths of it.
//!
//! ## animals/grass_snake.bbmodel
//!
//! **A snake is a head and a run of lengths** (`Gait::Coil`): two texels
//! square in section, laid in an S on the half-texel grid (every x a half),
//! each length a texel across from the one before. The wave that slides them
//! as it goes is the animation's. Every snake's lengths wear the hide's
//! middle columns on top and its middle rows down the sides, cut at the place
//! along the body each length is, so the pattern runs on with no seam
//! (`tools/draw_wild_newcomers.py`).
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
//! **The ostrich: legs, a neck, and a plume** -- the three things that are an
//! ostrich at thirty blocks, in that order. Black plumage with white wings
//! and tail on the cock; bare pink-grey neck and legs.
//!
//! - **leg left**: Fifteen texels of bare leg, a bird's two: the left swings
//!   with `leg_front` and the right with `leg_back`, the fowl's walk. Folded
//!   under it on the nest (`Motion::lie`), and the body rolls from foot to
//!   foot as it runs (`animal_model::OSTRICH_SWAY`).
//!
//! - **foot left**: The toe forward of the leg, swinging about the hip with
//!   it -- its joint is the leg's, not its own top.
//!
//! - **neck**: Two texels thick and ten tall, in the leg's bare skin and not
//!   the beak's: the muzzle test finds the beak by its skin.
//!
//! - **tail**: The fluffy plume, white, standing over the back of the body.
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
//! ## furniture/stall.bbmodel
//!
//! A barter stall: a counter on four legs with a cloth over it and hanging down
//! the front, a shelf under it, and an awning on two posts at the back. Front
//! toward north, the drape's side, where a buyer stands.
//!
//! - **cloth drape**: A texel in front of the counter, its top level with the
//!   cloth on the counter's and meeting it edge to edge -- the two share no
//!   plane facing one way over any patch (`model_overlap`).
//!
//! - **awning**: Held on the back posts alone and reaching over the counter: a
//!   buyer's head is under it, and two posts at the front would stand where
//!   they stand. It stays in its cell (under a roof, a taller one would put its
//!   corners through the thatch).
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

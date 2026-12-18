use super::*;

/// A CPU-only book proof with the actual carried textures, including the
/// wood variants. The generic layout sheets use placeholders for items.
#[test]
#[ignore = "writes the recipe book to UI_SNAPSHOT_DIR"]
fn textured_recipe_book_snapshot() {
    use crate::ui::{journal::{Journal, Tab}, lang::Language, map_screen::PlayerMark, preview, widgets};
    use bad_engine_ui::snapshot::{Canvas, Pictures, Sampling, to_srgb};
    use primitive_shared::{inventory::{Inventory, Stack}, types::*};
    struct BookPictures(preview::Game, HashMap<u32, image::RgbaImage>);
    impl Pictures for BookPictures {
        fn glyph(&self, c: char) -> crate::engine::font::Rows { self.0.glyph(c) }
        fn picture(&self, layer: u32, draw: &mut dyn FnMut(&image::RgbaImage, Sampling)) -> bool {
            if let Some(icon) = self.1.get(&layer) {
                draw(icon, Sampling::Nearest);
                true
            } else {
                self.0.picture(layer, draw)
            }
        }
    }
    let out = std::path::PathBuf::from(std::env::var_os("UI_SNAPSHOT_DIR").unwrap());
    std::fs::create_dir_all(&out).unwrap();
    let layers = FaceLayers::by_kind_for_test();
    let config: BlocksToml = toml::from_str(crate::embedded::BLOCKS_TOML).unwrap();
    let font = FontAtlas::for_size(32, 4096);
    widgets::use_skin(layers.extra(EXTRA_UI_SKIN));
    let mut pack = Inventory::new();
    for (slot, block) in [BLOCK_LOG, BLOCK_STONE_AXE, BLOCK_FLINT, BLOCK_STICK, BLOCK_COBBLESTONE,
        BLOCK_CLAY, BLOCK_COAL, BLOCK_COPPER_ORE, BLOCK_PLANKS, BLOCK_RAW_MEAT].into_iter().enumerate() {
        pack.put_in_slot(slot, Stack::new(block, if block == BLOCK_STONE_AXE { 1 } else { 6 }));
    }
    let mut book = Journal::new();
    book.set_discovered(primitive_shared::discovery::Discovered::from_kinds(pack.slots().iter().flatten().map(|s| s.block)));
    book.toggle(Tab::Recipes);
    let player = PlayerMark { x: 0.0, z: 0.0, yaw: 0.0, known: true };
    for (w, h, touch, name) in [(1600, 900, false, "desktop"), (1600, 720, true, "phone")] {
        widgets::pretend_touch(Some(touch));
        let aspect = w as f32 / h as f32;
        let mut vertices = Vec::new();
        book.build_into(font, &layers, &pack, player, aspect, Language::Russian, &mut vertices);
        let mut pictures = BookPictures(preview::Game::pictures(), HashMap::new());
        for &(id, key) in ALL_BLOCK_IDS {
            let layer = crate::ui::inventory_screen::icon_layer(&layers, id);
            if layer == 0 || !vertices.iter().any(|v| v.tex_layer == layer) { continue; }
            let file = EXTRA_TEXTURES.iter().enumerate().find(|(i, _)| layers.extra(*i) == layer)
                .map(|(_, file)| *file).or_else(|| config.textures.get(key).and_then(|s|
                    s.for_item().or_else(|| s.for_face(FACE_SOUTH)).or_else(|| s.for_face(FACE_TOP))));
            if let Some(bytes) = file.and_then(crate::embedded::texture) {
                pictures.1.insert(layer, image::load_from_memory(bytes).unwrap().to_rgba8());
            }
        }
        let mut canvas = Canvas::flat(w, h, [70, 78, 92]);
        canvas.paint(&vertices, font, &pictures);
        image::RgbImage::from_fn(w, h, |x, y| {
            let p = canvas.pixels[(y * w + x) as usize];
            image::Rgb([to_srgb(p[0]), to_srgb(p[1]), to_srgb(p[2])])
        }).save(out.join(format!("book-{name}.png"))).unwrap();
    }
    widgets::pretend_touch(None);
}

/// The body of each top-level `fn` in the terrain shader, by name.
fn shader_functions() -> Vec<(String, String)> {
    include_str!("shader.wgsl")
        .replace("\r\n", "\n")
        .split("\nfn ")
        .skip(1)
        .map(|chunk| {
            let name = chunk.split('(').next().unwrap_or("").trim().to_string();
            // A function ends where the next top-level item's comment or
            // attribute begins; the closing brace at column 0 is enough.
            let body = chunk.split("\n}\n").next().unwrap_or(chunk).to_string();
            (name, body)
        })
        .collect()
}

/// **`texture_params.x` is a switch, not a size.** The frame hands the
/// atlas resolution there only while filtering is on and zero with
/// anisotropy off, which is how `sample_block` knows to take the plain
/// nearest fetch. `sample_cutout` read it as the picture's size with a
/// floor of one, so with anisotropy off a texel was the whole picture:
/// the top of every plant, flame and campfire was held on its middle row
/// and drawn as solid stripes. Anything that needs the size asks the
/// texture (`textureDimensions`).
///
/// The snapping is two functions now, and both read it as the switch it is:
/// a block's (`sample_block`) and a footprint's (`sample_print`), which takes
/// the plain fetch when it is nought exactly as the block's does.
#[test]
fn only_the_snapping_reads_the_filtering_switch() {
    let readers: Vec<String> = shader_functions()
        .into_iter()
        .filter(|(_, body)| body.lines().any(|l| !l.trim_start().starts_with("//") && l.contains("texture_params.x")))
        .map(|(name, _)| name)
        .collect();
    assert_eq!(
        readers,
        vec!["sample_block".to_string(), "sample_print".to_string()],
        "texture_params.x is zero with anisotropy off"
    );
}

/// **A face still magnified along one texture axis is snapped.** The
/// plain filtered fetch used to be taken as soon as *either* axis was
/// minified, which is ground at a slant: along the view a texel is under
/// a pixel, across it it is several, and anisotropic filtering takes its
/// level from that short axis -- a bilinear magnification of the
/// full-size picture, unsnapped. The middle distance went soft at
/// anisotropy 4 and 16 and stayed hard at 1 (`aniso_repro`).
#[test]
fn a_texel_wider_than_a_pixel_along_either_axis_is_still_snapped() {
    let (_, body) = shader_functions()
        .into_iter()
        .find(|(name, _)| name == "sample_block")
        .expect("sample_block in shader.wgsl");
    let code: String = body.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
    // The first early return is filtering off; the second is the
    // minified one, and its condition is the last `if (` before it.
    let guard = code
        .split("return plain;")
        .nth(1)
        .and_then(|between| between.rsplit("if (").next())
        .expect("sample_block leaves early for minified fragments");
    assert!(guard.contains("min("), "the early exit must need both axes minified: `if ({guard}`");
    assert!(code.contains("min(ramp, vec2<f32>(1.0))"), "a minified axis must reach crisp_uv unsqueezed");
}

fn parse(toml_text: &str) -> BlocksToml {
    toml::from_str(toml_text).expect("config should parse")
}

/// **The atlas has to fit on a phone, not only on a graphics card.**
///
/// Two ceilings of 256 used to meet in this file, and sharing a
/// number made them look like one. The block *vertex* addressed a
/// layer in eight bits, and the *texture array itself* was capped at
/// 256 by wgpu's default limits. 1.5 walked into the second one --
/// `Dimension Z value 260 exceeds the limit of 256`, before a frame was
/// drawn -- and both were lifted: the array ceiling asked of the
/// adapter (`renderer::terrain_limits`), a ninth bit in the vertex.
///
/// That was one number again, 512, and the atlas reached it at 522 --
/// and it was never a number a GLES phone had, since GLES promises
/// 256 layers an array and not a layer more. What it is now is the
/// split (`AtlasSplit`): eleven bits a vertex, and an array a device
/// cannot make deep enough made several. So the property is that the
/// atlas can be *addressed* on the least a conforming device offers --
/// eight arrays of 256 -- which is also what a vertex names.
///
/// It counts the way `load` counts rather than trusting a number
/// somebody wrote down.
#[test]
fn the_whole_atlas_fits_in_what_the_gles_minimum_can_address() {
    let config: BlocksToml =
        toml::from_str(crate::embedded::BLOCKS_TOML).expect("the built-in config parses");
    let resolution = config.resolution.clamp(1, 512);

    // Distinct *images*, which is what a layer is -- two blocks
    // naming the same file share one.
    let mut images: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for spec in config.textures.values() {
        for face in 0..FACES {
            images.extend(spec.for_face(face));
        }
        images.extend(spec.for_item());
    }

    let (columns, rows) = FontAtlas::grid(resolution);
    let glyph_layers = GLYPHS.chars().count().div_ceil((columns * rows).max(1) as usize);

    // **The animals, counted the way `load` counts them.** They were
    // once left out of this sum, and the check passed at two hundred
    // while the game was creating an array of two hundred and forty.
    // A blank tile is an alias for the hide rather than a layer.
    let animal_layers: usize = ANIMAL_SHEETS
        .iter()
        .map(|filename| {
            let sheet = load_sheet(std::path::Path::new(filename), filename);
            let tiles = sheet_tiles(&sheet, resolution);
            1 + (1..SHEET_SLOTS).filter(|&slot| !is_blank(&tiles[slot])).count()
        })
        .sum();

    // **A layer without a file still costs a layer**: the fire's
    // mirrored second sheet.
    let derived_layers = FLAME_FRAMES as usize;
    // ...and the year's pictures (`engine::year`), a layer each.
    let year_layers = crate::embedded::TEXTURES.iter().filter(|(path, _)| path.starts_with("seasons/")).count();

    let total = (1 // the placeholder
        + images.len()
        + EXTRA_TEXTURES.len()
        + derived_layers
        + year_layers
        + BREAK_STAGES
        + animal_layers
        + glyph_layers) as u32;

    let phone = AtlasSplit::new(total, MIN_PER_ARRAY);
    assert!(
        phone.addresses(total),
        "{total} layers: {} block images, {} extra plus {derived_layers} the fire derives \
         from them, {BREAK_STAGES} break stages, {animal_layers} of animal and \
         {glyph_layers} of font. At GLES's 256 a layer that is {} arrays, and a fragment \
         stage binds {MAX_ARRAYS}; a vertex names {}. The atlas is full.\n\n\
         The ways past it, cheapest first:\n\
         1. POINT AT AN EXISTING FILE. Identical filenames in blocks.toml are uploaded \
         once and share a layer. `stripped_log` wears `log_top.png` and cost nothing.\n\
         2. TINT A SHARED PICTURE. Draw it in greys and give the block a colour in \
         `types::garment_tint`. Twelve pieces of armour share four pictures that way.\n\
         3. PACK SEVERAL PER LAYER, the way the font already does (`FontAtlas::place`).\n\n\
         ...and past those, a twelfth bit in the vertex (bit 28 of the coordinate word \
         is spare, beside `mesh::LAYER_TOP_SHIFT`) together with more arrays than a GLES \
         fragment stage has units for -- which is the phone this split exists for.",
        images.len(),
        EXTRA_TEXTURES.len(),
        phone.arrays,
        crate::engine::mesh::MAX_TEXTURE_LAYERS,
    );
    // ...and on a desktop, where an array holds 2048, it is still one.
    assert_eq!(AtlasSplit::new(total, MAX_PER_ARRAY).arrays, 1, "{total} layers split on Vulkan");
}

/// **Where one array holds the atlas, one array is what is made** --
/// and the shaders are the text in their files, so the frame on a
/// desktop is the frame from before the split existed.
#[test]
fn an_atlas_the_device_can_hold_whole_is_one_array_and_the_shaders_as_written() {
    for (layers, ceiling) in [(522, 2048), (256, 256), (1, 256), (2048, 4096)] {
        let split = AtlasSplit::new(layers, ceiling);
        assert_eq!(split.arrays, 1, "{layers} layers at {ceiling}");
        assert_eq!(split.depth(0, layers), layers);
        assert_eq!(split.locate(layers - 1), (0, layers - 1));
        assert_eq!(split.layout_entries().len(), 2, "one array still binds two entries");
        let source = include_str!("shader.wgsl");
        let specialised = split.specialise(std::borrow::Cow::Borrowed(source));
        assert!(
            matches!(specialised, std::borrow::Cow::Borrowed(s) if std::ptr::eq(s, source)),
            "one array rewrote the shader"
        );
    }
    assert_eq!(AtlasSplit::new(257, 256).arrays, 2, "one past a GLES array is two");
}

/// **A phone with the GLES minimum can bind every array**, next to
/// everything else the terrain's fragment stage reads. Counted out of
/// `shader.wgsl`, so a fourth shadow texture tomorrow fails here and
/// not on a device nobody is holding.
#[test]
fn a_phone_with_the_gles_minimum_can_bind_every_array() {
    let source = include_str!("shader.wgsl");
    let others = source
        .lines()
        .filter(|line| line.trim_start().starts_with("var ") && line.contains(": texture_"))
        .filter(|line| !line.contains("block_textures"))
        .count() as u32;
    let units = wgpu::Limits::downlevel_webgl2_defaults().max_sampled_textures_per_shader_stage;
    assert!(
        MAX_ARRAYS + others <= units,
        "{MAX_ARRAYS} arrays and {others} other textures in one fragment stage, which GLES \
         only promises {units} of"
    );
}

/// **Every shader that reads the atlas still compiles split**, and
/// nothing in it still samples the first array by name. A sampling site
/// the rewrite missed compiles perfectly -- it reads `block_textures`,
/// which exists -- and on a phone draws the first array's picture of
/// that slot: a torch wearing a block of dirt.
#[test]
fn the_split_shaders_compile_and_nothing_reads_one_array_by_name() {
    use crate::engine::lighting::Quality;
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    let shaders = [
        ("shader.wgsl", Quality::Simple.specialise(include_str!("shader.wgsl"))),
        ("shader.wgsl, Balanced", Quality::Balanced.specialise(include_str!("shader.wgsl"))),
        ("shader.wgsl, High", Quality::High.specialise(include_str!("shader.wgsl"))),
        // HIGH's step, which a phone can choose: it has to compile split.
        ("shader.wgsl, Vivid", Quality::Vivid.specialise(include_str!("shader.wgsl"))),
        ("hotbar.wgsl", std::borrow::Cow::Borrowed(include_str!("hotbar.wgsl"))),
        ("particles.wgsl", std::borrow::Cow::Borrowed(include_str!("particles.wgsl"))),
    ];
    for arrays in [2, 3, MAX_ARRAYS] {
        let split = AtlasSplit { per_array: MIN_PER_ARRAY, arrays };
        for (name, source) in &shaders {
            let split_source = split.specialise(std::borrow::Cow::Borrowed(source.as_ref()));
            let module = naga::front::wgsl::parse_str(&split_source).unwrap_or_else(|e| {
                panic!("{name} in {arrays} arrays failed to parse:\n{}", e.emit_to_string(&split_source))
            });
            Validator::new(ValidationFlags::all(), Capabilities::all())
                .validate(&module)
                .unwrap_or_else(|e| panic!("{name} in {arrays} arrays failed validation: {e:?}"));
            // Everything above the appended functions has already been
            // rewritten, so rewriting it again changes nothing.
            let marker = split_source.find("// ---- the atlas in").expect("the dispatch was appended");
            let rewritten = &split_source[..marker];
            assert!(rewritten.contains("atlas_sample("), "{name}: nothing was rewritten");
            for call in [
                "textureSample(",
                "textureSampleGrad(",
                "textureSampleLevel(",
                "textureSampleBias(",
                "textureLoad(",
            ] {
                assert_eq!(
                    rewrite_calls(rewritten, call, "missed("),
                    rewritten,
                    "{name}: a {call}block_textures, ..) was left reading the first array"
                );
            }
        }
    }
}

/// **The belief that cost the atlas its last layer, tested.**
///
/// For two years this repository said a GTX 1050 Ti refuses an array
/// deeper than 256 -- from an error message that was wgpu's validation
/// against its own default limits and not the card's answer at all.
///
/// This asks: it makes every array the split asks this device for, as
/// deep as the atlas at its fullest, one texel wide so it costs nothing.
#[test]
fn the_device_makes_every_array_the_split_asks_it_for() {
    let Some((device, _queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let layers = crate::engine::mesh::MAX_TEXTURE_LAYERS;
    let split = AtlasSplit::new(layers, device.limits().max_texture_array_layers);
    assert!(split.addresses(layers), "{split:?} cannot address {layers} layers");
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let arrays: Vec<wgpu::Texture> = (0..split.arrays)
        .map(|array| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("an array of the fullest atlas"),
                size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: split.depth(array, layers) },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        })
        .collect();
    let refused = pollster::block_on(device.pop_error_scope());
    assert!(refused.is_none(), "this device will not make the arrays {split:?} asks for: {refused:?}");
    drop(arrays);
}

/// **A picture in a slot has to have something in it.**
///
/// `seeds.png` was seven lit pixels of two hundred and fifty-six --
/// one sprout, which is exactly right for a cell that has just been
/// sown and invisible in a hand. A player carrying seeds saw an
/// empty slot and an empty fist, reported it as "the seed cannot be
/// seen", and nothing in the build disagreed with them: the file
/// was there, it loaded, it drew, and what it drew was nothing.
///
/// Five per cent is the bar and the faintest real icon is a flint
/// knife head at seven, so this has room to be true without being a
/// rule about how to draw. What it catches is the case above: a
/// *world* picture used where a *hand* picture was needed. The fix
/// is an `item = ` entry in `blocks.toml`, which is what `ash` and
/// `backpack` already do and why the mechanism existed before the
/// bug did.
#[test]
fn nothing_a_player_can_hold_is_drawn_as_a_handful_of_nothing() {
    let config: BlocksToml =
        toml::from_str(crate::embedded::BLOCKS_TOML).expect("the built-in config parses");
    let dir = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/textures"));
    let mut faint: Vec<(String, f32)> = Vec::new();
    for (name, spec) in &config.textures {
        // What the hotbar and the hand would sample: the item
        // picture if there is one, and the block's own otherwise.
        // See `FaceLayers::layer_for_item`.
        let Some(picture) = spec.for_item().or_else(|| spec.for_face(0)) else {
            continue;
        };
        let path = dir.join(picture);
        if !path.is_file() {
            continue; // a name with no file is the placeholder's business
        }
        let image = load_sheet(&path, picture);
        let lit = image.pixels().filter(|p| p.0[3] > 0).count();
        let share = lit as f32 / (image.width() * image.height()).max(1) as f32;
        if share < 0.05 {
            faint.push((format!("{name} ({picture})"), share));
        }
    }
    assert!(
        faint.is_empty(),
        "these are invisible in a slot; give them an `item = ` picture in blocks.toml: {faint:?}"
    );
}

/// **Every animal wears its own coat.**
///
/// `sheet_index` is a hand-written map from species to sheet, and a
/// species with no sheet of its own does not fail to draw -- it
/// silently wears somebody else's. The fowl answered zero for five
/// versions, which is the hare's, so every bird in the world was a
/// small brown hare-coloured thing and a player reported that there
/// were no birds at all. Nothing in the build disagreed with them.
#[test]
fn no_two_animals_share_a_coat() {
    use primitive_shared::animals::Species;
    let mut seen = std::collections::HashMap::new();
    for &species in Species::ALL {
        let index = sheet_index(species);
        assert!(
            index < ANIMAL_SHEETS.len(),
            "{} points at sheet {index} and there are {}",
            species.name(),
            ANIMAL_SHEETS.len()
        );
        if let Some(other) = seen.insert(index, species) {
            panic!(
                "{} and {} both wear {}",
                species.name(),
                other.name(),
                ANIMAL_SHEETS[index]
            );
        }
    }
}


#[test]
fn the_torch_s_fire_is_the_last_sheet_of_the_run_the_shader_animates() {
    // **The bug this is for**: the torch's frames were filed after the
    // rack's hide, outside the run `animated` advances, so the fire on
    // a standing torch -- in a chunk mesh, where nothing picks a frame
    // on the CPU -- stood still. The run is the hearth's two sheets and
    // then the torch's two, back to back, and `ANIMATED_LAYERS` covers
    // all four.
    let layers = extra_layers_for_test(1);
    let hearth = layers[EXTRA_FLAME];
    let torch = layers[EXTRA_TORCH_FLAME];
    assert_eq!(torch, hearth + FLAME_FRAMES * FLAME_SHEETS, "the torch's fire is not straight after the hearth's two sheets");
    // The torch's derived sheet is the last of the run.
    assert_eq!(torch + 2 * FLAME_FRAMES, hearth + ANIMATED_LAYERS, "the run does not end with the torch's second sheet");
    assert!(
        layers[EXTRA_STRETCHED_HIDE] >= hearth + ANIMATED_LAYERS,
        "the rack's hide is inside the animated run, and would flicker through the fire's frames"
    );
}

#[test]
fn the_fire_is_one_drawn_sheet_of_frames_and_one_derived_from_it() {
    // What the shader is told and what the array actually holds have
    // to be the same thing. `animated` divides a layer's distance
    // from the first frame by the frame count to find its sheet, so
    // the drawn run must be exactly `FLAME_FRAMES` long, must start
    // at `EXTRA_FLAME`, and the derived sheet must sit immediately
    // behind it -- which is why nothing else may be filed between
    // them and why `EXTRA_STRETCHED_HIDE` counts files rather than
    // layers.
    // **By prefix and not by "contains".** The torch's fire is a
    // second set of files whose names also have `flame` in them --
    // deliberately a different picture, for a reason written at
    // `EXTRA_TORCH_FLAME` -- and a substring match counted twelve
    // where it wanted six. The rule this test is about is the
    // hearth's alone.
    let flames: Vec<&&str> = EXTRA_TEXTURES
        .iter()
        .filter(|name| name.starts_with("effects/flame."))
        .collect();
    assert_eq!(
        flames.len(),
        FLAME_FRAMES as usize,
        "the fire is drawn once and mirrored in `load`; a second set of files would be
             a copy that goes stale the first time a frame is redrawn"
    );
    // The torch's own set: the same count, its own contiguous run,
    // and no derived sheet -- one billboard has no second
    // silhouette to disagree with.
    for frame in 0..FLAME_FRAMES as usize {
        assert_eq!(
            EXTRA_TEXTURES[EXTRA_TORCH_FLAME + frame],
            format!("effects/torch_flame.{frame}.png"),
            "the torch's fire is not a run of {FLAME_FRAMES} starting at
                 EXTRA_TORCH_FLAME, and the hand adds a frame number to one layer"
        );
    }
    for frame in 0..FLAME_FRAMES as usize {
        assert_eq!(
            EXTRA_TEXTURES[EXTRA_FLAME + frame],
            format!("effects/flame.{frame}.png"),
            "the frames are out of order, and out of order they play as a shuffle"
        );
    }
    assert_eq!(EXTRA_TEXTURES[EXTRA_STRETCHED_HIDE], "hide/stretched_hide.png");
    assert_eq!(EXTRA_TEXTURES[EXTRA_STRETCHED_LEATHER], "hide/stretched_leather.png");
    assert_eq!(EXTRA_TEXTURES[EXTRA_TURF_BLADES], "plants/turf_blades.png");
    assert_eq!(EXTRA_TEXTURES[EXTRA_TURF_BLADES_DRY], "plants/turf_blades_dry.png");
    assert_eq!(EXTRA_TEXTURES[EXTRA_MOWN_TURF], "terrain/mown_turf_top.png");
    assert_eq!(EXTRA_TEXTURES[EXTRA_ROOT_CLOD], "plants/root_clod.png");
    // The runs counted back from the prints, each by its own names: the
    // hollow logs' ends were once the blood's index, and a birch log in the
    // pack wore a bloodied butcher's table.
    assert_eq!(EXTRA_TEXTURES[EXTRA_BONE], "hide/bone_grain.png");
    for (i, wood) in ["birch", "fir", "willow"].iter().enumerate() {
        assert_eq!(EXTRA_TEXTURES[EXTRA_HOLLOW_ENDS + i], format!("terrain/hollow_log_end_{wood}.png"));
    }
    for level in 0..primitive_shared::butchery::SOAKED as usize {
        assert_eq!(EXTRA_TEXTURES[EXTRA_BUTCHER_BLOOD + level], format!("furniture/butcher_top_blood{}.png", level + 1));
    }

    // ...and the arithmetic the mesher uses agrees with all of it.
    let layers = FaceLayers::numbered_for_test();
    assert_eq!(layers.flame(1), layers.flame(0) + FLAME_FRAMES);
    assert_eq!(layers.flame(2), layers.flame(0), "the sheet index wraps");
    assert_ne!(
        layers.flame(1),
        layers.stretched_hide(),
        "the derived sheet's layers are not the drying rack's: a fixture that says
             they are cannot see the collision it exists to catch"
    );
}

/// **Every lode is drawn in its rock, and only the lodes a world holds**:
/// the run is exactly the pairs `lode::fits` allows outside plain stone,
/// each at the file named for it, and the green gossan after them.
#[test]
fn every_lode_a_world_can_hold_wears_the_picture_of_its_own_rock() {
    use primitive_shared::lode::{fits, lode_in, Host, ORES};
    use primitive_shared::types::block_name;
    let wanted: Vec<_> = ORES
        .iter()
        .flat_map(|&ore| Host::ALL.iter().filter(move |&&h| h != Host::Stone && fits(ore, h)).map(move |&h| (ore, h)))
        .collect();
    assert_eq!(LODES_IN_ROCK.to_vec(), wanted, "the lodes' pictures and `lode::fits` disagree");
    for (i, (ore, host)) in LODES_IN_ROCK.iter().enumerate() {
        let family = format!("{host:?}").to_lowercase();
        assert_eq!(EXTRA_TEXTURES[EXTRA_LODES + i], format!("metal/{}_{family}.png", block_name(*ore)));
        let rock = match host {
            Host::Granite => primitive_shared::types::BLOCK_GRANITE,
            Host::Limestone => primitive_shared::types::BLOCK_LIMESTONE,
            Host::Sandstone => primitive_shared::types::BLOCK_SANDSTONE,
            Host::Shale => primitive_shared::types::BLOCK_SHALE,
            Host::Volcanic => primitive_shared::types::BLOCK_ANDESITE,
            Host::Stone => unreachable!(),
        };
        let lode = lode_in(*ore, rock).expect("a lode the run draws");
        assert_eq!(lode_picture(lode), Some(EXTRA_LODES + i), "{} in {family} wears another picture", block_name(*ore));
        assert_eq!(lode_picture(*ore), None, "a lode in plain stone left its own picture");
    }
    assert_eq!(EXTRA_TEXTURES[EXTRA_GOSSAN_GREEN], "rocks/gossan_green.png");
    assert_eq!(
        lode_picture(primitive_shared::types::BLOCK_GOSSAN | primitive_shared::lode::GOSSAN_GREEN),
        Some(EXTRA_GOSSAN_GREEN)
    );
    assert_eq!(lode_picture(primitive_shared::types::BLOCK_GOSSAN), None);
}

#[test]
fn the_fire_s_second_sheet_is_the_first_one_mirrored_and_late() {
    // The rule, held to without a graphics card. A frame of the
    // second sheet is a *different frame* of the first, flipped --
    // and it has to be both: same frame flipped is two quads
    // breathing in step, and a different frame unflipped leaves the
    // two silhouettes closer than they need to be for free.
    let drawn: Vec<RgbaImage> = (0..FLAME_FRAMES)
        .map(|frame| {
            let mut image = RgbaImage::new(4, 1);
            // A row that is not its own mirror, and a value that
            // says which frame it came from.
            image.put_pixel(0, 0, image::Rgba([frame as u8 + 1, 0, 0, 255]));
            image
        })
        .collect();
    let derived = mirrored_flame_sheet(&drawn);
    assert_eq!(derived.len(), drawn.len());
    for (frame, picture) in derived.iter().enumerate() {
        let source = (frame + FLAME_SHEET_LAG as usize) % FLAME_FRAMES as usize;
        assert_eq!(
            picture.get_pixel(3, 0).0,
            [source as u8 + 1, 0, 0, 255],
            "frame {frame} of the derived sheet is neither mirrored nor {FLAME_SHEET_LAG}
                 frames late"
        );
    }
}

#[test]
fn every_frame_of_the_fire_is_a_silhouette_with_air_around_it() {
    // **A fire with no transparency is a burning box.** The frames
    // are two quads crossing on a cell's diagonals, so everything
    // that is not flame has to show the world behind it -- and the
    // way this breaks is not in code: it is somebody saving a frame
    // from an editor that flattened the alpha, which looks perfectly
    // fine in a file browser.
    for frame in 0..FLAME_FRAMES as usize {
        let name = format!("effects/flame.{frame}.png");
        let bytes = crate::embedded::texture(&name).expect("the frame is in the binary");
        let picture = image::load_from_memory(bytes).expect("the frame is a picture").to_rgba8();
        let (width, height) = picture.dimensions();
        assert_eq!(width, height, "{name} is not square");
        let opaque = picture.pixels().filter(|texel| texel.0[3] > 0).count();
        let texels = (width * height) as usize;
        assert!(opaque > 0, "{name} is empty");
        assert!(
            opaque * 2 < texels,
            "{name} covers {opaque} of {texels} texels, which is a block of fire rather
                 than a fire"
        );
        // The top row especially: a flame that reaches the ceiling
        // of its own picture has been cropped, not drawn.
        assert!(
            (0..width).all(|x| picture.get_pixel(x, 0).0[3] == 0),
            "{name} touches the top of its tile"
        );
    }
}

#[test]
fn a_sheet_is_cut_into_tiles_and_a_blank_one_means_no_such_part() {
    // The two rules the animal sheets rest on. A tile is cut at the
    // *picture's* own scale and then resized, so a pack drawn at 32
    // pixels a tile does not come back as a smear; and a tile left
    // alone is not a picture at all, which is what lets a hare have
    // no tusks without a line of code anywhere saying so.
    let mut sheet = RgbaImage::new(SHEET_COLUMNS * 32, SHEET_ROWS * 32);
    // Slot 0 painted, slot 1 painted, everything else left alone.
    for y in 0..32 {
        for x in 0..32 {
            sheet.put_pixel(x, y, image::Rgba([10, 20, 30, 255]));
            sheet.put_pixel(32 + x, y, image::Rgba([40, 50, 60, 255]));
        }
    }
    let tiles = sheet_tiles(&sheet, 16);
    assert_eq!(tiles.len(), SHEET_SLOTS);
    for tile in &tiles {
        assert_eq!(tile.dimensions(), (16, 16), "a tile came out the wrong size");
    }
    assert!(!is_blank(&tiles[0]));
    assert!(!is_blank(&tiles[1]));
    assert_eq!(tiles[0].get_pixel(0, 0).0, [10, 20, 30, 255], "the tiles are in the wrong order");
    assert_eq!(tiles[1].get_pixel(0, 0).0, [40, 50, 60, 255]);
    for (slot, tile) in tiles.iter().enumerate().skip(2) {
        assert!(is_blank(tile), "slot {slot} is not blank");
    }
    // One opaque texel is a decision somebody made.
    let mut nearly = RgbaImage::new(SHEET_COLUMNS * 16, SHEET_ROWS * 16);
    nearly.put_pixel(SHEET_COLUMNS * 16 - 1, 0, image::Rgba([1, 2, 3, 1]));
    assert!(!is_blank(&sheet_tiles(&nearly, 16)[SHEET_COLUMNS as usize - 1]));
}

#[test]
fn every_picture_the_game_asks_for_is_actually_in_the_binary() {
    // **A missing texture is not an error anywhere.** `load_texture`
    // falls back to the magenta placeholder and prints a warning, and
    // a warning on stderr behind a running game is a warning nobody
    // reads -- so the way this fails in practice is that somebody
    // adds a picture, forgets the line in `embedded.rs`, and a player
    // reports that an animal's face is a checkerboard.
    //
    // Both lists, because they are reached differently: block faces
    // come out of `blocks.toml` by name, and everything that is not a
    // block face -- the animals, the rain, the break stages -- is
    // asked for by name from here.
    let mut missing: Vec<String> = Vec::new();
    // The animals' sheets, which are asked for by name like the rest
    // and would come back as a magenta checkerboard the same way.
    for name in ANIMAL_SHEETS {
        if crate::embedded::texture(name).is_none() {
            missing.push((*name).to_string());
        }
    }
    for name in EXTRA_TEXTURES {
        // A lump's icon in its rock is made at load (`pebble_art`) -- and
        // must be makeable, which is what stands in for being compiled in.
        if crate::embedded::texture(name).is_none() && crate::engine::pebble_art::generate(name, 16).is_none() {
            missing.push((*name).to_string());
        }
    }
    for stage in 0..BREAK_STAGES {
        let name = format!("effects/break.{stage}.png");
        if crate::embedded::texture(&name).is_none() {
            missing.push(name);
        }
    }
    let config: BlocksToml =
        toml::from_str(crate::embedded::BLOCKS_TOML).expect("the built-in config parses");
    for spec in config.textures.values() {
        let faces = (0..FACES).flat_map(|face| spec.for_face(face)).chain(spec.for_item());
        for name in faces {
            if crate::embedded::texture(name).is_none() && !crate::engine::pebble_art::is_generated(name) {
                missing.push(name.to_string());
            }
        }
    }
    missing.sort();
    missing.dedup();
    assert!(
        missing.is_empty(),
        "not compiled in, so the game ships a placeholder instead: {missing:?}"
    );
}

/// **Everything a hand can hold has a picture of its own**: a row in
/// `blocks.toml` under its name, whose pictures are compiled in. A thing held
/// that has no model file (`assets/models/items`) is drawn as its picture a
/// texel thick, in the hand, on the ground and on a table; a row that was
/// never written is drawn as the magenta placeholder, and nothing else says
/// so -- the test above walks the rows there are, and a row missing is not
/// one of them. Asked when the cleaver was photographed in a hand
/// (`butchery`): its row is here, and this is the test that would have said
/// if it were not.
#[test]
fn every_thing_a_hand_holds_has_a_row_and_a_picture() {
    let config: BlocksToml = toml::from_str(crate::embedded::BLOCKS_TOML).expect("the built-in config parses");
    let mut missing: Vec<&str> = Vec::new();
    for &(id, name) in primitive_shared::types::ALL_BLOCK_IDS {
        if !primitive_shared::types::is_item(id) {
            continue;
        }
        let pictured = config.textures.get(name).is_some_and(|spec| {
            (0..FACES).flat_map(|face| spec.for_face(face)).chain(spec.for_item()).all(|picture| {
                crate::embedded::texture(picture).is_some() || crate::engine::pebble_art::is_generated(picture)
            }) && (0..FACES).flat_map(|face| spec.for_face(face)).chain(spec.for_item()).next().is_some()
        });
        if !pictured {
            missing.push(name);
        }
    }
    assert!(missing.is_empty(), "held as the magenta placeholder, with no picture of their own: {missing:?}");
    assert!(
        !missing.contains(&"bronze_cleaver") && config.textures.contains_key("bronze_cleaver"),
        "the cleaver has no row"
    );
}

#[test]
fn packing_the_font_puts_every_glyph_somewhere_of_its_own() {
    // Glyphs share a layer now, so "somewhere" is a layer *and* a
    // corner -- and two characters landing on the same corner of the
    // same layer is one of them drawn as the other.
    // A 32-texel pack: two glyphs to a layer, each 10 by 16 texels in a
    // cell of 11 by 17.
    let atlas = FontAtlas::for_size(32, 7);
    assert_eq!((atlas.u_max, atlas.v_max), (10.0 / 32.0, 16.0 / 32.0));
    let mut seen = std::collections::HashSet::new();
    for c in GLYPHS.chars() {
        let (layer, u, v) = atlas.place(c);
        assert!(layer >= atlas.base, "{c:?} landed before the font");
        assert!(
            seen.insert((layer, u.to_bits(), v.to_bits())),
            "{c:?} shares a place with another character"
        );
        // ...and stays inside its layer.
        assert!(u + atlas.u_max <= 1.0 + 1e-6, "{c:?} runs off the side");
        assert!(v + atlas.v_max <= 1.0 + 1e-6, "{c:?} runs off the bottom");
    }
}

#[test]
fn a_glyph_is_read_out_of_the_square_it_was_drawn_in() {
    // **The bug this is here for**, and it was invisible at the one
    // resolution the game ships with: the sheet drew glyphs on a
    // grid of `layer / columns` and the table read them off a grid
    // of `cell`, and the two agree only when the layer is sixteen
    // texels and the grid is two by one. A pack of any other size --
    // and a 32-texel pack is the ordinary next step -- came out
    // reading somebody else's letters, with no error anywhere.
    //
    // Checked by *reconstruction*: draw a sheet, then read the
    // pixels back out of the square `place` points at and compare
    // them with the font's own bitmap.
    for resolution in [16u32, 32, 48, 64] {
        let atlas = FontAtlas::for_size(resolution, 0);
        let per_layer = {
            let (columns, rows) = FontAtlas::grid(resolution);
            (columns * rows).max(1) as usize
        };
        let glyphs: Vec<char> = GLYPHS.chars().collect();
        for (index, chunk) in glyphs.chunks(per_layer).enumerate() {
            let sheet = glyph_sheet(chunk, resolution);
            for &c in chunk {
                let (layer, u, v) = atlas.place(c);
                assert_eq!(layer as usize, index, "{c:?} at {resolution} is on the wrong layer");
                let (ox, oy) = (
                    (u * resolution as f32).round() as u32,
                    (v * resolution as f32).round() as u32,
                );
                assert!(
                    ox + crate::engine::font::GLYPH_WIDTH as u32 <= resolution
                        && oy + crate::engine::font::CELL as u32 <= resolution,
                    "{c:?} at {resolution} is packed off the layer"
                );
                let rows = crate::engine::font::glyph(c);
                for row in 0..crate::engine::font::CELL {
                    for column in 0..crate::engine::font::GLYPH_WIDTH {
                        let lit = crate::engine::font::lit(&rows, row, column);
                        let pixel = sheet.get_pixel(ox + column as u32, oy + row as u32);
                        assert_eq!(
                            pixel.0[3] > 0,
                            lit,
                            "{c:?} at {resolution}: the pixel at {column},{row} of the \
                             square `place` points at is not the one the font drew"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn a_sheet_is_the_size_of_a_layer_whatever_is_on_it() {
    // Every image in the array has to be the same square, or the
    // upload writes the wrong number of bytes into a layer.
    for chunk in GLYPHS.chars().collect::<Vec<_>>().chunks(2) {
        let sheet = glyph_sheet(chunk, 32);
        assert_eq!(sheet.dimensions(), (32, 32));
    }
    // A pack whose tiles are smaller than a glyph still gets one
    // glyph per layer rather than a division by zero.
    assert_eq!(FontAtlas::grid(4), (1, 1));
    assert_eq!(glyph_sheet(&['A'], 4).dimensions(), (4, 4));
}

#[test]
fn a_plain_string_applies_to_every_face() {
    let cfg = parse("[textures]\nstone = \"stone.png\"\n");
    let spec = &cfg.textures["stone"];
    for face in 0..FACES {
        assert_eq!(spec.for_face(face), Some("stone.png"));
    }
}

#[test]
fn top_side_bottom_resolve_per_face() {
    let cfg = parse(
        "[textures]\ngrass = { top = \"grass_top.png\", side = \"grass_side.png\", bottom = \"dirt.png\" }\n",
    );
    let spec = &cfg.textures["grass"];
    assert_eq!(spec.for_face(FACE_TOP), Some("grass_top.png"));
    assert_eq!(spec.for_face(FACE_BOTTOM), Some("dirt.png"));
    for face in [FACE_NORTH, FACE_SOUTH, FACE_EAST, FACE_WEST] {
        assert_eq!(spec.for_face(face), Some("grass_side.png"));
    }
}

#[test]
fn side_does_not_leak_onto_top_or_bottom() {
    // A block with only `side` set must fall through to the
    // placeholder on top/bottom, not silently reuse the side image.
    let cfg = parse("[textures]\nlog = { side = \"log_side.png\" }\n");
    let spec = &cfg.textures["log"];
    assert_eq!(spec.for_face(FACE_EAST), Some("log_side.png"));
    assert_eq!(spec.for_face(FACE_TOP), None);
    assert_eq!(spec.for_face(FACE_BOTTOM), None);
}

#[test]
fn all_is_the_last_resort_and_a_named_face_beats_it() {
    let cfg = parse(
        "[textures]\nchest = { all = \"chest_side.png\", north = \"chest_front.png\" }\n",
    );
    let spec = &cfg.textures["chest"];
    assert_eq!(spec.for_face(FACE_NORTH), Some("chest_front.png"));
    assert_eq!(spec.for_face(FACE_SOUTH), Some("chest_side.png"));
    assert_eq!(spec.for_face(FACE_TOP), Some("chest_side.png"));
}

#[test]
fn a_typo_in_a_face_name_is_rejected_loudly() {
    // `deny_unknown_fields` matters here: silently ignoring "tpo"
    // would ship a block textured with the placeholder and no
    // explanation of why.
    let result: Result<BlocksToml, _> =
        toml::from_str("[textures]\ngrass = { tpo = \"grass_top.png\" }\n");
    assert!(result.is_err(), "an unknown face key should be an error");
}

#[test]
fn the_old_single_string_config_still_parses() {
    // Backwards compatibility: existing blocks.toml files must keep
    // working unchanged.
    let cfg = parse(
        "resolution = 16\n[textures]\ngrass = \"grass.png\"\ndirt = \"dirt.png\"\nstone = \"stone.png\"\n",
    );
    assert_eq!(cfg.resolution, 16);
    assert_eq!(cfg.textures.len(), 3);
}

#[test]
fn the_placeholder_is_a_visible_checkerboard() {
    let img = placeholder_texture(16);
    assert_eq!(img.dimensions(), (16, 16));
    assert_ne!(img.get_pixel(0, 0), img.get_pixel(15, 0));
}

#[test]
fn local_face_tables_are_rotations_not_reflections() {
    use primitive_shared::types::Axis;
    // Face index -> the signed unit vector it names, in the
    // mesher's order: +Y, -Y, +X, -X, +Z, -Z.
    fn vec_of(face: usize) -> [i32; 3] {
        [[0, 1, 0], [0, -1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]][face]
    }
    let cross = |a: [i32; 3], b: [i32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let dot = |a: [i32; 3], b: [i32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

    for axis in [Axis::Y, Axis::X, Axis::Z] {
        // The map as a matrix: where the world's +X, +Y and +Z axes
        // land in the block's own frame.
        let x = vec_of(local_face(2, axis));
        let y = vec_of(local_face(0, axis));
        let z = vec_of(local_face(4, axis));
        // A turned block is *turned*: determinant +1. A -1 here is a
        // reflection, which no rotation produces -- it means two
        // opposite faces have been swapped, and each end's texture
        // is drawn on the other end.
        assert_eq!(
            dot(x, cross(y, z)),
            1,
            "{axis:?}: the table is a reflection, not a rotation"
        );
        // ...and opposite world faces must show opposite local ones.
        for face in 0..FACES {
            assert_eq!(
                local_face(face, axis) ^ 1,
                local_face(face ^ 1, axis),
                "{axis:?}: faces {face} and {} do not map to an opposite pair",
                face ^ 1
            );
        }
    }
    // The anchors the docs promise: a block lying along an axis
    // shows its own top at the positive end of that axis.
    assert_eq!(local_face(FACE_EAST, Axis::X), FACE_TOP);
    assert_eq!(local_face(FACE_SOUTH, Axis::Z), FACE_TOP);
    // Y is the identity: an upright block is not turned at all.
    for face in 0..FACES {
        assert_eq!(local_face(face, Axis::Y), face);
    }
}

/// The chain of mips built the way `TextureManager::load` builds it,
/// with the share of texels a cutout would keep at each level.
fn coverage_chain(image: &RgbaImage, held: bool) -> Vec<f32> {
    let wanted = mask_coverage(image);
    let mut level = image.clone();
    let mut size = image.width();
    let mut out = Vec::new();
    loop {
        let shown = match wanted {
            Some(share) if held && !out.is_empty() => held_to_coverage(&level, share),
            _ => level.clone(),
        };
        let kept = shown.pixels().filter(|p| p.0[3] >= CUTOUT_BYTE).count();
        out.push(kept as f32 / shown.pixels().len() as f32);
        if size == 1 {
            return out;
        }
        size = (size / 2).max(1);
        level = downsample(&level, size);
    }
}

/// **A canopy must not fill in, and a meadow must not go bald.**
///
/// Both are the same fault: a box-filtered mip plus a hard cutoff
/// keeps a share of the picture that has nothing to do with the
/// share the picture had. Measured on the game's own art before the
/// fix, leaves went 0.742 -> 0.984 -> 1.000 and grass went
/// 0.207 -> 0.219 -> 0.250 -> 0.000: the tree became a solid cube
/// at a distance and the grass disappeared. The test is on the
/// mechanism -- *the coverage stays near the coverage* -- and not on
/// either picture, so a repainted leaf is still covered by it.
#[test]
fn a_mip_of_a_cutout_keeps_as_much_of_it_as_the_picture_had() {
    let assets = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/textures"));
    for name in ["plants/leaves.png", "plants/grass_mesh.png", "plants/wheat.png"] {
        let Ok(image) = image::open(assets.join(name)) else {
            // The pictures are in the repository; a checkout without
            // them is not a reason to fail the build.
            continue;
        };
        let image = image.to_rgba8();
        let base = mask_coverage(&image).expect("these three are cutout pictures");
        let before = coverage_chain(&image, false);
        let after = coverage_chain(&image, true);
        for (level, (was, now)) in before.iter().zip(&after).enumerate().skip(1) {
            // Never further from the picture than doing nothing --
            // true at every level, including the two-texel one where
            // the only coverages that exist are quarters. This is
            // the half of the property that holds everywhere, and it
            // is the half a future "simplification" of the search
            // would break.
            assert!(
                (now - base).abs() <= (was - base).abs() + 1e-6,
                "{name} level {level}: coverage {now:.3} is further from {base:.3}                      than the plain mip's {was:.3}"
            );
            // ...and nothing vanishes or fills in solid, which is
            // the fault itself. Not asked of the last two levels: at
            // four texels and at one, 0 and 1 are two of the five
            // coverages there are, and a sprite that small is one
            // pixel on the screen.
            if level + 2 >= before.len() {
                continue;
            }
            assert!(
                *now > 0.0 && *now < 1.0,
                "{name} level {level}: coverage {now:.3} against {base:.3} -- it has gone                      {} (it was {was:.3} before the fix)",
                if *now == 0.0 { "bald" } else { "solid" }
            );
        }
    }
}

/// A picture whose alpha is a blend weight is left alone.
///
/// The crack sheets and the rain sprite carry soft alpha, and
/// stretching that would be stretching a *shade* -- a distant crack
/// drawn darker than a near one. Nothing names those files here;
/// the shape of their alpha is what excludes them, so a new soft
/// sprite is excluded on the day it is added.
#[test]
fn only_a_mask_is_held_to_its_coverage() {
    let mut soft = RgbaImage::new(2, 2);
    soft.put_pixel(0, 0, image::Rgba([255, 255, 255, 0]));
    soft.put_pixel(1, 0, image::Rgba([255, 255, 255, 90]));
    soft.put_pixel(0, 1, image::Rgba([255, 255, 255, 200]));
    soft.put_pixel(1, 1, image::Rgba([255, 255, 255, 255]));
    assert_eq!(mask_coverage(&soft), None, "a soft sprite is not a mask");

    let mut opaque = RgbaImage::new(2, 2);
    for pixel in opaque.pixels_mut() {
        *pixel = image::Rgba([12, 34, 56, 255]);
    }
    assert_eq!(mask_coverage(&opaque), None, "an opaque block has no coverage to keep");

    let mut mask = RgbaImage::new(2, 2);
    mask.put_pixel(0, 0, image::Rgba([255, 255, 255, 255]));
    mask.put_pixel(1, 0, image::Rgba([255, 255, 255, 0]));
    mask.put_pixel(0, 1, image::Rgba([255, 255, 255, 0]));
    mask.put_pixel(1, 1, image::Rgba([255, 255, 255, 0]));
    assert_eq!(mask_coverage(&mask), Some(0.25));
}

/// The mean brightness of the texels a cutout keeps, level by
/// level, as a fraction of the full-size picture's own.
///
/// Measured in linear light, because that is what the shader gets:
/// the array is `Rgba8UnormSrgb` and the card undoes the transfer
/// curve on every fetch. Averaging the bytes instead would flatter
/// the answer by about a third.
fn brightness_chain(image: &RgbaImage, bleed: bool) -> Vec<f32> {
    fn linear(byte: u8) -> f32 {
        let c = byte as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    // Rec. 709, the weights the eye reads a green canopy with.
    let luminance = |p: &image::Rgba<u8>| {
        0.2126 * linear(p.0[0]) + 0.7152 * linear(p.0[1]) + 0.0722 * linear(p.0[2])
    };
    let mean = |level: &RgbaImage| {
        let kept: Vec<f32> = level
            .pixels()
            .filter(|p| p.0[3] >= CUTOUT_BYTE)
            .map(luminance)
            .collect();
        if kept.is_empty() {
            0.0
        } else {
            kept.iter().sum::<f32>() / kept.len() as f32
        }
    };

    let wanted = mask_coverage(image);
    let base = mean(image);
    let mut level = if bleed {
        bleed_into_transparency(image)
    } else {
        image.clone()
    };
    let mut size = image.width();
    let mut out = Vec::new();
    loop {
        let shown = match wanted {
            Some(share) if !out.is_empty() => held_to_coverage(&level, share),
            _ => level.clone(),
        };
        out.push(mean(&shown) / base.max(f32::EPSILON));
        if size == 1 {
            return out;
        }
        size = (size / 2).max(1);
        level = downsample(&level, size);
    }
}

/// **A canopy at forty blocks is still made of leaves, and a
/// meadow at forty blocks is still made of grass.**
///
/// Anything drawn on transparency carries `#000000` under its
/// transparent texels -- that is what a paint program leaves there.
/// Nothing ever draws those texels, and everything *averages* them:
/// the mip box filter here, and the card's own linear and
/// anisotropic filters at run time. Measured on the game's own art
/// before the fix, by the mean brightness of the texels the cutout
/// keeps:
///
/// ```text
/// plants/leaves.png       1.00 -> 1.00 -> 0.67 -> 0.51 -> 0.49
/// plants/grass_mesh.png   1.00 -> 1.00 -> 0.64 -> 0.43 -> 0.16
/// plants/wheat.png        1.00 -> 1.00 -> 0.23 -> 0.20 -> 0.12
/// ```
///
/// A player photographed a wood of near-black cubes with a few
/// bright specks in it, and then said the plants had it too. They
/// are one fault: a leaf, a tuft of grass, a flower and an ear of
/// wheat are the same alpha mask through the same `fs_cutout`.
///
/// So the test is asked of **every masked picture in the pack**
/// rather than of a list somebody has to remember to extend: a new
/// bush, a new crop or a repainted leaf is covered by it on the day
/// it is added. `mask_coverage` is what decides which pictures
/// those are, and it is the same judge the loader uses.
#[test]
fn every_cutout_picture_keeps_its_colour_all_the_way_down_the_mip_chain() {
    let assets = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/textures"));
    // What `blocks.toml` asks for, and therefore the size every
    // layer in the array is. Read from the pack rather than
    // written down here, so a pack that moves to 64 moves the test
    // with it instead of quietly testing a size nothing uses.
    let stock_resolution = std::fs::read_to_string(assets.join("blocks.toml"))
        .ok()
        .and_then(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix("resolution =")?.trim().parse::<u32>().ok())
        })
        .unwrap_or(32);
    let mut checked = 0;
    for entry in walk_pictures(assets) {
        let Ok(image) = image::open(&entry) else {
            // The pictures are in the repository; a checkout without
            // them is not a reason to fail the build.
            continue;
        };
        // At the size the loader actually puts it in the array, so
        // the chain under test is the chain the card is handed. A
        // 16x16 picture upscaled to 32 gains a level at the top,
        // and it is the levels *below* that this is about.
        let image = resize_to(image, stock_resolution);
        if mask_coverage(&image).is_none() {
            // Opaque, or soft alpha: neither is a cutout, and
            // neither is what this is about.
            continue;
        }
        checked += 1;
        let name = entry.display().to_string();
        let chain = brightness_chain(&image, true);
        for (level, share) in chain.iter().enumerate() {
            // Only while a level is still eight texels square.
            //
            // Below that a mask is a handful of texels and the
            // cutout keeps three or four of them, so "the mean
            // colour of what survives" is a statement about which
            // three -- not about colour. It is also a level nothing
            // reads until the thing is a single pixel on the
            // screen. The coverage test stops for the same reason
            // and says so in the same words.
            if stock_resolution >> level < 8 {
                continue;
            }
            // **Tight below, loose above, and the asymmetry is the
            // point.** The fault is a picture going *dark* -- the
            // black under the holes averaged into it -- and that is
            // what the floor catches. Drifting the other way is
            // arithmetic rather than a fault: the cutout keeps the
            // most opaque texels of a level, and on a thin shape
            // eight texels square those happen to be its brighter
            // ones. The chain is a box filter over a picture whose
            // leaves are not all one green, so it wanders either
            // way; what it must not do is walk off towards nothing.
            assert!(
                (0.85..=1.30).contains(share),
                "{name} level {level}: what survives the cutout is at {share:.2} of the                      colour it was painted -- the whole chain is {chain:.2?}"
            );
        }
    }
    assert!(
        checked > 5,
        "only {checked} masked pictures found -- the walk over the pack is broken, and a                  test that inspects nothing passes"
    );
}

/// Every `.png` under a directory, however deep.
///
/// The pack is sorted into `plants/`, `metal/`, `fire/` and the
/// rest, and a test that only looked in the top level would quietly
/// check nothing at all.
fn walk_pictures(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            out.extend(walk_pictures(&path));
        } else if path.extension().is_some_and(|e| e == "png") {
            out.push(path);
        }
    }
    out.sort();
    out
}

/// The bleed moves colour and never alpha.
///
/// Which is what makes it safe to put in front of everything else
/// in the loader: `mask_coverage` and `held_to_coverage` both read
/// alpha alone, and the cutout's silhouette is alpha alone, so a
/// bleed that kept its hands off alpha cannot change the shape of
/// anything on screen -- only what colour it is.
#[test]
fn bleeding_a_picture_into_its_holes_changes_no_texel_that_is_drawn() {
    let mut leaf = RgbaImage::new(4, 4);
    for (i, pixel) in leaf.pixels_mut().enumerate() {
        *pixel = if i % 3 == 0 {
            image::Rgba([0, 0, 0, 0])
        } else {
            image::Rgba([70, 140, 40, 255])
        };
    }
    let bled = bleed_into_transparency(&leaf);
    for (x, y, before) in leaf.enumerate_pixels() {
        let after = bled.get_pixel(x, y);
        assert_eq!(before.0[3], after.0[3], "the alpha at {x},{y} moved");
        if before.0[3] > 0 {
            assert_eq!(before.0[..3], after.0[..3], "a visible texel at {x},{y} moved");
        } else {
            assert_ne!(
                after.0[..3],
                [0, 0, 0],
                "the hole at {x},{y} is still black, which is what the filters average in"
            );
        }
    }

    // An opaque picture -- which is nearly every block in the game
    // -- comes back untouched, so this costs the loader nothing on
    // the layers that have no holes to fill.
    let mut stone = RgbaImage::new(2, 2);
    for pixel in stone.pixels_mut() {
        *pixel = image::Rgba([90, 90, 96, 255]);
    }
    assert_eq!(bleed_into_transparency(&stone), stone);
}

/// The stretch touches alpha and nothing else.
///
/// It would be an easy thing to write as a multiply over the whole
/// pixel, and the result would be a canopy that gets brighter with
/// distance -- which is the sort of fault that gets blamed on the
/// lighting.
#[test]
fn holding_the_coverage_leaves_the_colour_alone() {
    let mut level = RgbaImage::new(4, 4);
    for (i, pixel) in level.pixels_mut().enumerate() {
        *pixel = image::Rgba([200, 100, 50, (i * 16) as u8]);
    }
    let held = held_to_coverage(&level, 0.5);
    for (before, after) in level.pixels().zip(held.pixels()) {
        assert_eq!(before.0[..3], after.0[..3], "the colour moved");
    }
    let kept = held.pixels().filter(|p| p.0[3] >= CUTOUT_BYTE).count();
    assert_eq!(kept, 8, "half of sixteen texels should survive the cutoff");
}

#[test]
fn an_explicit_assets_dir_wins() {
    assert_eq!(
        resolve_assets_dir("/tmp/custom-assets"),
        PathBuf::from("/tmp/custom-assets")
    );
}

/// A tool: the whole mip chain of one plant picture, level by
/// level, exactly as `TextureManager::load` builds it -- coverage,
/// the mean colour of what survives the cutout, and the alphas that
/// are left at each size.
///
/// **What it is for.** When a player says a plant looks wrong at a
/// distance, the first suspects are always in here: a mip that
/// darkens, a coverage that fills in or goes bald, survivors
/// sitting on the knife of `ALPHA_CUTOFF`. Printing the whole chain
/// takes a second and rules all three in or out before anyone
/// touches the sampler. It is how the tall-grass complaint was
/// pinned on the picture rather than on the filtering: grass came
/// back `1.00 -> 1.00 -> 0.99 -> 1.01`, which is a chain with
/// nothing wrong with it.
///
/// ```text
/// cargo test -p primitive_client --lib what_a_plant_looks_like_down_its_mip_chain \
///     -- --ignored --nocapture
/// ```
#[test]
#[ignore = "a tool: prints numbers"]
fn what_a_plant_looks_like_down_its_mip_chain() {
    fn linear(byte: u8) -> f32 {
        let c = byte as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    }
    let lum = |p: &image::Rgba<u8>| {
        0.2126 * linear(p.0[0]) + 0.7152 * linear(p.0[1]) + 0.0722 * linear(p.0[2])
    };
    let assets = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/textures"));
    for name in [
        "plants/grass_mesh.png",
        "plants/leaves.png",
        "plants/flower.png",
        "plants/wheat.png",
    ] {
        let Ok(image) = image::open(assets.join(name)) else { continue };
        let image = resize_to(image, 32);
        let Some(wanted) = mask_coverage(&image) else {
            println!("{name}: not a mask");
            continue;
        };
        println!("== {name} coverage {wanted:.3}");
        let base: Vec<f32> =
            image.pixels().filter(|p| p.0[3] >= CUTOUT_BYTE).map(&lum).collect();
        let base_mean = base.iter().sum::<f32>() / base.len() as f32;
        let mut level = bleed_into_transparency(&image);
        let mut size = image.width();
        let mut first = true;
        loop {
            let shown = if first { level.clone() } else { held_to_coverage(&level, wanted) };
            first = false;
            let kept: Vec<&image::Rgba<u8>> =
                shown.pixels().filter(|p| p.0[3] >= CUTOUT_BYTE).collect();
            let mean = kept.iter().map(|p| lum(p)).sum::<f32>() / kept.len().max(1) as f32;
            let mut greens: Vec<u8> = kept.iter().map(|p| p.0[1]).collect();
            greens.sort_unstable();
            println!(
                "  {size:>3}: kept {:>4}/{:<4} cover {:.3} lum {:.2}x greens {:?}..{:?} \
                 alphas {:?}",
                kept.len(),
                shown.pixels().len(),
                kept.len() as f32 / shown.pixels().len() as f32,
                mean / base_mean,
                greens.first(),
                greens.last(),
                {
                    let mut a: Vec<u8> = shown.pixels().map(|p| p.0[3]).collect();
                    a.sort_unstable();
                    a.dedup();
                    a
                }
            );
            if size == 1 { break; }
            size = (size / 2).max(1);
            level = downsample(&level, size);
        }
    }
}

/// The mean brightness of a picture's drawn texels, in linear
/// light, and how red it is against how green.
///
/// Linear because that is what the shader gets: the array is
/// `Rgba8UnormSrgb` and the card undoes the transfer curve on every
/// fetch, so averaging the bytes would flatter a dark picture by
/// about a third. Rec. 709, the weights the eye reads a green field
/// with.
fn drawn_colour(image: &RgbaImage) -> (f32, f32, f32) {
    fn linear(byte: u8) -> f32 {
        let c = byte as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    let drawn: Vec<&image::Rgba<u8>> =
        image.pixels().filter(|p| p.0[3] >= CUTOUT_BYTE).collect();
    if drawn.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let luminance = |p: &image::Rgba<u8>| {
        0.2126 * linear(p.0[0]) + 0.7152 * linear(p.0[1]) + 0.0722 * linear(p.0[2])
    };
    let mean = drawn.iter().map(|p| luminance(p)).sum::<f32>() / drawn.len() as f32;
    let brightest = drawn.iter().map(|p| luminance(p)).fold(0.0f32, f32::max);
    let red = drawn.iter().map(|p| f32::from(p.0[0])).sum::<f32>();
    let green = drawn.iter().map(|p| f32::from(p.0[1])).sum::<f32>();
    (mean, brightest, red / green.max(1.0))
}

/// **A blade of grass is made of the turf it grows out of.**
///
/// The bug, and it was one picture. `plants/grass_mesh.png` was
/// painted in a green nothing else in the world wears -- `#00b100`
/// on four texels in ten, against the grass block's own `#238b0b` --
/// which put its mean linear luminance at **1.51x** the turf's and
/// its red at 0.08 of its green where the turf sits at 0.28.
///
/// What that looked like, measured on the frame a player
/// photographed by re-rendering the same seat with the tufts
/// suppressed and diffing the two: the pixels a tuft covered came
/// out **2.06x brighter than the ground under them**, and along the
/// far shoreline 5.4x. Two complaints, one cause. Up close a blade
/// one texel wide, its bright core against its own dark edge -- a
/// step of 3.3x between neighbouring texels, each of them six
/// screen pixels under magnification -- reads as a dark outline
/// drawn round every stem. Far off the tufts overlap at a grazing
/// angle until they cover the ground completely, and a surface
/// twice as bright as the field beside it is a band along the tree
/// line.
///
/// **And it got worse with distance rather than better**, which is
/// what made it look like a filtering fault and is not one. A
/// cutout does not fade: `held_to_coverage` exists precisely so a
/// distant meadow does not go bald, so a tuft a hundred blocks away
/// still paints a fifth of its quad at the full strength of its
/// brightest texels while everything around it averages down. The
/// mip chain was checked and is innocent -- grass runs
/// `1.00 -> 1.00 -> 0.99 -> 1.01` down it. Nothing in the sampler
/// can rescue a colour that is already wrong at the top of the
/// chain.
///
/// So the property is about the **two pictures together**: repaint
/// either and the test moves with it. The bounds are wide on
/// purpose -- this guards against a palette borrowed from another
/// game, it does not dictate art.
#[test]
fn a_tuft_of_tall_grass_is_the_same_green_as_the_turf_it_grows_out_of() {
    let assets = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/textures"));
    let (Ok(tuft), Ok(turf)) = (
        image::open(assets.join("plants/grass_mesh.png")),
        image::open(assets.join("terrain/grass_top.png")),
    ) else {
        // The pictures are in the repository; a checkout without
        // them is not a reason to fail the build.
        return;
    };
    let (tuft_mean, tuft_max, tuft_warmth) = drawn_colour(&tuft.to_rgba8());
    let (turf_mean, turf_max, turf_warmth) = drawn_colour(&turf.to_rgba8());

    let ratio = tuft_mean / turf_mean;
    assert!(
        (0.75..=1.25).contains(&ratio),
        "a tuft averages {tuft_mean:.4} against the turf's {turf_mean:.4}, which is \
         {ratio:.2}x -- it will read as a band wherever the tufts hide the ground"
    );
    // No blade brighter than the brightest thing the field itself
    // has in it. This is the half that bit at distance: the cutout
    // keeps a level's *most opaque* texels, which on a thin shape
    // are its brightest ones, so the top of the picture is what a
    // far meadow is made of.
    assert!(
        tuft_max <= turf_max + 1e-4,
        "the brightest blade is at {tuft_max:.4} against the turf's brightest {turf_max:.4}"
    );
    // ...and the same hue. A ratio rather than an absolute, so a
    // pack that repaints both keeps passing.
    let warmth = tuft_warmth / turf_warmth;
    assert!(
        (0.6..=1.6).contains(&warmth),
        "a blade's red is {tuft_warmth:.3} of its green against the turf's \
         {turf_warmth:.3} -- the tuft is a hue the ground it stands in never wears"
    );
}

/// **The cut of the turf wears a short fringe of its own grass, and none
/// further down.** "Все называют её клоном Minecraft", and the first sign
/// named was the block of grass -- a green top over an earth side with a
/// green fringe dripping half way down it. So the side became a bare cut:
/// dead thatch along the top row, then a band of humus, which from a
/// player's eye was a near-black stripe under every brow, and the owner
/// asked for the grass back in a small measure: "измени эту текстуру и
/// добавь немного бахромы из травы соответствующего цвета". The rule now:
/// the top row is the mat's living edge, blades may hang over the two rows
/// under it and in fewer than two thirds of their texels, and from the
/// fourth row down nothing is green -- the drip stays gone
/// (`tools/textures/draw_turf_edge.py`; the shader thins the blades again
/// per column of the world, `cut_fringe`).
///
/// Read the way the shader reads it: a texel is tinted by the climate in
/// proportion to how much greener it is than its red and blue (`greenness`
/// in shader.wgsl), so a texel with greenness is one that turns into grass
/// on screen. The dry turf's fringe is straw and has none: it is held by
/// its brightness instead.
#[test]
fn the_cut_of_the_turf_wears_a_short_fringe_of_its_grass_and_none_further_down() {
    let assets = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/textures"));
    for (name, green) in [("terrain/grass_side.png", true), ("terrain/dry_turf_side.png", false)] {
        let Ok(picture) = image::open(assets.join(name)) else {
            return;
        };
        let picture = picture.to_rgba8();
        let mut hanging = 0;
        for (x, y, texel) in picture.enumerate_pixels() {
            let [r, g, b, _] = texel.0.map(|c| f32::from(c) / 255.0);
            let greenness = ((g - r.max(b)) * 4.0).clamp(0.0, 1.0);
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            // A blade: green on the meadow, straw-bright on the dry turf.
            let blade = if green { greenness > 0.3 } else { luma > 0.5 };
            match y {
                0 => assert!(blade, "{name}: the mat's edge at ({x}, 0) is not its grass ({greenness:.2} green, {luma:.2} bright)"),
                1 | 2 => hanging += u32::from(blade),
                _ => assert!(
                    greenness < 0.05 && (green || luma < 0.5),
                    "{name}: ({x}, {y}) is grass ({greenness:.2} green, {luma:.2} bright) -- the fringe drips down the side of the cut"
                ),
            }
        }
        let room = picture.width() * 2;
        assert!(hanging > 0, "{name}: no blade hangs over the brow at all");
        assert!(hanging * 3 < room * 2, "{name}: {hanging} of {room} texels under the brow are blades -- a band of grass, not a fringe");
    }
}

/// **No riser of a hillside ends on the thatch.** "Чёрная линия вдоль края
/// блока травы", on a meadow of quarter steps at noon: a dashed black line
/// along the foot of every half step, which looked like a slot in the mesh
/// with the void showing through. It was not a slot -- recoloured magenta in
/// a copy of the picture, every dash of it turned magenta -- it was the
/// picture. A riser wears the top rows of its edge picture, as many as it is
/// tall (a quarter step rows 0..3, a half 0..7, three quarters 0..11), and
/// `tools/textures/draw_turf_edge.py` ended most blades at rows 6 to 9 and laid the
/// thatch under them in the darkest colours the soil has -- `(37, 31, 26)`,
/// nearly black -- on purpose, as "the contact shadow a step casts at its own
/// foot". The renderer already darkens that foot (occlusion, and the sun's
/// shadow), so a shadow painted under it as well came out as black as the
/// void beside the bright tread below.
///
/// So the last row of every riser a hillside makes must be lighter than the
/// thatch: blades on a quarter and a half step, soil on three quarters. The
/// thatch stays, a little way up the face of the tall ones.
#[test]
fn no_riser_of_a_hillside_ends_on_the_thatch() {
    let assets = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/textures"));
    // The thatch's colours are the soil's two darkest, at a luma of 0.125 and
    // 0.145; the soil's body starts at 0.151 and a blade's darkest is above 0.2.
    const THATCH: f32 = 0.148;
    for name in ["terrain/grass_edge.png", "terrain/dry_turf_edge.png"] {
        let Ok(picture) = image::open(assets.join(name)) else {
            return;
        };
        let picture = picture.to_rgba8();
        let rows = picture.height();
        // A quarter, a half and three quarters of a block: the risers of a
        // ramp of lips (`ground::turf_riser`).
        for quarters in 1..=3u32 {
            let foot = rows * quarters / 4 - 1;
            for x in 0..picture.width() {
                let [r, g, b, _] = picture.get_pixel(x, foot).0.map(|c| f32::from(c) / 255.0);
                let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                assert!(
                    luma > THATCH,
                    "{name}: a riser {quarters}/4 of a block tall ends on ({x}, {foot}), {luma:.3} bright -- \
                     the thatch at the foot of a step, which reads as a black slot to the void"
                );
            }
        }
    }
}

/// **The biome tint is a multiplier, and 1.55 times nothing is
/// nothing.**
///
/// `foliage_tint` in the shader spreads plant life across the
/// climate square mostly in the *red* channel -- 0.45 in a swamp
/// against 1.55 in dry steppe -- because that is what turns a green
/// field straw-coloured without a second texture. A picture painted
/// with red at zero is outside that arrangement entirely: it is the
/// same green in every biome in the world while the ground under it
/// changes, and no amount of tinting can pull it back into key.
/// That is how `grass_mesh.png` came to be `#00b100` in a meadow
/// whose turf is `#238b0b`, and it is the second half of why the
/// tufts read as something drawn on top of the world rather than
/// part of it.
///
/// Asked of every picture any foliage block wears, found through
/// `is_foliage` and `blocks.toml` rather than from a list somebody
/// has to remember to extend -- so a new bush is covered on the day
/// it is added.
#[test]
fn every_foliage_picture_leaves_the_biome_tint_something_to_multiply() {
    let assets = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/textures"));
    let Ok(text) = std::fs::read_to_string(assets.join("blocks.toml")) else {
        return;
    };
    let config: BlocksToml = toml::from_str(&text).expect("the shipped blocks.toml parses");
    let mut checked = 0;
    for &(id, name) in ALL_BLOCK_IDS {
        if !primitive_shared::types::is_foliage(id) {
            continue;
        }
        let Some(spec) = config.textures.get(name) else {
            continue;
        };
        for face in 0..FACES {
            let Some(file) = spec.for_face(face) else {
                continue;
            };
            let Ok(image) = image::open(assets.join(file)) else {
                continue;
            };
            let (_, _, warmth) = drawn_colour(&image.to_rgba8());
            checked += 1;
            // A sixth. Every picture in the pack sits between 0.27
            // and 1.19; the one that broke the meadow was at 0.079.
            assert!(
                warmth >= 1.0 / 6.0,
                "{file} (worn by {name}) has red at {warmth:.3} of its green -- the \
                 biome tint cannot move it, so it is one colour in every climate"
            );
        }
    }
    assert!(checked > 0, "no foliage picture was looked at; the walk found nothing");
}

/// A chest put down from each of the four sides shows its front -- the
/// picture `blocks.toml` gives its north face -- on the side that looks
/// back at whoever put it there, and on no other.
///
/// **The picture half of the facing, which is the half that was
/// wrong.** The id was right all along (`types` holds that the step
/// points back at the placer); the ring in `faced_face` turned the
/// pictures the other way, so east and west swapped sides and a kiln
/// built by a player looking along x had its mouth on the far side.
#[test]
fn a_chest_placed_from_each_side_shows_its_front_to_whoever_placed_it() {
    use primitive_shared::types::{placed, BLOCK_CHEST};
    let layers = FaceLayers::numbered_for_test();
    let front = layers.layer_for_face(BLOCK_CHEST, FACE_NORTH);
    let sides = [(FACE_EAST, 1.0f32, 0.0f32), (FACE_WEST, -1.0, 0.0), (FACE_SOUTH, 0.0, 1.0), (FACE_NORTH, 0.0, -1.0)];
    for turn in 0..4 {
        let yaw = turn as f32 * std::f32::consts::FRAC_PI_2;
        let (fx, fz) = (yaw.cos(), yaw.sin());
        let chest = placed(BLOCK_CHEST, yaw, (0, 1, 0));
        // The side whose outward normal points back along the look.
        let toward_eye = sides
            .iter()
            .min_by(|a, b| (a.1 * fx + a.2 * fz).total_cmp(&(b.1 * fx + b.2 * fz)))
            .map(|side| side.0)
            .unwrap();
        for &(face, _, _) in &sides {
            let shows = layers.layer_for_face(chest, face);
            if face == toward_eye {
                assert_eq!(shows, front, "looking along {yaw}, the front is not on the side facing the eye");
            } else {
                assert_ne!(shows, front, "looking along {yaw}, face {face} shows the front as well");
            }
        }
    }
}

/// **Which blocks turn is read off what they look like, both ways.**
///
/// The player's rule: a block may be put down facing different ways
/// only if it is not the same from every side. Two things say whether
/// it is, and neither is a list: the pictures in `blocks.toml`, and the
/// mesher's own output for the models. So for every block a player can
/// put down, or that carries a direction anyway:
///
/// * a **front** is shown when a quarter turn about the vertical
///   changes the drawing -- the side pictures differ, or the model is
///   not the same turned -- and the row's `faces` must say exactly
///   that. A model drawn differently in different *cells* (a tuft, a
///   carcass) is turned by the world rather than by a placer, and must
///   not turn as well.
/// * a **length** is shown by a cube whose two ends are one picture and
///   whose sides are another, standing on its own feet (a cactus grows
///   up out of the sand and is not laid down), and the row's
///   `orientable` must say so -- or be there because breaking the block
///   depends on its axis (`felled`), which is the stripped trunk.
///
/// A new block with a mouth drawn on one side and no `faces`, or a
/// stone given a facing it cannot show, fails here by name.
#[test]
fn every_rocks_rubble_is_its_own_picture_and_not_another_rocks() {
    // "сделай для каждого вида камня, песка и булыжника свою текстуру".
    // Fifteen rocks and four forms (`ground::ROCKS`); a `blocks.toml`
    // entry that names a file another entry names costs no layer and
    // shows no difference, which is exactly what this forbids -- a
    // granite gravel that is the common gravel is a hillside that does
    // not say it is granite. The pebbles are not here because they are
    // not files: `pebble_art` makes each from that rock's own cobble, so
    // distinct cobbles are distinct pebbles by construction.
    //
    // Sandstone's sand is the exception the table itself states: it *is*
    // sand, and `ROCKS` gives it `BLOCK_SAND`, so there is one picture
    // under one name rather than two that do not stack.
    let config: BlocksToml = toml::from_str(crate::embedded::BLOCKS_TOML).expect("the shipped blocks.toml parses");
    let name_of = |id: primitive_shared::types::BlockId| {
        ALL_BLOCK_IDS.iter().find(|&&(other, _)| other == id).map(|&(_, name)| name).expect("every rock is named")
    };
    let mut seen: std::collections::HashMap<&str, String> = std::collections::HashMap::new();
    let mut shared = Vec::new();
    for rock in primitive_shared::ground::ROCKS {
        for (form, id) in [
            ("stone", rock.stone),
            ("cobble", rock.cobble),
            ("gravel", rock.gravel),
            ("sand", rock.sand),
        ] {
            let name = name_of(id);
            let Some(file) = config.textures.get(name).and_then(|spec| spec.for_face(FACE_TOP)) else {
                shared.push(format!("{name} ({form}) names no picture at all"));
                continue;
            };
            let who = format!("{name} ({form})");
            if let Some(first) = seen.insert(file, who.clone()) {
                shared.push(format!("{who} wears {file}, which is already {first}'s"));
            }
        }
    }
    // The one picture two rows are allowed to share, for the reason above.
    shared.retain(|line| !line.contains("sandstone_sand") && !line.starts_with("sand ("));
    assert!(shared.is_empty(), "rocks sharing a picture: {shared:#?}");
}

#[test]
fn a_block_turns_when_it_is_placed_exactly_when_turning_it_would_show() {
    use crate::engine::mesh::{drawn_as_model, what_a_quarter_turn_does, QuarterTurn};
    let config: BlocksToml = toml::from_str(crate::embedded::BLOCKS_TOML).expect("the shipped blocks.toml parses");
    let mut wrong = Vec::new();
    for &(id, name) in ALL_BLOCK_IDS {
        let def = primitive_shared::blocks::definition(id);
        if !def.placeable && !def.faces && !def.orientable {
            continue;
        }
        let picture = |face: usize| config.textures.get(name).and_then(|spec| spec.for_face(face));
        let model = drawn_as_model(id);
        let sides = [FACE_NORTH, FACE_EAST, FACE_SOUTH, FACE_WEST].map(picture);
        let (top, bottom) = (picture(FACE_TOP), picture(FACE_BOTTOM));
        let turn = what_a_quarter_turn_does(id);

        // **A spit keeps its axle east to west**, though a quarter turn of it
        // shows: every bit its id has to spare is spent -- the roast's piece
        // and the side down (`spit::loaded`) -- and a facing would need two
        // more. A concession, written down where the rule is, and the
        // owner's to undo if the axle's way matters more than the roast.
        if primitive_shared::spit::is_spit(id) {
            continue;
        }
        let shows_a_front = turn == QuarterTurn::Changed
            || (!model && sides.iter().any(|side| *side != sides[0]));
        let wants_front = shows_a_front && turn != QuarterTurn::ChosenByTheCell;
        if def.faces != wants_front {
            wrong.push(format!(
                "{name}: `faces: {}`, but a quarter turn of it {} ({turn:?})",
                def.faces,
                if shows_a_front { "shows" } else { "shows nothing" }
            ));
        }

        let shows_a_length = !model
            && !def.propped
            && top == bottom
            && sides.iter().all(|side| *side == sides[0])
            && top != sides[0];
        if shows_a_length && !def.orientable {
            wrong.push(format!("{name}: its ends and its sides differ, and it cannot be laid down"));
        }
        if def.orientable && !shows_a_length && def.felled.is_none() {
            wrong.push(format!("{name}: `orientable`, and laying it down shows nothing and changes nothing"));
        }
    }
    assert!(wrong.is_empty(), "blocks whose direction disagrees with their look:\n{}", wrong.join("\n"));
}


/// **A hare with its skin off wears the skinned picture**, at every cut after
/// the skin and at any age in the pack; a whole one wears its fur, and the
/// three entries are where the index says.
#[test]
fn a_carried_hare_wears_its_fur_until_the_skin_is_off() {
    use primitive_shared::animals::{carcass_at_stage, Species};
    assert_eq!(EXTRA_TEXTURES[EXTRA_SKINNED], "food/carcass_hare_skinned.png");
    assert_eq!(EXTRA_TEXTURES[EXTRA_SKINNED + 1], "food/carcass_fowl_plucked.png");
    assert_eq!(EXTRA_TEXTURES[EXTRA_SKINNED + 2], "food/carcass_fox_skinned.png");
    assert_eq!(EXTRA_TEXTURES[EXTRA_SEALED], "pottery/jug_sealed_wax.png", "the skinned run moved the sealed jugs");
    for (species, index) in [(Species::Hare, 0), (Species::Fowl, 1), (Species::Fox, 2)] {
        assert_eq!(skinned_icon(carcass_at_stage(species, 0)), None, "a whole {species:?} wears a skinned picture");
        for stage in 1..species.butchering().len() {
            let body = primitive_shared::carcass::with_carried_age(carcass_at_stage(species, stage), 3);
            assert_eq!(skinned_icon(body), Some(EXTRA_SKINNED + index), "a {species:?} cut {stage} times wears the wrong picture");
        }
    }
    assert_eq!(skinned_icon(carcass_at_stage(Species::Deer, 2)), None, "a deer is never in a pack");
}

/// **A lump of rubble wears its own rock's icon in the pack**, picked by
/// the rock in its full id: the run in `EXTRA_TEXTURES` is in
/// `ground::ROCKS` order, each entry names the rock it is for, and the
/// common stone's is the row's own picture. A run one out of step is a
/// granite lump in the pack drawn as limestone -- a build that compiles and a
/// stack that lies.
#[test]
fn every_rocks_lump_wears_the_icon_named_for_its_rock() {
    use primitive_shared::ground::ROCKS;
    for (r, rock) in ROCKS.iter().enumerate() {
        let lump = primitive_shared::build::handful_of(rock.cobble).expect("cobble comes in handfuls");
        let Some(index) = lump_icon(lump) else {
            assert_eq!(r, 0, "rock {r}'s lump has no icon of its own");
            continue;
        };
        let name = format!("rocks/{}_lump.png", primitive_shared::types::block_name(rock.stone));
        assert_eq!(EXTRA_TEXTURES[index], name, "rock {r}'s lump wears another rock's icon");
    }
    assert_eq!(lump_icon(primitive_shared::types::BLOCK_PEBBLE), None, "a pebble is not a lump");
}
#[test]
fn a_burning_hearth_flickers_without_changing_size_between_frames() {
    let mut heights = Vec::new();
    let mut areas = Vec::new();
    for frame in 0..FLAME_FRAMES {
        let path = format!("effects/flame.{frame}.png");
        let image = image::load_from_memory(crate::embedded::texture(&path).unwrap()).unwrap().to_rgba8();
        let mut visible = image.enumerate_pixels().filter(|(_, _, p)| p[3] >= 128);
        let (_, tip, _) = visible.next().expect("a visible flame");
        heights.push(image.height() - tip);
        areas.push(1 + visible.count());
    }
    // The tongue may move a texel; growth of the whole silhouette
    // belongs to the stage chosen from the hearth's fuel and heat.
    assert!(heights.iter().max().unwrap() - heights.iter().min().unwrap() <= 1);
    assert!(areas.iter().max().unwrap() * 10 <= areas.iter().min().unwrap() * 11);
}

use super::*;
use crate::engine::camera::Camera;

/// The number written in a line `const NAME ...` of a shader, as the text
/// after the `=` up to the `;`.
fn constant<'a>(source: &'a str, line_start: &str) -> &'a str {
    let line = source
        .lines()
        .find(|line| line.trim_start().starts_with(line_start))
        .unwrap_or_else(|| panic!("no line starting {line_start:?}"));
    line.split('=').nth(1).expect("a value").trim().trim_end_matches(';').trim()
}

#[test]
fn the_sky_picture_is_the_size_the_sky_shader_draws_it_at() {
    // `fs_sky_dome` turns a pixel into a direction by the size it was told,
    // and a picture of another size would be the sky squeezed round the
    // compass -- a cloud mirrored a quarter turn from where it is.
    let wanted = format!("vec2<f32>({:.1}, {:.1})", DOME_SIZE.0 as f32, DOME_SIZE.1 as f32);
    assert_eq!(constant(crate::engine::sky::wgsl(), "const DOME_SIZE"), wanted);
}

#[test]
fn the_copy_writes_the_sky_further_off_than_the_ray_takes_for_the_sky() {
    let copied: f32 = constant(bad_engine_render::reflection::REFLECTION_WGSL, "const SKY_DISTANCE").parse().unwrap();
    let taken: f32 = constant(include_str!("shader.wgsl"), "const SCREEN_SKY").parse().unwrap();
    assert_eq!(copied, SKY_DISTANCE, "reflection.wgsl and reflection.rs disagree about the sky's distance");
    assert!(taken < copied, "the ray would never know a pixel of sky for one");
    // ...and nothing on the screen is that far: the far plane is nearer.
    assert!(taken > 1000.0, "a far hill would be taken for open sky");
}

fn camera_looking_at_water() -> (Mat4, Mat4, Vec3) {
    let eye = Vec3::new(3.0, 12.0, -2.0);
    let view = Mat4::look_to_rh(eye, Vec3::new(0.3, -0.25, -1.0).normalize(), Vec3::Y);
    let projection = Mat4::perspective_rh(70f32.to_radians(), 16.0 / 9.0, 0.05, 1000.0);
    (view, projection, eye)
}

#[test]
fn the_mirror_keeps_what_stands_over_the_water_and_clips_what_is_under_it() {
    let (view, _, eye) = camera_looking_at_water();
    let plane = 10.0;
    let (mirror, _) = mirror_view_proj(view, 70f32.to_radians(), 16.0 / 9.0, 0.05, 1000.0, eye, plane);
    let depth = |point: Vec3| {
        let clip = mirror * point.extend(1.0);
        clip.z / clip.w
    };
    // A tree across the water and the bed under it, both in front of the
    // eye: the tree must survive the clip, the bed must not.
    for ahead in [8.0, 30.0, 120.0] {
        let over = Vec3::new(3.0 + ahead * 0.3, plane + 4.0, -2.0 - ahead);
        let under = Vec3::new(3.0 + ahead * 0.3, plane - 1.0, -2.0 - ahead);
        let kept = depth(over);
        assert!((0.0..=1.0).contains(&kept), "a tree {ahead} blocks off was clipped from the mirror (depth {kept})");
        assert!(depth(under) < 0.0, "the bed {ahead} blocks off stood in front of the mirror (depth {})", depth(under));
    }
}

#[test]
fn the_mirror_shows_a_point_where_the_eye_sees_its_reflection_turned_left_for_right() {
    // What `fs_water` reads back: the mirror's picture at the lid's own
    // pixel, turned. So a point over the water must land in the mirror at
    // the place the eye sees its image under the water, x flipped.
    let (view, projection, eye) = camera_looking_at_water();
    let plane = 10.0;
    let (mirror, under) = mirror_view_proj(view, 70f32.to_radians(), 16.0 / 9.0, 0.05, 1000.0, eye, plane);
    assert_eq!(under, Vec3::new(eye.x, 2.0 * plane - eye.y, eye.z));
    let main = projection * view;
    for point in [Vec3::new(6.0, 14.0, -40.0), Vec3::new(-4.0, 10.5, -20.0), Vec3::new(9.0, 25.0, -90.0)] {
        let image = Vec3::new(point.x, 2.0 * plane - point.y, point.z);
        let seen = main * image.extend(1.0);
        let mirrored = mirror * point.extend(1.0);
        let (sx, sy) = (seen.x / seen.w, seen.y / seen.w);
        let (mx, my) = (mirrored.x / mirrored.w, mirrored.y / mirrored.w);
        assert!((mx + sx).abs() < 1e-4 && (my - sy).abs() < 1e-4, "{point}: eye sees ({sx}, {sy}), mirror drew ({mx}, {my})");
    }
}

/// A world of stone with a pond cut into it: the pond's water from `x0..x1`
/// and `z0..z1`, its lid in cell `top`.
fn pond(x0: i32, x1: i32, z0: i32, z1: i32, top: i32) -> impl Fn(i32, i32, i32) -> Option<primitive_shared::types::BlockId> {
    use primitive_shared::types::{BLOCK_AIR, BLOCK_STONE, BLOCK_WATER};
    move |x, y, z| {
        let in_pond = (x0..x1).contains(&x) && (z0..z1).contains(&z);
        Some(if y > top {
            BLOCK_AIR
        } else if in_pond && y > top - 3 {
            BLOCK_WATER
        } else if y <= top {
            if in_pond || y < top { BLOCK_STONE } else { BLOCK_AIR }
        } else {
            BLOCK_AIR
        })
    }
}

#[test]
fn the_mirror_is_laid_at_the_lid_of_the_water_the_player_looks_at() {
    let world = pond(0, 20, 0, 20, 40);
    let lid = 40.0 + f64::from(primitive_shared::fluid::surface_height(primitive_shared::types::BLOCK_WATER));
    // On the bank, looking out over it.
    let found = plane_for(&world, DVec3::new(-3.0, 42.6, 10.0), Vec3::new(1.0, -0.2, 0.0));
    assert_eq!(found, Some(lid));
    // Looking up at the sky from the same bank: the pond is still the
    // water round the eye.
    let found = plane_for(&world, DVec3::new(-3.0, 42.6, 10.0), Vec3::new(0.0, 1.0, 0.0));
    assert_eq!(found, Some(lid));
    // Nowhere near any water: nothing to mirror.
    let dry = pond(0, 0, 0, 0, 40);
    assert_eq!(plane_for(&dry, DVec3::new(-3.0, 42.6, 10.0), Vec3::new(1.0, -0.2, 0.0)), None);
}

/// **Every step compiles, whole and split, at every lighting step**: the
/// steps are a constant rewritten into the text (`opt::specialise`), so a
/// step nobody's settings chose is a shader nothing else would compile.
#[test]
fn every_reflection_step_compiles_whole_and_split() {
    use crate::engine::lighting::Quality;
    use naga::valid::{Capabilities, ValidationFlags, Validator};
    let stock = "const WATER_REFLECT: u32 = 2u;";
    for quality in [Quality::Simple, Quality::High] {
        let source = quality.specialise(include_str!("shader.wgsl"));
        assert_eq!(source.matches(stock).count(), 1, "the step's line, once");
        for step in Reflections::ALL {
            let text = source.replacen(stock, &format!("const WATER_REFLECT: u32 = {}u;", step.level()), 1);
            for arrays in [1u32, 3] {
                let split = crate::engine::texture::AtlasSplit { per_array: crate::engine::texture::MIN_PER_ARRAY, arrays };
                let text = split.specialise(std::borrow::Cow::Borrowed(text.as_str()));
                let module = naga::front::wgsl::parse_str(&text)
                    .unwrap_or_else(|e| panic!("{step:?} at {quality:?} in {arrays} array(s):\n{}", e.emit_to_string(&text)));
                Validator::new(ValidationFlags::all(), Capabilities::all())
                    .validate(&module)
                    .unwrap_or_else(|e| panic!("{step:?} at {quality:?} in {arrays} array(s): {e:?}"));
            }
        }
    }
    for samples in [1, 4] {
        let text = copy_source(samples);
        let module = naga::front::wgsl::parse_str(&text).unwrap_or_else(|e| panic!("the copy at {samples}:\n{}", e.emit_to_string(&text)));
        Validator::new(ValidationFlags::all(), Capabilities::all())
            .validate(&module)
            .unwrap_or_else(|e| panic!("the copy at {samples} sample(s): {e:?}"));
    }
}

/// **The Screen and Full steps' pipelines are built over the atlas as the
/// split lays it out**, on a real device: the water, the mirror's two and
/// the copy, against a layout of three GLES-sized arrays and a shader
/// rewritten for three. Built over the two-entry layout a desktop uses, the
/// water pipeline is a validation error -- which is how a pipeline that
/// works on a desktop and draws the wrong picture on a phone is caught here
/// rather than there.
#[test]
fn the_screen_and_full_pipelines_are_built_through_the_atlas_split() {
    let Some((device, _)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let split = crate::engine::texture::AtlasSplit { per_array: crate::engine::texture::MIN_PER_ARRAY, arrays: 3 };
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("split test globals"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        }],
    });
    let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("split test atlas"),
        entries: &split.layout_entries(),
    });
    let chunk_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("split test terrain"),
        bind_group_layouts: &[&globals_layout, &texture_layout],
        push_constant_ranges: &[],
    });
    let reflection_layout = layout(device);
    let water_layout = water_pipeline_layout(device, &globals_layout, &texture_layout, &reflection_layout);
    for step in [Reflections::Screen, Reflections::Full] {
        let source = include_str!("shader.wgsl")
            .replacen("const WATER_REFLECT: u32 = 2u;", &format!("const WATER_REFLECT: u32 = {}u;", step.level()), 1);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("split test terrain shader"),
            source: wgpu::ShaderSource::Wgsl(split.specialise(std::borrow::Cow::Borrowed(source.as_str()))),
        });
        for samples in [1, 4] {
            let multisample = wgpu::MultisampleState { count: samples, ..Default::default() };
            let _water = water_pipeline(device, &module, &water_layout, format, multisample);
            let depth = picture_at(device, samples);
            let targets = Targets::new(
                device,
                TargetsFor {
                    level: step,
                    format,
                    size: (64, 36),
                    samples,
                    depth: Some(&depth),
                    globals_layout: &globals_layout,
                    layout: &reflection_layout,
                    depth_format: crate::engine::opt::depth_format(),
                    mirror: crate::engine::opt::mirror_resolution(),
                },
            );
            assert!(targets.breaks_the_pass(), "{step:?} reads the screen");
            assert_eq!(targets.has_mirror(), step == Reflections::Full);
        }
        if step.draws_the_mirror() {
            let _mirror = mirror_pipelines(device, &module, &chunk_layout, format);
        }
    }
}

/// A depth buffer the screen's copy may read, at `samples`.
fn picture_at(device: &wgpu::Device, samples: u32) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("split test depth"),
            size: wgpu::Extent3d { width: 64, height: 36, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format: crate::engine::opt::depth_format(),
            usage: depth_usage(Reflections::Screen),
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() })
}

/// What the water under the horizon measured before the fix: see below.
const APART_BEFORE: f32 = 54.1;
const ACROSS_BEFORE: f32 = 5.6;

/// **Water looked along from just over it is not one flat sheet of the sky's
/// colour, at any step** -- "вода под определённым углом становится цвета
/// неба", rendered.
///
/// The eye a third of a block over a pond, looking along it past a canopy,
/// through the real passes and at each step's own shader. Two numbers:
///
/// * at the Off step, how far the water just under the horizon is from the
///   sky just over it (`apart`): its one colour may be one colour along a
///   row, as long as it is not the sky's;
/// * at every step above it, how much a row of the water varies across the
///   frame (`across`): clouds and the world mirrored, which a sheet of one
///   colour does not have. (`apart` says nothing there -- a lake that
///   mirrors white clouds under white clouds is right to match them.)
///
/// Before the fix (the shader read out of git and drawn through
/// `GRAZING_SHADER`, which prints and asserts nothing) the two came out at
/// `APART_BEFORE` and `ACROSS_BEFORE`, and after it at 81 for Off and 10.7,
/// 13.7 and 12.1 across for Sky, Screen and Full: the lid under a low eye taken for
/// edge-on by the interpolated distance, and every edge-on lid mirroring the
/// same colour as the haze over it.
#[test]
fn water_looked_along_from_just_over_it_is_not_one_flat_sheet_of_the_sky_at_any_step() {
    use crate::engine::renderer::offscreen_repro::{draw_scene, water_world, OFFSCREEN_REFLECTIONS, OFFSCREEN_WATER_PLANE};
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    let assets = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../assets"));
    let settings = crate::settings::ClientSettings { fov_degrees: 80.0, ..Default::default() };
    let textures = crate::engine::texture::TextureManager::load(device, queue, assets, 1).expect("textures load");
    let meshes = water_world(textures.face_layers());
    let sky = crate::engine::sky::Sky::new(0.45, 900.0);
    let size = (512u32, 288u32);
    let lid = 8.0 + primitive_shared::fluid::surface_height(primitive_shared::types::BLOCK_WATER);
    let pitch = -2f32;
    let mut camera = Camera::new(DVec3::new(58.5, f64::from(lid) + 0.35, 38.5), size.0 as f32 / size.1 as f32);
    camera.yaw = 180f32.to_radians();
    camera.pitch = pitch.to_radians();
    camera.fov_y_radians = settings.fov_degrees.to_radians();
    let focal = size.1 as f32 * 0.5 / (camera.fov_y_radians * 0.5).tan();
    let horizon = (size.1 as f32 * 0.5 + focal * pitch.to_radians().tan()) as u32;
    let luma = |p: &image::Rgba<u8>| 0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]);
    // Away from the canopy and the fall in the middle of the frame.
    let sides = |x: u32| !(size.0 * 3 / 10..size.0 * 8 / 10).contains(&x);
    let instrument = std::env::var("GRAZING_SHADER").ok().map(|path| std::fs::read_to_string(path).expect("the shader"));
    for step in Reflections::ALL {
        let source = match &instrument {
            Some(text) => text.clone(),
            None => crate::engine::opt::water_step(include_str!("shader.wgsl").into(), step).into_owned(),
        };
        OFFSCREEN_REFLECTIONS.with(|cell| cell.set(Some(step)));
        OFFSCREEN_WATER_PLANE.with(|cell| cell.set(Some(lid)));
        let png = draw_scene(device, queue, &textures, &settings, &camera, &sky, &meshes, size, &source, None, None, false, 1);
        OFFSCREEN_REFLECTIONS.with(|cell| cell.set(None));
        let band = |rows: std::ops::Range<u32>| {
            let values: Vec<f32> = rows.flat_map(|y| (0..size.0).filter(|x| sides(*x)).map(move |x| (x, y))).map(|(x, y)| luma(png.get_pixel(x, y))).collect();
            values.iter().sum::<f32>() / values.len() as f32
        };
        let apart = (band(horizon + 4..horizon + 30) - band(horizon - 24..horizon - 4)).abs();
        let rows = horizon + 10..size.1;
        let across = rows.clone().map(|y| {
            let row: Vec<f32> = (0..size.0).map(|x| luma(png.get_pixel(x, y))).collect();
            let mean = row.iter().sum::<f32>() / row.len() as f32;
            (row.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / row.len() as f32).sqrt()
        }).sum::<f32>() / rows.len() as f32;
        println!("{step:?}: the water under the horizon {apart:.1} levels from the sky over it, {across:.1} across a row");
        if let Ok(dir) = std::env::var("GRAZING_DIR") {
            let tag = if instrument.is_some() { "instrument" } else { "stock" };
            png.save(format!("{dir}/grazing_{tag}_{step:?}.png")).expect("write png");
        }
        if instrument.is_none() {
            if step == Reflections::Off {
                assert!(apart > APART_BEFORE * 1.3, "{step:?}: the water under the horizon is the sky's colour again ({apart:.1} levels apart)");
            } else {
                assert!(across > ACROSS_BEFORE * 1.6, "{step:?}: a row of the water is one colour again ({across:.1})");
            }
        }
    }
}

/// **The top resolution is the frame's own size, and the water reads it at
/// the middle of a texel**, so the linear filter has nothing to blend: the
/// owner's "максимальное разрешение ... без размытий". `fs_water` reads the
/// mirror at `1 - clip.x / width` across (turned back left for right) and
/// `clip.y / height` down, where `clip` is a pixel's middle; at the full
/// size that is texel `width - 1 - x`'s middle, for every pixel of frames
/// of every shape a player plays at.
#[test]
fn the_max_reflection_resolution_is_the_full_frame_and_reads_every_texel_at_its_middle() {
    assert_eq!(MirrorResolution::Full.shrink(), 1);
    assert_eq!(MirrorResolution::Half.shrink(), MIRROR_SHRINK, "the default moved: the mirror the game had was half");
    assert_eq!(MirrorResolution::default(), MirrorResolution::Half);
    for size in [(1920u32, 1080u32), (1280, 720), (2400, 1080), (1366, 767), (3840, 2160)] {
        assert_eq!(MirrorResolution::Full.picture_size(size), size);
        let (width, height) = (size.0 as f32, size.1 as f32);
        for x in (0..size.0).step_by(7).chain([size.0 - 1]) {
            let texel = (1.0 - (x as f32 + 0.5) / width) * width - 0.5;
            assert!((texel - (size.0 - 1 - x) as f32).abs() < 2e-3, "pixel column {x} of {size:?} reads texel {texel}");
        }
        for y in (0..size.1).step_by(7).chain([size.1 - 1]) {
            let texel = (y as f32 + 0.5) / height * height - 0.5;
            assert!((texel - y as f32).abs() < 2e-3, "pixel row {y} of {size:?} reads texel {texel}");
        }
    }
    // The coarser two never lose the frame's last row or column to rounding.
    assert_eq!(MirrorResolution::Quarter.picture_size((1366, 767)), (342, 192));
    assert_eq!(MirrorResolution::Half.picture_size((1, 1)), (1, 1));
    // Walked, not wrapped.
    assert_eq!(MirrorResolution::Full.step(1), MirrorResolution::Full);
    assert_eq!(MirrorResolution::Quarter.step(-1), MirrorResolution::Quarter);
    assert_eq!(MirrorResolution::Quarter.step(2), MirrorResolution::Full);
}

/// **What the water mirrors is taken back out of the grade before the lid
/// grades it** (`ungrade` in shader.wgsl): the mirrored world and the
/// frame's own sky are both drawn through `grade`, and the lid grades what
/// it mirrors with itself. Graded twice, the trees in a still lake came out
/// a tenth less saturated and paler than the trees over it -- a milky film
/// that was half of "максимальные ... такая же мыльная каша".
///
/// Run through the shader's own two functions on the GPU, over colours a
/// bank and a sky are made of: grade then ungrade must give back the light
/// it started from, within two levels of 255 on the screen -- the leaves
/// too, which came back 11.7 levels redder before `ungrade` took the
/// foliage's own olive and saturation back out.
#[test]
fn what_the_water_mirrors_is_ungraded_before_the_lid_grades_it_again() {
    let Some((device, queue)) = crate::engine::test_gpu() else {
        println!("no GPU adapter on this machine; skipping");
        return;
    };
    // (linear colour, how many screen levels it may come back off by)
    let colours: [([f32; 3], f32); 9] = [
        ([0.45, 0.60, 0.85], 2.0), // the sky overhead
        ([0.80, 0.82, 0.86], 2.0), // a cloud
        ([0.25, 0.17, 0.10], 2.0), // bark
        ([0.40, 0.38, 0.35], 2.0), // stone
        ([0.70, 0.62, 0.40], 2.0), // sand
        ([0.05, 0.05, 0.06], 2.0), // the dark under a crown
        ([0.20, 0.35, 0.12], 2.0), // leaves
        ([0.92, 0.90, 0.85], 2.0), // a sunlit cloud, near the curve's top
        ([0.10, 0.30, 0.05], 2.0), // a dark crown
    ];
    let mut source = include_str!("shader.wgsl").to_string();
    let mut table = String::new();
    for (i, (c, _)) in colours.iter().enumerate() {
        table.push_str(&format!("    if (i == {i}u) {{ return vec3<f32>({:?}, {:?}, {:?}); }}\n", c[0], c[1], c[2]));
    }
    source.push_str(&format!(
        "\nfn probe_colour(i: u32) -> vec3<f32> {{\n{table}    return vec3<f32>(0.0);\n}}\n\
         @vertex fn vs_ungrade_probe(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> {{\n\
             return vec4<f32>(f32((v << 1u) & 2u) * 2.0 - 1.0, f32(v & 2u) * 2.0 - 1.0, 0.0, 1.0);\n}}\n\
         @fragment fn fs_ungrade_probe(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {{\n\
             return vec4<f32>(ungrade(grade(probe_colour(u32(at.x)))), 1.0);\n}}\n"
    ));
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("ungrade probe"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let format = wgpu::TextureFormat::Rgba32Float;
    // No layout: the two entry points bind nothing, so wgpu derives an empty one.
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("ungrade probe"),
        layout: None,
        vertex: wgpu::VertexState { module: &module, entry_point: "vs_ungrade_probe", buffers: &[] },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: "fs_ungrade_probe",
            targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
    });
    let width = colours.len() as u32;
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("ungrade probe"),
        size: wgpu::Extent3d { width, height: 1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = target.create_view(&Default::default());
    let read = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ungrade probe read"),
        size: 256,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("ungrade probe"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&pipeline);
        pass.draw(0..3, 0..1);
    }
    encoder.copy_texture_to_buffer(
        target.as_image_copy(),
        wgpu::ImageCopyBuffer {
            buffer: &read,
            layout: wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(256), rows_per_image: Some(1) },
        },
        wgpu::Extent3d { width, height: 1, depth_or_array_layers: 1 },
    );
    queue.submit([encoder.finish()]);
    read.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::Maintain::Wait);
    let back: Vec<f32> = bytemuck::cast_slice(&read.slice(..).get_mapped_range()).to_vec();
    // A level of 255 on the screen, in linear light, where the colour is.
    let screen = |linear: f32| 255.0 * linear.max(0.0).powf(1.0 / 2.2);
    for (i, (c, levels)) in colours.iter().enumerate() {
        for (channel, wanted) in c.iter().enumerate() {
            let got = back[i * 4 + channel];
            let off = (screen(got) - screen(*wanted)).abs();
            assert!(
                off <= *levels,
                "{c:?} came back {:?}: channel {channel} is {off:.1} levels off -- the water mirrors a graded picture graded twice",
                &back[i * 4..i * 4 + 3]
            );
        }
    }
}

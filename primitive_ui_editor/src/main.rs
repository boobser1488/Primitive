//! `primitive_ui_editor`: the game's screens, and the style sheet they are
//! drawn with, edited by pointing at them.
//!
//! ```text
//! primitive_ui_editor.exe                                      # the sheet the game beside it reads
//! cargo run --release -p primitive_ui_editor                   # assets/ui/style.toml
//! cargo run --release -p primitive_ui_editor -- path/to/style.toml
//! cargo run --release -p primitive_ui_editor -- --shot out.png [--screen 0] [--select main.play]
//! primitive_ui_editor --dump <dir> [--screen main] [--preset 0] [--lang ru]   # for tools/ui_editor
//! ```
//!
//! ## Why a window of its own, and why plain winit + wgpu
//!
//! The owner asked for a program he can adjust every element in without
//! asking anybody. The candidates were:
//!
//! * **An editing mode inside the game.** The game is the most faithful
//!   picture there is, but it is a game: a world to load, a menu that
//!   swallows the mouse, a pack that only opens in play. A screen the
//!   editor cannot reach without playing to it is a screen nobody edits.
//! * **The client's `platform` layer.** It is the line between the game
//!   and whatever holds its window, and it carries the phone's lifecycle,
//!   touch and text input -- all of which a desktop tool needs none of,
//!   and all of which would become the editor's to keep compiling.
//! * **winit and wgpu directly** (chosen), at the versions the client
//!   already links, so the graph carries one of each. The whole window
//!   is painted on the CPU (`draw.rs`) and uploaded as one texture a
//!   frame, so the GPU half is forty lines that cannot disagree with the
//!   game about anything: every pixel of the game's screen comes from
//!   `ui::preview`, which is the game's own building code.

// **A program, not a console tool.** The owner opens it by double-clicking
// the .exe in the game's folder; a release build that also opened a black
// console window behind it read as something broken. Debug builds keep the
// console for `println!`, and `--shot` still writes its file either way.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod draw;
mod dump;
mod sheet;

use std::sync::Arc;

use app::{Act, App, Drag};
use draw::Frame;
use winit::event::{ElementState, Event, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};

fn main() {
    let mut args = std::env::args().skip(1);
    let mut path = default_sheet_path();
    let mut shot: Option<String> = None;
    let mut screen: Option<String> = None;
    let mut dump_to: Option<String> = None;
    let mut language: Option<String> = None;
    let mut select: Option<String> = None;
    let mut touch = false;
    let mut preset: Option<usize> = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--shot" => shot = args.next(),
            "--screen" => screen = args.next(),
            "--dump" => dump_to = args.next(),
            "--lang" => language = args.next(),
            // What `tools/ui_editor` asks before it trusts a program with
            // `--dump`: an older editor took every unknown word for the
            // sheet's path and opened its window instead.
            "--protocol" => {
                println!("primitive_ui_editor dump 1");
                return;
            }
            "--select" => select = args.next(),
            "--touch" => touch = true,
            "--preset" => preset = args.next().and_then(|s| s.parse().ok()),
            other => path = std::path::PathBuf::from(other),
        }
    }
    if let Some(dir) = dump_to {
        // Headless and quick to leave: the Python editor runs this for
        // the screen on show after every change, and waits for it.
        let parsed = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display())).and_then(|t| {
            primitive::editor_api::style::Style::parse(&t)
        });
        let result = parsed.and_then(|sheet| {
            dump::dump(&sheet, &path, std::path::Path::new(&dir), &dump::Ask { screen, preset, language })
        });
        match result {
            Ok(n) => println!("[ui-editor] wrote {n} screens into {dir}"),
            Err(e) => {
                eprintln!("the dump failed: {e}");
                std::process::exit(1);
            }
        }
        return;
    }
    let sheet = match sheet::Sheet::open(&path) {
        Ok(sheet) => sheet,
        Err(e) => {
            eprintln!("the style sheet could not be opened: {e}");
            std::process::exit(1);
        }
    };
    println!("[ui-editor] editing {}", path.display());
    let mut app = App::new(sheet);
    if let Some(i) = preset {
        app.act(Act::Preset(i.min(app::PRESETS.len() - 1)), (0.0, 0.0));
    }
    if touch {
        app.touch = true;
    }
    if let Some(s) = screen.and_then(|s| {
        s.parse::<usize>().ok().or_else(|| primitive::editor_api::preview::Shot::ALL.iter().position(|shot| shot.key() == s))
    }) {
        app.shot = s.min(primitive::editor_api::preview::Shot::ALL.len() - 1);
    }
    app.stale = true;
    if let Some(id) = select {
        app.selected = Some(id);
    }

    if let Some(out) = shot {
        // A picture of the editor without a window: the same `draw` the
        // window shows, written to a file -- how a change to the editor is
        // looked at from a terminal.
        let mut frame = Frame::new(1600, 900);
        app.draw(&mut frame);
        app.draw(&mut frame);
        let image = image::RgbaImage::from_raw(frame.w, frame.h, frame.px).expect("a frame");
        image.save(&out).expect("write the picture");
        println!("[ui-editor] wrote {out}");
        return;
    }

    if let Err(e) = run(app) {
        eprintln!("the editor stopped: {e}");
        std::process::exit(1);
    }
}

struct Gpu {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    texture: Option<(wgpu::Texture, wgpu::BindGroup, u32, u32)>,
}

const SHADER: &str = r#"
struct Out { @builtin(position) position: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs(@builtin(vertex_index) i: u32) -> Out {
    // One triangle over the whole window.
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: Out;
    o.position = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2<f32>(p.x, 1.0 - p.y);
    return o;
}
@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var nearest: sampler;
@fragment fn fs(o: Out) -> @location(0) vec4<f32> {
    return textureSample(picture, nearest, o.uv);
}
"#;

impl Gpu {
    fn new(window: Arc<winit::window::Window>) -> Result<Self, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::default());
        let surface = instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .ok_or("no graphics adapter")?;
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("ui editor"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
            },
            None,
        ))
        .map_err(|e| e.to_string())?;
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("the surface cannot be drawn to")?;
        // The frame is sRGB bytes already; a non-sRGB view keeps them as
        // they are rather than encoding them a second time.
        let caps = surface.get_capabilities(&adapter);
        if let Some(plain) = caps.formats.iter().find(|f| !f.is_srgb()) {
            config.format = *plain;
        }
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&device, &config);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("blit"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("blit"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &module, entry_point: "vs", buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: "fs",
                targets: &[Some(config.format.into())],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor::default());
        Ok(Self { surface, device, queue, config, pipeline, layout, sampler, texture: None })
    }

    fn resize(&mut self, w: u32, h: u32) {
        self.config.width = w.max(1);
        self.config.height = h.max(1);
        self.surface.configure(&self.device, &self.config);
    }

    fn present(&mut self, frame: &Frame) {
        if self.texture.as_ref().map(|t| (t.2, t.3)) != Some((frame.w, frame.h)) {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("frame"),
                size: wgpu::Extent3d { width: frame.w, height: frame.h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                ],
            });
            self.texture = Some((texture, group, frame.w, frame.h));
        }
        let Some((texture, group, ..)) = &self.texture else { return };
        self.queue.write_texture(
            texture.as_image_copy(),
            &frame.px,
            wgpu::ImageDataLayout { offset: 0, bytes_per_row: Some(frame.w * 4), rows_per_image: Some(frame.h) },
            wgpu::Extent3d { width: frame.w, height: frame.h, depth_or_array_layers: 1 },
        );
        let Ok(output) = self.surface.get_current_texture() else {
            self.surface.configure(&self.device, &self.config);
            return;
        };
        let view = output.texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([encoder.finish()]);
        output.present();
    }
}

/// The window's title: the game's name as the build has it
/// (`primitive::editor_api::brand` -- "Voxel Game" in the unbranded
/// one), and a star while the sheet has unsaved changes.
fn window_title(dirty: bool) -> String {
    let star = if dirty { " *" } else { "" };
    format!("{} — редактор интерфейса{star}", primitive::editor_api::brand::NAME)
}

fn run(mut app: App) -> Result<(), String> {
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    let window = Arc::new(
        winit::window::WindowBuilder::new()
            .with_title(window_title(false))
            .with_inner_size(winit::dpi::LogicalSize::new(1600.0, 900.0))
            .build(&event_loop)
            .map_err(|e| e.to_string())?,
    );
    let mut gpu = Gpu::new(window.clone())?;
    let mut mouse = (0.0f32, 0.0f32);
    let mut held = false;
    let mut ctrl = false;
    let mut shift = false;
    event_loop.set_control_flow(ControlFlow::Wait);
    event_loop
        .run(move |event, target| {
            let Event::WindowEvent { event, .. } = event else { return };
            match event {
                WindowEvent::CloseRequested => {
                    if app.sheet.dirty() {
                        // Closing with changes keeps them: losing a
                        // session's work to a stray click on the cross is
                        // the one failure this tool must not have.
                        app.save();
                        println!("[ui-editor] {}", app.status);
                    }
                    target.exit();
                }
                WindowEvent::Resized(size) => {
                    gpu.resize(size.width, size.height);
                    window.request_redraw();
                }
                WindowEvent::ModifiersChanged(m) => {
                    ctrl = m.state().control_key();
                    shift = m.state().shift_key();
                }
                WindowEvent::CursorMoved { position, .. } => {
                    mouse = (position.x as f32, position.y as f32);
                    if held && !matches!(app.drag, Drag::None) {
                        app.drag_to(mouse);
                    } else {
                        let over_panel = mouse.0 >= window.inner_size().width as f32 - app::PANEL_WIDTH;
                        let hovered = if over_panel { None } else { app.pick(app.to_canvas(mouse)) };
                        if hovered == app.hovered {
                            return;
                        }
                        app.hovered = hovered;
                    }
                    window.request_redraw();
                }
                WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                    held = state == ElementState::Pressed;
                    if held {
                        let over_panel = mouse.0 >= window.inner_size().width as f32 - app::PANEL_WIDTH;
                        if over_panel {
                            let hit = app.hot.iter().rev().find(|(r, _)| r.contains(mouse)).map(|(_, a)| a.clone());
                            if let Some(act) = hit {
                                app.act(act, mouse);
                            }
                        } else {
                            app.press_on_screen(mouse);
                        }
                    } else {
                        app.release();
                    }
                    window.request_redraw();
                }
                WindowEvent::MouseWheel { delta, .. } => {
                    let lines = match delta {
                        MouseScrollDelta::LineDelta(_, y) => y * 60.0,
                        MouseScrollDelta::PixelDelta(p) => p.y as f32,
                    };
                    app.scroll = (app.scroll - lines).max(0.0);
                    window.request_redraw();
                }
                WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                    let PhysicalKey::Code(code) = event.physical_key else { return };
                    let step = if shift { 10.0 } else { 1.0 };
                    // Physical keys, so Ctrl+Z is Ctrl+Z on a Russian layout too.
                    match code {
                        KeyCode::KeyZ if ctrl && shift => app.act(Act::Redo, mouse),
                        KeyCode::KeyZ if ctrl => app.act(Act::Undo, mouse),
                        KeyCode::KeyY if ctrl => app.act(Act::Redo, mouse),
                        KeyCode::KeyS if ctrl => app.act(Act::Save, mouse),
                        KeyCode::ArrowLeft => app.nudge(-step, 0.0),
                        KeyCode::ArrowRight => app.nudge(step, 0.0),
                        KeyCode::ArrowUp => app.nudge(0.0, step),
                        KeyCode::ArrowDown => app.nudge(0.0, -step),
                        KeyCode::Delete | KeyCode::Backspace => app.act(Act::ResetElement, mouse),
                        KeyCode::KeyH => app.act(Act::Hidden, mouse),
                        KeyCode::PageUp => app.act(Act::Shot(-1), mouse),
                        KeyCode::PageDown => app.act(Act::Shot(1), mouse),
                        KeyCode::Escape => app.selected = None,
                        _ => return,
                    }
                    window.request_redraw();
                }
                WindowEvent::RedrawRequested => {
                    let size = window.inner_size();
                    let mut frame = Frame::new(size.width.max(1), size.height.max(1));
                    app.draw(&mut frame);
                    window.set_title(&window_title(app.sheet.dirty()));
                    gpu.present(&frame);
                }
                _ => {}
            }
        })
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests;

/// The sheet to edit when none is named: the one the game beside this
/// program reads.
///
/// **By the game's own rule** (`resolve_assets_dir`): an `assets` folder
/// beside the executable, else the repository's. The editor used to open
/// the repository's file by a path fixed at compile time, which only
/// worked through `cargo run` -- copied next to the game as a program of
/// its own, it would have edited a file on a path that machine does not
/// have, or one the game there never reads.
///
/// Where neither exists (the game unpacked on another computer) the
/// built-in sheet is written out as `assets/ui/style.toml` beside the
/// program: a file there is exactly what the game beside it overrides its
/// built-in sheet with, one file at a time, so the folder holding just
/// that one file changes nothing else.
fn default_sheet_path() -> std::path::PathBuf {
    use primitive::editor_api::{resolve_assets_dir, style};
    let found = resolve_assets_dir("").join(style::SHEET_PATH);
    if found.is_file() {
        return found;
    }
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("assets").join(style::SHEET_PATH)))
        .unwrap_or(found);
    if !beside.is_file() {
        if let Some(dir) = beside.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&beside, style::DEFAULT_SHEET);
    }
    beside
}

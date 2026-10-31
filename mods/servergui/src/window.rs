//! The window's thread: a preflight that keeps a headless machine quiet,
//! then eframe until the window is closed or the server stops.
//!
//! ## Why a preflight, and not just eframe's own error
//!
//! eframe returns an error when the event loop cannot be made -- that much
//! is a line in the log. But **a window that cannot be drawn into is a
//! `panic!` inside eframe's event handler** ("eframe encountered a fatal
//! error"), raised from the first `Resumed`, when its painter finds no
//! adapter. On this thread a panic would only end the thread -- except that
//! the server is built with `panic = "abort"`, and there a panic anywhere is
//! the whole process gone. A server whose panel could kill it on a machine
//! with no GPU is the opposite of "the server runs exactly as before". So
//! the two things eframe would panic over are asked first, here, where the
//! answer can be a line:
//!
//! * a display at all -- on Linux, `DISPLAY` or `WAYLAND_DISPLAY`;
//! * an adapter the painter can use, asked of wgpu exactly as egui-wgpu will
//!   ask it (the same backends, no surface yet).
//!
//! Under `cfg(test)` the preflight always says no: **a test never opens a
//! window**, whatever machine it runs on, and the no-display path is the one
//! a test of the hooks exercises.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui;
use primitive_server::Context;

use crate::panel::Panel;
use crate::source::Source;

/// An open window, from the server's side: how to close it.
pub struct Opened {
    stop: Arc<AtomicBool>,
    egui: Arc<Mutex<Option<egui::Context>>>,
    done: mpsc::Receiver<()>,
}

impl Opened {
    /// Asks the window to close and waits up to `wait` for its thread to
    /// finish. `false` if it did not: the process ends under it then, which
    /// is what it would have done without this, only less tidily.
    pub fn close(self, wait: Duration) -> bool {
        self.stop.store(true, Ordering::Release);
        // A window waiting for input does not run a frame on its own; this
        // wakes it so the frame that sees `stop` happens now.
        if let Some(ctx) = self.egui.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            ctx.request_repaint();
        }
        match self.done.recv_timeout(wait) {
            Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => true,
            Err(mpsc::RecvTimeoutError::Timeout) => false,
        }
    }
}

/// Whether a window can be shown here, or why not.
pub fn preflight() -> Result<(), String> {
    if cfg!(test) {
        return Err("tests never open a window".to_string());
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return Err("no display (neither DISPLAY nor WAYLAND_DISPLAY is set)".to_string());
    }
    let backends = eframe::egui_wgpu::WgpuConfiguration::default().supported_backends;
    let instance = eframe::wgpu::Instance::new(eframe::wgpu::InstanceDescriptor {
        backends,
        // Not `DEBUG`: the validation layer is not what is being asked, and
        // on a machine without it installed asking for it is a warning.
        flags: eframe::wgpu::InstanceFlags::empty(),
        ..Default::default()
    });
    let adapter = pollster::block_on(instance.request_adapter(&eframe::wgpu::RequestAdapterOptions {
        power_preference: eframe::wgpu::PowerPreference::LowPower,
        compatible_surface: None,
        force_fallback_adapter: false,
    }));
    match adapter {
        Some(_) => Ok(()),
        None => Err("no graphics adapter the window could be drawn with".to_string()),
    }
}

/// Starts the window's thread, after the preflight. Returns once the thread
/// is running; whatever goes wrong after that is said in the log by the
/// thread itself.
pub fn open(ctx: Arc<Context>) -> Result<Opened, String> {
    preflight()?;
    let stop = Arc::new(AtomicBool::new(false));
    let egui_slot: Arc<Mutex<Option<egui::Context>>> = Arc::new(Mutex::new(None));
    let (done_tx, done) = mpsc::channel();
    let thread_stop = Arc::clone(&stop);
    let thread_slot = Arc::clone(&egui_slot);
    std::thread::Builder::new()
        .name("servergui".into())
        .spawn(move || {
            let said = run(Arc::clone(&ctx), thread_stop, thread_slot);
            match said {
                Ok(()) if ctx.is_shutting_down() => {}
                Ok(()) => crate::hooks::say(&ctx, "[servergui] the panel was closed; the server goes on (restart it to open the panel again)"),
                Err(why) => crate::hooks::say(&ctx, &format!("[servergui] the window could not be opened: {why}; the server goes on")),
            }
            // The panel holds the server's context; let it go before saying
            // so, so that nothing of the window outlives `close`.
            drop(ctx);
            let _ = done_tx.send(());
        })
        .map_err(|e| format!("no thread for the window: {e}"))?;
    Ok(Opened { stop, egui: egui_slot, done })
}

/// eframe, on this thread, until the window closes.
fn run(ctx: Arc<Context>, stop: Arc<AtomicBool>, slot: Arc<Mutex<Option<egui::Context>>>) -> Result<(), String> {
    let title = format!("ServerGui+ -- {}", ctx.settings.server_name);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title(title).with_inner_size([1180.0, 760.0]).with_min_inner_size([720.0, 480.0]),
        renderer: eframe::Renderer::Wgpu,
        // **Return, never exit.** With `run_and_return` off, eframe ends a
        // closed window with `std::process::exit(0)` -- the server with it.
        // Closing the panel must leave the server running.
        run_and_return: true,
        // The event loop off the main thread, which is the server's: winit
        // refuses that unless asked, on every desktop system but macOS
        // (where it cannot be done at all, and the build is not made).
        // The only use of winit in this mod: eframe hands over winit's own
        // builder, and this is the one thing done to it.
        event_loop_builder: Some(Box::new(|builder| {
            #[cfg(windows)]
            {
                use winit::platform::windows::EventLoopBuilderExtWindows;
                builder.with_any_thread(true);
            }
            #[cfg(all(unix, not(target_os = "macos")))]
            {
                winit::platform::x11::EventLoopBuilderExtX11::with_any_thread(builder, true);
                winit::platform::wayland::EventLoopBuilderExtWayland::with_any_thread(builder, true);
            }
            let _ = builder;
        })),
        ..Default::default()
    };
    let app_ctx = Arc::clone(&ctx);
    eframe::run_native(
        "ServerGui+",
        options,
        Box::new(move |cc| {
            *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(cc.egui_ctx.clone());
            crate::ui::style(&cc.egui_ctx);
            Box::new(App { panel: Panel::new(&app_ctx), source: app_ctx, stop }) as Box<dyn eframe::App>
        }),
    )
    .map_err(|e| e.to_string())
}

struct App {
    panel: Panel,
    source: Arc<Context>,
    stop: Arc<AtomicBool>,
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.stop.load(Ordering::Acquire) || self.source.stopping() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        let now = ctx.input(|i| i.time);
        self.panel.refresh(&self.source, now);
        crate::ui::draw(ctx, &mut self.panel, &self.source);
        // Live without input: the log and the graphs move by themselves.
        // Four frames a second is enough to read and costs a server nothing.
        ctx.request_repaint_after(Duration::from_millis(250));
    }
}

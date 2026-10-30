//! **The developer console's game, as `run` plays it**: the settings, the
//! renderer, the world and the socket the console's commands reach through
//! (`console::commands::Game`). A scenario plays the same commands through a
//! game of its own (`scenario::Scenario::console_frame`).

use std::time::Duration;

use primitive_shared::lighting::LightMap;
use primitive_shared::protocol::ClientMessage;

use crate::console::commands::{Game, Ledger};
use crate::engine::camera::Camera;
use crate::engine::renderer::GraphicsState;
use crate::logic::chunk_manager::ChunkManager;
use crate::net::network::NetworkHandle;
use crate::settings::ClientSettings;
use crate::ui::debug::DebugStats;
use crate::Audio;

/// One frame's borrow of what the console may touch.
pub struct InTheGame<'a> {
    pub settings: &'a mut ClientSettings,
    pub graphics: &'a mut GraphicsState,
    pub camera: &'a mut Camera,
    pub chunks: &'a mut ChunkManager,
    pub light: &'a LightMap,
    pub render_distance: &'a mut i32,
    pub server_view_distance: i32,
    pub net: Option<&'a NetworkHandle>,
    pub debug_stats: &'a mut DebugStats,
    pub audio: &'a Audio,
    pub frame_floor: &'a mut Option<Duration>,
}

impl Game for InTheGame<'_> {
    fn settings(&mut self) -> &mut ClientSettings {
        self.settings
    }

    /// What the settings screen's `Tweak` does, and then what leaving the
    /// screen does: applied to the picture and the world at once, and the
    /// file written. The console has no screen to leave, so it saves now.
    fn settings_changed(&mut self) {
        crate::apply_settings(
            self.settings,
            self.graphics,
            self.camera,
            self.chunks,
            self.render_distance,
            self.server_view_distance,
        );
        if let Err(e) = self.settings.save() {
            eprintln!("{e}");
        }
    }

    /// As the chat box's `submit_chat` sends a `/command`: the same message,
    /// the same counter.
    fn send_command(&mut self, line: &str) -> Result<(), String> {
        let net = self.net.ok_or("not in a world: there is no server to ask")?;
        net.send(ClientMessage::Chat(line.to_owned()));
        self.debug_stats.network_messages_out_this_second += 1;
        Ok(())
    }

    fn stats(&mut self) -> Option<&mut DebugStats> {
        Some(self.debug_stats)
    }

    fn gpu(&self) -> Vec<String> {
        self.graphics.adapter_lines()
    }

    fn memory(&mut self) -> Vec<Ledger> {
        let mut rows = vec![
            Ledger {
                what: "chunk blocks",
                bytes: self.chunks.heap_bytes() as u64,
                how: format!("cells of {} loaded chunks, summed", self.chunks.loaded_count()),
            },
            Ledger { what: "chunk light", bytes: self.light.heap_bytes() as u64, how: "light sections held, summed".into() },
        ];
        for (what, bytes, how) in self.graphics.memory_estimate() {
            rows.push(Ledger { what, bytes, how });
        }
        if let Some((clips, recordings)) = self.audio.bank_bytes() {
            rows.push(Ledger {
                what: "sound bank",
                bytes: (clips + recordings) as u64,
                how: "16-bit samples of the recordings and a pack's clips".into(),
            });
        }
        rows
    }

    fn shot(&mut self, path: std::path::PathBuf) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
        }
        self.graphics.request_shot(path);
        Ok(())
    }

    fn set_fps_cap(&mut self, fps: Option<f32>) -> Result<(), String> {
        *self.frame_floor = fps.map(|fps| Duration::from_secs_f32(1.0 / fps));
        Ok(())
    }

    fn fps_cap(&self) -> Option<f32> {
        self.frame_floor.map(|floor| 1.0 / floor.as_secs_f32())
    }

    /// The anisotropy, the resolution and the haze are read as the settings
    /// are applied, so a switch of theirs is applied by applying them again.
    fn opt_changed(&mut self) {
        crate::apply_settings(
            self.settings,
            self.graphics,
            self.camera,
            self.chunks,
            self.render_distance,
            self.server_view_distance,
        );
    }
}

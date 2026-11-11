//! **Geometry rewritten every frame into buffers that persist**: what the
//! figures, the dropped items, the cracks and the outline are drawn from.
//!
//! Moved out of a game's `renderer.rs` at Bad Engine step 8b-2d-ii, because
//! the engine's outline pass draws one. The buffers grow to the next power
//! of two of what they were last asked to hold and never shrink; the
//! renderer that owns the device fills them (its `write_dynamic_mesh`).
//! The fields are public so that a tool which uploads a mesh once can build
//! one without a renderer.

/// Geometry that is rewritten every frame into buffers that persist.
///
/// Why it exists rather than a fresh mesh a frame (a game's
/// `GraphicsState::write_dynamic_mesh` has the whole of it): falling blocks
/// and other players were uploaded as two new GPU buffers per mesh per
/// frame -- more than two hundred allocations a second at sixty frames, for
/// data whose size barely changes.
pub struct DynamicMesh {
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    /// Bytes the buffers can hold, which is at least what they were last
    /// asked to hold.
    pub vertex_capacity: usize,
    pub index_capacity: usize,
    pub index_count: u32,
}

impl DynamicMesh {
    /// Nothing to draw this frame.
    pub fn is_empty(&self) -> bool {
        self.index_count == 0
    }

    pub fn vertex_buffer(&self) -> &wgpu::Buffer {
        &self.vertex_buffer
    }

    pub fn index_buffer(&self) -> &wgpu::Buffer {
        &self.index_buffer
    }

    pub fn index_count(&self) -> u32 {
        self.index_count
    }
}

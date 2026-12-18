//! One vertex buffer and one index buffer for the whole terrain.
//!
//! ## Why
//!
//! A chunk used to own two GPU buffers, and drawing the world meant, per
//! visible chunk, `set_vertex_buffer` + `set_index_buffer` + one draw.
//! At a render distance of eight that is around 250 visible chunks and
//! so around 750 calls into wgpu, and measurement put the whole of a
//! frame's terrain at roughly 0.6 ms -- about two thirds of it in the
//! two binds rather than in the draws.
//!
//! Binds are per-buffer, not per-draw. With every chunk's geometry
//! living at some offset inside *one* pair of buffers, the pass binds
//! once and each chunk costs exactly one `draw_indexed`: the index range
//! says which of the shared indices to read, and `base_vertex` shifts
//! them onto that chunk's own vertices, which is what lets the mesher go
//! on writing indices from zero as if it owned the buffer.
//!
//! ## The allocator
//!
//! First fit over a sorted free list, with adjacent free blocks merged
//! back together. That is the plainest allocator that does not fragment
//! itself to death, and it fits the access pattern: chunks are freed in
//! roughly the order they were made (the player walks away from what
//! they walked into), so freed space is usually adjacent to more freed
//! space.
//!
//! Sizes are in *elements* -- vertices and indices -- not bytes, because
//! that is what `base_vertex` and an index range are counted in, and a
//! unit conversion in the middle of an allocator is a bug waiting for a
//! Tuesday.
//!
//! ## Growing
//!
//! When nothing fits, the buffer grows by half again (see
//! `grown_capacity` for why not double): a new one is made, the old
//! contents are copied across on the GPU, and the new tail joins the
//! free list. **Every existing offset stays valid**, which is the whole
//! reason to grow by copying rather than by repacking -- no live
//! allocation has to be found and rewritten, so no `GpuMesh` handed out
//! earlier can be left pointing at the wrong place.
//!
//! ## The ceiling
//!
//! **A buffer has a largest legal size, and doubling past it is a crash
//! rather than an error.** A player at render distance 24 filled the
//! vertex arena to 167 MB, the next doubling asked the driver for 320,
//! and the game died before the frame:
//!
//! ```text
//! In Device::create_buffer, label = `terrain vertex arena`
//! Buffer size 335544320 is greater than the maximum buffer size (268435456)
//! ```
//!
//! That 256 MB was not the card's limit. It is `wgpu::Limits::default()`,
//! which the renderer was asking for verbatim; the GTX 1050 Ti this
//! happened on offers gigabytes. So the first half of the fix is in
//! `GraphicsState::new`, which now asks for the *adapter's*
//! `max_buffer_size`, and the second half is here: the arena is told what
//! that number turned out to be and never grows past it. Where the real
//! ceiling is genuinely reached, an upload is **refused** -- the chunk
//! goes undrawn and says so once -- because a hole in the far terrain is
//! a thing a player can walk out of, and a panic is not.

/// A run of free elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Run {
    start: u64,
    len: u64,
}

/// Free space in one buffer, sorted by offset.
#[derive(Default)]
struct FreeList {
    runs: Vec<Run>,
}

impl FreeList {
    /// Takes `len` elements, or reports that nothing is big enough.
    fn alloc(&mut self, len: u64) -> Option<u64> {
        if len == 0 {
            return Some(0);
        }
        let index = self.runs.iter().position(|run| run.len >= len)?;
        let start = self.runs[index].start;
        if self.runs[index].len == len {
            self.runs.remove(index);
        } else {
            self.runs[index].start += len;
            self.runs[index].len -= len;
        }
        Some(start)
    }

    /// Gives a run back, merging it with whatever it now touches.
    ///
    /// Merging is what keeps this usable over a long session: without
    /// it, a world walked across for an hour leaves the free list as a
    /// few thousand chunk-sized holes, none of which fits the next
    /// chunk, and the buffer grows forever with most of it free.
    fn free(&mut self, start: u64, len: u64) {
        if len == 0 {
            return;
        }
        let index = self.runs.partition_point(|run| run.start < start);
        self.runs.insert(index, Run { start, len });

        // Merge forwards first, so the backward merge sees the whole
        // combined run and one `free` can never leave two adjacent
        // entries behind.
        if index + 1 < self.runs.len()
            && self.runs[index].start + self.runs[index].len == self.runs[index + 1].start
        {
            self.runs[index].len += self.runs[index + 1].len;
            self.runs.remove(index + 1);
        }
        if index > 0
            && self.runs[index - 1].start + self.runs[index - 1].len == self.runs[index].start
        {
            self.runs[index - 1].len += self.runs[index].len;
            self.runs.remove(index);
        }
    }

    /// Adds newly created space at the end of the buffer.
    fn extend(&mut self, start: u64, len: u64) {
        self.free(start, len);
    }

    fn total_free(&self) -> u64 {
        self.runs.iter().map(|run| run.len).sum()
    }

    #[cfg(test)]
    fn holes(&self) -> usize {
        self.runs.len()
    }
}

/// Where one chunk's geometry lives inside the shared buffers.
///
/// `capacity` rather than the used length, because that is what has to
/// go back to the free list: a mesh is written into the block it was
/// given, and a shorter mesh next time does not shrink the block.
#[derive(Debug, Clone, Copy, Default)]
pub struct Block {
    pub start: u64,
    pub capacity: u64,
}

/// The shared buffers, plus who owns which part of them.
pub struct Arena {
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    vertex_capacity: u64,
    index_capacity: u64,
    vertex_free: FreeList,
    index_free: FreeList,
    vertex_stride: u64,
    /// The largest buffer this device will make, in bytes. See the
    /// module header: growing past it is a validation panic, so it is
    /// carried here rather than looked up at the point of despair.
    max_bytes: u64,
    /// Whether a chunk has already been turned away for want of room.
    /// One line per session, not one per frame: a full arena refuses
    /// every chunk the player walks toward.
    refused: bool,
    /// Space given back, waiting out the frames the GPU might still be
    /// reading it in. See `free`.
    quarantine: Vec<(u64, Block, Block)>,
    frame: u64,
}

/// How big a buffer to ask for next, or `None` where the request cannot
/// be served at all.
///
/// Half again, then whatever the request needs, then the ceiling -- in
/// that order, so the ceiling wins. Everything is a *capacity in
/// elements*: `needed` is the total the buffer must hold (the caller
/// asks for `old + len`, since the free space it could not use may be
/// scattered), and `cap_elements` is the device's largest buffer in the
/// same unit, which is the caller's job to convert because vertices and
/// indices are different sizes.
///
/// `None` means the ceiling is real and this mesh does not fit under it.
/// It is not a failure to grow -- there is nowhere to grow to -- and the
/// caller turns the chunk away rather than asking again next frame.
///
/// **Half again rather than double, and it was double until the world
/// was measured.** A growth copies the whole buffer and waits for the
/// GPU twice, so the factor trades video memory against how many of
/// those a session pays for -- and doubling was spending the memory. The
/// benchmark world at render distance 24 (its game's world-cost test) streams
/// 119 MB of vertices and 40 MB of indices into the arena, and doubling
/// had grown the buffers to 160 and 64 by then: **224 MB on the card for
/// 159 MB of terrain**, the difference allocated and never drawn from.
/// Half again takes the same world to 135 and 54, **189 MB**, for one
/// more growth of each buffer -- three rather than two, once per
/// session, on a stream that is already landing a chunk at a time.
///
/// A quarter was worked through the same simulation and not taken: 122
/// and 49, 171 MB, for **five** growths of each buffer. That is eighteen
/// megabytes bought with four more copies of the biggest buffers in the
/// game, each with two waits on the GPU, and the eighteen are luck --
/// what a finer step saves depends on where this particular world's
/// terrain stops against the steps, while the extra copies are paid
/// every time.
///
/// Public, with the sizes below, so that a game can run its own world
/// through the same arithmetic: what the terrain costs is a fact about
/// the terrain, and only the game has one.
pub fn grown_capacity(old: u64, needed: u64, cap_elements: u64) -> Option<u64> {
    let wanted = (old + old / 2).max(needed).min(cap_elements);
    // Strictly bigger: a "growth" to the size it already is would spend
    // a buffer copy and two GPU waits to change nothing, and then be
    // asked for again on the very next chunk.
    (wanted > old && wanted >= needed).then_some(wanted)
}

/// How many frames a freed block waits before it can be handed out
/// again.
///
/// The renderer lets the CPU run up to two frames ahead of the GPU
/// (`desired_maximum_frame_latency`), so a chunk unloaded now may still
/// be referenced by command buffers that have not finished executing.
/// Writing another chunk's vertices over it while that is true puts one
/// chunk's geometry at another chunk's coordinates -- terrain stretched
/// into long leaning slabs, with the textures and lighting still
/// perfectly correct, because only the positions came from somewhere
/// else.
///
/// Three rather than two: the cost of being wrong is a rendering fault
/// that appears once a minute and cannot be reproduced on demand, and
/// the cost of one extra frame is that a few tens of kilobytes stay
/// reserved for another sixteenth of a second.
const QUARANTINE_FRAMES: u64 = 3;

/// Room for a world at a middling render distance before the first
/// growth: 2M vertices is 32 MB, and a chunk averages a few thousand.
///
/// Sized to make growth rare rather than impossible. Growing is correct
/// but it is not free -- it copies the whole buffer and waits for the
/// GPU twice -- and the cheapest growth is the one that never happens.
pub const INITIAL_VERTICES: u64 = 1 << 21;
pub const INITIAL_INDICES: u64 = 1 << 22;

/// The largest either buffer is allowed to become, whatever the driver
/// says it would accept.
///
/// A gigabyte. **The card's own answer turned out to be no answer at
/// all**: the GTX 1050 Ti this was measured on reports a
/// `max_buffer_size` of about sixteen petabytes -- the limit is a
/// formality in Vulkan, and the real wall is the four gigabytes of video
/// memory, which no limit mentions. Doubling toward that wall would end
/// in an allocation failure inside the driver, which is a crash with a
/// worse message than the one this replaced.
///
/// A gigabyte is eight times what a render distance of 24 actually uses
/// (measured: 167 MB of vertices), so nothing a player is likely to set
/// reaches it -- and a world that does gets chunks refused with a line
/// saying so, which is a thing to read rather than a thing to debug.
pub const MAX_ARENA_BYTES: u64 = 1 << 30;

/// The ceiling in force on this device: ours, or the driver's if it is
/// somehow lower. Public so the startup line and the arena cannot
/// disagree about the number.
pub fn ceiling(device: &wgpu::Device) -> u64 {
    device.limits().max_buffer_size.min(MAX_ARENA_BYTES)
}

impl Arena {
    pub fn new(device: &wgpu::Device, vertex_stride: u64) -> Self {
        // Start at 14 MiB instead of 56 MiB for phone terrain. Grow on
        // demand using the same allocator as large desktop worlds.
        #[cfg(target_os = "android")]
        return Self::with_capacity(device, vertex_stride, INITIAL_VERTICES / 4, INITIAL_INDICES / 4);
        #[cfg(not(target_os = "android"))]
        Self::with_capacity(device, vertex_stride, INITIAL_VERTICES, INITIAL_INDICES)
    }

    /// The same, sized explicitly. Public so a test can start it small
    /// enough that growing is the *first* thing that happens -- see
    /// `tests/arena_growth.rs`, which exists because the growth path is
    /// where this got it wrong.
    pub fn with_capacity(
        device: &wgpu::Device,
        vertex_stride: u64,
        vertices: u64,
        indices: u64,
    ) -> Self {
        // Asked of the device that will make the buffers, not of the
        // adapter and not written down: `GraphicsState::new` raises the
        // driver's limit where the card allows, and `MAX_ARENA_BYTES`
        // is what we are willing to spend of it.
        let max_bytes = ceiling(device);
        let vertex_buffer = make_buffer(
            device,
            "terrain vertex arena",
            vertices * vertex_stride,
            wgpu::BufferUsages::VERTEX,
        );
        let index_buffer = make_buffer(
            device,
            "terrain index arena",
            indices * 4,
            wgpu::BufferUsages::INDEX,
        );
        let mut vertex_free = FreeList::default();
        let mut index_free = FreeList::default();
        vertex_free.extend(0, vertices);
        index_free.extend(0, indices);
        Self {
            vertex_buffer,
            index_buffer,
            vertex_capacity: vertices,
            index_capacity: indices,
            vertex_free,
            index_free,
            vertex_stride,
            max_bytes,
            refused: false,
            quarantine: Vec::new(),
            frame: 0,
        }
    }

    /// Call once per frame, before anything is uploaded.
    ///
    /// Releases whatever has waited long enough. Everything else stays
    /// reserved -- see `QUARANTINE_FRAMES`.
    pub fn begin_frame(&mut self) {
        self.frame += 1;
        let frame = self.frame;
        let mut released = std::mem::take(&mut self.quarantine);
        released.retain(|&(freed_on, vertices, indices)| {
            if frame.saturating_sub(freed_on) < QUARANTINE_FRAMES {
                return true;
            }
            self.vertex_free.free(vertices.start, vertices.capacity);
            self.index_free.free(indices.start, indices.capacity);
            false
        });
        self.quarantine = released;
    }

    /// How many vertices and indices the arena currently holds room
    /// for. Used by the growth tests, which have to be sure the growth
    /// they are checking actually happened.
    #[cfg(test)]
    pub fn capacity(&self) -> (u64, u64) {
        (self.vertex_capacity, self.index_capacity)
    }

    /// Bytes of terrain the buffers hold, and bytes the buffers are:
    /// `(used, allocated)`, both buffers together.
    ///
    /// **For the F3 line, so the card's share can be read off a running
    /// game.** The gap between the two is what growing costs (see
    /// `grown_capacity`), and it was invisible: the only arena number the
    /// game ever printed was the size of a growth, once, at the moment
    /// it happened. Space waiting out its quarantine counts as used,
    /// which it is for those three frames.
    pub fn usage(&self) -> (u64, u64) {
        let used = (self.vertex_capacity - self.vertex_free.total_free()) * self.vertex_stride
            + (self.index_capacity - self.index_free.total_free()) * 4;
        let allocated = self.vertex_capacity * self.vertex_stride + self.index_capacity * 4;
        (used, allocated)
    }

    /// Writes one chunk's geometry in, returning where it went.
    ///
    /// Grows either buffer if it has to, which is why this needs the
    /// queue and the device rather than just the queue.
    ///
    /// `None` where the device's largest buffer is already in use and
    /// this mesh does not fit in what is free: the chunk is not drawn,
    /// and the caller keeps whatever it had before rather than a
    /// half-written mesh. See the module header.
    pub fn upload<V: bytemuck::Pod>(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        vertices: &[V],
        indices: &[u32],
    ) -> Option<(Block, Block)> {
        self.upload_inner(device, queue, vertices, indices, false)
    }

    /// Metal's virtual GPU can fetch the wrong chunk with a nonzero
    /// base vertex. Bake the offset once, not on every draw or frame.
    pub fn upload_terrain<V: bytemuck::Pod>(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        vertices: &[V],
        indices: &[u32],
    ) -> Option<(Block, Block)> {
        self.upload_inner(device, queue, vertices, indices, cfg!(target_os = "macos"))
    }

    fn upload_inner<V: bytemuck::Pod>(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        vertices: &[V],
        indices: &[u32],
        absolute: bool,
    ) -> Option<(Block, Block)> {
        let vertex_block = self.claim_vertices(device, queue, vertices.len() as u64)?;
        let Some(index_block) = self.claim_indices(device, queue, indices.len() as u64) else {
            // The vertices were claimed and nothing will be written into
            // them: hand them straight back, or the arena leaks a
            // chunk's worth of space every time this happens.
            self.free(vertex_block, Block::default());
            return None;
        };

        if !vertices.is_empty() {
            queue.write_buffer(
                &self.vertex_buffer,
                vertex_block.start * self.vertex_stride,
                bytemuck::cast_slice(vertices),
            );
        }
        if !indices.is_empty() {
            let rebased;
            let indices = if absolute && vertex_block.start != 0 {
                let base = vertex_block.start as u32;
                rebased = indices.iter().map(|i| base + i).collect::<Vec<_>>();
                &rebased[..]
            } else {
                indices
            };
            queue.write_buffer(
                &self.index_buffer,
                index_block.start * 4,
                bytemuck::cast_slice(indices),
            );
        }
        Some((vertex_block, index_block))
    }

    /// Hands a chunk's space back -- in a few frames' time.
    ///
    /// Not immediately, because "this chunk is no longer drawn" is a
    /// statement about the frame being built, not about the ones the GPU
    /// is still working through. See `QUARANTINE_FRAMES`.
    pub fn free(&mut self, vertex_block: Block, index_block: Block) {
        if vertex_block.capacity == 0 && index_block.capacity == 0 {
            return;
        }
        self.quarantine.push((self.frame, vertex_block, index_block));
    }

    /// Gives everything back at once, for a session ending.
    ///
    /// Safe without the wait because the caller is dropping every mesh
    /// in the world: nothing that could still be in flight will be drawn
    /// again, and the next frame starts from an empty map.
    pub fn release_all(&mut self) {
        for (_, vertices, indices) in std::mem::take(&mut self.quarantine) {
            self.vertex_free.free(vertices.start, vertices.capacity);
            self.index_free.free(indices.start, indices.capacity);
        }
    }

    fn claim_vertices(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        len: u64,
    ) -> Option<Block> {
        loop {
            if let Some(start) = self.vertex_free.alloc(len) {
                return Some(Block { start, capacity: len });
            }
            let old = self.vertex_capacity;
            let Some(wanted) = grown_capacity(old, old + len, self.max_bytes / self.vertex_stride)
            else {
                self.refuse("terrain vertex arena", old * self.vertex_stride);
                return None;
            };
            self.vertex_buffer = grow(
                device,
                queue,
                &self.vertex_buffer,
                "terrain vertex arena",
                old * self.vertex_stride,
                wanted * self.vertex_stride,
                wgpu::BufferUsages::VERTEX,
            );
            self.vertex_free.extend(old, wanted - old);
            self.vertex_capacity = wanted;
        }
    }

    fn claim_indices(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        len: u64,
    ) -> Option<Block> {
        loop {
            if let Some(start) = self.index_free.alloc(len) {
                return Some(Block { start, capacity: len });
            }
            let old = self.index_capacity;
            let Some(wanted) = grown_capacity(old, old + len, self.max_bytes / 4) else {
                self.refuse("terrain index arena", old * 4);
                return None;
            };
            self.index_buffer = grow(
                device,
                queue,
                &self.index_buffer,
                "terrain index arena",
                old * 4,
                wanted * 4,
                wgpu::BufferUsages::INDEX,
            );
            self.index_free.extend(old, wanted - old);
            self.index_capacity = wanted;
        }
    }

    /// Says once that the world is bigger than the card's largest
    /// buffer, and names the lever: this is a render-distance problem,
    /// and a player who is told that can fix it in ten seconds.
    fn refuse(&mut self, label: &str, bytes: u64) {
        if self.refused {
            return;
        }
        self.refused = true;
        println!(
            "{label} is full at {} MB, which is this device's largest buffer -- \
             far chunks will not be drawn. Lower the render distance.",
            bytes / (1024 * 1024)
        );
    }
}

fn make_buffer(
    device: &wgpu::Device,
    label: &str,
    size: u64,
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        // COPY_SRC as well as COPY_DST: growing copies the old buffer
        // into the new one, and the old one is the source.
        usage: usage | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    })
}

/// A bigger buffer with the old contents at the same offsets.
fn grow(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    old: &wgpu::Buffer,
    label: &str,
    old_bytes: u64,
    new_bytes: u64,
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    println!("terrain arena grew: {label} {old_bytes} -> {new_bytes} bytes");

    // Everything already written this frame goes into the old buffer
    // *first*.
    //
    // `write_buffer` does not write anything: it stages the data against
    // the buffer it was given and applies it at the next submit. Growing
    // replaces that buffer, so any chunk uploaded earlier in this frame
    // has its data staged against a buffer that is about to be thrown
    // away -- the copy below carries across a region those chunks were
    // never written into, and what the GPU then draws from their offsets
    // is whatever the driver left there. On screen that is terrain
    // stretched into long leaning slabs, because uninitialised bytes
    // read as arbitrary float positions.
    //
    // An empty *command buffer*, not an empty submit: a submit with
    // nothing in it is entitled to do nothing at all, staged writes
    // included, and the first attempt at this fix -- which passed an
    // empty iterator -- left the corruption exactly where it was.
    // Waiting afterwards removes the last of the doubt: by the time
    // `poll` returns, everything queued against the old buffer has
    // actually happened.
    //
    // Both cost real time, and both are paid two or three times in the
    // life of a world rather than per frame.
    let flush = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("arena flush"),
    });
    queue.submit(std::iter::once(flush.finish()));
    device.poll(wgpu::Maintain::Wait);

    let fresh = make_buffer(device, label, new_bytes, usage);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("arena growth"),
    });
    encoder.copy_buffer_to_buffer(old, 0, &fresh, 0, old_bytes);
    queue.submit(std::iter::once(encoder.finish()));
    // ...and the copy has to be finished before anything is written
    // into the new buffer, or the copy would land on top of it.
    device.poll(wgpu::Maintain::Wait);
    fresh
}

#[cfg(test)]
#[path = "arena_tests.rs"]
mod tests;

/// The arena against a real GPU.
///
/// Everything above can be unit-tested except the one thing that went
/// wrong, which was not arithmetic: `Queue::write_buffer` does not write
/// anything, it *stages* the data against the buffer it was handed and
/// applies it at the next submit. Growing replaces that buffer, so every
/// chunk uploaded earlier in the same frame had its data staged against
/// a buffer that was about to be thrown away, and the copy into the new
/// one carried across a region those chunks had never been written into.
///
/// What the player saw was terrain stretched into long leaning slabs:
/// the block those vertices sat in still held the *previous* occupant's
/// geometry, which is why the textures and the lighting looked right and
/// only the positions were wrong. The free-list arithmetic was correct
/// throughout, and no amount of testing it would have found this.
///
/// So these do the only thing that could: write real data, force a
/// growth, read the buffer back off the GPU and check that what went in
/// is still there.
///
/// They need an adapter. On a machine without one -- a CI runner with no
/// GPU -- they say so and pass, because the alternative is a suite that
/// cannot be run at all in the place it is most wanted.
#[cfg(test)]
#[path = "arena_gpu_tests.rs"]
mod gpu_tests;

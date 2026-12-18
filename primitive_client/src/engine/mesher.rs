//! Off-thread chunk meshing.
//!
//! ## Why
//!
//! Meshing a chunk costs ~14 ms in a debug build. It used to run on the
//! main thread under a 4 ms budget, which the budget could not actually
//! enforce -- the check happens *between* chunks, so a single chunk
//! blew straight through it. The result was exactly the reported
//! symptom: frame times that swing between fine and terrible depending
//! on whether the frame happened to mesh anything.
//!
//! It also made breaking a block feel broken. The edit marked the chunk
//! dirty, the chunk went to the back of a queue that could be a hundred
//! deep during terrain streaming, and the rebuild landed seconds later.
//!
//! ## Split
//!
//! The main thread does the cheap part: filling a `Neighbourhood` (324
//! column lookups -- the chunk plus one block of padding, blocks and
//! light). Worker threads do the expensive part: iterating half a
//! million cells to emit faces, light and ambient occlusion.
//!
//! ## Buffers go round, not away
//!
//! Both the neighbourhood (~60 KB) and the output vertex/index buffers
//! travel to the worker and come back, and the main thread keeps them in
//! a pool. Nothing is allocated per chunk in the steady state; without
//! this, meshing at a few chunks per second would churn megabytes.
//!
//! ## Priority
//!
//! Player edits are submitted ahead of streaming work. A chunk the
//! player just changed is the one they're looking at.

use std::collections::VecDeque;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};

use primitive_shared::types::ChunkPos;

use primitive_shared::lighting::compute_isolated;
use primitive_shared::packed::{PackedChunk, PackedLight};
use primitive_shared::worldgen::WorldGen;

use crate::engine::mesh::{build_mesh, MeshBuffers, Neighbourhood};
use crate::engine::texture::FaceLayers;

enum Job {
    Mesh {
        pos: ChunkPos,
        /// The chunk's edit counter when this snapshot was taken.
        version: u64,
        /// How coarsely to mesh it: 0 is block for block, and anything
        /// above that is `lod::coarsen` run over the snapshot first.
        /// Carried with the job rather than worked out here because it
        /// is a fact about where the player was standing when the job
        /// was made, and the player has moved by the time it is run.
        lod: u8,
        /// How much that coarse chunk may give up -- the player's
        /// setting, carried with the job for the reason `lod` is: a
        /// worker has no settings, and a job that lands after the
        /// player changed them must still be the job that was
        /// submitted. See `lod::Quality`.
        quality: crate::engine::lod::Quality,
        cache: Box<Neighbourhood>,
        /// Boxed for the same reason the cache is: the buffers carry a
        /// dozen vectors' worth of headers now that the solid range is
        /// filed by direction, and a job should be a handful of words.
        out: Box<MeshBuffers>,
        /// The world's own generator, for the climate that colours
        /// foliage. Carried per job rather than held by the worker
        /// because the seed only arrives with the handshake, and
        /// reconnecting to a different world has to change it.
        world: Arc<WorldGen>,
    },
    /// Light a chunk in isolation. Pure computation over the chunk's
    /// blocks -- the expensive half of chunk integration, and the half
    /// that doesn't touch the shared light map.
    ///
    /// The chunk is shared rather than copied: this runs once per chunk
    /// as terrain streams, and nothing here writes to it.
    Light {
        pos: ChunkPos,
        chunk: Arc<PackedChunk>,
    },
}

pub enum Finished {
    Mesh {
        pos: ChunkPos,
        version: u64,
        buffers: Box<MeshBuffers>,
        cache: Box<Neighbourhood>,
    },
    Light {
        pos: ChunkPos,
        /// Packed on the worker, so landing it is a hash insert and the
        /// seam pass rather than a walk of 64 KB on the main thread.
        /// Boxed so the sixteen section headers do not make every mesh
        /// result that shares this enum a quarter of a kilobyte bigger.
        data: Box<PackedLight>,
    },
}

pub struct Mesher {
    jobs: Sender<Job>,
    finished: Receiver<Finished>,
    /// Boxed, and clippy is wrong about it here: the *point* is that a
    /// `Neighbourhood` keeps its address while it travels to a worker
    /// and back, so the pool hands out the same allocation rather than
    /// moving 60 KB into and out of a vector every time a chunk is
    /// meshed.
    #[allow(clippy::vec_box)]
    cache_pool: Vec<Box<Neighbourhood>>,
    #[allow(clippy::vec_box)]
    buffer_pool: Vec<Box<MeshBuffers>>,
    in_flight: usize,
    lighting_in_flight: usize,
    /// Results the workers have handed back and the frame has not
    /// landed yet.
    ///
    /// **A queue rather than a batch, because landing one is not
    /// cheap.** Taking a result off the channel costs a pointer move;
    /// *using* one means uploading a mesh to the card or reconciling a
    /// chunk's light with its neighbours', and a burst of forty in a
    /// frame is a frame the player feels. The channel is still drained
    /// eagerly -- a worker must never block on a full queue -- and what
    /// comes out waits here until there is frame time to spend on it.
    /// See `Mesher::drain` and the budget in `collect_worker_results`.
    pending: VecDeque<Finished>,
    workers: usize,
    /// The generator for the world currently being played, shared with
    /// every job in flight. See `set_world`.
    world: Arc<WorldGen>,
    /// How thick the meadow of the world being played grows. See
    /// `set_meadow`.
    meadow: crate::engine::meadow::Density,
}

impl Mesher {
    /// `configured` is the thread count from settings; 0 means "decide
    /// automatically".
    pub fn new(layers: FaceLayers, configured: usize) -> Self {
        // Use the whole machine. One core is left for the main thread,
        // which still renders, runs physics and drives the network -- on
        // an 8-core box that's 7 workers rather than the 4 this used to
        // cap at. The cap existed out of caution about idle threads
        // holding pooled buffers; the pools are bounded per worker
        // instead, which is the direct fix for that concern.
        let workers = if configured > 0 {
            configured.clamp(1, 64)
        } else {
            std::thread::available_parallelism()
                .map(|n| n.get().saturating_sub(1).max(1))
                .unwrap_or(1)
        };

        // Outstanding jobs and retained mesh buffers both scale with this
        // count. Mobile GPU allocations compete for the same physical RAM.
        #[cfg(target_os = "android")]
        let workers = workers.min(2);
        let (job_tx, job_rx) = channel::<Job>();
        let (done_tx, done_rx) = channel::<Finished>();
        let job_rx = Arc::new(Mutex::new(job_rx));

        for index in 0..workers {
            let job_rx = Arc::clone(&job_rx);
            let done_tx = done_tx.clone();
            let layers = layers.clone();
            std::thread::Builder::new()
                .name(format!("primitive-mesher-{index}"))
                .spawn(move || loop {
                    // Hold the lock only long enough to take a job, not
                    // for the meshing itself -- otherwise the workers
                    // would serialise on each other.
                    let job = {
                        let guard = job_rx.lock().unwrap_or_else(|e| e.into_inner());
                        guard.recv()
                    };
                    let Ok(job) = job else {
                        break; // main thread went away
                    };

                    let result = match job {
                        Job::Mesh {
                            pos,
                            version,
                            lod,
                            quality,
                            mut cache,
                            mut out,
                            world,
                        } => {
                            // The whole of the detail level, right
                            // here: a coarser chunk is the same mesher
                            // run over a blockier copy of the world.
                            // See `engine::lod`.
                            crate::engine::lod::coarsen(&mut cache, lod, quality);
                            build_mesh(pos, &cache, &layers, &world, &mut out);
                            Finished::Mesh {
                                pos,
                                version,
                                buffers: out,
                                cache,
                            }
                        }
                        Job::Light { pos, chunk } => Finished::Light {
                            pos,
                            // Decoded, lit and packed again, all on this
                            // thread. The isolated pass is written for a
                            // flat array and is a hundred times the cost
                            // of making one; packing its result here is
                            // what keeps the frame from walking the
                            // whole of it to find the sky.
                            data: Box::new(PackedLight::pack(&compute_isolated(&chunk.to_blocks()))),
                        },
                    };

                    if done_tx.send(result).is_err() {
                        break;
                    }
                })
                .expect("failed to spawn mesher thread");
        }

        println!("chunk meshing and lighting on {workers} worker thread(s)");

        Self {
            jobs: job_tx,
            finished: done_rx,
            cache_pool: Vec::new(),
            buffer_pool: Vec::new(),
            in_flight: 0,
            lighting_in_flight: 0,
            pending: VecDeque::new(),
            workers,
            // Replaced by `set_world` as soon as a handshake names the
            // real seed. Until then nothing has been submitted, so the
            // placeholder never colours anything.
            world: Arc::new(WorldGen::new(0)),
            meadow: crate::engine::meadow::Density::default(),
        }
    }

    pub fn workers(&self) -> usize {
        self.workers
    }

    /// Points the workers at the world now being played.
    ///
    /// Jobs already in flight keep the generator they were sent with,
    /// which is the right answer: they are meshing chunks of the world
    /// that generator describes, and the results are thrown away on
    /// disconnect anyway.
    pub fn set_world(&mut self, world: WorldGen) {
        self.world = Arc::new(world);
    }

    /// The world's meadow (`Welcome::grass`), learned with its generator.
    ///
    /// **Here, beside the generator, rather than in the settings**, because
    /// it is a fact about the world the mesher is building and not about the
    /// player: it was a graphics step until the owner asked for it to be
    /// chosen once, when the world is made, and a value parked in the
    /// settings would be written into the player's file and carried into the
    /// next world they open.
    pub fn set_meadow(&mut self, density: crate::engine::meadow::Density) {
        self.meadow = density;
    }

    pub fn meadow(&self) -> crate::engine::meadow::Density {
        self.meadow
    }

    /// Mesh jobs the workers haven't returned yet.
    pub fn in_flight(&self) -> usize {
        self.in_flight
    }

    /// Lighting jobs outstanding.
    pub fn lighting_in_flight(&self) -> usize {
        self.lighting_in_flight
    }

    /// A scratch neighbourhood to fill, taken from the pool.
    pub fn take_cache(&mut self) -> Box<Neighbourhood> {
        self.cache_pool
            .pop()
            .unwrap_or_else(|| Box::new(Neighbourhood::default()))
    }

    /// Hands a filled neighbourhood to a worker.
    /// `version` is the chunk's edit counter at the moment the snapshot
    /// was taken; it comes back with the result so the caller can throw
    /// away a mesh that the world has since moved past. **A change of
    /// detail level bumps that counter too** -- see
    /// `lib::restripe_detail_levels` -- so a job overtaken by the player
    /// walking is thrown away by the machinery that already existed for
    /// a job overtaken by an edit.
    pub fn submit(
        &mut self,
        pos: ChunkPos,
        version: u64,
        lod: u8,
        quality: crate::engine::lod::Quality,
        cache: Box<Neighbourhood>,
    ) {
        let out = self.buffer_pool.pop().unwrap_or_default();
        if self
            .jobs
            .send(Job::Mesh {
                pos,
                version,
                lod,
                quality,
                cache,
                out,
                world: Arc::clone(&self.world),
            })
            .is_ok()
        {
            self.in_flight += 1;
        }
    }

    /// Queues the pure half of lighting a newly arrived chunk.
    pub fn submit_lighting(&mut self, pos: ChunkPos, chunk: Arc<PackedChunk>) {
        if self.jobs.send(Job::Light { pos, chunk }).is_ok() {
            self.lighting_in_flight += 1;
        }
    }

    /// Collects whatever the workers have finished. Never blocks.
    // Not a `while let`: the two error arms mean different things (empty
    // now, and gone for good) and both end the loop, which is exactly
    // what a `match` says and a `while let` hides.
    #[allow(clippy::while_let_loop)]
    /// Takes everything the workers have finished off the channel.
    ///
    /// **Draining and using are two different things, and this is only
    /// the first.** The channel is emptied every frame whatever else is
    /// happening, because a worker that cannot hand its result back is a
    /// worker that stops working. What comes out goes on `pending` and
    /// waits for `take_pending` to have frame time for it.
    ///
    /// `nearest` is where the player is standing. Results are ordered by
    /// how close they are to it, which does two things at once: terrain
    /// fills in outward from the player instead of in the arbitrary
    /// order six worker threads happened to finish in, and the chunk the
    /// player *just edited* -- which is by definition the one they are
    /// standing in -- can never be stuck behind forty chunks of
    /// streaming. Without that, budgeting this phase would make breaking
    /// a block feel slower than not budgeting it.
    pub fn drain(&mut self, nearest: ChunkPos) {
        let before = self.pending.len();
        loop {
            match self.finished.try_recv() {
                Ok(finished) => {
                    match &finished {
                        Finished::Mesh { .. } => {
                            self.in_flight = self.in_flight.saturating_sub(1)
                        }
                        Finished::Light { .. } => {
                            self.lighting_in_flight = self.lighting_in_flight.saturating_sub(1)
                        }
                    }
                    self.pending.push_back(finished);
                }
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            }
        }
        // Only when something arrived, and only when there is enough of
        // a queue for the order to matter. Sorting two items by distance
        // every frame would be work spent deciding nothing.
        if self.pending.len() != before && self.pending.len() > 2 {
            self.reorder_pending(nearest);
        }
    }

    /// Puts the queue in nearest-first order.
    ///
    /// Split out of `drain` so it can be called -- and tested -- on its
    /// own. `sort_by_key` is stable, so results the same distance away
    /// keep the order the workers finished them in.
    pub fn reorder_pending(&mut self, nearest: ChunkPos) {
        self.pending.make_contiguous().sort_by_key(|f| {
            let pos = match f {
                Finished::Mesh { pos, .. } | Finished::Light { pos, .. } => *pos,
            };
            let (dx, dz) = (pos.x - nearest.x, pos.z - nearest.z);
            // Squared, and an integer: chunk coordinates are whole
            // numbers and this only ever decides an order.
            (dx * dx + dz * dz) as u64
        });
    }

    /// The next result to land, nearest the player first.
    pub fn take_pending(&mut self) -> Option<Finished> {
        self.pending.pop_front()
    }

    /// How many results are waiting for frame time.
    ///
    /// Read by the F3 panel: a queue that only grows is a budget set too
    /// low for the machine, and that is worth being able to see.
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    /// Returns a finished job's memory to the pool, after the caller has
    /// uploaded the mesh to the GPU.
    pub fn recycle(&mut self, cache: Box<Neighbourhood>, mut buffers: Box<MeshBuffers>) {
        // Cap the pools: a burst shouldn't leave a permanently inflated
        // memory footprint.
        if self.cache_pool.len() < self.workers * 2 {
            self.cache_pool.push(cache);
        }
        if self.buffer_pool.len() < self.workers * 2 {
            buffers.clear();
            self.buffer_pool.push(buffers);
        }
    }
}

#[cfg(test)]
#[path = "mesher_tests.rs"]
mod tests;

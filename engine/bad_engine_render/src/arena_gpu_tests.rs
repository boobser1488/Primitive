use super::{Arena, QUARANTINE_FRAMES};

/// **What the F3 line says the arena costs is what it holds.** Used
/// is what has been written and not yet given back -- including space
/// still waiting out its quarantine, which the GPU may be reading --
/// and allocated is the size of the two buffers, whatever is in them.
#[test]
fn usage_counts_what_was_written_and_what_the_buffers_are() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping the arena usage test");
        return;
    };
    let mut arena = Arena::with_capacity(device, 4, 64, 64);
    let allocated = 64 * 4 + 64 * 4;
    assert_eq!(arena.usage(), (0, allocated));

    let data: Vec<u32> = (0..40).collect();
    let (vertices, indices) = arena.upload(device, queue, &data, &data).expect("room");
    assert_eq!(arena.usage(), (40 * 4 + 40 * 4, allocated));

    arena.free(vertices, indices);
    assert_eq!(arena.usage().0, 40 * 4 + 40 * 4, "quarantined space was reported free");
    for _ in 0..QUARANTINE_FRAMES {
        arena.begin_frame();
    }
    assert_eq!(arena.usage(), (0, allocated));
}


/// The one shared device. See `device::test_gpu` for why every test
/// borrows the same one instead of making its own.
fn gpu() -> Option<&'static (wgpu::Device, wgpu::Queue)> {
    crate::device::test_gpu()
}

/// Reads `count` u32s back from a buffer.
fn read_back(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    offset: u64,
    count: usize,
) -> Vec<u32> {
    let bytes = (count * 4) as u64;
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_buffer_to_buffer(buffer, offset, &staging, 0, bytes);
    queue.submit(std::iter::once(encoder.finish()));

    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = tx.send(result);
    });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().expect("map never completed").expect("map failed");
    let data = slice.get_mapped_range();
    let out: Vec<u32> = bytemuck::cast_slice(&data).to_vec();
    drop(data);
    staging.unmap();
    out
}

#[test]
fn what_was_written_before_a_growth_is_still_there_after_it() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping the arena growth test");
        return;
    };

    // Deliberately too small to hold both uploads, so the second one
    // has to grow the buffers. Four bytes a "vertex" keeps the
    // arithmetic in the test obvious.
    let mut arena = Arena::with_capacity(device, 4, 64, 64);

    // Two uploads in a row with no submit between them -- which is
    // exactly what a frame of streaming terrain does, and exactly the
    // case that used to lose the first one.
    let first: Vec<u32> = (0..40).map(|i| 0xA000_0000 + i).collect();
    let second: Vec<u32> = (0..40).map(|i| 0xB000_0000 + i).collect();

    let before = arena.capacity();
    let (a_vertices, a_indices) =
        arena.upload(device, queue, &first, &first).expect("room for the first upload");
    let (b_vertices, b_indices) =
        arena.upload(device, queue, &second, &second).expect("room for the second upload");

    assert!(
        arena.capacity().0 > before.0 && arena.capacity().1 > before.1,
        "the second upload did not grow the arena, so this proves nothing"
    );
    assert_ne!(
        a_vertices.start, b_vertices.start,
        "two uploads landed in the same place"
    );

    let read_a = read_back(device, queue, &arena.vertex_buffer, a_vertices.start * 4, 40);
    assert_eq!(
        read_a, first,
        "the first upload was lost when the arena grew under it"
    );
    let read_b = read_back(device, queue, &arena.vertex_buffer, b_vertices.start * 4, 40);
    assert_eq!(read_b, second, "the upload that caused the growth was lost");

    // ...and the same for the index buffer, which grows independently.
    let read_a = read_back(device, queue, &arena.index_buffer, a_indices.start * 4, 40);
    assert_eq!(read_a, first, "the first upload's indices were lost");
    let read_b = read_back(device, queue, &arena.index_buffer, b_indices.start * 4, 40);
    assert_eq!(read_b, second, "the growing upload's indices were lost");
}

#[test]
fn a_run_of_uploads_across_several_growths_all_survive() {
    let Some((device, queue)) = gpu() else {
        println!("no GPU adapter on this machine; skipping the arena growth test");
        return;
    };

    // Small enough that this grows repeatedly, the way a world streaming
    // in for the first time does.
    let mut arena = Arena::with_capacity(device, 4, 32, 32);
    let mut placed = Vec::new();
    for chunk in 0..24u32 {
        let data: Vec<u32> = (0..16).map(|i| (chunk << 16) | i).collect();
        let (vertices, _) = arena
            .upload(device, queue, &data, &data)
            .expect("the arena is nowhere near this device's largest buffer");
        placed.push((vertices.start, data));
    }

    for (start, expected) in placed {
        let got = read_back(device, queue, &arena.vertex_buffer, start * 4, expected.len());
        assert_eq!(got, expected, "an upload at {start} did not survive");
    }
}

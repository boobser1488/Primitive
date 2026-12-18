use super::*;

/// The bytes one attribute of a format takes on the card.
fn width(format: wgpu::VertexFormat) -> u64 {
    format.size()
}

/// Each attribute starts where the one before it ended and the last ends
/// at the struct's end: what a `#[repr(C)]` struct of plain fields and an
/// `vertex_attr_array!` over the same fields both promise, and what is
/// broken the day a field is added to one and not the other -- the card
/// then reads every vertex after the first a few bytes askew.
fn tiles(name: &str, attributes: &[wgpu::VertexAttribute], stride: usize) {
    let mut at = 0;
    for attribute in attributes {
        assert_eq!(attribute.offset, at, "{name}: location {} starts at {} and not at {at}", attribute.shader_location, attribute.offset);
        at += width(attribute.format);
    }
    assert_eq!(at, stride as u64, "{name}: the attributes cover {at} bytes of a {stride}-byte vertex");
}

#[test]
fn every_format_s_attributes_tile_its_struct_without_a_gap_or_an_overlap() {
    tiles("ActorVertex", &ActorVertex::ATTRS, std::mem::size_of::<ActorVertex>());
    tiles("HandVertex", &HandVertex::ATTRS, std::mem::size_of::<HandVertex>());
    tiles("OverlayVertex", &OVERLAY_ATTRS, std::mem::size_of::<OverlayVertex>());
    tiles("ItemVertex", &ItemVertex::ATTRS, std::mem::size_of::<ItemVertex>());
    assert_eq!(ActorVertex::layout().array_stride, std::mem::size_of::<ActorVertex>() as u64);
    assert_eq!(HandVertex::layout().array_stride, std::mem::size_of::<HandVertex>() as u64);
}

/// The terrain's three attributes fill its twenty bytes without a gap, and
/// skip location 2, which is the instance's chunk offset.
#[test]
fn the_terrain_vertex_is_twenty_bytes_and_leaves_location_two_to_the_chunk_offset() {
    tiles("terrain", &TERRAIN_ATTRS, TERRAIN_STRIDE as usize);
    assert_eq!(terrain_layout().array_stride, 20);
    let locations: Vec<u32> = TERRAIN_ATTRS.iter().chain(TERRAIN_INSTANCE_ATTRS.iter()).map(|a| a.shader_location).collect();
    assert_eq!(locations, [0, 1, 3, 2]);
    assert_eq!(terrain_instance_layout().step_mode, wgpu::VertexStepMode::Instance);
}

/// **A corner with no picture can never be mistaken for one with a
/// picture**: the figure's sentinel is outside the sheet (the hand's is
/// held above every layer an atlas can have at compile time, beside it).
#[test]
fn the_no_picture_sentinels_are_outside_every_picture_there_can_be() {
    let flat = ActorVertex::flat([1.0, 2.0, 3.0], [0.5; 3], [0.0, 1.0, 0.0]);
    assert!(flat.uv.iter().all(|&c| c < 0.0), "a flat corner reads a picture at {:?}", flat.uv);
    assert_eq!(flat.light, OPEN_AIR);
}

/// The overlay's shader takes exactly the overlay's two inputs, at the
/// locations `OVERLAY_ATTRS` gives them.
#[test]
fn the_overlay_shader_compiles_and_reads_the_overlay_vertex() {
    let module = naga::front::wgsl::parse_str(OVERLAY_WGSL).expect("overlay.wgsl parses");
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .expect("overlay.wgsl validates");
    let source = OVERLAY_WGSL.replace("\r\n", "\n");
    assert!(source.contains("@location(0) position: vec2<f32>"));
    assert!(source.contains("@location(1) color: vec4<f32>"));
    assert!(!source.contains("@location(2)"), "the overlay's shader reads an input its vertex does not have");
}

// ---------------------------------------------------------------------
// **Блеск блоков** (`engine::shine`): appended to the terrain shader only
// when the row is on, so a frame with it off is compiled from the file's
// own text. Drawn after the screen's copy (`engine::reflection`), over the
// solid and cut-out ranges of the chunks that hold a shiny picture, on the depth the
// solid pass laid. `shine_material` is generated after this text from the
// atlas's layers (`shine::material_function`).
// ---------------------------------------------------------------------

// **How far a shine fades with its ray's guess.** Where the screen's ray
// leaves the frame, nothing is known of what the face mirrors; a face that
// looks up at open sky mirrors the sky, and one that looks along the ground
// mirrors whatever stands round it, which the frame does not hold. So the
// sky stands in only for rays that climb: nothing at the horizon, all of it
// by this sine of the climb.
const SHINE_SKY_CLIMB: f32 = 0.3;

// **How far off its face the ray starts**, in blocks along the normal: the
// face is in the picture the ray marches, and a ray begun on it meets its
// own face in the first step at a grazing look.
const SHINE_LIFT: f32 = 0.02;

// **A face of the grid is one of six directions**, and a normal worked out
// from the screen's derivatives is that direction to within a rounding; it
// is snapped to it past this cosine, so a frozen lake mirrors one flat
// plane rather than a plane that wobbles by a pixel's arithmetic. A model's
// turned box falls short of it and keeps its own.
const SHINE_SNAP: f32 = 0.995;

@fragment
fn fs_shine(in: VertexOutput) -> @location(0) vec4<f32> {
    // The face's plane, from how the cell point moves across the screen --
    // first, in uniform control flow, before anything is thrown away.
    // `shade_cell` is the fragment's place stepped half a block into its
    // face, a constant offset over a face, so its derivatives lie in it.
    let across = dpdx(in.shade_cell);
    let down = dpdy(in.shade_cell);
    let material = shine_material(in.tex_layer);
    if (material.z <= 0.0 || globals.texture_params.w > 0.5) {
        discard;
    }
    // The fragment, from its depth: the point the solid pass drew here.
    let size = vec2<f32>(textureDimensions(water_scene));
    let ndc = vec2<f32>(in.clip_position.x / size.x * 2.0 - 1.0, 1.0 - in.clip_position.y / size.y * 2.0);
    let unprojected = globals.inv_view_proj * vec4<f32>(ndc, in.clip_position.z, 1.0);
    let at = unprojected.xyz / unprojected.w;
    let eye = globals.camera_pos.xyz;
    let look = normalize(at - eye);
    var normal = normalize(cross(across, down));
    if (dot(normal, look) > 0.0) {
        normal = -normal;
    }
    let axis = abs(normal);
    if (max(axis.x, max(axis.y, axis.z)) > SHINE_SNAP) {
        normal = select(select(vec3<f32>(0.0, 0.0, sign(normal.z)), vec3<f32>(0.0, sign(normal.y), 0.0), axis.y >= axis.z),
                        vec3<f32>(sign(normal.x), 0.0, 0.0), axis.x >= axis.y && axis.x >= axis.z);
    }
    let facing = clamp(dot(normal, -look), 0.0, 1.0);
    let mirrored = reflect(look, normal);

    // What the face mirrors: the screen's ray first, as the water's lid
    // marches it (`water_screen`), and where it finds nothing the sky -- the
    // frame's own where the frame holds it, the dome's elsewhere.
    water_open = 0.0;
    let seen = water_screen(at + normal * SHINE_LIFT, mirrored);
    let framed = water_frame_sky(mirrored);
    // The dome is drawn ungraded (`fs_sky_dome`) and this is blended over a
    // graded frame, so it is graded here; the frame's own sky already is.
    let dome = grade(textureSampleLevel(water_sky, water_linear, reflection_dome_uv(mirrored), 0.0).rgb);
    let sky = mix(dome, framed.rgb, framed.a);
    // Open to the sky as the face is: a frozen pond under a roof mirrors no
    // sky it cannot see. The baked sky level, squared, as the light's own
    // floor falls.
    let open = in.light_terms.x * in.light_terms.x;
    var sky_share = smoothstep(0.0, SHINE_SKY_CLIMB, mirrored.y);
    if (water_open > 0.5) {
        sky_share = 1.0;
    }
    sky_share = sky_share * open;
    var colour = mix(sky, seen.rgb, seen.a);
    let known = seen.a + (1.0 - seen.a) * sky_share;

    // Fresnel: Schlick, its ceiling taken down by the roughness, so a rough
    // face never turns into a mirror at the horizon however flat it is seen.
    let metal = material.w > 0.5;
    var f0 = vec3<f32>(material.x);
    if (metal) {
        // The picture's own colour, from its coarsest mip -- one fetch at a
        // fixed level, legal past the discard -- held at its brightest
        // channel, so copper mirrors red-gold and not darker than it is.
        let mean = textureSampleLevel(block_textures, block_sampler, in.uv, i32(in.tex_layer), 16.0).rgb;
        let tint = mean / max(max(mean.r, max(mean.g, mean.b)), 1e-3);
        colour = colour * tint;
        f0 = f0 * tint;
    }
    let ceiling = max(vec3<f32>(1.0 - material.y), f0);
    let grazing = pow(1.0 - facing, 5.0);
    let fresnel = f0 + (ceiling - f0) * grazing;
    var share = dot(fresnel, vec3<f32>(0.2126, 0.7152, 0.0722)) * material.z * (1.0 - 0.5 * material.y) * known;

    // Into the fog as the face itself goes (`shade_lit_sky`): a shine on a
    // face the fog has taken would be a bright patch in the haze.
    if (globals.extra.w > 0.5) {
        let fog_start = globals.fog_params.x;
        let fog_end = max(globals.fog_params.y, fog_start + 1.0);
        let t = clamp((in.view_distance - fog_start) / (fog_end - fog_start), 0.0, 1.0);
        share = share * (1.0 - t * t);
    }
    return vec4<f32>(colour, clamp(share, 0.0, 1.0));
}

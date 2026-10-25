// **The water lid as it shipped before it was a surface over a volume**:
// the branch of `shade_lit_sky` that `engine::opt::water_as_before` puts
// back in place of the one between the "water lid" lines of shader.wgsl,
// for `PRIMITIVE_OPT_WATER_LOOK=0`. Verbatim, comments and all, so the
// before of a picture or a timing is the shader that shipped and not a
// reconstruction of it. Not a module: a piece of one, never compiled alone.
    if (WATER_REFLECT > 0u && in.translucent != 0u && (in.mottled & UPWARD_BIT) != 0u && globals.extra.z < 0.5) {
        // `shade_cell` sits half a block under the face, as the alpha below
        // has to put back for the same reason.
        let ray = in.shade_cell + vec3<f32>(0.0, 0.5, 0.0) - globals.camera_pos.xyz;
        let steep = clamp(abs(ray.y) / max(in.view_distance, 0.001), 0.0, 1.0);
        // Schlick over water's own reflectance at normal incidence.
        let grazing = 1.0 - steep;
        let g2 = grazing * grazing;
        let mirrored = vec3<f32>(ray.x, -ray.y, ray.z);
        // The plain step mirrors the horizon's colour and nothing round
        // the sun: `glow_over` is the dearer half of the sky term.
        var sky_seen = globals.fog_color.rgb;
        if (WATER_REFLECT >= 2u) {
            sky_seen = glow_over(globals.fog_color.rgb, mirrored);
        }
        let schlick = WATER_F0 + (1.0 - WATER_F0) * g2 * g2 * grazing;
        color = mix(color, sky_seen, schlick * WATER_SHEEN);
        // ...and the sun itself, where the mirrored ray points at it. Two
        // squarings and a cube rather than a `pow`, the way `glow_over`
        // shapes its halo.
        let facing = max(dot(mirrored, -globals.sun.xyz), 0.0) * inverseSqrt(dot(mirrored, mirrored) + 1e-8);
        let f2 = facing * facing;
        let f8 = f2 * f2 * f2 * f2;
        let f24 = f8 * f8 * f8;
        // **Through the same Fresnel as the sky, and through its own
        // ceiling.** The sun is part of what the surface reflects, so it
        // obeys the same curve: two per cent of it straight down and
        // nearly all of it along. Added on its own it was a white disc on
        // the water under the sun whatever the angle, which reads as a
        // lens artefact rather than as a sun path -- and a pond looked
        // straight into had a lamp in it.
        //
        // The *ceiling* is its own, though, and it used to be `WATER_SHEEN`
        // as well. That was fine while the two wanted the same number and
        // wrong the moment the sky's wash came down: a highlight is a
        // highlight, and nobody complained about the highlight.
        if (WATER_REFLECT >= 2u) {
            color = color + globals.sun_color.rgb * (globals.sun.w * WATER_GLITTER * schlick * f24 * f24);
        }
    }


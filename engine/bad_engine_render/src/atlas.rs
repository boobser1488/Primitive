//! **A texture atlas laid across as many arrays as the device allows.**
//!
//! A layer is one number everywhere above the fragment shader -- the n-th
//! picture of the atlas -- and only the shader splits it into an array and
//! a slot. [`AtlasSplit`] is the arithmetic, the bind group layout every
//! pipeline over the atlas takes, and the rewrite of a shader's fetches;
//! a game fills the arrays, in its own order.
//!
//! **The contract**, which a game's tests hold its pictures and shaders
//! to: at most [`MAX_LAYERS`] layers (what a vertex can name), at most
//! [`MAX_ARRAYS`] arrays of at least [`MIN_PER_ARRAY`]; a pipeline takes
//! its layout from [`AtlasSplit::layout_entries`], its bind group from
//! [`AtlasSplit::bind_entries`] and its WGSL through
//! [`AtlasSplit::specialise`] -- or it works on a desktop and draws the
//! wrong picture on a phone. Where one array is enough, nothing about a
//! shader or a bind group changes at all.

/// **The most layers a vertex may name**: eleven bits of it. A game's
/// vertex format has to carry this many and no more, and says so where it
/// is laid out; the split below is built to address exactly this.
pub const MAX_LAYERS: u32 = 2048;

/// The fewest layers an array may be split at: what GLES promises.
pub const MIN_PER_ARRAY: u32 = 256;
/// The most layers one array is ever asked to hold: what Vulkan and D3D12
/// promise, and what a vertex can name ([`MAX_LAYERS`]).
pub const MAX_PER_ARRAY: u32 = 2048;
/// How many arrays the atlas may be split into.
///
/// **Eight, because eight arrays of GLES's 256 is exactly what a vertex can
/// name**, and because a fragment stage has only so many texture units to
/// give. GLES 3.0 promises sixteen, and wgpu's own default
/// `max_sampled_textures_per_shader_stage` is the same sixteen; the terrain
/// shader already binds three textures that are not the atlas (the sun's
/// shadow map, the lamp cells and the column heights), so eight arrays is
/// eleven of sixteen and a ninth array would buy layers no vertex can
/// address. A game should count its other textures out of its own shader
/// in a test rather than trust this paragraph; the one this came from
/// does (`a_phone_with_the_gles_minimum_can_bind_every_array`).
pub const MAX_ARRAYS: u32 = 8;
// ...and those eight, at GLES's least, reach what a vertex names. Checked
// by the compiler, since both sides are constants.
const _: () = assert!(
    MIN_PER_ARRAY * MAX_ARRAYS >= MAX_LAYERS,
    "eight arrays of 256 do not reach what a vertex can name"
);

/// **How the atlas is laid across texture arrays**, and the one place the
/// arithmetic between a layer and an array lives.
///
/// A layer is still one number everywhere above the shader -- in a vertex,
/// in `FaceLayers`, in the fire's animated run -- and it means "the n-th
/// picture of the atlas". Only the fragment shader splits it:
/// `array = layer / per_array`, `slot = layer % per_array`, and samples
/// `slot` of that array.
///
/// **Why it exists.** One array was enough while a device granted as many
/// layers as the pack had: 2048 on Vulkan and D3D12. A GLES driver is only
/// obliged to offer 256, the atlas is past 500, and a phone with no Vulkan
/// driver could not start at all -- `TextureManager::load` said so in words
/// and that was the whole of the support. Split at what the device grants,
/// the same pack fits in three arrays there and in one everywhere else.
///
/// Rejected, in the order they were weighed:
///
/// * **A draw per array**: sorting the terrain by which array its pictures
///   are in. A chunk is one draw today, and a chunk with grass (array 0) and
///   a bronze tool (array 1) would become two -- on exactly the GLES phones
///   where a draw call costs most. Rejected on sight.
/// * **`binding_array<texture_2d_array>`**, one binding holding all of them:
///   the clean spelling, and a feature (`TEXTURE_BINDING_ARRAY`) GLES does
///   not have. The device that needs the split is the one that cannot use it.
/// * **Several arrays, chosen per fragment** -- this. A branch on a flat
///   layer and one fetch; draws unchanged, the vertex unchanged in size.
///
/// **Where one array is enough nothing changes at all.** `arrays == 1`
/// leaves every shader exactly the text in its file (`specialise` hands it
/// back borrowed), the bind group layout is the two entries it always was,
/// and the frame is byte for byte the frame before the split existed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasSplit {
    /// Layers in every array but the last. Only meaningful when `arrays` is
    /// above one; a single array is exactly as deep as the atlas.
    pub per_array: u32,
    pub arrays: u32,
}

impl AtlasSplit {
    /// One array, the shaders as written: what every repro that builds its
    /// own two-entry layout is drawing with.
    pub const ONE: Self = Self { per_array: MAX_PER_ARRAY, arrays: 1 };

    /// `layers` pictures on a device whose arrays hold `device_ceiling`.
    ///
    /// Held between GLES's floor and Vulkan's promise: below 256 is not a
    /// conforming device, and above 2048 buys nothing a vertex can name.
    pub fn new(layers: u32, device_ceiling: u32) -> Self {
        let per_array = device_ceiling.clamp(MIN_PER_ARRAY, MAX_PER_ARRAY);
        Self { per_array, arrays: layers.max(1).div_ceil(per_array) }
    }

    /// Whether the split can be bound: few enough arrays for a fragment
    /// stage, few enough layers for a vertex.
    pub fn addresses(self, layers: u32) -> bool {
        self.arrays <= MAX_ARRAYS
            && layers <= MAX_LAYERS
            && layers <= self.per_array.saturating_mul(self.arrays)
    }

    /// Which array holds `layer`, and where in it. What the shader does.
    pub fn locate(self, layer: u32) -> (u32, u32) {
        if self.arrays == 1 {
            return (0, layer);
        }
        (layer / self.per_array, layer % self.per_array)
    }

    /// The inverse of `locate`.
    pub fn layer(self, array: u32, slot: u32) -> u32 {
        if self.arrays == 1 {
            return slot;
        }
        array * self.per_array + slot
    }

    /// How deep array `array` is made, for an atlas of `layers`: full but
    /// for the last, which holds what is left.
    pub fn depth(self, array: u32, layers: u32) -> u32 {
        if self.arrays == 1 {
            return layers.max(1);
        }
        layers.saturating_sub(array * self.per_array).min(self.per_array)
    }

    /// The bind group layout the terrain, the interface and the particles
    /// share: the arrays and the sampler, at the bindings `specialise`
    /// declares.
    pub fn layout_entries(self) -> Vec<wgpu::BindGroupLayoutEntry> {
        let array = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2Array,
                multisampled: false,
            },
            count: None,
        };
        let mut entries = vec![
            array(0),
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ];
        entries.extend((1..self.arrays).map(|i| array(Self::binding(i))));
        entries
    }

    /// The entries of a bind group for `layout_entries`: `views` one per
    /// array, in order. The player's skin hands its one picture for every
    /// array, which is why this takes a list rather than a `TextureManager`.
    pub fn bind_entries<'a>(
        self,
        views: &[&'a wgpu::TextureView],
        sampler: &'a wgpu::Sampler,
    ) -> Vec<wgpu::BindGroupEntry<'a>> {
        assert_eq!(views.len() as u32, self.arrays, "one view per array of the atlas");
        let mut entries = vec![wgpu::BindGroupEntry {
            binding: 1,
            resource: wgpu::BindingResource::Sampler(sampler),
        }];
        entries.extend(views.iter().enumerate().map(|(i, view)| wgpu::BindGroupEntry {
            binding: Self::binding(i as u32),
            resource: wgpu::BindingResource::TextureView(view),
        }));
        entries
    }

    /// Where array `i` is bound: 0 for the first, as it always was, and the
    /// rest after the sampler.
    fn binding(i: u32) -> u32 {
        if i == 0 {
            0
        } else {
            i + 1
        }
    }

    /// The shader, rewritten to read a split atlas.
    ///
    /// **A rewrite and not a second copy of every sampling site**, because
    /// the files are also compiled as written: by `shaders_compile`, by every
    /// repro that builds a two-entry layout, and by the tests that find a
    /// line of `sample_block` and replace it. With one array this returns
    /// the text it was handed; with more, every
    /// `textureSample*(block_textures, block_sampler, ...)` and
    /// `textureLoad(block_textures, ...)` becomes the `atlas_*` function of
    /// the same arguments, and those functions -- and the other arrays'
    /// bindings -- are appended.
    ///
    /// **Inside a branch, and legal for a reason worth writing down.**
    /// `textureSample` takes its derivatives from the 2x2 quad of pixels, and
    /// the language forbids it under a branch on a varying because the
    /// neighbours might take the other path. They cannot here: the branch is
    /// on the *layer*, which is `@interpolate(flat)` -- one value for the
    /// whole triangle -- and the quad's helper pixels belong to that same
    /// triangle. naga does not enforce the rule for fragment shaders
    /// (`DISABLE_UNIFORMITY_REQ_FOR_FRAGMENT_STAGE`), and the alternative,
    /// `textureSampleGrad` everywhere, is the instruction `sample_block`
    /// measured as the expensive one.
    pub fn specialise<'a>(self, source: std::borrow::Cow<'a, str>) -> std::borrow::Cow<'a, str> {
        if self.arrays <= 1 {
            return source;
        }
        let mut text = source.into_owned();
        for (call, replacement) in [
            ("textureSampleGrad(", "atlas_sample_grad("),
            ("textureSampleLevel(", "atlas_sample_level("),
            // Before the plain one, though `find` matches on the open
            // bracket and so could not confuse the two: the order of this
            // list is the order a reader checks it in, and a fetch left
            // out of it is a phone drawing the wrong picture for every
            // layer past the first array.
            ("textureSampleBias(", "atlas_sample_bias("),
            ("textureSample(", "atlas_sample("),
            ("textureLoad(", "atlas_load("),
        ] {
            text = rewrite_calls(&text, call, replacement);
        }
        text.push_str(&self.dispatch());
        std::borrow::Cow::Owned(text)
    }

    /// The bindings and the four `atlas_*` functions `specialise` appends.
    fn dispatch(self) -> String {
        use std::fmt::Write;
        let name = |i: u32| if i == 0 { "block_textures".to_string() } else { format!("block_textures_{i}") };
        let mut out = String::new();
        let _ = writeln!(
            out,
            "\n// ---- the atlas in {} arrays of {} (`texture::AtlasSplit`) ----",
            self.arrays, self.per_array
        );
        let _ = writeln!(out, "const ATLAS_PER_ARRAY: u32 = {}u;", self.per_array);
        for i in 1..self.arrays {
            let _ = writeln!(
                out,
                "@group(1) @binding({})\nvar {}: texture_2d_array<f32>;",
                Self::binding(i),
                name(i)
            );
        }
        for (function, params, returns, call) in [
            ("atlas_sample", "uv: vec2<f32>, layer: i32", "vec4<f32>", "textureSample({t}, block_sampler, uv, slot)"),
            (
                "atlas_sample_grad",
                "uv: vec2<f32>, layer: i32, ddx: vec2<f32>, ddy: vec2<f32>",
                "vec4<f32>",
                "textureSampleGrad({t}, block_sampler, uv, slot, ddx, ddy)",
            ),
            (
                "atlas_sample_level",
                "uv: vec2<f32>, layer: i32, level: f32",
                "vec4<f32>",
                "textureSampleLevel({t}, block_sampler, uv, slot, level)",
            ),
            (
                "atlas_sample_bias",
                "uv: vec2<f32>, layer: i32, bias: f32",
                "vec4<f32>",
                "textureSampleBias({t}, block_sampler, uv, slot, bias)",
            ),
            ("atlas_load", "texel: vec2<i32>, layer: i32, level: i32", "vec4<f32>", "textureLoad({t}, texel, slot, level)"),
        ] {
            let _ = writeln!(out, "fn {function}({params}) -> {returns} {{");
            let _ = writeln!(out, "    let which = u32(layer) / ATLAS_PER_ARRAY;");
            let _ = writeln!(out, "    let slot = i32(u32(layer) % ATLAS_PER_ARRAY);");
            // The last array also takes anything past the end, so a layer
            // out of range is clamped by the sampler as it always was
            // rather than falling back into the first array.
            for i in (1..self.arrays).rev() {
                let test = if i == self.arrays - 1 { ">=" } else { "==" };
                let _ = writeln!(
                    out,
                    "    if (which {test} {i}u) {{ return {}; }}",
                    call.replace("{t}", &name(i))
                );
            }
            let _ = writeln!(out, "    return {};\n}}", call.replace("{t}", &name(0)));
        }
        out
    }
}

/// **The atlas as a pipeline binds it**: the split, one view an array, and
/// the sampler. What a pass over the atlas that is not the game's own --
/// a mod's, say -- is handed instead of the whole texture manager, so it
/// can take its layout and its bind group from the split as every other
/// pipeline does.
pub struct AtlasBinding<'a> {
    pub split: AtlasSplit,
    pub views: Vec<&'a wgpu::TextureView>,
    pub sampler: &'a wgpu::Sampler,
}

impl<'a> AtlasBinding<'a> {
    /// The bind group's entries, for `split.layout_entries()`.
    pub fn bind_entries(&self) -> Vec<wgpu::BindGroupEntry<'a>> {
        self.split.bind_entries(&self.views, self.sampler)
    }
}

/// Every `call` whose first argument is `block_textures` (and, for the
/// samplers, whose second is `block_sampler`), renamed to `replacement` with
/// those arguments dropped. Whitespace between them is whatever the file has:
/// a shader may spell a `textureLoad` over several lines.
///
/// Public because it is also the check that nothing was missed: run over a
/// shader that `specialise` has already rewritten, it must change nothing.
pub fn rewrite_calls(text: &str, call: &str, replacement: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(call) {
        // `textureSample(` must not match inside `atlas_textureSample(`
        // or a longer name; the ones this is used on are all builtins.
        let preceded = rest[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_');
        out.push_str(&rest[..at]);
        let after = &rest[at + call.len()..];
        let args = after.trim_start();
        let Some(args) = args.strip_prefix("block_textures") else {
            out.push_str(call);
            rest = after;
            continue;
        };
        let args = args.trim_start();
        let Some(mut args) = args.strip_prefix(',') else {
            out.push_str(call);
            rest = after;
            continue;
        };
        if preceded {
            out.push_str(call);
            rest = after;
            continue;
        }
        if call != "textureLoad(" {
            let Some(past) = args.trim_start().strip_prefix("block_sampler").and_then(|a| a.trim_start().strip_prefix(',')) else {
                out.push_str(call);
                rest = after;
                continue;
            };
            args = past;
        }
        out.push_str(replacement);
        rest = args.trim_start();
    }
    out.push_str(rest);
    out
}


#[cfg(test)]
#[path = "atlas_tests.rs"]
mod tests;

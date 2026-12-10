struct LyricsUniforms {
    screen_size: vec2<f32>,
    atlas_size: f32,
    px_range: f32,
};

@group(0) @binding(0)
var<uniform> u: LyricsUniforms;

@group(1) @binding(0)
var msdf_tex: texture_2d<f32>;

@group(1) @binding(1)
var msdf_sampler: sampler;

struct VsIn {
    @location(0) rect: vec4<f32>,       // left, top, width, height (px)
    @location(1) uv_rect: vec4<f32>,    // u0, v0, u_w, v_h
    @location(2) color: vec4<f32>,      // RGB + opacity
    @location(3) glow_color: vec4<f32>, // RGB + glow intensity
};

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) glow_color: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) v_idx: u32, inst: VsIn) -> VsOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(0.0, 1.0),
    );
    let c = corners[v_idx];
    let px = inst.rect.xy + c * inst.rect.zw;
    let ndc = vec2<f32>(
        (px.x / max(u.screen_size.x, 1.0)) * 2.0 - 1.0,
        1.0 - (px.y / max(u.screen_size.y, 1.0)) * 2.0
    );

    var out: VsOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = inst.uv_rect.xy + c * inst.uv_rect.zw;
    out.color = inst.color;
    out.glow_color = inst.glow_color;
    return out;
}

fn median(r: f32, g: f32, b: f32) -> f32 {
    return max(min(r, g), min(max(r, g), b));
}

fn screen_px_range(uv: vec2<f32>) -> f32 {
    let unit_range = vec2<f32>(u.px_range, u.px_range) / vec2<f32>(u.atlas_size, u.atlas_size);
    let screen_tex_size = vec2<f32>(1.0, 1.0) / max(fwidth(uv), vec2<f32>(1e-5, 1e-5));
    return max(0.5 * dot(unit_range, screen_tex_size), 1.0);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let msdf = textureSample(msdf_tex, msdf_sampler, in.uv).rgb;
    let sd = median(msdf.r, msdf.g, msdf.b) - 0.5;
    let px_dist = sd * screen_px_range(in.uv);

    // Crisp anti-aliased glyph body.
    let body_alpha = clamp(px_dist + 0.5, 0.0, 1.0) * in.color.a;

    // Subtle dark drop shadow + warm/accent outer glow directly from the distance field.
    let shadow_sample = textureSample(
        msdf_tex,
        msdf_sampler,
        in.uv - vec2<f32>(0.0014, 0.0018)
    ).rgb;
    let shadow_sd = (median(shadow_sample.r, shadow_sample.g, shadow_sample.b) - 0.5) * 4.0;
    let shadow_alpha = smoothstep(-1.4, 0.4, shadow_sd) * 0.42 * in.color.a;

    let outside_dist = max(-px_dist, 0.0);
    let glow_alpha = exp(-outside_dist * 0.48) * 0.34 * in.glow_color.a * in.color.a;

    let rgb = in.glow_color.rgb * glow_alpha + in.color.rgb * body_alpha;
    let alpha = clamp(max(body_alpha, max(shadow_alpha, glow_alpha)), 0.0, 1.0);
    return vec4<f32>(rgb, alpha);
}

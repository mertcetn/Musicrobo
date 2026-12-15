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
    @location(0) rect: vec4<f32>,          // left, top, width, height (px)
    @location(1) uv_rect: vec4<f32>,       // u0, v0, u_w, v_h
    @location(2) color: vec4<f32>,         // RGB + opacity
    @location(3) glow_color: vec4<f32>,    // RGB + glow intensity
    @location(4) outline_color: vec4<f32>, // outline RGBA (or gradient bottom RGBA)
    @location(5) style_params: vec4<f32>,  // x=mode(0 solid,1 hollow,2 neon,3 grad), y=outline_w, z=shadow, w=blur
    @location(6) xform: vec4<f32>,         // x=rot_rad, y=skew_x, z=mirror_x, w=mirror_y
    @location(7) pivot: vec2<f32>,         // word center pivot (px)
};

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) glow_color: vec4<f32>,
    @location(3) outline_color: vec4<f32>,
    @location(4) style_params: vec4<f32>,
    @location(5) local_uv: vec2<f32>,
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
    let raw_px = inst.rect.xy + c * inst.rect.zw;
    var local = raw_px - inst.pivot;
    local.x *= select(1.0, inst.xform.z, abs(inst.xform.z) > 0.1);
    local.y *= select(1.0, inst.xform.w, abs(inst.xform.w) > 0.1);
    local.x += local.y * inst.xform.y;
    let rot = inst.xform.x;
    let cs = cos(rot);
    let sn = sin(rot);
    let px = inst.pivot + vec2<f32>(local.x * cs - local.y * sn, local.x * sn + local.y * cs);

    let ndc = vec2<f32>(
        (px.x / max(u.screen_size.x, 1.0)) * 2.0 - 1.0,
        1.0 - (px.y / max(u.screen_size.y, 1.0)) * 2.0
    );

    var out: VsOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = inst.uv_rect.xy + c * inst.uv_rect.zw;
    out.color = inst.color;
    out.glow_color = inst.glow_color;
    out.outline_color = inst.outline_color;
    out.style_params = inst.style_params;
    out.local_uv = c;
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

    let mode = i32(round(in.style_params.x));
    let outline_w = max(in.style_params.y, 0.0);
    let shadow_strength = clamp(in.style_params.z, 0.0, 2.0);
    let softness = 0.5 + clamp(in.style_params.w, 0.0, 4.0) * 2.5;
    let outside_dist = max(-px_dist, 0.0);

    // Subtle dark drop shadow directly from the distance field.
    let shadow_sample = textureSample(
        msdf_tex,
        msdf_sampler,
        in.uv - vec2<f32>(0.0014, 0.0018)
    ).rgb;
    let shadow_sd = (median(shadow_sample.r, shadow_sample.g, shadow_sample.b) - 0.5) * 4.0;
    let shadow_alpha = smoothstep(-1.4, 0.4, shadow_sd) * 0.42 * shadow_strength * in.color.a;

    var body_rgb = in.color.rgb;
    var body_alpha = smoothstep(-softness, softness, px_dist) * in.color.a;
    var stroke_rgb = in.color.rgb;
    var stroke_alpha = 0.0;
    var glow_decay = 0.48;
    var glow_gain = 0.34;

    if mode == 1 {
        // Hollow outline-only MSDF stroke.
        let ring_w = max(outline_w, 1.25);
        let ring_cov = 1.0 - smoothstep(ring_w - softness, ring_w + softness, abs(px_dist));
        body_rgb = select(in.color.rgb, in.outline_color.rgb, in.outline_color.a > 0.01);
        body_alpha = ring_cov * in.color.a;
    } else if mode == 2 {
        // Neon bloom: bright core + luminous edge halo.
        let core = smoothstep(-softness, softness, px_dist);
        let rim = exp(-abs(px_dist) * 0.55);
        body_rgb = mix(in.glow_color.rgb, vec3<f32>(1.0, 1.0, 1.0), core * 0.72);
        body_alpha = clamp(max(core, rim * 0.65), 0.0, 1.0) * in.color.a;
        glow_decay = 0.24;
        glow_gain = 0.58;
    } else if mode == 3 {
        // Vertical two-stop gradient across glyph height.
        let bot_rgb = select(in.color.rgb * 0.52, in.outline_color.rgb, in.outline_color.a > 0.01);
        body_rgb = mix(in.color.rgb, bot_rgb, clamp(in.local_uv.y, 0.0, 1.0));
    } else if outline_w > 0.05 && in.outline_color.a > 0.01 {
        // Solid fill with explicit outline stroke.
        let outer_cov = smoothstep(-outline_w - softness, -outline_w + softness, px_dist);
        stroke_rgb = in.outline_color.rgb;
        stroke_alpha = max(outer_cov - smoothstep(-softness, softness, px_dist), 0.0)
            * in.outline_color.a
            * in.color.a;
    }

    let glow_alpha = exp(-outside_dist * glow_decay) * glow_gain * in.glow_color.a * in.color.a;
    let rgb = in.glow_color.rgb * glow_alpha + stroke_rgb * stroke_alpha + body_rgb * body_alpha;
    let alpha = clamp(max(max(body_alpha, stroke_alpha), max(shadow_alpha, glow_alpha)), 0.0, 1.0);
    return vec4<f32>(rgb, alpha);
}

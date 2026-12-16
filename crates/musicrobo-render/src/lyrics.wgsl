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
    @location(0) rect: vec4<f32>,         // left, top, width, height (px)
    @location(1) uv_rect: vec4<f32>,      // u0, v0, u_w, v_h
    @location(2) color: vec4<f32>,        // fill RGB + fill_opacity (independent of anim_alpha)
    @location(3) glow_color: vec4<f32>,   // glow RGB + glow intensity (gradient bottom RGB in mode 3)
    @location(4) border_color: vec4<f32>, // character border RGB + border_alpha
    @location(5) bg_color: vec4<f32>,     // per-character box RGB + bg_alpha (0.0 by default)
    @location(6) style_params: vec4<f32>, // x=mode(-1 deco, 0 solid, 2 neon, 3 grad), y=border_w, z=shadow, w=blur
    @location(7) xform: vec4<f32>,        // x=rot_rad, y=skew_x, z=mirror_x, w=mirror_y
    @location(8) pivot_anim: vec4<f32>,   // x=pivot_x, y=pivot_y, z=anim_alpha, w=bg_inset_px
    @location(9) bg_meta: vec4<f32>,      // x=bg_radius_px, yzw=reserved
};

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) glow_color: vec4<f32>,
    @location(3) border_color: vec4<f32>,
    @location(4) bg_color: vec4<f32>,
    @location(5) style_params: vec4<f32>,
    @location(6) local_uv_anim: vec3<f32>,
    @location(7) uv_bounds: vec4<f32>,
    @location(8) box_params: vec4<f32>,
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
    let pivot = inst.pivot_anim.xy;
    var local = raw_px - pivot;
    local.x *= select(1.0, inst.xform.z, abs(inst.xform.z) > 0.1);
    local.y *= select(1.0, inst.xform.w, abs(inst.xform.w) > 0.1);
    local.x += local.y * inst.xform.y;
    let rot = inst.xform.x;
    let cs = cos(rot);
    let sn = sin(rot);
    let px = pivot + vec2<f32>(local.x * cs - local.y * sn, local.x * sn + local.y * cs);

    let ndc = vec2<f32>(
        (px.x / max(u.screen_size.x, 1.0)) * 2.0 - 1.0,
        1.0 - (px.y / max(u.screen_size.y, 1.0)) * 2.0
    );

    let half_texel = 0.5 / max(u.atlas_size, 1.0);
    let u0 = inst.uv_rect.x + half_texel;
    let v0 = inst.uv_rect.y + half_texel;
    let u1 = max(u0, inst.uv_rect.x + inst.uv_rect.z - half_texel);
    let v1 = max(v0, inst.uv_rect.y + inst.uv_rect.w - half_texel);

    var out: VsOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.uv = inst.uv_rect.xy + c * inst.uv_rect.zw;
    out.color = inst.color;
    out.glow_color = inst.glow_color;
    out.border_color = inst.border_color;
    out.bg_color = inst.bg_color;
    out.style_params = inst.style_params;
    out.local_uv_anim = vec3<f32>(c, inst.pivot_anim.z);
    out.uv_bounds = vec4<f32>(u0, v0, u1, v1);
    out.box_params = vec4<f32>(inst.rect.z, inst.rect.w, inst.pivot_anim.w, inst.bg_meta.x);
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

fn sd_rounded_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r, r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0, 0.0))) - r;
}

fn over(src: vec4<f32>, dst: vec4<f32>) -> vec4<f32> {
    return src + dst * (1.0 - src.a);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let anim_alpha = clamp(in.local_uv_anim.z, 0.0, 1.0);
    let mode = i32(round(in.style_params.x));

    // Mode -1: rotated/skewed solid decoration quad (underline / overline / strike).
    if mode < 0 {
        let a = in.color.a * anim_alpha;
        return vec4<f32>(in.color.rgb * a, a);
    }

    let msdf = textureSample(msdf_tex, msdf_sampler, in.uv).rgb;
    let sd = median(msdf.r, msdf.g, msdf.b) - 0.5;
    let px_range = screen_px_range(in.uv);
    let half_px_range = 0.5 * px_range;
    let px_dist = sd * px_range;

    let softness = min(
        0.55 + clamp(in.style_params.w, 0.0, 4.0) * 1.5,
        max(half_px_range * 0.42, 0.55)
    );

    // Centered MSDF character border (clamped strictly inside half_px_range so it never fills the quad).
    let border_w = max(in.style_params.y, 0.0);
    let has_border = border_w > 0.05 && in.border_color.a > 0.005;
    let max_half = max(half_px_range - softness - 0.35, 0.25);
    let half_border = select(0.0, min(border_w * 0.5, max_half), has_border);

    let outer_cov = smoothstep(-half_border - softness, -half_border + softness, px_dist);
    let inner_cov = smoothstep(half_border - softness, half_border + softness, px_dist);
    let border_cov = select(0.0, clamp(outer_cov - inner_cov, 0.0, 1.0), has_border);
    let fill_cov = select(smoothstep(-softness, softness, px_dist), inner_cov, has_border);

    var body_rgb = in.color.rgb;
    var glow_decay = 0.48;
    var glow_gain = 0.34;

    if mode == 2 {
        // Neon bloom: bright core + luminous edge halo.
        body_rgb = mix(in.glow_color.rgb, vec3<f32>(1.0, 1.0, 1.0), fill_cov * 0.72);
        glow_decay = 0.28;
        glow_gain = 0.55;
    } else if mode == 3 {
        // Vertical two-stop gradient across glyph height.
        let bot_rgb = select(in.color.rgb * 0.45, in.glow_color.rgb, length(in.glow_color.rgb) > 0.01);
        body_rgb = mix(in.color.rgb, bot_rgb, clamp(in.local_uv_anim.y, 0.0, 1.0));
    }

    let body_alpha = fill_cov * in.color.a;
    let border_alpha = border_cov * in.border_color.a;
    let visible_weight = max(in.color.a, select(0.0, in.border_color.a, has_border));

    // Glow radiates strictly outward (masked out inside the border and character interior)
    // and fades to zero before the quad boundary (sd = -0.5) using squared sRGB falloff.
    var glow_alpha = 0.0;
    if in.glow_color.a > 0.005 {
        let outside_dist = max(-(px_dist + half_border), 0.0);
        let edge_fade = smoothstep(-0.46, -0.04, sd);
        let g_falloff = exp(-outside_dist * glow_decay) * edge_fade;
        let outside_mask = 1.0 - outer_cov;
        glow_alpha = clamp(
            g_falloff * g_falloff * glow_gain * in.glow_color.a * visible_weight * outside_mask,
            0.0,
            0.85
        );
    }

    // Clamped drop shadow inside glyph tile bounds; ring-only when character fill is hollow.
    let shadow_strength = clamp(in.style_params.z, 0.0, 2.0);
    var shadow_alpha = 0.0;
    if shadow_strength > 0.01 {
        let shadow_uv = clamp(in.uv - vec2<f32>(0.0016, 0.0022), in.uv_bounds.xy, in.uv_bounds.zw);
        let shadow_sample = textureSample(msdf_tex, msdf_sampler, shadow_uv).rgb;
        let shadow_sd = median(shadow_sample.r, shadow_sample.g, shadow_sample.b) - 0.5;
        let shadow_px = shadow_sd * px_range;
        let sh_outer = smoothstep(-half_border - softness - 0.6, -half_border + softness + 0.6, shadow_px);
        let sh_inner = smoothstep(half_border - softness - 0.6, half_border + softness + 0.6, shadow_px);
        let is_hollow = in.color.a < 0.08 && has_border;
        let sh_cov = select(sh_outer, clamp(sh_outer - sh_inner, 0.0, 1.0), is_hollow);
        let shadow_edge_fade = smoothstep(-0.46, -0.04, shadow_sd);
        shadow_alpha = sh_cov
            * shadow_edge_fade
            * 0.42
            * shadow_strength
            * visible_weight;
    }

    // Optional per-character rounded backdrop box (100% transparent by default).
    var bg_a = 0.0;
    if in.bg_color.a > 0.001 {
        let box_half = max(
            in.box_params.xy * 0.5 - vec2<f32>(in.box_params.z, in.box_params.z),
            vec2<f32>(1.0, 1.0)
        );
        let radius = min(in.box_params.w, min(box_half.x, box_half.y));
        let p = (in.local_uv_anim.xy - vec2<f32>(0.5, 0.5)) * in.box_params.xy;
        let d_box = sd_rounded_box(p, box_half, radius);
        let bg_cov = 1.0 - smoothstep(-0.75, 0.75, d_box);
        bg_a = bg_cov * in.bg_color.a;
    }

    var out = vec4<f32>(0.0, 0.0, 0.0, 0.0);
    out = over(vec4<f32>(in.bg_color.rgb * bg_a, bg_a), out);
    out = over(vec4<f32>(0.0, 0.0, 0.0, shadow_alpha), out);
    out = over(vec4<f32>(in.glow_color.rgb * glow_alpha, glow_alpha), out);
    out = over(vec4<f32>(body_rgb * body_alpha, body_alpha), out);
    out = over(vec4<f32>(in.border_color.rgb * border_alpha, border_alpha), out);
    return out * anim_alpha;
}

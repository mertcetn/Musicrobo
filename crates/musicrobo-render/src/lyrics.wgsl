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
    @location(6) style_params: vec4<f32>, // x=mode(-1 deco, 0 solid, 2 neon, 3 grad, 4 soft shadow), y=border_w, z=is_hollow (mode 4), w=blur (modes 0..3) / shadow_blur_px (mode 4)
    @location(7) xform: vec4<f32>,        // x=rot_rad, y=skew_x, z=mirror_x, w=mirror_y
    @location(8) pivot_anim: vec4<f32>,   // x=pivot_x, y=pivot_y, z=anim_alpha, w=bg_inset_px
    @location(9) bg_meta: vec4<f32>,      // x=bg_radius_px, y=shadow_expand_px (mode 4), zw=reserved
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
    let is_shadow_pass = inst.style_params.x > 3.5;
    let sx = max(abs(select(1.0, inst.xform.z, abs(inst.xform.z) > 0.1)), 0.2);
    let sy = max(abs(select(1.0, inst.xform.w, abs(inst.xform.w) > 0.1)), 0.2);
    let exp_px = max(inst.bg_meta.y, 0.0);
    let ex = (exp_px / sx) / max(inst.rect.z, 1.0);
    let ey = (exp_px / sy) / max(inst.rect.w, 1.0);
    let c_eval = select(
        c,
        vec2<f32>(mix(-ex, 1.0 + ex, c.x), mix(-ey, 1.0 + ey, c.y)),
        is_shadow_pass
    );
    let raw_px = inst.rect.xy + c_eval * inst.rect.zw;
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
    out.uv = inst.uv_rect.xy + c_eval * inst.uv_rect.zw;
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

fn sample_shadow_cov(
    tap_uv: vec2<f32>,
    uv_bounds: vec4<f32>,
    px_range: f32,
    half_border: f32,
    tap_soft: f32,
    is_hollow: bool,
) -> f32 {
    if tap_uv.x < uv_bounds.x || tap_uv.x > uv_bounds.z || tap_uv.y < uv_bounds.y || tap_uv.y > uv_bounds.w {
        return 0.0;
    }
    let s = textureSampleLevel(msdf_tex, msdf_sampler, tap_uv, 0.0).rgb;
    let sd = median(s.r, s.g, s.b) - 0.5;
    let px_dist = sd * px_range;
    let outer = smoothstep(-half_border - tap_soft, -half_border + tap_soft, px_dist);
    let edge_fade = smoothstep(-0.48, -0.06, sd);
    if is_hollow {
        let inner = smoothstep(half_border - tap_soft, half_border + tap_soft, px_dist);
        return clamp(outer - inner, 0.0, 1.0) * edge_fade;
    }
    return outer * edge_fade;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let duv_dx = dpdx(in.uv);
    let duv_dy = dpdy(in.uv);
    let px_range = screen_px_range(in.uv);

    let anim_alpha = clamp(in.local_uv_anim.z, 0.0, 1.0);
    let mode = i32(round(in.style_params.x));

    // Mode -1: rotated/skewed solid decoration quad (underline / overline / strike).
    if mode < 0 {
        let a = in.color.a * anim_alpha;
        return vec4<f32>(in.color.rgb * a, a);
    }

    let half_px_range = 0.5 * px_range;

    // Mode 4: dedicated soft Gaussian MSDF drop shadow pass.
    if mode == 4 {
        let border_w = max(in.style_params.y, 0.0);
        let is_hollow = in.style_params.z > 0.5;
        let blur_px = clamp(in.style_params.w, 0.0, 48.0);
        let tap_soft = min(0.65 + blur_px * 0.45, max(half_px_range * 0.65, 0.65));
        let max_half = max(half_px_range - tap_soft - 0.35, 0.25);
        let half_border = select(0.0, min(border_w * 0.5, max_half), border_w > 0.05);

        var sh_cov = 0.0;
        let single_limit = max(half_px_range * 0.65, 1.5);
        if blur_px <= single_limit {
            let single_soft = clamp(0.65 + blur_px * 0.85, 0.65, max(half_px_range - 0.35, 0.65));
            sh_cov = sample_shadow_cov(in.uv, in.uv_bounds, px_range, half_border, single_soft, is_hollow);
        } else {
            // Precomputed 8-tap Vogel disk (dx, dy, Gaussian weight) without per-pixel trig.
            var taps = array<vec3<f32>, 8>(
                vec3<f32>(0.2500, 0.0000, 0.8290),
                vec3<f32>(-0.3193, 0.2925, 0.5698),
                vec3<f32>(0.0489, -0.5569, 0.3916),
                vec3<f32>(0.4024, 0.5249, 0.2691),
                vec3<f32>(-0.7385, -0.1306, 0.1850),
                vec3<f32>(0.6996, -0.4450, 0.1271),
                vec3<f32>(-0.2340, 0.8705, 0.0874),
                vec3<f32>(-0.4463, -0.8593, 0.0601),
            );
            let spread = blur_px * 1.15;
            var sum_cov = 0.0;
            var sum_w = 0.0;
            for (var i = 0; i < 8; i = i + 1) {
                let tap = taps[i];
                let d_px = tap.xy * spread;
                let tap_uv = in.uv + duv_dx * d_px.x + duv_dy * d_px.y;
                let cov = sample_shadow_cov(tap_uv, in.uv_bounds, px_range, half_border, tap_soft, is_hollow);
                sum_cov += cov * tap.z;
                sum_w += tap.z;
            }
            sh_cov = sum_cov / max(sum_w, 1e-4);
        }

        let a = clamp(sh_cov * in.color.a, 0.0, 1.0) * anim_alpha;
        return vec4<f32>(in.color.rgb * a, a);
    }

    let msdf = textureSampleLevel(msdf_tex, msdf_sampler, in.uv, 0.0).rgb;
    let sd = median(msdf.r, msdf.g, msdf.b) - 0.5;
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
        body_rgb = mix(in.color.rgb, vec3<f32>(1.0, 1.0, 1.0), fill_cov * 0.72);
        glow_decay = 0.28;
        glow_gain = 0.55;
    } else if mode == 3 {
        // Vertical two-stop gradient across glyph height (exact bottom stop supplied by CPU).
        body_rgb = mix(in.color.rgb, in.glow_color.rgb, clamp(in.local_uv_anim.y, 0.0, 1.0));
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
    out = over(vec4<f32>(in.glow_color.rgb * glow_alpha, glow_alpha), out);
    out = over(vec4<f32>(body_rgb * body_alpha, body_alpha), out);
    out = over(vec4<f32>(in.border_color.rgb * border_alpha, border_alpha), out);
    return out * anim_alpha;
}

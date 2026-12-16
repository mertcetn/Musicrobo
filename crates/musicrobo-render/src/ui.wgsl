struct UiUniforms {
    screen_size: vec2<f32>,
    _pad: vec2<f32>,
};

@group(0) @binding(0)
var<uniform> u: UiUniforms;

@group(1) @binding(0)
var label_tex: texture_2d<f32>;

@group(1) @binding(1)
var label_sampler: sampler;

struct VsIn {
    @location(0) rect: vec4<f32>,       // left, top, width, height (px)
    @location(1) color: vec4<f32>,      // RGBA (straight alpha for SDF/icon modes, tint for text)
    @location(2) border_color: vec4<f32>,
    @location(3) params: vec4<f32>,     // radius_px, border_px, kind, extra
};

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_px: vec2<f32>,
    @location(1) size_px: vec2<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) border_color: vec4<f32>,
    @location(5) params: vec4<f32>,
};

// Instance quad kinds:
// 0 = Rounded SDF box (cards, progress bar, edit handles)
// 1 = Textured premultiplied RGBA label quad
// 2 = SDF Play icon (fallback)
// 3 = SDF Pause icon (fallback)
// 4 = SDF Previous icon (fallback)
// 5 = SDF Next icon (fallback)
// 7 = Real blurred wallpaper frosted glass card (135deg frost tint + overlay fractal grain + inner rim highlights + crisp border)
// 8 = Soft Gaussian outer drop shadow (params.w = spread px)
// 9 = Linear alpha-mask vector SVG icon quad tinted by `color`

@vertex
fn vs_main(
    @builtin(vertex_index) v_idx: u32,
    inst: VsIn,
) -> VsOut {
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
    out.local_px = c * inst.rect.zw;
    out.size_px = inst.rect.zw;
    out.uv = c;
    out.color = inst.color;
    out.border_color = inst.border_color;
    out.params = inst.params;
    return out;
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let clamped = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    let lo = clamped / 12.92;
    let hi = pow((clamped + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, clamped <= vec3<f32>(0.04045));
}

fn linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let clamped = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    let lo = clamped * 12.92;
    let hi = 1.055 * pow(clamped, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055);
    return select(hi, lo, clamped <= vec3<f32>(0.0031308));
}

fn hash21(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453123);
}

fn value_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn frost_noise(p: vec2<f32>) -> f32 {
    return value_noise(p) * 0.67 + value_noise(p * 2.03 + vec2<f32>(17.3, 9.1)) * 0.33;
}

fn overlay_blend(base: vec3<f32>, blend: vec3<f32>) -> vec3<f32> {
    let dark = 2.0 * base * blend;
    let light = 1.0 - 2.0 * (1.0 - base) * (1.0 - blend);
    return select(light, dark, base < vec3<f32>(0.5));
}

fn sd_rounded_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r, r);
    return min(max(q.x, q.y), 0.0) + length(max(q, vec2<f32>(0.0, 0.0))) - r;
}

fn sd_triangle_right(p: vec2<f32>, r: f32) -> f32 {
    let q = vec2<f32>(p.x + r * 0.14, abs(p.y));
    let edge = q.x * 0.8660254 + q.y * 0.5 - r * 0.52;
    let back = -q.x - r * 0.34;
    return max(edge, back);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let tex_sample = textureSample(label_tex, label_sampler, in.uv);
    let kind = i32(round(in.params.z));

    if kind == 1 {
        // Textured premultiplied label quad.
        return tex_sample * in.color;
    }

    if kind == 9 {
        // Gamma-correct linear alpha-mask vector SVG icon quad.
        let a = tex_sample.a * in.color.a;
        return vec4<f32>(in.color.rgb * a, a);
    }

    let half_size = in.size_px * 0.5;
    let p = in.local_px - half_size;

    if kind == 0 {
        let radius = min(in.params.x, min(half_size.x, half_size.y));
        let border_w = in.params.y;
        let d = sd_rounded_box(p, half_size - vec2<f32>(0.5, 0.5), radius);
        let fill_mask = 1.0 - smoothstep(-0.75, 0.75, d);

        var fill_rgb = in.color.rgb;
        if in.params.w > 0.5 && fill_mask > 0.01 {
            let top_edge = smoothstep(2.4, 0.4, in.local_px.y);
            fill_rgb = mix(fill_rgb, vec3<f32>(1.0, 1.0, 1.0), top_edge * 0.07);
        }
        let fill_a = in.color.a * fill_mask;
        let fill_prem = vec4<f32>(fill_rgb * fill_a, fill_a);

        if border_w > 0.01 && in.border_color.a > 0.005 {
            let border_mask = 1.0 - smoothstep(-0.75, 0.75, abs(d) - border_w * 0.5);
            let b_a = in.border_color.a * border_mask;
            let b_prem = vec4<f32>(in.border_color.rgb * b_a, b_a);
            return b_prem + fill_prem * (1.0 - b_prem.a);
        }
        return fill_prem;
    }

    if kind == 7 {
        // Real translucent frosted glass card in sRGB space.
        // in.color.rgb < 0.5 selects Dark smoked frost; >= 0.5 selects Light airy frost.
        // params.w: 0 = PureTranslucent (live wallpaper pass-through), 1 = StaticBlurred, 2 = LiveBlurred.
        let radius = min(in.params.x, min(half_size.x, half_size.y));
        let border_w = in.params.y;
        let mode = i32(round(in.params.w));
        let is_dark = in.color.r < 0.5;
        let d = sd_rounded_box(p, half_size - vec2<f32>(0.5, 0.5), radius);
        let fill_mask = 1.0 - smoothstep(-0.75, 0.75, d);

        let dir = vec2<f32>(0.70710678, 0.70710678);
        let diag = clamp(dot(in.local_px, dir) / max(dot(in.size_px, dir), 1.0), 0.0, 1.0);
        let frost_scale = in.color.a;

        var col_srgb = vec3<f32>(1.0, 1.0, 1.0);
        var card_alpha = 1.0;

        let inside_band = smoothstep(0.5, -1.0, d) * smoothstep(-2.4, -0.4, d);
        let top_rim = smoothstep(0.2, -0.35, in.uv.y - 0.15) * smoothstep(2.5, 0.4, in.local_px.y);
        let bot_rim = smoothstep(2.5, 0.4, in.size_px.y - in.local_px.y);
        let rim_strength = max(
            top_rim * 0.55,
            max(bot_rim * 0.22, inside_band * max(0.0, -p.y / max(half_size.y, 1.0)) * 0.30)
        );
        let n = frost_noise(in.local_px * 0.85);

        if is_dark {
            let dark_grad = mix(vec3<f32>(0.09, 0.11, 0.17), vec3<f32>(0.04, 0.06, 0.11), diag);
            let dark_haze_col = vec3<f32>(0.05, 0.07, 0.12);
            if mode == 0 {
                col_srgb = mix(dark_grad, overlay_blend(dark_grad, vec3<f32>(n)), 0.12);
                col_srgb = mix(col_srgb, vec3<f32>(1.0, 1.0, 1.0), clamp(rim_strength * 0.38, 0.0, 0.22));
                card_alpha = clamp(mix(0.62, 0.40, diag) * frost_scale, 0.18, 0.88);
            } else {
                let bg_srgb = linear_to_srgb(tex_sample.rgb);
                let frost_haze = clamp(mix(0.56, 0.34, diag) * frost_scale, 0.16, 0.84);
                col_srgb = mix(bg_srgb, dark_haze_col, frost_haze);
                col_srgb = mix(col_srgb, overlay_blend(col_srgb, vec3<f32>(n)), 0.14);
                col_srgb = mix(col_srgb, vec3<f32>(1.0, 1.0, 1.0), clamp(rim_strength * 0.35, 0.0, 0.20));

                let alpha_mult = clamp(0.65 + 0.35 * frost_scale, 0.45, 1.0);
                if mode == 2 {
                    card_alpha = clamp(mix(0.80, 0.64, diag) * alpha_mult, 0.35, 0.90);
                } else {
                    card_alpha = clamp(mix(0.90, 0.78, diag) * alpha_mult, 0.42, 0.94);
                }
            }
        } else {
            if mode == 0 {
                col_srgb = mix(vec3<f32>(0.97, 0.985, 1.0), vec3<f32>(0.88, 0.93, 1.0), diag);
                col_srgb = mix(col_srgb, overlay_blend(col_srgb, vec3<f32>(n)), 0.16);
                col_srgb = mix(col_srgb, vec3<f32>(1.0, 1.0, 1.0), clamp(rim_strength, 0.0, 0.70));
                card_alpha = clamp(mix(0.46, 0.24, diag) * frost_scale, 0.14, 0.82);
            } else {
                let bg_srgb = linear_to_srgb(tex_sample.rgb);
                let frost_haze = clamp(mix(0.44, 0.22, diag) * frost_scale, 0.12, 0.78);
                col_srgb = mix(bg_srgb, vec3<f32>(1.0, 1.0, 1.0), frost_haze);
                col_srgb = mix(col_srgb, overlay_blend(col_srgb, vec3<f32>(n)), 0.18);
                col_srgb = mix(col_srgb, vec3<f32>(1.0, 1.0, 1.0), clamp(rim_strength, 0.0, 0.72));

                let alpha_mult = clamp(0.65 + 0.35 * frost_scale, 0.45, 1.0);
                if mode == 2 {
                    card_alpha = clamp(mix(0.78, 0.62, diag) * alpha_mult, 0.35, 0.90);
                } else {
                    card_alpha = clamp(mix(0.90, 0.76, diag) * alpha_mult, 0.40, 0.94);
                }
            }
        }

        let fill_a = card_alpha * fill_mask;
        let fill_lin = srgb_to_linear(col_srgb);
        let fill_prem = vec4<f32>(fill_lin * fill_a, fill_a);

        if border_w > 0.01 && in.border_color.a > 0.005 {
            let border_mask = 1.0 - smoothstep(-0.75, 0.75, abs(d) - border_w * 0.5);
            let b_a = in.border_color.a * border_mask;
            let b_prem = vec4<f32>(in.border_color.rgb * b_a, b_a);
            return b_prem + fill_prem * (1.0 - b_prem.a);
        }
        return fill_prem;
    }

    if kind == 8 {
        // Soft Gaussian outer drop shadow.
        let spread = max(in.params.w, 2.0);
        let inner_half = max(half_size - vec2<f32>(spread, spread), vec2<f32>(1.0, 1.0));
        let radius = min(in.params.x, min(inner_half.x, inner_half.y));
        let d = sd_rounded_box(p, inner_half, radius);
        let outside = max(d, 0.0);
        let sigma = max(spread * 0.5, 1.0);
        let edge_fade = 1.0 - smoothstep(spread * 0.72, spread, outside);
        let g = exp(-(outside * outside) / (2.0 * sigma * sigma)) * edge_fade;
        let a = clamp(g * in.color.a, 0.0, 1.0);
        return vec4<f32>(in.color.rgb * a, a);
    }

    let icon_r = min(half_size.x, half_size.y) * 0.58;
    var d_icon = 100.0;

    if kind == 2 {
        d_icon = sd_triangle_right(p, icon_r);
    } else if kind == 3 {
        let bar_b = vec2<f32>(icon_r * 0.17, icon_r * 0.54);
        let d1 = sd_rounded_box(p - vec2<f32>(-icon_r * 0.27, 0.0), bar_b, 1.2);
        let d2 = sd_rounded_box(p - vec2<f32>( icon_r * 0.27, 0.0), bar_b, 1.2);
        d_icon = min(d1, d2);
    } else if kind == 4 {
        let d_bar = sd_rounded_box(p - vec2<f32>(-icon_r * 0.42, 0.0), vec2<f32>(icon_r * 0.11, icon_r * 0.48), 0.9);
        let d_tri = sd_triangle_right(vec2<f32>(-(p.x - icon_r * 0.12), p.y), icon_r * 0.84);
        d_icon = min(d_bar, d_tri);
    } else if kind == 5 {
        let d_tri = sd_triangle_right(vec2<f32>(p.x + icon_r * 0.12, p.y), icon_r * 0.84);
        let d_bar = sd_rounded_box(p - vec2<f32>(icon_r * 0.42, 0.0), vec2<f32>(icon_r * 0.11, icon_r * 0.48), 0.9);
        d_icon = min(d_tri, d_bar);
    }

    let aa = 1.0 - smoothstep(-0.85, 0.85, d_icon);
    let a = in.color.a * aa;
    return vec4<f32>(in.color.rgb * a, a);
}

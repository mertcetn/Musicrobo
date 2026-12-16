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
    @location(1) color: vec4<f32>,      // RGBA (straight alpha for SDF modes, tint for text)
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
// 2 = SDF Play icon (triangle)
// 3 = SDF Pause icon (two rounded bars)
// 4 = SDF Previous icon (bar + left triangle)
// 5 = SDF Next icon (right triangle + bar)
// 7 = Frosted light glass card (cool frost gradient + grain + specular rim)
// 8 = Soft Gaussian-like rounded/circular drop shadow (params.w = spread px)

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
        // Frosted light glass card (diagonal cool-white frost + micro-grain + specular rim).
        let radius = min(in.params.x, min(half_size.x, half_size.y));
        let border_w = in.params.y;
        let d = sd_rounded_box(p, half_size - vec2<f32>(0.8, 0.8), radius);
        let fill_mask = 1.0 - smoothstep(-0.75, 0.75, d);

        let diag = clamp(in.uv.x * 0.55 + in.uv.y * 0.45, 0.0, 1.0);
        var frost_rgb = mix(
            vec3<f32>(0.80, 0.86, 0.98),
            vec3<f32>(0.36, 0.46, 0.72),
            diag
        );

        let grain = fract(sin(dot(floor(in.local_px), vec2<f32>(12.9898, 78.233))) * 43758.5453) - 0.5;
        frost_rgb = clamp(frost_rgb + vec3<f32>(grain * 0.028), vec3<f32>(0.0), vec3<f32>(1.0));

        let top_sheen = smoothstep(3.0, 0.5, in.local_px.y);
        frost_rgb = mix(frost_rgb, vec3<f32>(1.0, 1.0, 1.0), top_sheen * 0.16);

        let fill_a = in.color.a * fill_mask;
        let fill_prem = vec4<f32>(frost_rgb * fill_a, fill_a);

        let rim_fade = mix(0.92, 0.52, diag);
        let border_mask = 1.0 - smoothstep(-0.75, 0.75, abs(d) - border_w * 0.5);
        let b_a = in.border_color.a * border_mask * rim_fade;
        let b_prem = vec4<f32>(in.border_color.rgb * b_a, b_a);
        return b_prem + fill_prem * (1.0 - b_prem.a);
    }

    if kind == 8 {
        // Soft Gaussian-like rounded/circular shadow with smooth edge falloff.
        let spread = max(in.params.w, 2.0);
        let inner_half = max(half_size - vec2<f32>(spread, spread), vec2<f32>(1.0, 1.0));
        let radius = min(in.params.x, min(inner_half.x, inner_half.y));
        let d = sd_rounded_box(p, inner_half, radius);
        let outside = max(d, 0.0);
        let edge_fade = 1.0 - smoothstep(spread * 0.55, spread, outside);
        let falloff = exp(-outside * (2.6 / spread)) * edge_fade;
        let a = clamp(falloff * falloff * in.color.a, 0.0, 1.0);
        return vec4<f32>(in.color.rgb * a, a);
    }

    let icon_r = min(half_size.x, half_size.y) * 0.58;
    var d_icon = 100.0;

    if kind == 2 {
        // Play triangle.
        d_icon = sd_triangle_right(p, icon_r);
    } else if kind == 3 {
        // Pause two bars.
        let bar_b = vec2<f32>(icon_r * 0.17, icon_r * 0.54);
        let d1 = sd_rounded_box(p - vec2<f32>(-icon_r * 0.27, 0.0), bar_b, 1.2);
        let d2 = sd_rounded_box(p - vec2<f32>( icon_r * 0.27, 0.0), bar_b, 1.2);
        d_icon = min(d1, d2);
    } else if kind == 4 {
        // Previous: left bar + left-pointing triangle.
        let d_bar = sd_rounded_box(p - vec2<f32>(-icon_r * 0.42, 0.0), vec2<f32>(icon_r * 0.11, icon_r * 0.48), 0.9);
        let d_tri = sd_triangle_right(vec2<f32>(-(p.x - icon_r * 0.12), p.y), icon_r * 0.84);
        d_icon = min(d_bar, d_tri);
    } else if kind == 5 {
        // Next: right-pointing triangle + right bar.
        let d_tri = sd_triangle_right(vec2<f32>(p.x + icon_r * 0.12, p.y), icon_r * 0.84);
        let d_bar = sd_rounded_box(p - vec2<f32>(icon_r * 0.42, 0.0), vec2<f32>(icon_r * 0.11, icon_r * 0.48), 0.9);
        d_icon = min(d_tri, d_bar);
    }

    let aa = 1.0 - smoothstep(-0.85, 0.85, d_icon);
    let a = in.color.a * aa;
    return vec4<f32>(in.color.rgb * a, a);
}

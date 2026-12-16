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
// 6 = Rounded SDF-clipped image quad (album art thumbnail)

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

    if kind == 6 {
        let radius = min(in.params.x, min(half_size.x, half_size.y));
        let border_w = in.params.y;
        let d = sd_rounded_box(p, half_size - vec2<f32>(0.5, 0.5), radius);
        let mask = 1.0 - smoothstep(-0.75, 0.75, d);
        let fill_a = in.color.a * mask;
        let fill_prem = vec4<f32>(tex_sample.rgb * fill_a, fill_a);

        if border_w > 0.01 && in.border_color.a > 0.005 {
            let b_mask = 1.0 - smoothstep(-0.75, 0.75, abs(d) - border_w * 0.5);
            let b_a = in.border_color.a * b_mask;
            let b_prem = vec4<f32>(in.border_color.rgb * b_a, b_a);
            return b_prem + fill_prem * (1.0 - b_prem.a);
        }
        return fill_prem;
    }

    let icon_r = min(half_size.x, half_size.y) * 0.56;
    var d_icon = 100.0;

    if kind == 2 {
        // Play triangle.
        d_icon = sd_triangle_right(p, icon_r);
    } else if kind == 3 {
        // Pause two bars.
        let bar_b = vec2<f32>(icon_r * 0.16, icon_r * 0.56);
        let d1 = sd_rounded_box(p - vec2<f32>(-icon_r * 0.27, 0.0), bar_b, 1.4);
        let d2 = sd_rounded_box(p - vec2<f32>( icon_r * 0.27, 0.0), bar_b, 1.4);
        d_icon = min(d1, d2);
    } else if kind == 4 {
        // Previous: left bar + left-pointing triangle.
        let d_bar = sd_rounded_box(p - vec2<f32>(-icon_r * 0.42, 0.0), vec2<f32>(icon_r * 0.11, icon_r * 0.50), 1.0);
        let d_tri = sd_triangle_right(vec2<f32>(-(p.x - icon_r * 0.12), p.y), icon_r * 0.84);
        d_icon = min(d_bar, d_tri);
    } else if kind == 5 {
        // Next: right-pointing triangle + right bar.
        let d_tri = sd_triangle_right(vec2<f32>(p.x + icon_r * 0.12, p.y), icon_r * 0.84);
        let d_bar = sd_rounded_box(p - vec2<f32>(icon_r * 0.42, 0.0), vec2<f32>(icon_r * 0.11, icon_r * 0.50), 1.0);
        d_icon = min(d_tri, d_bar);
    }

    let aa = 1.0 - smoothstep(-0.85, 0.85, d_icon);
    let a = in.color.a * aa;
    return vec4<f32>(in.color.rgb * a, a);
}

struct ShapeUniforms {
    screen_size: vec2<f32>,
    widget_center: vec2<f32>,
    widget_scale: vec2<f32>,
    glow_intensity: f32,
    rms: f32,
    spin_angle: f32,
    has_album_art: f32,
    pulse_strength: f32,
    _pad: f32,
    primary_color: vec4<f32>,
    secondary_color: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> u: ShapeUniforms;

@group(0) @binding(1)
var album_tex: texture_2d<f32>;

@group(0) @binding(2)
var album_sampler: sampler;

@group(0) @binding(3)
var svg_tex: texture_2d<f32>;

struct VsIn {
    @location(0) seg_a: vec2<f32>,
    @location(1) seg_b: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) tip_color: vec4<f32>,
    // params: x=kind(0=bar,1=contour,2=center_art,3=svg_artwork), y=half_width/thickness, z=bar_shape, w=energy
    @location(4) params: vec4<f32>,
    @location(5) glow_color: vec4<f32>,
};

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_p: vec2<f32>,
    @location(1) seg_a: vec2<f32>,
    @location(2) seg_b: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) tip_color: vec4<f32>,
    @location(5) params: vec4<f32>,
    @location(6) glow_color: vec4<f32>,
};

@vertex
fn vs_main(
    @builtin(vertex_index) v_idx: u32,
    inst: VsIn,
) -> VsOut {
    var quad = array<vec2<f32>, 6>(
        vec2<f32>(0.0, -1.0),
        vec2<f32>(1.0, -1.0),
        vec2<f32>(1.0,  1.0),
        vec2<f32>(0.0, -1.0),
        vec2<f32>(1.0,  1.0),
        vec2<f32>(0.0,  1.0),
    );
    let q = quad[v_idx];
    let scale = max(u.widget_scale, vec2<f32>(1.0, 1.0));
    let kind = inst.params.x;

    var out: VsOut;
    out.color = inst.color;
    out.tip_color = inst.tip_color;
    out.params = inst.params;
    out.glow_color = inst.glow_color;

    if kind > 2.5 {
        let extent = max(inst.seg_a.x, 0.5);
        let pulse = 1.0 + u.rms * 0.04 * max(u.pulse_strength, 0.0);
        let corner = vec2<f32>(
            select(-extent, extent, q.x > 0.5),
            q.y * extent
        );
        let pixel = u.widget_center + (corner * pulse) * scale;
        let ndc = vec2<f32>(
            (pixel.x / max(u.screen_size.x, 1.0)) * 2.0 - 1.0,
            1.0 - (pixel.y / max(u.screen_size.y, 1.0)) * 2.0
        );
        out.pos = vec4<f32>(ndc, 0.0, 1.0);
        out.local_p = corner;
        out.seg_a = inst.seg_a;
        out.seg_b = vec2<f32>(0.0, 0.0);
        return out;
    }

    if kind > 1.5 {
        let art_radius = clamp(inst.seg_a.x, 0.14, 0.65);
        let art_extent = art_radius + 0.03;
        let corner = vec2<f32>(
            select(-art_extent, art_extent, q.x > 0.5),
            q.y * art_extent
        );
        let pixel = u.widget_center + corner * scale;
        let ndc = vec2<f32>(
            (pixel.x / max(u.screen_size.x, 1.0)) * 2.0 - 1.0,
            1.0 - (pixel.y / max(u.screen_size.y, 1.0)) * 2.0
        );
        out.pos = vec4<f32>(ndc, 0.0, 1.0);
        out.local_p = corner;
        out.seg_a = vec2<f32>(art_radius, 0.0);
        out.seg_b = vec2<f32>(0.0, 0.0);
        return out;
    }

    let pulse = 1.0 + u.rms * 0.04 * max(u.pulse_strength, 0.0);
    let a = inst.seg_a * pulse;
    let b = inst.seg_b * pulse;
    let delta = b - a;
    let seg_len = length(delta);
    let axis = select(vec2<f32>(1.0, 0.0), delta / seg_len, seg_len > 1e-5);
    let perp = vec2<f32>(-axis.y, axis.x);

    var axis_pad = 0.015;
    var perp_pad = 0.015;
    if kind > 0.5 {
        let thick = clamp(inst.params.y, 0.25, 4.0);
        let has_aura = u.glow_intensity > 0.01 && inst.tip_color.a > 0.01;
        let core_p = select(0.005 * thick + 0.006, 0.055 * thick + 0.008, has_aura);
        let aura_p = select(0.0, 0.16 * sqrt(thick) + 0.008, has_aura);
        perp_pad = min(max(core_p, aura_p), 0.35);
        axis_pad = min(perp_pad, select(0.006 * thick + 0.006, 0.08 * thick + 0.015, has_aura));
    } else {
        let bar_r = clamp(inst.params.y, 0.002, 0.06);
        let bar_shape = i32(round(inst.params.z));
        var core_p = bar_r + 0.008;
        if bar_shape == 4 {
            core_p = bar_r * 2.1 + 0.010;
        } else if bar_shape == 2 {
            core_p = bar_r * 1.65 + 0.008;
        } else if bar_shape == 3 {
            core_p = bar_r * 1.45 + 0.008;
        }
        let has_glow = inst.glow_color.a > 0.01;
        let glow_p = select(0.0, 0.075 + min(inst.glow_color.a, 3.0) * 0.025, has_glow);
        perp_pad = core_p + glow_p;
        axis_pad = select(perp_pad, bar_r * 1.35 + 0.012 + select(0.0, 0.018, has_glow), bar_shape == 5);
    }
    let local_p = a + axis * (q.x * (seg_len + 2.0 * axis_pad) - axis_pad) + perp * (q.y * perp_pad);
    let pixel = u.widget_center + local_p * scale;
    let ndc = vec2<f32>(
        (pixel.x / max(u.screen_size.x, 1.0)) * 2.0 - 1.0,
        1.0 - (pixel.y / max(u.screen_size.y, 1.0)) * 2.0
    );

    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.local_p = local_p;
    out.seg_a = a;
    out.seg_b = b;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let kind = in.params.x;
    let p = in.local_p;

    if kind > 2.5 {
        let extent = max(in.seg_a.x, 0.001);
        let uv = (p / extent) * 0.5 + vec2<f32>(0.5, 0.5);
        let tex = textureSampleLevel(svg_tex, album_sampler, uv, 0.0);
        let preserve = in.seg_a.y > 0.5;
        let luma = dot(tex.rgb, vec3<f32>(0.299, 0.587, 0.114));
        let tinted = in.color.rgb * mix(0.65, 1.0, luma);
        let rgb = select(tinted, tex.rgb, preserve);
        let alpha = tex.a * in.color.a;
        return vec4<f32>(rgb * alpha, alpha);
    }

    if kind > 1.5 {
        let art_radius = clamp(in.seg_a.x, 0.14, 0.65);
        let r = length(p);
        let art_mask = 1.0 - smoothstep(art_radius - 0.008, art_radius + 0.006, r);
        if art_mask <= 0.001 {
            return vec4<f32>(0.0);
        }
        let fallback_core = mix(
            vec3<f32>(0.05, 0.07, 0.11),
            u.primary_color.rgb * 0.35,
            smoothstep(0.0, art_radius, r)
        );
        var core_rgb = fallback_core;
        if u.has_album_art > 0.5 {
            let s = sin(u.spin_angle);
            let c = cos(u.spin_angle);
            let local_art = p / max(art_radius, 0.001);
            let rot = vec2<f32>(local_art.x * c - local_art.y * s, local_art.x * s + local_art.y * c);
            let art_uv = rot * 0.5 + vec2<f32>(0.5, 0.5);
            core_rgb = textureSampleLevel(album_tex, album_sampler, art_uv, 0.0).rgb;
        }
        let hole = 1.0 - smoothstep(0.025, 0.034, r);
        let rim = select(0.0, exp(-abs(r - art_radius) * 140.0) * 0.45 * clamp(u.glow_intensity, 0.0, 1.0), u.glow_intensity > 0.01);
        let final_core = mix(core_rgb, vec3<f32>(0.04, 0.05, 0.08), hole * 0.85)
            + u.secondary_color.rgb * rim;
        let alpha = art_mask * 0.96;
        return vec4<f32>(final_core * alpha, alpha);
    }

    let pa = p - in.seg_a;
    let ba = in.seg_b - in.seg_a;
    let ba_dot = max(dot(ba, ba), 1e-6);
    let h = clamp(dot(pa, ba) / ba_dot, 0.0, 1.0);
    let d_seg = length(pa - ba * h);

    if kind > 0.5 {
        // Contour polyline segment: crisp pixel-AA line when glow is off, neon halo when enabled.
        let thick = clamp(in.params.y, 0.25, 4.0);
        let line_r = 0.0022 * thick;
        let line_aa = clamp(
            0.75 / max(min(u.widget_scale.x, u.widget_scale.y), 1.0),
            0.0008,
            max(line_r * 0.6, 0.0008)
        );
        let crisp_line = (1.0 - smoothstep(line_r - line_aa, line_r + line_aa, d_seg))
            * (0.45 + u.rms * 0.45)
            * in.color.a;
        var line_alpha = crisp_line;
        var aura_alpha = 0.0;
        if u.glow_intensity > 0.01 && in.tip_color.a > 0.01 {
            let neon_line = exp(-d_seg * (115.0 / thick)) * (0.45 + u.rms * 0.45) * in.color.a;
            line_alpha = mix(crisp_line, neon_line, clamp(u.glow_intensity, 0.0, 1.0));
            aura_alpha = exp(-d_seg * (24.0 / sqrt(thick)))
                * (0.045 + u.rms * 0.12)
                * u.glow_intensity
                * in.tip_color.a
                * in.color.a;
        }
        let a = clamp(line_alpha + aura_alpha * (1.0 - line_alpha), 0.0, 1.0);
        let premul_rgb = in.color.rgb * line_alpha + in.tip_color.rgb * aura_alpha * (1.0 - line_alpha);
        return vec4<f32>(min(premul_rgb, vec3<f32>(a)), a);
    }

    let bar_radius = clamp(in.params.y, 0.002, 0.06);
    let bar_shape = i32(round(in.params.z));
    let energy = in.params.w;

    // Pixel-aware anti-aliasing width capped cleanly below half the bar radius so bars stay solid.
    let aa = clamp(
        0.75 / max(min(u.widget_scale.x, u.widget_scale.y), 1.0),
        0.0008,
        max(bar_radius * 0.45, 0.0008)
    );

    var bar_alpha = 0.0;
    var glow_dist = max(d_seg - bar_radius, 0.0);

    if bar_shape == 1 {
        // True signed distance to an oriented sharp rectangular bar.
        let seg_len = sqrt(ba_dot);
        let dir = ba / seg_len;
        let perp = vec2<f32>(-dir.y, dir.x);
        let proj = dot(pa, dir);
        let along_d = max(-proj, proj - seg_len);
        let perp_d = abs(dot(pa, perp)) - bar_radius;
        let outside_v = max(vec2<f32>(along_d, perp_d), vec2<f32>(0.0, 0.0));
        let rect_d = length(outside_v) + min(max(along_d, perp_d), 0.0);
        bar_alpha = 1.0 - smoothstep(-aa, aa, rect_d);
        glow_dist = max(rect_d, 0.0);
    } else if bar_shape == 2 {
        // Floating orb / dot at tip + subtle stem.
        let tip_d = length(p - in.seg_b);
        let dot_r = bar_radius * 1.45;
        let orb_alpha = 1.0 - smoothstep(dot_r - aa, dot_r + aa, tip_d);
        let stem_aa = min(aa, max(bar_radius * 0.25, 0.0008));
        let stem_alpha = (1.0 - smoothstep(bar_radius * 0.35 - stem_aa, bar_radius * 0.35 + stem_aa, d_seg)) * 0.25;
        bar_alpha = max(orb_alpha, stem_alpha);
        glow_dist = max(tip_d - dot_r, 0.0);
    } else if bar_shape == 3 {
        // Tapered needle spike.
        let r_taper = mix(bar_radius * 1.35, bar_radius * 0.14, h);
        let n_aa = min(aa, max(r_taper * 0.5, 0.0008));
        bar_alpha = 1.0 - smoothstep(r_taper - n_aa, r_taper + n_aa, d_seg);
        glow_dist = max(d_seg - r_taper, 0.0);
    } else if bar_shape == 4 {
        // Soft ribbon band.
        let r_rib = bar_radius * 1.9;
        bar_alpha = (1.0 - smoothstep(0.0, r_rib + aa * 2.0, d_seg)) * (0.65 + 0.35 * (1.0 - h));
        glow_dist = max(d_seg - r_rib * 0.6, 0.0);
    } else {
        // Classic rounded capsule (and continuous Curve segment bar_shape == 5).
        bar_alpha = 1.0 - smoothstep(bar_radius - aa, bar_radius + aa, d_seg);
    }

    bar_alpha *= in.color.a;
    let bar_color = select(
        mix(
            in.color.rgb,
            in.tip_color.rgb,
            clamp(energy * 0.72 + h * 0.35, 0.0, 1.0)
        ),
        mix(in.color.rgb, in.tip_color.rgb, h),
        bar_shape == 5
    );
    var bar_glow = 0.0;
    if in.glow_color.a > 0.001 {
        var curve_glow_mask = 1.0;
        if bar_shape == 5 {
            let seg_len = sqrt(ba_dot);
            let proj = dot(pa, ba) / max(seg_len, 1e-6);
            let glow_along = max(-proj, proj - seg_len);
            curve_glow_mask = (1.0 - smoothstep(0.0, bar_radius * 1.2 + 0.008, glow_along)) * 0.65;
        }
        bar_glow = exp(-glow_dist * 28.0)
            * (0.14 + energy * 0.28)
            * in.glow_color.a
            * in.color.a
            * curve_glow_mask;
    }

    let glow_a = clamp(bar_glow, 0.0, 1.0) * (1.0 - bar_alpha);
    let out_alpha = clamp(bar_alpha + glow_a, 0.0, 1.0);
    let premul_rgb = bar_color * bar_alpha + in.glow_color.rgb * glow_a;
    return vec4<f32>(premul_rgb, out_alpha);
}

struct ShapeUniforms {
    screen_size: vec2<f32>,
    widget_center: vec2<f32>,
    widget_scale: vec2<f32>,
    sensitivity: f32,
    glow_intensity: f32,
    primary_color: vec4<f32>,
    secondary_color: vec4<f32>,
    rms: f32,
    spin_angle: f32,
    has_album_art: f32,
    show_center_art: f32,
    is_closed: f32,
    show_contour: f32,
    is_linear_wave: f32,
    _pad: f32,
    bands: array<vec4<f32>, 16>,
    samples: array<vec4<f32>, 64>,
    contours: array<vec4<f32>, 128>,
};

@group(0) @binding(0)
var<uniform> u: ShapeUniforms;

@group(0) @binding(1)
var album_tex: texture_2d<f32>;

@group(0) @binding(2)
var album_sampler: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_p: vec2<f32>,
    @location(1) seg_a: vec2<f32>,
    @location(2) seg_b: vec2<f32>,
    // kind: 0.0 = bar, 1.0 = contour, 2.0 = center art
    @location(3) params: vec2<f32>,
};

fn sample_band(index: u32) -> f32 {
    let vec_idx = index / 4u;
    let comp = index % 4u;
    let v = u.bands[vec_idx];
    if comp == 0u { return v.x; }
    if comp == 1u { return v.y; }
    if comp == 2u { return v.z; }
    return v.w;
}

@vertex
fn vs_main(
    @builtin(vertex_index) v_idx: u32,
    @builtin(instance_index) inst_idx: u32,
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
    let pulse = 1.0 + u.rms * 0.04;
    let scale = max(u.widget_scale, vec2<f32>(1.0, 1.0));

    var out: VsOut;
    out.pos = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    out.local_p = vec2<f32>(0.0, 0.0);
    out.seg_a = vec2<f32>(0.0, 0.0);
    out.seg_b = vec2<f32>(0.0, 0.0);
    out.params = vec2<f32>(0.0, 0.0);

    var a = vec2<f32>(0.0, 0.0);
    var b = vec2<f32>(0.0, 0.0);
    var pad = 0.06;
    var kind = 0.0;
    var energy = 0.0;

    if inst_idx < 64u {
        // Spectrum bar capsule quad (O(1) per pixel).
        let samp = u.samples[inst_idx];
        let anchor = samp.xy * pulse;
        let normal = samp.zw;
        energy = clamp(sample_band(inst_idx) * u.sensitivity, 0.0, 1.25);
        let forward_len = select(0.025 + energy * 0.36, 0.03 + energy * 0.58, u.is_linear_wave > 0.5);
        let back_len = select(0.0, forward_len * 0.30, u.is_linear_wave > 0.5);
        a = anchor - normal * back_len;
        b = anchor + normal * forward_len;
        pad = 0.065;
        kind = 0.0;
    } else if inst_idx < 192u {
        // Neon contour polyline segment quad (strictly within subpath; no cross-subpath jump lines).
        let i = inst_idx - 64u;
        if u.show_contour < 0.5 {
            return out;
        }
        let seg = u.contours[i];
        a = seg.xy * pulse;
        b = seg.zw * pulse;
        let seg_delta = b - a;
        if dot(seg_delta, seg_delta) < 1e-10 {
            return out;
        }
        pad = 0.055;
        kind = 1.0;
        energy = clamp(sample_band(i % 64u) * u.sensitivity, 0.0, 1.25);
    } else {
        // Center album art medallion quad.
        if u.show_center_art < 0.5 {
            return out;
        }
        let art_extent = 0.28;
        let corner = vec2<f32>(select(-art_extent, art_extent, q.x > 0.5), q.y * art_extent);
        let pixel = u.widget_center + corner * scale;
        let ndc = vec2<f32>(
            (pixel.x / max(u.screen_size.x, 1.0)) * 2.0 - 1.0,
            1.0 - (pixel.y / max(u.screen_size.y, 1.0)) * 2.0
        );
        out.pos = vec4<f32>(ndc, 0.0, 1.0);
        out.local_p = corner;
        out.params = vec2<f32>(2.0, 0.0);
        return out;
    }

    let delta = b - a;
    let seg_len = length(delta);
    let axis = select(vec2<f32>(1.0, 0.0), delta / seg_len, seg_len > 1e-5);
    let perp = vec2<f32>(-axis.y, axis.x);

    let local_p = a + axis * (q.x * (seg_len + 2.0 * pad) - pad) + perp * (q.y * pad);
    let pixel = u.widget_center + local_p * scale;
    let ndc = vec2<f32>(
        (pixel.x / max(u.screen_size.x, 1.0)) * 2.0 - 1.0,
        1.0 - (pixel.y / max(u.screen_size.y, 1.0)) * 2.0
    );

    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.local_p = local_p;
    out.seg_a = a;
    out.seg_b = b;
    out.params = vec2<f32>(kind, energy);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let kind = in.params.x;
    let energy = in.params.y;
    let p = in.local_p;

    if kind > 1.5 {
        let art_radius = 0.25;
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
        let rim = exp(-abs(r - art_radius) * 140.0) * 0.45;
        let final_core = mix(core_rgb, vec3<f32>(0.04, 0.05, 0.08), hole * 0.85)
            + u.secondary_color.rgb * rim;
        let alpha = art_mask * 0.96;
        return vec4<f32>(final_core * alpha, alpha);
    }

    let pa = p - in.seg_a;
    let ba = in.seg_b - in.seg_a;
    let denom = max(dot(ba, ba), 1e-6);
    let h = clamp(dot(pa, ba) / denom, 0.0, 1.0);
    let d = length(pa - ba * h);

    if kind > 0.5 {
        // Neon contour polyline segment.
        let line_alpha = exp(-d * 115.0) * (0.45 + u.rms * 0.45);
        let aura_alpha = exp(-d * 24.0) * (0.045 + u.rms * 0.12) * u.glow_intensity;
        let rgb = u.primary_color.rgb * (line_alpha + aura_alpha);
        let a = clamp(line_alpha * 0.85 + aura_alpha, 0.0, 1.0);
        return vec4<f32>(rgb * a, a);
    }

    // Spectrum bar capsule + glow aura.
    let bar_radius = select(0.011, 0.0085, u.is_linear_wave > 0.5);
    let bar_alpha = 1.0 - smoothstep(bar_radius - 0.004, bar_radius + 0.005, d);
    let bar_color = mix(
        u.primary_color.rgb,
        u.secondary_color.rgb,
        clamp(energy * 0.72 + h * 0.35, 0.0, 1.0)
    );
    let bar_glow = exp(-max(d - bar_radius, 0.0) * 32.0)
        * (0.05 + energy * 0.22)
        * u.glow_intensity;

    let out_rgb = bar_color * (bar_alpha + bar_glow);
    let out_alpha = clamp(bar_alpha + bar_glow, 0.0, 1.0);
    return vec4<f32>(out_rgb * out_alpha, out_alpha);
}

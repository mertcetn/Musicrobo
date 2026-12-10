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
};

@group(0) @binding(0)
var<uniform> u: ShapeUniforms;

@group(0) @binding(1)
var album_tex: texture_2d<f32>;

@group(0) @binding(2)
var album_sampler: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) pixel_pos: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VsOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 3.0,  1.0)
    );
    let p = positions[idx];
    let uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.pixel_pos = uv * u.screen_size;
    return out;
}

fn sample_band(index: u32) -> f32 {
    let vec_idx = index / 4u;
    let comp = index % 4u;
    let v = u.bands[vec_idx];
    if comp == 0u { return v.x; }
    if comp == 1u { return v.y; }
    if comp == 2u { return v.z; }
    return v.w;
}

fn dist_segment(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let denom = max(dot(ba, ba), 1e-6);
    let h = clamp(dot(pa, ba) / denom, 0.0, 1.0);
    return length(pa - ba * h);
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let p = (in.pixel_pos - u.widget_center) / max(u.widget_scale, vec2<f32>(1.0, 1.0));

    // Precompute album art UV and sample uniformly before early exits.
    let art_radius = 0.25;
    let r = length(p);
    let s = sin(u.spin_angle);
    let c = cos(u.spin_angle);
    let local_art = p / max(art_radius, 0.001);
    let rot = vec2<f32>(local_art.x * c - local_art.y * s, local_art.x * s + local_art.y * c);
    let art_uv = rot * 0.5 + vec2<f32>(0.5, 0.5);
    let sampled_art = textureSampleLevel(album_tex, album_sampler, art_uv, 0.0);

    // Quick bounding reject outside widget + glow halo.
    if abs(p.x) > 1.38 || abs(p.y) > 1.38 {
        return vec4<f32>(0.0);
    }

    var min_bar_dist = 10.0;
    var best_energy = 0.0;
    var best_along = 0.0;
    var min_contour_dist = 10.0;
    var min_pt_dist = 10.0;

    let pulse = 1.0 + u.rms * 0.04;
    let seg_limit = select(63u, 64u, u.is_closed > 0.5);

    for (var i = 0u; i < 64u; i = i + 1u) {
        let samp = u.samples[i];
        let anchor = samp.xy * pulse;
        let normal = samp.zw;
        let energy = clamp(sample_band(i) * u.sensitivity, 0.0, 1.25);

        let forward_len = select(0.025 + energy * 0.36, 0.03 + energy * 0.58, u.is_linear_wave > 0.5);
        let back_len = select(0.0, forward_len * 0.30, u.is_linear_wave > 0.5);

        let a = anchor - normal * back_len;
        let b = anchor + normal * forward_len;
        let pa = p - a;
        let ba = b - a;
        let denom = max(dot(ba, ba), 1e-6);
        let h = clamp(dot(pa, ba) / denom, 0.0, 1.0);
        let d_bar = length(pa - ba * h);

        if d_bar < min_bar_dist {
            min_bar_dist = d_bar;
            best_energy = energy;
            best_along = h;
        }

        let d_anchor = length(p - anchor);
        if d_anchor < min_pt_dist {
            min_pt_dist = d_anchor;
        }

        if i < seg_limit {
            let next_samp = u.samples[(i + 1u) % 64u];
            let d_seg = dist_segment(p, anchor, next_samp.xy * pulse);
            if d_seg < min_contour_dist {
                min_contour_dist = d_seg;
            }
        }
    }

    let bar_radius = select(0.011, 0.0085, u.is_linear_wave > 0.5);
    let bar_alpha = 1.0 - smoothstep(bar_radius - 0.004, bar_radius + 0.005, min_bar_dist);
    let bar_color = mix(
        u.primary_color.rgb,
        u.secondary_color.rgb,
        clamp(best_energy * 0.72 + best_along * 0.35, 0.0, 1.0)
    );

    let bar_glow = exp(-max(min_bar_dist - bar_radius, 0.0) * 28.0)
        * (0.06 + best_energy * 0.24)
        * u.glow_intensity;

    var contour_line = 0.0;
    var contour_aura = 0.0;
    if u.show_contour > 0.5 {
        contour_line = exp(-min_contour_dist * 115.0) * (0.50 + u.rms * 0.55);
        contour_aura = exp(-min_contour_dist * 18.0)
            * (0.08 + u.rms * 0.25)
            * u.glow_intensity;
    } else {
        contour_aura = exp(-min_pt_dist * 14.0) * 0.06 * u.glow_intensity;
    }

    var out_rgb = bar_color * bar_alpha
        + bar_color * bar_glow
        + u.primary_color.rgb * (contour_line + contour_aura);
    var out_alpha = clamp(bar_alpha + bar_glow + contour_line * 0.85 + contour_aura, 0.0, 1.0);

    // Optional center album art medallion for closed shapes.
    if u.show_center_art > 0.5 {
        let art_mask = 1.0 - smoothstep(art_radius - 0.008, art_radius + 0.006, r);
        if art_mask > 0.001 {
            let fallback_core = mix(
                vec3<f32>(0.05, 0.07, 0.11),
                u.primary_color.rgb * 0.35,
                smoothstep(0.0, art_radius, r)
            );
            let core_rgb = select(fallback_core, sampled_art.rgb, u.has_album_art > 0.5);
            let hole = 1.0 - smoothstep(0.025, 0.034, r);
            let rim = exp(-abs(r - art_radius) * 140.0) * 0.45;
            let final_core = mix(core_rgb, vec3<f32>(0.04, 0.05, 0.08), hole * 0.85)
                + u.secondary_color.rgb * rim;

            out_rgb = mix(out_rgb, final_core, art_mask);
            out_alpha = max(out_alpha, art_mask * 0.96);
        }
    }

    return vec4<f32>(out_rgb * out_alpha, out_alpha);
}

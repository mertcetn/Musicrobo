struct RadialUniforms {
    screen_size: vec2<f32>,
    widget_center: vec2<f32>,
    widget_half_size: f32,
    inner_radius_ratio: f32,
    sensitivity: f32,
    glow_intensity: f32,
    primary_color: vec4<f32>,
    secondary_color: vec4<f32>,
    rms: f32,
    spin_angle: f32,
    has_album_art: f32,
    show_center_core: f32,
    bands: array<vec4<f32>, 16>,
};

@group(0) @binding(0)
var<uniform> u: RadialUniforms;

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
    // Tight bounding quad covering only widget_center +/- 1.38 * widget_half_size.
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.38, -1.38),
        vec2<f32>( 1.38, -1.38),
        vec2<f32>( 1.38,  1.38),
        vec2<f32>(-1.38, -1.38),
        vec2<f32>( 1.38,  1.38),
        vec2<f32>(-1.38,  1.38)
    );
    let local = corners[idx];
    let pixel = u.widget_center + local * max(u.widget_half_size, 1.0);
    let ndc = vec2<f32>(
        (pixel.x / max(u.screen_size.x, 1.0)) * 2.0 - 1.0,
        1.0 - (pixel.y / max(u.screen_size.y, 1.0)) * 2.0
    );
    var out: VsOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.pixel_pos = pixel;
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

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let delta = (in.pixel_pos - u.widget_center) / max(u.widget_half_size, 1.0);
    let r = length(delta);

    // Quick reject outside widget circle + glow halo.
    if r > 1.35 {
        return vec4<f32>(0.0);
    }

    let base_radius = clamp(u.inner_radius_ratio, 0.18, 0.65) + u.rms * 0.025;
    let tau = 6.2831853;
    let angle = fract((atan2(delta.y, delta.x) + tau * 0.25) / tau);

    let bar_count = 64.0;
    let sector = angle * bar_count;
    let idx0 = u32(floor(sector)) % 64u;
    let frac_s = fract(sector);

    let angular_dist = abs(frac_s - 0.5) * (tau * max(r, 0.05) / bar_count);
    let bar_half_width = 0.011;

    let energy = clamp(sample_band(idx0) * u.sensitivity, 0.0, 1.25);
    let bar_len = 0.025 + energy * 0.42;
    let outer_radius = base_radius + bar_len;

    // Radial bars SDF.
    let radial_in = smoothstep(base_radius - 0.004, base_radius + 0.003, r);
    let radial_out = 1.0 - smoothstep(outer_radius - 0.004, outer_radius + 0.004, r);
    let angular_mask = 1.0 - smoothstep(bar_half_width - 0.002, bar_half_width + 0.002, angular_dist);
    let bar_alpha = radial_in * radial_out * angular_mask;

    let bar_color = mix(u.primary_color.rgb, u.secondary_color.rgb, clamp(energy * 0.9, 0.0, 1.0));

    // Crisp ring when glow is off, smoothly blending into neon glow halo when enabled.
    let ring_dist = abs(r - base_radius);
    let ring_aa = clamp(0.75 / max(u.widget_half_size, 1.0), 0.0008, 0.0025);
    let crisp_ring = (1.0 - smoothstep(0.0022 - ring_aa, 0.0022 + ring_aa, ring_dist)) * (0.45 + u.rms * 0.55);
    var ring_line = crisp_ring;
    var aura_glow = 0.0;
    if u.glow_intensity > 0.01 {
        let neon_ring = exp(-ring_dist * 110.0) * (0.45 + u.rms * 0.55);
        ring_line = mix(crisp_ring, neon_ring, clamp(u.glow_intensity, 0.0, 1.0));
        let radial_edge_fade = 1.0 - smoothstep(1.10, 1.34, r);
        aura_glow = exp(-abs(r - (base_radius + bar_len * 0.35)) * 7.5)
            * (0.08 + energy * 0.26)
            * u.glow_intensity
            * radial_edge_fade;
    }

    let halo_a = clamp(ring_line * 0.85 + aura_glow, 0.0, 1.0) * (1.0 - bar_alpha);
    var out_alpha = clamp(bar_alpha + halo_a, 0.0, 1.0);
    var out_rgb = bar_color * bar_alpha + u.primary_color.rgb * halo_a;

    // Center circular album art or dark vinyl core (hidden completely when disabled).
    let art_radius = base_radius - 0.022;
    let art_mask = 1.0 - smoothstep(art_radius - 0.009, art_radius + 0.006, r);
    if u.show_center_core > 0.5 && art_mask > 0.001 {
        let s = sin(u.spin_angle);
        let c = cos(u.spin_angle);
        let local = delta / max(art_radius, 0.001);
        let rot = vec2<f32>(local.x * c - local.y * s, local.x * s + local.y * c);
        let art_uv = rot * 0.5 + vec2<f32>(0.5, 0.5);
        // Always sample uniformly so texture_2d sampling remains in uniform control flow.
        let sampled_art = textureSampleLevel(album_tex, album_sampler, art_uv, 0.0);

        let fallback_core = mix(
            vec3<f32>(0.05, 0.07, 0.11),
            u.primary_color.rgb * 0.35,
            smoothstep(0.0, art_radius, r)
        );
        let core_rgb = select(fallback_core, sampled_art.rgb, u.has_album_art > 0.5);

        // Subtle center vinyl spindle ring.
        let hole = 1.0 - smoothstep(0.032, 0.042, r);
        let rim = select(0.0, exp(-abs(r - art_radius) * 140.0) * 0.45 * clamp(u.glow_intensity, 0.0, 1.0), u.glow_intensity > 0.01);
        let final_core = mix(core_rgb, vec3<f32>(0.04, 0.05, 0.08), hole * 0.85)
            + u.secondary_color.rgb * rim;

        let core_a = art_mask * 0.96;
        out_rgb = final_core * core_a + out_rgb * (1.0 - core_a);
        out_alpha = clamp(core_a + out_alpha * (1.0 - core_a), 0.0, 1.0);
    }

    return vec4<f32>(min(out_rgb, vec3<f32>(out_alpha)), out_alpha);
}

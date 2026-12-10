struct Uniforms {
    resolution: vec2<f32>,
    time: f32,
    rms: f32,
    bands: array<vec4<f32>, 16>,
};

@group(0) @binding(0)
var<uniform> u: Uniforms;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VsOut {
    // Fullscreen triangle covering NDC [-1, 1].
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(-1.0,  1.0),
        vec2<f32>( 3.0,  1.0)
    );
    let p = positions[idx];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = p * 0.5 + vec2<f32>(0.5, 0.5);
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
    let aspect = u.resolution.x / max(u.resolution.y, 1.0);
    let centered = (in.uv - vec2<f32>(0.5, 0.5)) * vec2<f32>(aspect, 1.0) * 2.0;

    let r = length(centered);
    let tau = 6.2831853;
    // Start angle from top (-Y/+Y depending on screen UV) and wrap to [0, 1).
    let angle = fract((atan2(centered.y, centered.x) + tau * 0.25) / tau);

    let bar_count = 64.0;
    let sector = angle * bar_count;
    let idx0 = u32(floor(sector)) % 64u;
    let frac_s = fract(sector);

    // Distance from center of current angular bar sector.
    let angular_dist = abs(frac_s - 0.5) * (tau * max(r, 0.05) / bar_count);
    let bar_half_width = 0.0055;

    let energy = sample_band(idx0);
    let base_radius = 0.24 + u.rms * 0.03;
    let bar_len = 0.02 + energy * 0.26;
    let outer_radius = base_radius + bar_len;

    // Bar body SDF along radial interval [base_radius, outer_radius].
    let radial_in = smoothstep(base_radius - 0.006, base_radius + 0.003, r);
    let radial_out = 1.0 - smoothstep(outer_radius - 0.006, outer_radius + 0.006, r);
    let angular_mask = 1.0 - smoothstep(bar_half_width - 0.002, bar_half_width + 0.002, angular_dist);
    let bar_alpha = radial_in * radial_out * angular_mask;

    // Subtle analytic inner ring + soft glow around the visualizer core.
    let ring_dist = abs(r - base_radius);
    let ring_line = exp(-ring_dist * 140.0) * (0.45 + u.rms * 0.55);
    let aura_glow = exp(-abs(r - (base_radius + bar_len * 0.35)) * 12.0) * (0.10 + energy * 0.28);

    // Cosmic cyan -> mint -> soft white palette matching the desktop aesthetic.
    let c_low = vec3<f32>(0.24, 0.84, 0.96);
    let c_high = vec3<f32>(0.78, 0.98, 0.92);
    let bar_color = mix(c_low, c_high, clamp(energy * 1.15, 0.0, 1.0));

    let rgb = bar_color * bar_alpha + c_low * (ring_line + aura_glow);
    let alpha = clamp(bar_alpha + ring_line * 0.85 + aura_glow, 0.0, 1.0);

    // Premultiplied alpha output for DirectComposition / DWM blending.
    return vec4<f32>(rgb * alpha, alpha);
}

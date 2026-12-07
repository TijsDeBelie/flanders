import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

@group(0) @binding(0) var hdr: texture_2d<f32>;
@group(0) @binding(1) var<uniform> exposure: f32;

// Khronos PBR Neutral and the display grade from web/src/render/look.ts.
fn neutral(input: vec3<f32>) -> vec3<f32> {
    let low = min(input.r, min(input.g, input.b));
    let offset = select(0.04, low - 6.25 * low * low, low < 0.08);
    let color = input - vec3(offset);
    let peak = max(color.r, max(color.g, color.b));
    if peak < 0.76 {
        return color;
    }
    let new_peak = 1.0 - 0.24 * 0.24 / (peak + 0.24 - 0.76);
    let desaturate = 1.0 - 1.0 / (0.15 * (peak - new_peak) + 1.0);
    return mix(color * (new_peak / peak), vec3(new_peak), desaturate);
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let input = textureLoad(hdr, vec2<i32>(in.position.xy), 0);
    let color = neutral(max(input.rgb, vec3(0.0)) * exposure);
    let luma = dot(color, vec3(0.2126, 0.7152, 0.0722));
    let saturation = mix(1.08, 0.5, smoothstep(0.42, 0.95, luma));
    let balance = mix(vec3(0.985, 0.995, 1.02), vec3(1.012, 1.0, 0.988), smoothstep(0.0, 0.6, luma));
    return vec4(clamp(mix(vec3(luma), color, saturation) * balance, vec3(0.0), vec3(1.0)), input.a);
}

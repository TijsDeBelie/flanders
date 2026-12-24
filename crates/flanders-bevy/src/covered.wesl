@group(0) @binding(0) var<uniform> areas: array<vec4<f32>, 4>;

// Two triangles for each area, as near to the eye as can be.
@vertex
fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let area = areas[index / 6u];
    let corner = vec2(f32((0x32u >> (index % 6u)) & 1u), f32((0x2cu >> (index % 6u)) & 1u));
    return vec4(mix(area.xy, area.zw, corner), 1.0, 1.0);
}

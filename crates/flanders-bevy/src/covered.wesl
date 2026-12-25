@group(0) @binding(0) var<uniform> areas: array<vec4<f32>, 4>;

struct Close {
    clip_from_world: mat4x4<f32>,
    world_from_local: array<mat4x4<f32>, 24>,
}

@group(0) @binding(0) var<uniform> close: Close;

// A building close by, a hair farther away than it is drawn later, so that it does not hide itself.
@vertex
fn solid(@location(0) position: vec3<f32>, @builtin(instance_index) index: u32) -> @builtin(position) vec4<f32> {
    let world = close.world_from_local[index] * vec4(position, 1.0);
    let clip = close.clip_from_world * vec4(world.xyz, 1.0);
    return vec4(clip.xy, clip.z * 0.9996, clip.w);
}

// Two triangles for each area, as near to the eye as can be.
@vertex
fn vertex(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let area = areas[index / 6u];
    let corner = vec2(f32((0x32u >> (index % 6u)) & 1u), f32((0x2cu >> (index % 6u)) & 1u));
    return vec4(mix(area.xy, area.zw, corner), 1.0, 1.0);
}

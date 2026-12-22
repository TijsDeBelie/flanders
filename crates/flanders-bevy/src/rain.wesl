import bevy_pbr::render::mesh_view_bindings::view;

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> focus: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1)
var<uniform> clock: vec4<f32>;

struct DropVertex {
    @location(0) seed: vec3<f32>,
    @location(2) parameters: vec2<f32>,
}

struct DropFragment {
    @builtin(position) clip: vec4<f32>,
    @location(0) coverage: f32,
}

@vertex
fn vertex(drop: DropVertex) -> DropFragment {
    let layer = drop.parameters.y;
    let span = mix(68.0, 300.0, layer);
    let height = mix(34.0, 160.0, layer);
    let fall = fract(drop.seed.y - clock.x * (21.0 + drop.seed.x * 8.0) / height);
    let cell = floor(focus.xz / span - drop.seed.xz + 0.5);
    let world_xz = (cell + drop.seed.xz) * span;
    let delta = abs(world_xz - focus.xz);
    let edge = max(delta.x, delta.y);
    let coverage = (1.0 - smoothstep(0.35, 0.5, edge / span))
        * mix(1.0, smoothstep(18.0, 37.0, edge), layer);
    let show = step(drop.seed.z, focus.w * coverage);
    let streak = vec3(0.25, mix(1.1, 2.8, layer), 0.12) * drop.parameters.x * show;
    let position = vec3(world_xz.x, focus.y + (fall - 0.45) * height, world_xz.y) + streak;
    var output: DropFragment;
    output.clip = view.clip_from_world * vec4(position, 1.0);
    output.coverage = show;
    return output;
}

@fragment
fn fragment(drop: DropFragment) -> @location(0) vec4<f32> {
    return vec4(0.456, 0.515, 0.577, 0.32 * drop.coverage);
}

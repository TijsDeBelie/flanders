import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, decompress_vertex},
    mesh_functions,
    view_transformations::position_world_to_clip,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var motion_atlas: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101)
// How many times a second each movement repeats.
var<uniform> cadence: array<vec4<f32>, 3>;
// climate[0].x is the scene clock: it stops while the village is paused, so figures hold their pose.
@group(constants::MATERIAL_BIND_GROUP) @binding(102)
var<storage, read> climate: array<vec4<f32>, 2>;

fn linear(colour: vec3<f32>) -> vec3<f32> {
    return select(pow((colour + 0.055) / 1.055, vec3(2.4)), colour / 12.92, colour <= vec3(0.04045));
}

@vertex
fn vertex(input: Vertex) -> VertexOutput {
    let v = decompress_vertex(input, input.instance_index);
    let world = mesh_functions::get_world_from_local(input.instance_index);
    let dimensions = textureDimensions(motion_atlas);
    let column = i32(clamp(v.uv_b.x * f32(dimensions.x), 0.0, f32(dimensions.x - 1u)));
    let seed = dot(world[3].xz, vec2(0.074, 0.139));
    // The movement and the colour differ from one to the next: they are in the tag, so that all share one material.
    let tag = mesh_functions::get_tag(input.instance_index);
    let clip = tag >> 24u;
    let frame = fract(climate[0].x * cadence[clip / 4u][clip % 4u] + seed) * 16.0;
    let row = i32(clip) * 16;
    let a = textureLoad(motion_atlas, vec2(column, row + i32(frame)), 0).rgb;
    let b = textureLoad(motion_atlas, vec2(column, row + (i32(frame) + 1) % 16), 0).rgb;
    let sampled = mix(a, b, fract(frame));
    let pose = sampled * vec3(2.0, 2.3, 2.0) - vec3(1.0, 0.2, 1.0);
    var out: VertexOutput;
    out.world_position = mesh_functions::mesh_position_local_to_world(world, vec4(pose, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, input.instance_index);
    out.uv = v.uv;
    out.uv_b = v.uv_b;
    @if(VERTEX_COLORS)
    out.color = v.color * vec4(linear(unpack4x8unorm(tag).zyx), 1.0);
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = input.instance_index;
    @if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(input.instance_index, world[3]);
    return out;
}

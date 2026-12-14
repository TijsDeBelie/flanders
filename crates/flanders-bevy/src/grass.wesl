import flanders_bevy::surface_weather::{cloud_shade, cloud_lighting};

import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    mesh_functions,
    mesh_view_bindings::globals,
    view_transformations::position_world_to_clip,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<storage, read> climate: array<vec4<f32>, 2>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101)
var<storage, read> trail_grid: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102)
var trail: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103)
var trail_sampler: sampler;

@vertex
fn vertex(input: Vertex) -> VertexOutput {
    let v = decompress_vertex(input, input.instance_index);
    let world = mesh_functions::get_world_from_local(input.instance_index);
    let root = v.uv;
    let tip = v.uv_b.x;
    let angle = v.uv_b.y;
    let time = climate[0].x;
    let gust = sin(time * 1.6 + root.x * 0.23 + root.y * 0.19) * 0.5 + 0.5;
    let sway = vec2(
        (0.10 + 0.14 * gust) * sin(time * 2.1 + root.x * 0.7),
        (0.06 + 0.10 * gust) * cos(time * 1.7 + root.y * 0.6),
    ) * (tip * tip * v.color.a);
    let axis = vec2(cos(angle), sin(angle));
    var offset = vec2(dot(axis, sway), dot(vec2(-axis.y, axis.x), sway));
    var flattened = 0.0;
    if trail_grid.w > 0.5 {
        let trail_uv = (v.position.xz - trail_grid.xy) / trail_grid.z;
        if all(trail_uv > vec2(0.0)) && all(trail_uv < vec2(1.0)) {
            let pressure = textureSampleLevel(trail, trail_sampler, trail_uv, 0.0).r;
            flattened = tip * pressure * 0.58;
            offset += axis * flattened * 0.52;
        }
    }
    let local = v.position + vec3(offset.x, -flattened, offset.y);
    var out: VertexOutput;
    out.world_position = mesh_functions::mesh_position_local_to_world(world, vec4(local, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, input.instance_index);
    out.color = vec4(v.color.rgb, cloud_shade(root, globals.time, climate[1].y));
    out.uv = v.uv;
    out.uv_b = v.uv_b;
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = input.instance_index;
    @if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(input.instance_index, world[3]);
    return out;
}

@fragment
fn fragment(vertex: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(vertex, front);
    let tint = mix(vec3(1.0), vec3(1.32, 1.02, 0.5), climate[0].z * 0.55);
    pbr.material.base_color = vec4(pbr.material.base_color.rgb * tint, 1.0);
    var output: FragmentOutput;
    output.color = main_pass_post_lighting_processing(pbr, cloud_lighting(apply_pbr_lighting(pbr), vertex.color.a));
    return output;
}

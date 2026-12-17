import flanders_bevy::surface_weather::{cloud_lighting, cloud_shade};

import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    mesh_functions,
    mesh_view_bindings::{globals, view},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    view_transformations::position_world_to_clip,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> map_origin: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101)
var<storage, read> climate: array<vec4<f32>, 2>;

@vertex
fn vertex(input: Vertex) -> VertexOutput {
    let v = decompress_vertex(input, input.instance_index);
    let world = mesh_functions::get_world_from_local(input.instance_index);
    let centre = mesh_functions::mesh_position_local_to_world(world, vec4(0.0, 0.0, 0.0, 1.0)).xyz;
    let toward = normalize(view.world_position - centre);
    let axis = cross(vec3(0.0, 1.0, 0.0), toward);
    let right = normalize(select(vec3(1.0, 0.0, 0.0), axis, dot(axis, axis) > 0.00001));
    let up = cross(toward, right);
    let local_x = normalize(world[0].xyz);
    let local_z = normalize(world[2].xyz);
    let angle = atan2(dot(toward, local_x), dot(toward, local_z));
    let column = fract((angle + 0.3926991) / 6.2831853) * 8.0;
    let row = select(0.0, 1.0, toward.y > 0.38);
    var out: VertexOutput;
    out.uv = (vec2(floor(column), row) + mix(vec2(0.018), vec2(0.982), v.uv)) / vec2(8.0, 2.0);
    out.world_position = vec4(centre + right * v.position.x + up * v.position.y, 1.0);
    out.position = position_world_to_clip(out.world_position.xyz);
    out.world_normal = toward;
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = input.instance_index;
    @if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(input.instance_index, world[3]);
    return out;
}

@fragment
fn fragment(vertex: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(vertex, front);
    pbr.material.base_color = alpha_discard(
        pbr.material.flags, pbr.material.alpha_cutoff, pbr.material.base_color,
    );
    let shade = cloud_shade(vertex.world_position.xz + map_origin.xy, globals.time, climate[1].y);
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, cloud_lighting(apply_pbr_lighting(pbr), shade));
    return out;
}

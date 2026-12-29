import flanders_bevy::surface_weather::{cloud_shade, cloud_lighting};

import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    mesh_functions,
    mesh_functions::get_tag,
    mesh_view_bindings::{globals, view},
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

// Where a tuft stands and its turn; its colour and width (below nothing for who walks here); its spot on the map, its height and the colour of its petals.
struct Tuft {
    root: vec4<f32>,
    color: vec4<f32>,
    more: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(104)
var<storage, read> tufts: array<Tuft>;

// How many a mesh has: `TUFTS` in grass.rs.
const TUFTS = 128u;
// How many of the last in the list are flowers: `FLOWERS` there.
const FLOWERS = 4096u;

@vertex
fn vertex(input: Vertex) -> VertexOutput {
    let v = decompress_vertex(input, input.instance_index);
    let world = mesh_functions::get_world_from_local(input.instance_index);
    var position = v.position;
    var color = v.color;
    var root = v.uv;
    var tip = v.uv_b.x;
    var angle = v.uv_b.y;
    // Grass is the same tufts again and again, put in their places here (`tuft_mesh`). Crops have their own corners.
    let tag = get_tag(input.instance_index);
    if tag > 0u {
        let tuft = tufts[(tag - 1u) * TUFTS + u32(v.uv.x)];
        root = tuft.more.xy;
        tip = v.position.y;
        angle = tuft.root.w;
        let wide = abs(tuft.color.a);
        let on_foot = tuft.color.a < 0.0;
        let petals = u32(tuft.more.w);
        // Flowers keep their size, whatever the grass round them does.
        let tall = select(tuft.more.z, 0.55 + tuft.more.z * 0.45, tag > (arrayLength(&tufts) - FLOWERS) / TUFTS);
        var part = v.position * vec3(wide, tall, wide) * select(vec3(1.0), vec3(0.4, 1.0, 0.4), on_foot);
        // A blade (`clump`): broad when seen from afar; thin, further apart and with more round it for who walks here.
        if v.uv_b.x > 5.0 {
            let more = v.uv_b.x > 20.0;
            let spine = vec2(v.uv_b.x - select(10.0, 30.0, more), v.uv_b.y);
            let near = 1.0 - smoothstep(8.0, 24.0, distance(view.world_position.xyz, tuft.root.xyz));
            let blade = spine * (1.0 + 0.9 * near) + (v.position.xz - spine) * mix(1.0, select(0.36, 0.13, on_foot), near);
            part = vec3(blade.x * wide, part.y, blade.y * wide) * select(1.0, near, more);
        }
        let turn = vec2(cos(angle), sin(angle));
        position = tuft.root.xyz
            + vec3(part.x * turn.x + part.z * turn.y, part.y, part.z * turn.x - part.x * turn.y);
        if v.color.a < 0.5 {
            color = vec4(color.rgb * tuft.color.rgb, wide);
        } else if v.color.a > 1.5 {
            let petal = vec3(f32(petals & 255u), f32((petals >> 8u) & 255u), f32((petals >> 16u) & 255u)) / 255.0;
            color = vec4(color.rgb * petal, wide);
        } else {
            color.a = wide;
        }
    }
    let time = climate[0].x;
    let gust = sin(time * 1.6 + root.x * 0.23 + root.y * 0.19) * 0.5 + 0.5;
    let sway = vec2(
        (0.10 + 0.14 * gust) * sin(time * 2.1 + root.x * 0.7),
        (0.06 + 0.10 * gust) * cos(time * 1.7 + root.y * 0.6),
    ) * (tip * tip * color.a);
    let axis = vec2(cos(angle), sin(angle));
    var offset = vec2(dot(axis, sway), dot(vec2(-axis.y, axis.x), sway));
    var flattened = 0.0;
    if trail_grid.w > 0.5 {
        let trail_uv = (position.xz - trail_grid.xy) / trail_grid.z;
        if all(trail_uv > vec2(0.0)) && all(trail_uv < vec2(1.0)) {
            let pressure = textureSampleLevel(trail, trail_sampler, trail_uv, 0.0).r;
            flattened = tip * pressure * 0.58;
            offset += axis * flattened * 0.52;
        }
    }
    let local = position + vec3(offset.x, -flattened, offset.y);
    var out: VertexOutput;
    out.world_position = mesh_functions::mesh_position_local_to_world(world, vec4(local, 1.0));
    out.position = position_world_to_clip(out.world_position.xyz);
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, input.instance_index);
    out.color = vec4(color.rgb, cloud_shade(root, globals.time, climate[1].y));
    out.uv = root;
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

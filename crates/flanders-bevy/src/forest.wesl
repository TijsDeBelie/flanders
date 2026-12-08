import flanders_bevy::surface_weather::{cloud_shade, cloud_lighting};

import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::globals,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> seasons: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101)
var<uniform> sun: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102)
var<uniform> daylight: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103)
var<uniform> sky: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104)
var<uniform> map_origin: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105)
var<storage, read> climate: array<vec4<f32>, 2>;

@fragment
fn fragment(vertex: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(vertex, front);
    var color = pbr.material.base_color.rgb;
    let seed = vertex.color.a;
    if seasons.x > 0.001 && seasons.z > 0.5 {
        let foliage = smoothstep(0.0, 0.04, color.g - color.r);
        let luma = dot(color, vec3(0.3, 0.59, 0.11)) * 1.45;
        let turned = mix(
            mix(vec3(1.18, 0.98, 0.32), vec3(1.3, 0.62, 0.2), smoothstep(0.25, 0.7, seed)),
            vec3(1.15, 0.4, 0.22),
            smoothstep(0.75, 1.0, seed),
        ) * luma;
        color = mix(color, turned, seasons.x * foliage * (0.55 + 0.45 * fract(seed * 7.13)));
    }
    if seasons.y > 0.001 {
        let flake = fract(seed * 15.83 + 0.31);
        let cover = smoothstep(0.05, 0.6, pbr.N.y + (flake - 0.5) * 0.3)
            * smoothstep(0.0, 0.5, seasons.y - flake * 0.3) * 0.85;
        color = mix(color, vec3(0.93, 0.95, 0.98), cover);
        pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, 0.7, cover);
    }
    pbr.material.base_color = vec4(color, 1.0);
    let shade = cloud_shade(vertex.world_position.xz + map_origin.xy, globals.time, climate[1].y);
    var output: FragmentOutput;
    if seasons.w > 0.5 {
        let facing_sun = max(dot(sun.xyz, normalize(vertex.world_normal)), 0.0) * (1.0 - shade);
        let illumination = (sky.xyz + daylight.xyz * (0.22 + 0.66 * facing_sun)) * (1.0 - 0.5 * shade);
        output.color = main_pass_post_lighting_processing(pbr, vec4(color * illumination, 1.0));
    } else {
        output.color = main_pass_post_lighting_processing(pbr, cloud_lighting(apply_pbr_lighting(pbr), shade));
    }
    return output;
}

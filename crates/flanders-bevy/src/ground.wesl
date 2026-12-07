import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::view,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var detail: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101)
var detail_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(102)
var<uniform> map_offset: vec4<f32>;

@fragment
fn fragment(vertex: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(vertex, front);
    let pos = vertex.world_position;
    let ground = pos.xz + map_offset.xy;
    let near = 1.0 - smoothstep(25.0, 150.0, distance(view.world_position, pos.xyz));
    let middle = textureSample(detail, detail_sampler, ground * 0.31 + vec2(0.37, 0.61));
    let broad = textureSample(detail, detail_sampler, ground * 0.065 + vec2(0.71, 0.13));
    let dx = dpdx(ground);
    let dy = dpdy(ground);
    var fine = vec4(0.5);
    var blades = 0.5;
    var clump = 0.5;
    if near > 0.0 {
        fine = textureSampleGrad(detail, detail_sampler, ground * 1.15, dx * 1.15, dy * 1.15);
        let blade_uv = mat2x2(vec2(3.4, 0.0), vec2(0.5, 0.42));
        blades = textureSampleGrad(detail, detail_sampler, blade_uv * ground, blade_uv * dx, blade_uv * dy).r;
        clump = textureSampleGrad(detail, detail_sampler, ground * 0.55 + vec2(0.19, 0.83), dx * 0.55, dy * 0.55).g;
    }
    var color = pbr.material.base_color.rgb;
    let grass = smoothstep(0.0, 0.05, color.g - max(color.r, color.b) + 0.02);
    let patch_strength = (0.9 + 0.2 * broad.g) * (0.94 + 0.12 * middle.g);
    color *= patch_strength * mix(1.0, (0.84 + 0.32 * fine.r) * (0.9 + 0.2 * blades * grass), near);
    color = mix(color, color * vec3(1.08, 1.04, 0.82), grass * smoothstep(0.55, 0.85, middle.g) * 0.6);
    color = mix(color, color * vec3(0.84, 0.95, 0.88), grass * (1.0 - smoothstep(0.1, 0.45, middle.g)) * 0.5);
    color *= mix(1.0, 0.8 + 0.3 * fine.b, near * (1.0 - grass) * 0.7);
    let sway = smoothstep(0.25, 0.75, broad.r * 0.6 + middle.g * 0.4);
    color = mix(color, mix(color * vec3(1.07, 1.05, 0.84), color * vec3(0.95, 1.02, 0.98), sway), grass * 0.7);
    color *= mix(1.0, 0.86 + 0.26 * smoothstep(0.35, 0.8, clump), grass * near);
    pbr.material.base_color = vec4(color, pbr.material.base_color.a);
    var output: FragmentOutput;
    output.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
    return output;
}

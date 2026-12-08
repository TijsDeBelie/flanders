import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{globals, view},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> map_origin: vec4<f32>;

@fragment
fn fragment(vertex: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    let depth = vertex.color.r;
    if depth <= 0.01 {
        discard;
    }
    let river = vertex.color.g > 0.5;
    let channel = vertex.color.b > 0.5;
    let coverage = smoothstep(0.01, 0.09, depth);
    let water_depth = select(depth, depth * 2.4, river);
    let shallow = exp(-water_depth * 0.62);
    let deep = vec3(0.055, 0.215, 0.33);
    let middle = vec3(0.10, 0.36, 0.46);
    let shore = vec3(0.34, 0.66, 0.66);
    var color = mix(mix(deep, middle, 1.0 - smoothstep(1.2, 5.0, water_depth)), shore, shallow * 0.85);
    let pos = vertex.world_position;
    let toward_view = normalize(view.world_position - pos.xyz);
    let reflection = pow(1.0 - clamp(toward_view.y, 0.0, 1.0), 4.0);
    color = mix(color, vec3(0.6, 0.72, 0.84), reflection * 0.45);
    let world = pos.xz + map_origin.xy;
    let time = globals.time;
    let a = world.x * 0.70 + world.y * 0.50 + time * 1.4;
    let b = world.x * -0.75 + world.y * 1.09 - time * 1.05;
    var alpha = mix(0.985, 0.42, shallow) * smoothstep(0.0, 0.1, depth + 0.05);
    var normal_scale = 0.055;
    if river {
        let bank = 1.0 - smoothstep(0.02, 0.22, depth + 0.04 * sin(a));
        color = mix(color, vec3(0.62, 0.74, 0.70), bank * 0.45);
        alpha = mix(alpha, 1.0, smoothstep(0.0, 0.55, pos.y - map_origin.z));
        normal_scale *= 0.42;
        if channel {
            color = mix(color, vec3(0.13, 0.25, 0.24), 0.48);
            alpha = 1.0;
        }
    } else {
        let crest = smoothstep(0.30, 0.85, sin(a) * sin(b));
        let foam = (1.0 - smoothstep(0.06, 0.5, depth + 0.045 * sin(a))) * crest;
        color = mix(color, vec3(0.93, 0.97, 0.98), foam * 0.54 * coverage);
        alpha = min(alpha + foam * 0.7, 1.0);
    }
    alpha = mix(alpha, 1.0, smoothstep(4.5, 7.5, depth)) * coverage;
    var pbr = pbr_input_from_standard_material(vertex, front);
    pbr.material.base_color = vec4(color, alpha);
    pbr.N = normalize(vec3(cos(a) * normal_scale, 1.0, cos(b) * normal_scale));
    var output: FragmentOutput;
    output.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
    return output;
}

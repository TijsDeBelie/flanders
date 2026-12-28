import flanders_bevy::surface_weather::{cloud_shade, cloud_lighting};
import bevy_pbr::decal::clustered::apply_decals;

import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{view, globals},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var paving: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101)
var paving_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(102)
var<uniform> road_clock: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103)
var<storage, read> climate: array<vec4<f32>, 2>;

fn hash(point: vec2<f32>) -> f32 {
    var p = fract(point * vec2(123.34, 456.21));
    p += vec2(dot(p, p + vec2(45.32)));
    return fract(p.x * p.y);
}

fn noise(point: vec2<f32>) -> f32 {
    let cell = floor(point);
    let f = smoothstep(vec2(0.0), vec2(1.0), fract(point));
    return mix(
        mix(hash(cell), hash(cell + vec2(1.0, 0.0)), f.x),
        mix(hash(cell + vec2(0.0, 1.0)), hash(cell + vec2(1.0, 1.0)), f.x),
        f.y,
    );
}

fn noise_layers(at: vec2<f32>) -> f32 {
    return noise(at * 2.1) * 0.5
        + noise(at * 5.3 + vec2(7.1)) * 0.3
        + noise(at * 11.7 + vec2(3.3)) * 0.2;
}

fn laid(uv: vec2<f32>, tier: i32) -> vec3<f32> {
    return textureSample(paving, paving_sampler, uv, min(tier, 3)).rgb;
}

@fragment
fn fragment(vertex: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(vertex, front);
    let at = vertex.world_position.xz + road_clock.xy;
    let tier = clamp(vertex.color.b, 0.0, 3.0);
    let floor_tier = i32(floor(tier));
    let fraction = fract(tier);
    let weight = select(0.0, smoothstep(0.30, 0.70, fraction + (noise_layers(at) - 0.5) * 0.62), fraction > 0.001);
    let along = mix(laid(vertex.uv, floor_tier), laid(vertex.uv, floor_tier + 1), weight);
    // Where roads meet, the stones lie by the compass. (Earth and gravel have tracks: those cross each other there.)
    let across = at * vec2(0.296, 0.25);
    let other = vec2(across.y, -across.x) + vec2(0.37, 0.21);
    let crossed = mix(laid(across, floor_tier), laid(across, floor_tier + 1), weight);
    let twice = mix(crossed, laid(other, min(floor_tier, 1)), 0.5 * (1.0 - smoothstep(0.7, 1.3, tier)));
    let surface = mix(along, twice, smoothstep(0.0, 1.0, vertex.uv_b.x));
    let edge = clamp(vertex.color.a / 0.95, 0.0, 1.0);
    let broad = noise_layers(at * 0.9 + vec2(11.0));
    let fine = noise(at * 7.0 + vec2(3.0));
    let ragged = edge + (broad - 0.5) * 0.6 + (fine - 0.5) * 0.22;
    let fringe = 1.0 - smoothstep(0.22, 0.62, ragged);
    var color = mix(surface, surface * vec3(0.78, 0.74, 0.55) + vec3(0.015, 0.02, 0.0), fringe * 0.45);
    color *= (0.94 + 0.06 * sin(at.x * 1.7 + at.y * 2.3)) * (0.9 + 0.2 * noise_layers(at * 0.33 + vec2(5.0)));
    let grow = clamp((road_clock.z - vertex.color.r) / 240.0, 0.0, 1.0);
    let alpha = 0.97 * smoothstep(0.04, 0.46, ragged) * smoothstep(0.0, 0.12, edge)
        * (1.0 - smoothstep(grow * 1.2 - 0.2, grow * 1.2, vertex.color.g));
    let range = distance(view.world_position, vertex.world_position.xyz);
    let relief = 1.0 - smoothstep(22.0, 85.0, range);
    let loose_ground = 1.0 - smoothstep(0.9, 2.0, tier);
    let rut = (1.0 - smoothstep(0.04, 0.20, abs(edge - 0.46 + (broad - 0.5) * 0.1)))
        * loose_ground * relief;
    let wet = climate[1].x * (1.0 - climate[0].w);
    let puddle = rut * smoothstep(0.35, 0.62, broad + wet * 0.28 - 0.2) * wet;
    color *= 1.0 - rut * 0.16 - puddle * 0.28;
    pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, 0.12, puddle);
    let height = dot(surface, vec3(0.3, 0.59, 0.11)) * 0.55 - rut * 0.20;
    let gradient = vec2(dpdx(height), dpdy(height)) * relief * (1.0 - puddle * 0.96);
    let dx = normalize(dpdx(vertex.world_position.xyz));
    let dy = normalize(dpdy(vertex.world_position.xyz));
    let cross_x = cross(dy, pbr.N);
    let cross_y = cross(pbr.N, dx);
    let determinant = dot(dx, cross_x) * select(-1.0, 1.0, front);
    let bent = abs(determinant) * pbr.N - sign(determinant) * (gradient.x * cross_x + gradient.y * cross_y);
    if dot(bent, bent) > 1e-12 {
        pbr.N = normalize(bent);
    }
    pbr.material.base_color = vec4(color, alpha);
    apply_decals(&pbr);
    var output: FragmentOutput;
    let shade = cloud_shade(at, globals.time, climate[1].y);
    output.color = main_pass_post_lighting_processing(pbr, cloud_lighting(apply_pbr_lighting(pbr), shade));
    return output;
}

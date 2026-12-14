import flanders_bevy::surface_weather::{snow_noise, cloud_shade, cloud_lighting};

import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::{view, globals},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var detail: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101)
var detail_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(102)
var<uniform> map_offset: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103)
var<storage, read> climate: array<vec4<f32>, 2>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104)
var photo_albedo: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105)
var photo_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(106)
var photo_normal: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(107)
var photo_arm: texture_2d_array<f32>;

struct Photo {
    albedo: vec3<f32>,
    normal: vec3<f32>,
    arm: vec3<f32>,
}

// One photo layer at two scales: close up the fine scan, further out a larger
// repeat, so neither the tiling nor a blur shows at map height.
fn photo_layer(uv: vec2<f32>, layer: u32, far: f32) -> Photo {
    let near_uv = uv * 0.32;
    let far_uv = uv * 0.071 + vec2(0.37, 0.11);
    var result: Photo;
    result.albedo = mix(
        textureSample(photo_albedo, photo_sampler, near_uv, layer).rgb,
        textureSample(photo_albedo, photo_sampler, far_uv, layer).rgb,
        far,
    );
    result.normal = mix(
        textureSample(photo_normal, photo_sampler, near_uv, layer).xyz,
        textureSample(photo_normal, photo_sampler, far_uv, layer).xyz,
        far,
    ) * 2.0 - vec3(1.0);
    result.arm = mix(
        textureSample(photo_arm, photo_sampler, near_uv, layer).rgb,
        textureSample(photo_arm, photo_sampler, far_uv, layer).rgb,
        far,
    );
    return result;
}

@fragment
fn fragment(vertex: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(vertex, front);
    let pos = vertex.world_position;
    let ground = pos.xz + map_offset.xy;
    let range = distance(view.world_position, pos.xyz);
    let near = 1.0 - smoothstep(25.0, 150.0, range);
    let bump = 0.9 * (1.0 - smoothstep(30.0, 120.0, range));
    let middle = textureSample(detail, detail_sampler, ground * 0.31 + vec2(0.37, 0.61));
    let broad = textureSample(detail, detail_sampler, ground * 0.065 + vec2(0.71, 0.13));
    let surface_x = dpdx(pos.xyz);
    let surface_y = dpdy(pos.xyz);
    let dx = surface_x.xz;
    let dy = surface_y.xz;
    var fine = vec4(0.5);
    var blades = 0.5;
    var clump = 0.5;
    if near > 0.0 {
        fine = textureSampleGrad(detail, detail_sampler, ground * 1.15, dx * 1.15, dy * 1.15);
        let blade_uv = mat2x2(vec2(3.4, 0.0), vec2(0.5, 0.42));
        blades = textureSampleGrad(detail, detail_sampler, blade_uv * ground, blade_uv * dx, blade_uv * dy).r;
        clump = textureSampleGrad(detail, detail_sampler, ground * 0.55 + vec2(0.19, 0.83), dx * 0.55, dy * 0.55).g;
    }
    let grain = textureSample(detail, detail_sampler, vec2(ground.x, -ground.y) * 0.22915).a;
    var color = pbr.material.base_color.rgb * grain;
    let grass = smoothstep(0.0, 0.05, color.g - max(color.r, color.b) + 0.02);
    let patch_strength = (0.9 + 0.2 * broad.g) * (0.94 + 0.12 * middle.g);
    color *= patch_strength * mix(1.0, (0.84 + 0.32 * fine.r) * (0.9 + 0.2 * blades * grass), near);
    color = mix(color, color * vec3(1.08, 1.04, 0.82), grass * smoothstep(0.55, 0.85, middle.g) * 0.6);
    color = mix(color, color * vec3(1.26, 0.98, 0.5), grass * climate[0].z * (0.45 + 0.35 * middle.g));
    color = mix(color, color * vec3(0.84, 0.95, 0.88), grass * (1.0 - smoothstep(0.1, 0.45, middle.g)) * 0.5);
    color *= mix(1.0, 0.8 + 0.3 * fine.b, near * (1.0 - grass) * 0.7);
    let sway = smoothstep(0.25, 0.75, broad.r * 0.6 + middle.g * 0.4);
    color = mix(color, mix(color * vec3(1.07, 1.05, 0.84), color * vec3(0.95, 1.02, 0.98), sway), grass * 0.7);
    color *= mix(1.0, 0.86 + 0.26 * smoothstep(0.35, 0.8, clump), grass * near);
    let snow = climate[0].w;
    let wet = climate[1].x;
    let upward = pbr.N.y;
    let photos = map_offset.z > 0.5;
    if photos {
        // Scanned grass, earth and rock, weighted by the terrain's own
        // colour and slope. The layers are recoloured to mid grey when loaded, so they
        // add detail without changing the map's palette.
        let far = smoothstep(18.0, 90.0, range);
        let steep = 1.0 - smoothstep(0.62, 0.86, upward);
        let w_grass = grass * (1.0 - steep);
        let w_rock = steep;
        let w_earth = max(1.0 - w_grass - w_rock, 0.0);
        let total = w_grass + w_earth + w_rock;
        let g = photo_layer(ground, 0u, far);
        let e = photo_layer(ground, 1u, far);
        let r = photo_layer(ground, 2u, far);
        let albedo = (g.albedo * w_grass + e.albedo * w_earth + r.albedo * w_rock) / total;
        let normal = (g.normal * w_grass + e.normal * w_earth + r.normal * w_rock) / total;
        let arm = (g.arm * w_grass + e.arm * w_earth + r.arm * w_rock) / total;
        let fade = 1.0 - smoothstep(150.0, 420.0, range);
        color *= mix(vec3(1.0), albedo / 0.2140, fade);
        pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, arm.g, fade);
        pbr.diffuse_occlusion *= mix(1.0, arm.r, fade);
        // The scans lie flat on the map: u runs along +x and v along +z.
        let bent = pbr.N * max(normal.z, 0.2) + vec3(normal.x, 0.0, normal.y) * fade;
        pbr.N = normalize(bent);
    }
    if bump > 0.0 && !photos && dot(surface_x, surface_x) > 1e-14 && dot(surface_y, surface_y) > 1e-14 {
        let uv = ground * 1.15;
        let gx = dx * 1.15;
        let gy = dy * 1.15;
        let gradient = vec2(
            textureSampleGrad(detail, detail_sampler, uv + gx, gx, gy).r - fine.r,
            textureSampleGrad(detail, detail_sampler, uv + gy, gx, gy).r - fine.r,
        ) * bump;
        let x = normalize(surface_x);
        let y = normalize(surface_y);
        let cross_x = cross(y, pbr.N);
        let cross_y = cross(pbr.N, x);
        let determinant = dot(x, cross_x) * select(-1.0, 1.0, front);
        let bent = abs(determinant) * pbr.N - sign(determinant)
            * (gradient.x * cross_x + gradient.y * cross_y);
        if dot(bent, bent) > 1e-12 {
            pbr.N = normalize(bent);
        }
    }
    if snow > 0.001 {
        let flecks = snow_noise(ground * 0.45) * 0.6 + snow_noise(ground * 2.3 + vec2(7.0)) * 0.4;
        let incline = smoothstep(0.38, 0.62, pbr.N.y + (flecks - 0.5) * 0.3);
        let cover = incline * smoothstep(0.0, 0.35, snow - (1.0 - flecks) * 0.45 + 0.2)
            * (0.86 + 0.14 * smoothstep(0.25, 0.5, flecks)) * smoothstep(0.0, 0.12, snow);
        let baked_tone = mix(1.0, dot(vertex.color.rgb, vec3(0.333)), 0.55);
        let snow_color = vec3(0.95, 0.96, 0.98) * (0.93 + 0.09 * flecks) * baked_tone;
        color = mix(color, snow_color, cover);
        pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, 0.7, cover);
    }
    let up = smoothstep(0.2, 0.9, upward);
    let wet_ground = wet * (1.0 - snow);
    color *= 1.0 - wet_ground * (0.22 + 0.18 * up);
    pbr.material.perceptual_roughness *= 1.0 - wet_ground * up * 0.65;
    pbr.material.base_color = vec4(color, pbr.material.base_color.a);
    var output: FragmentOutput;
    let shade = cloud_shade(ground, globals.time, climate[1].y);
    output.color = main_pass_post_lighting_processing(pbr, cloud_lighting(apply_pbr_lighting(pbr), shade));
    return output;
}

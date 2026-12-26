import flanders_bevy::surface_weather::{snow_noise, cloud_shade, cloud_lighting};
import bevy_pbr::decal::clustered::apply_decals;

import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_functions::get_tag,
    mesh_view_bindings::globals,
    pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
};

@if(BINDLESS)
import bevy_render::bindless::bindless_textures_2d;
@if(BINDLESS)
import bevy_pbr::render::mesh_bindings::mesh;

// `BuildingPlace` and `SceneMotion::climate`: one of each per material, or shared by all where the card allows it.
struct BuildingPlace {
    origin: vec4<f32>,
}

@if(BINDLESS) {
struct BuildingWeatherBindings {
    place: u32,
    climate: u32,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<storage> weather_indices: array<BuildingWeatherBindings>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<storage> places: array<BuildingPlace>;
}
@else {
@group(constants::MATERIAL_BIND_GROUP) @binding(50) var<uniform> place: BuildingPlace;
@group(constants::MATERIAL_BIND_GROUP) @binding(51) var climate_picture: texture_2d<f32>;
}

@fragment
fn fragment(vertex: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    @if(BINDLESS)
    let slot = mesh[vertex.instance_index].material_and_lightmap_bind_group_slot & 0xffffu;
    @if(BINDLESS)
    let map_origin = places[weather_indices[slot].place].origin;
    @else
    let map_origin = place.origin;
    // Snow, wetness and daylight.
    @if(BINDLESS)
    let climate = textureLoad(bindless_textures_2d[weather_indices[slot].climate], vec2(0), 0);
    @else
    let climate = textureLoad(climate_picture, vec2(0), 0);
    var pbr = pbr_input_from_standard_material(vertex, front);
    pbr.material.base_color = alpha_discard(
        pbr.material.flags, pbr.material.alpha_cutoff, pbr.material.base_color,
    );
    apply_decals(&pbr);
    // `BuildingShell::tag`: what sets this building apart from others with the same material.
    var tag = get_tag(vertex.instance_index);
    // A block of houses in one mesh (blocks.rs): each corner has the tag of its own house.
    @if(VERTEX_UVS_B)
    tag = select(tag, 0x80000000u | u32(round(vertex.uv_b.x)), (tag & 0x40000000u) != 0u);
    let shell = tag >> 31u;
    let tint = (f32(tag & 3u) - 1.5) * 0.036;
    let stains = (f32((tag >> 2u) & 3u) + 1.0) * 0.027;
    // Damage, burning, charred, age.
    let condition = vec4(
        f32((tag >> 4u) & 3u), f32((tag >> 6u) & 1u), f32((tag >> 7u) & 1u), f32((tag >> 8u) & 3u) / 3.0,
    );
    let window_light = f32((tag >> 11u) & 1u) * select(0.14, 1.0, ((tag >> 10u) & 1u) == 1u);
    let snow = climate.x;
    let wet = climate.y * (1.0 - snow);
    let up = pbr.N.y;
    let ground = vertex.world_position.xz + map_origin.xy;
    // Nothing real reflects more than about 80%: trim and plaster that the kit left at pure white would clip to glare in the sun.
    var rgb = min(pbr.material.base_color.rgb, vec3(0.8));
    if window_light > 0.0 {
        let night = 1.0 - climate.z;
        let seed = dot(floor(ground * 2.0), vec2(0.71, 0.39));
        let flicker = 0.85 + 0.10 * sin(globals.time * 14.0 + seed) + 0.05 * sin(globals.time * 25.0 - seed);
        pbr.material.emissive += vec4(vec3(2.3, 0.96, 0.31) * flicker * window_light * night, 0.0);
    }
    if shell == 1u {
        let stain = smoothstep(0.25, 0.74, snow_noise(ground * 1.35 + vertex.world_position.y * 0.35));
        rgb *= vec3(1.0 + tint, 1.0, 1.0 - tint) * (1.0 - stain * stains);
        pbr.material.perceptual_roughness = min(1.0, pbr.material.perceptual_roughness + stain * stains);
    }
    if condition.x > 0.0 || condition.z > 0.0 || condition.w > 0.0 {
        let at = vertex.world_position;
        let grain = snow_noise(ground * 1.4 + vec2(at.y * 2.7, -at.y * 1.8));
        let cracks = 1.0 - smoothstep(0.008, 0.049, abs(grain - 0.47));
        rgb *= 1.0 - cracks * 0.14 * condition.x;
        rgb = mix(rgb, rgb * vec3(0.77, 0.82, 0.69), grain * condition.w * 0.32);
        rgb *= 1.0 - smoothstep(0.25, 0.77, grain) * condition.z * 0.69;
        let ember = smoothstep(0.82, 0.96, grain) * condition.y;
        pbr.material.emissive += vec4(vec3(1.7, 0.30, 0.045) * ember * (0.65 + 0.35 * sin(globals.time * 8.0 + grain * 90.0)), 0.0);
    }
    // Weathering that every building gets, seeded by where it stands: moss on the surfaces that face the sky, and the long
    // dark streaks rain leaves down a wall. Both fade under snow.
    if snow < 0.6 {
        let open = 1.0 - snow;
        let at = vertex.world_position;
        if up > 0.35 {
            let patches = snow_noise(ground * 0.42 + vec2(3.1, -1.7));
            let moss = smoothstep(0.55, 0.82, patches) * smoothstep(0.35, 0.85, up) * open;
            let luma = dot(rgb, vec3(0.3, 0.55, 0.15));
            rgb = mix(rgb, vec3(0.55, 0.9, 0.32) * luma * 0.85, moss * 0.4);
            pbr.material.perceptual_roughness = min(1.0, pbr.material.perceptual_roughness + moss * 0.25);
        }
        if up < 0.6 {
            let streaks = snow_noise(vec2(dot(ground, vec2(1.7, 1.1)), at.y * 0.28));
            let wall = 1.0 - smoothstep(0.25, 0.6, up);
            rgb *= 1.0 - wall * smoothstep(0.58, 0.82, streaks) * 0.17 * open;
        }
    }
    if snow > 0.001 {
        let flecks = snow_noise(ground * 0.45) * 0.6
            + snow_noise(ground * 2.3 + vec2(7.0)) * 0.4;
        let cover = smoothstep(0.38, 0.62, up + (flecks - 0.5) * 0.3)
            * smoothstep(0.0, 0.35, snow - (1.0 - flecks) * 0.45 + 0.2)
            * (0.86 + 0.14 * smoothstep(0.25, 0.5, flecks));
        var snow_color = vec3(0.95, 0.96, 0.98) * (0.93 + 0.09 * flecks);
        @if(VERTEX_COLORS)
        snow_color *= mix(1.0, dot(vertex.color.rgb, vec3(0.333)), 0.55);
        rgb = mix(rgb, snow_color, cover);
        pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, 0.7, cover);
    }
    let flat = smoothstep(0.2, 0.9, up);
    rgb *= 1.0 - wet * (0.22 + 0.18 * flat);
    pbr.material.perceptual_roughness *= 1.0 - wet * flat * 0.65;
    pbr.material.base_color = vec4(rgb, pbr.material.base_color.a);
    var lit = pbr.material.base_color;
    if (pbr.material.flags & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        lit = cloud_lighting(apply_pbr_lighting(pbr), cloud_shade(ground, globals.time, climate.z));
    }
    var output: FragmentOutput;
    output.color = main_pass_post_lighting_processing(pbr, lit);
    return output;
}

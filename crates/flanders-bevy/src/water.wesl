import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    mesh_view_bindings::view,
    mesh_functions,
    view_transformations::{position_world_to_clip, position_world_to_ndc, ndc_to_uv},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};
import bevy_pbr::prepass::utils as prepass_utils;

@group(constants::MATERIAL_BIND_GROUP) @binding(100)
var<uniform> map_origin: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101)
var ripples: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102)
var ripple_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(103)
var<storage, read> clock: vec4<f32>;

// Screen-space reflection: march the reflected ray through the depth prepass and fetch the
// opaque scene where it passes behind something. Returns the colour and how sure the hit is.
// (the opaque-scene copy is bound only while the camera has ScreenSpaceTransmission: High and Ultra)
@if(DEPTH_PREPASS && VIEW_TRANSMISSION_TEXTURE)
fn traced(origin: vec3<f32>, ray: vec3<f32>, distance: f32) -> vec4<f32> {
    let size = view.viewport.zw;
    var step = clamp(distance * 0.03, 0.25, 6.0);
    var travelled = step;
    var previous = 0.0;
    for (var i = 0; i < i32(map_origin.z); i += 1) {
        let at = origin + ray * travelled;
        let ndc = position_world_to_ndc(at);
        if any(abs(ndc.xy) > vec2(1.0)) || ndc.z <= 0.0 {
            return vec4(0.0);
        }
        let uv = ndc_to_uv(ndc.xy);
        let scene = prepass_utils::prepass_depth(vec4(uv * size, 0.0, 1.0), 0u);
        // Reverse Z: the ray point is behind the scene when its depth is smaller.
        if scene > ndc.z && scene > 0.0 {
            // Refine between the last two points.
            var low = previous;
            var high = travelled;
            for (var j = 0; j < 5; j += 1) {
                let middle = 0.5 * (low + high);
                let p = position_world_to_ndc(origin + ray * middle);
                if prepass_utils::prepass_depth(vec4(ndc_to_uv(p.xy) * size, 0.0, 1.0), 0u) > p.z {
                    high = middle;
                } else {
                    low = middle;
                }
            }
            let hit = position_world_to_ndc(origin + ray * high);
            let hit_uv = ndc_to_uv(hit.xy);
            // A hit far behind the surface it went under is a gap, not a reflection.
            let gap = abs(1.0 / max(prepass_utils::prepass_depth(vec4(hit_uv * size, 0.0, 1.0), 0u), 1e-7)
                - 1.0 / max(hit.z, 1e-7));
            let solid = 1.0 - smoothstep(0.0, 0.15, gap / max(1.0 / max(hit.z, 1e-7), 1.0));
            let edge = smoothstep(0.0, 0.08, min(min(hit_uv.x, 1.0 - hit_uv.x), min(hit_uv.y, 1.0 - hit_uv.y)));
            let colour = textureSampleLevel(
                bevy_pbr::render::mesh_view_bindings::view_transmission_texture,
                bevy_pbr::render::mesh_view_bindings::view_transmission_sampler,
                hit_uv,
                0.0,
            ).rgb;
            return vec4(colour, edge * solid);
        }
        previous = travelled;
        step *= 1.12;
        travelled += step;
    }
    return vec4(0.0);
}

@if(!(DEPTH_PREPASS && VIEW_TRANSMISSION_TEXTURE))
fn traced(origin: vec3<f32>, ray: vec3<f32>, distance: f32) -> vec4<f32> {
    return vec4(0.0);
}

@vertex
fn vertex(input: Vertex) -> VertexOutput {
    let v = decompress_vertex(input, input.instance_index);
    let world = mesh_functions::get_world_from_local(input.instance_index);
    var out: VertexOutput;
    out.world_position = mesh_functions::mesh_position_local_to_world(world, vec4(v.position, 1.0));
    if v.color.b < 0.5 {
        let stage = v.color.a;
        out.world_position.y = max(clock.y, stage + clock.y * (1.0 - smoothstep(0.0, 1.2, stage)));
    }
    out.position = position_world_to_clip(out.world_position.xyz);
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, input.instance_index);
    out.color = v.color;
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = input.instance_index;
    @if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(input.instance_index, world[3]);
    return out;
}

@fragment
fn fragment(vertex: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    // The ground height and raised surface interpolate over the same triangle.
    let pos = vertex.world_position;
    let depth = pos.y - vertex.color.r;
    if depth <= 0.01 {
        discard;
    }
    let river = vertex.color.g > 0.5;
    let channel = vertex.color.b > 0.5;
    let sea = !river && !channel;
    let time = select(0.0, clock.x, sea);
    let world = pos.xz + map_origin.xy;
    let uv_a = world * 0.16 + time * vec2(0.0045, 0.0031);
    let uv_b = mat2x2(vec2(0.8, -0.6), vec2(0.6, 0.8)) * world * 0.43
        + time * vec2(-0.0072, 0.0108);
    let wave_a = textureSample(ripples, ripple_sampler, uv_a).xyz;
    var wave_b = vec3(0.5, 0.5, 1.0);
    if map_origin.w > 0.5 {
        wave_b = textureSample(ripples, ripple_sampler, uv_b).xyz;
    }
    let coverage = smoothstep(0.01, 0.09, depth);
    let water_depth = depth * select(2.4, 1.0, sea);
    let shallow = exp(-water_depth * 0.62);
    let deep = vec3(0.055, 0.215, 0.33);
    let middle = vec3(0.10, 0.36, 0.46);
    let shore = vec3(0.34, 0.66, 0.66);
    var color = mix(mix(deep, middle, 1.0 - smoothstep(1.2, 5.0, water_depth)), shore, shallow * 0.85);
    let coast_uv = world * select(0.11, 0.09, sea) + time * vec2(0.006, -0.004);
    let coast = textureSample(ripples, ripple_sampler, coast_uv).g;
    let crest = textureSample(ripples, ripple_sampler, uv_a * 2.1).g;
    if !sea {
        let bank = 1.0 - smoothstep(0.02, 0.22, depth + (coast - 0.5) * 0.12);
        color = mix(color, vec3(0.62, 0.74, 0.70), bank * 0.45);
    }
    let toward_view = normalize(view.world_position - pos.xyz);
    let reflection = pow(1.0 - clamp(toward_view.y, 0.0, 1.0), 4.0);
    let traced_reflections = map_origin.z > 0.5;
    if !traced_reflections {
        color = mix(color, vec3(0.6, 0.72, 0.84), reflection * 0.45);
    }
    var alpha = mix(0.985, 0.42, shallow) * smoothstep(0.0, 0.1, depth + 0.05);
    if sea && map_origin.w > 0.5 {
        let ripple = 0.045 * sin(time * 1.4 + world.x * 0.7 + world.y * 0.5);
        let edge = 1.0 - smoothstep(0.06, 0.5, depth + (coast - 0.5) * 0.24 + ripple);
        let flecks = smoothstep(0.78, 0.96, crest) * (1.0 - smoothstep(0.4, 2.2, depth)) * 0.35;
        let foam = clamp(edge * smoothstep(0.35, 0.7, coast + 0.25) + flecks, 0.0, 1.0);
        color = mix(color, vec3(0.93, 0.97, 0.98), foam * 0.54 * coverage);
        alpha = min(alpha + foam * 0.7, 1.0);
    }
    alpha = mix(alpha, 1.0, smoothstep(4.5, 7.5, depth));
    if river {
        alpha = mix(alpha, 1.0, smoothstep(0.0, 0.55, pos.y - clock.y));
    }
    let wave = wave_a + wave_b - vec3(1.0);
    let slope = wave.xy * select(0.7, 0.26, channel);
    var pbr = pbr_input_from_standard_material(vertex, front);
    pbr.material.base_color = vec4(color, alpha * coverage);
    pbr.N = normalize(vec3(slope.x, wave.z, slope.y));
    var lit = apply_pbr_lighting(pbr);
    if traced_reflections && !channel {
        // Ripples bend the mirror a little; the sky stays with the environment light.
        let bent = normalize(mix(vec3(0.0, 1.0, 0.0), pbr.N, 0.18));
        let ray = reflect(-toward_view, bent);
        let hit = traced(pos.xyz + bent * 0.02, ray, length(view.world_position - pos.xyz));
        let facing = clamp(dot(bent, toward_view), 0.0, 1.0);
        let fresnel = 0.02 + 0.98 * pow(1.0 - facing, 5.0);
        let amount = clamp(fresnel * 1.6 + 0.12, 0.0, 0.85) * hit.a * coverage;
        lit = vec4(mix(lit.rgb, hit.rgb, amount), max(lit.a, amount));
    }
    var output: FragmentOutput;
    output.color = main_pass_post_lighting_processing(pbr, lit);
    return output;
}

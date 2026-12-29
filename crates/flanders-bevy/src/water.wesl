import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    mesh_view_bindings::view,
    mesh_functions,
    view_transformations::{
        position_world_to_clip, position_world_to_ndc, ndc_to_uv,
        frag_coord_to_uv, depth_ndc_to_view_z,
    },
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
var<storage, read> climate: array<vec4<f32>>;
@group(constants::MATERIAL_BIND_GROUP) @binding(104)
var shore_distance: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105)
var shore_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(106)
var<uniform> shore_grid: vec4<f32>;

fn wake_foam(at: vec2<f32>, time: f32) -> f32 {
    var foam = 0.0;
    let end = 2u + min(12u, u32(max(climate[1].w, 0.0)));
    for (var i = 2u; i < end; i += 1u) {
        let source = climate[i];
        let relative = at - source.xy;
        if dot(relative, relative) > 324.0 {
            continue;
        }
        if dot(source.zw, source.zw) < 0.1 {
            let length = length(relative);
            let band = 1.0 - smoothstep(0.08, 0.33, abs(length - 0.9 - 0.16 * sin(time * 2.8)));
            foam = max(foam, band * 0.48);
        } else {
            let behind = -dot(relative, source.zw);
            let side = abs(dot(relative, vec2(-source.w, source.z)));
            let band = abs(side - 0.25 * behind - 0.45);
            let v = (1.0 - smoothstep(0.15, 0.57, band)) * smoothstep(0.0, 1.5, behind)
                * (1.0 - smoothstep(3.0, 15.0, behind));
            foam = max(foam, v * (0.65 + 0.25 * sin(behind * 2.7 + time * 4.0)));
        }
    }
    return foam;
}

fn gerstner(at: vec2<f32>, dir: vec2<f32>, k: f32, amplitude: f32, time: f32) -> vec3<f32> {
    let phase = k * dot(dir, at) - sqrt(9.81 * k) * time;
    let lead = amplitude * 0.6 * cos(phase) * dir;
    return vec3(lead.x, amplitude * sin(phase), lead.y);
}

fn rain_rings(at: vec2<f32>, time: f32) -> vec2<f32> {
    let grid = at * 2.4;
    let cell = floor(grid);
    let seed = fract(sin(dot(cell, vec2(27.13, 61.37))) * 17937.19);
    let centre = vec2(0.28 + seed * 0.44, 0.28 + fract(seed * 19.4) * 0.44);
    let from_drop = fract(grid) - centre;
    let distance = length(from_drop);
    let age = fract(time * 1.8 + seed);
    let offset = distance - age * 0.28;
    let pulse = sin(offset * 82.0) * (1.0 - smoothstep(0.0, 0.08, abs(offset))) * (1.0 - age);
    let inside = smoothstep(0.0, 0.05, min(min(fract(grid).x, fract(grid).y),
        min(1.0 - fract(grid).x, 1.0 - fract(grid).y)));
    return from_drop / max(distance, 0.001) * pulse * inside;
}

@if(DEPTH_PREPASS && VIEW_TRANSMISSION_TEXTURE)
fn refracted(at: vec4<f32>, slope: vec2<f32>, depth: f32) -> vec4<f32> {
    let uv = frag_coord_to_uv(at.xy);
    let bed = prepass_utils::prepass_depth(at, 0u);
    if bed <= 0.0 || bed >= at.z {
        return vec4(0.0);
    }
    let distance = min(depth_ndc_to_view_z(at.z) - depth_ndc_to_view_z(bed), depth * 6.0);
    let shifted_uv = clamp(uv + slope * min(distance * 0.008, 0.018), vec2(0.001), vec2(0.999));
    let displaced_bed = prepass_utils::prepass_depth(
        vec4(shifted_uv * view.main_pass_viewport.zw + view.main_pass_viewport.xy, 0.0, 1.0), 0u
    );
    let sample_uv = select(uv, shifted_uv, displaced_bed > 0.0 && displaced_bed < at.z);
    let colour = textureSampleLevel(
        bevy_pbr::render::mesh_view_bindings::view_transmission_texture,
        bevy_pbr::render::mesh_view_bindings::view_transmission_sampler,
        sample_uv, 0.0,
    ).rgb;
    return vec4(colour, exp(-distance * 0.95));
}

@if(!(DEPTH_PREPASS && VIEW_TRANSMISSION_TEXTURE))
fn refracted(at: vec4<f32>, slope: vec2<f32>, depth: f32) -> vec4<f32> {
    return vec4(0.0);
}

// Screen-space reflection: march the reflected ray through the depth prepass and fetch the
// opaque scene where it passes behind something. Returns the colour and how sure the hit is.
// (the opaque-scene copy is bound only while the camera has ScreenSpaceTransmission: High and Ultra)
@if(DEPTH_PREPASS && VIEW_TRANSMISSION_TEXTURE)
fn traced(origin: vec3<f32>, ray: vec3<f32>, distance: f32) -> vec4<f32> {
    let size = view.main_pass_viewport.zw;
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
    let clock = climate[0];
    out.world_position = mesh_functions::mesh_position_local_to_world(world, vec4(v.position, 1.0));
    if v.color.b < 0.5 {
        let stage = v.color.a;
        out.world_position.y = max(clock.y, stage + clock.y * (1.0 - smoothstep(0.0, 1.2, stage)));
    }
    @if(VERTEX_UVS_A)
    out.uv = v.uv;
    if map_origin.w >= 3.0 && v.color.g < 0.5 && length(v.uv) < 0.02 {
        let at = out.world_position.xz + map_origin.xy;
        let wave = gerstner(at, vec2(0.8, 0.6), 0.85, 0.09, clock.x)
            + gerstner(at, vec2(-0.6, 0.8), 1.4, 0.04, clock.x);
        let depth = out.world_position.y - v.color.r;
        out.world_position += vec4(wave * smoothstep(0.12, 0.85, depth), 0.0);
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
    let clock = climate[0];
    let depth = pos.y - vertex.color.r;
    if depth <= 0.01 {
        discard;
    }
    let river = vertex.color.g > 0.5;
    let channel = vertex.color.b > 0.5;
    // At its mouth a river becomes the sea by degrees, as its level does: a line across the water would give it away.
    let salt = select(select(1.0, 1.0 - smoothstep(0.0, 1.2, vertex.color.a), river), 0.0, channel);
    let sea = !river && !channel;
    let time = clock.x;
    let world = pos.xz + map_origin.xy;
    let drift = mix(-0.16 * vertex.uv, vec2(0.0045, 0.0031), salt);
    let flow = select(vec2(0.0), drift * time, map_origin.w > 0.5);
    let uv_a = world * 0.16 + flow;
    let uv_b = mat2x2(vec2(0.8, -0.6), vec2(0.6, 0.8)) * world * 0.43
        + flow * 1.8 + time * vec2(-0.0072, 0.0108);
    let wave_a = textureSample(ripples, ripple_sampler, uv_a).xyz;
    var wave_b = vec3(0.5, 0.5, 1.0);
    if map_origin.w > 0.5 {
        wave_b = textureSample(ripples, ripple_sampler, uv_b).xyz;
    }
    let coverage = smoothstep(0.01, 0.09, depth);
    let water_depth = depth * mix(2.4, 1.0, salt);
    let shallow = exp(-water_depth * 0.62);
    // Rivers carry the brown and green of the land; the sea is a colder grey-blue.
    let deep = mix(vec3(0.030, 0.088, 0.092), vec3(0.028, 0.105, 0.150), salt);
    let middle = mix(vec3(0.060, 0.140, 0.130), vec3(0.050, 0.165, 0.200), salt);
    let shore = mix(vec3(0.150, 0.210, 0.160), vec3(0.170, 0.300, 0.290), salt);
    var color = mix(mix(deep, middle, 1.0 - smoothstep(1.2, 5.0, water_depth)), shore, shallow * 0.85);
    let coast_uv = world * select(0.11, 0.09, sea) + flow * 0.7;
    let coast = textureSample(ripples, ripple_sampler, coast_uv).g;
    let crest = textureSample(ripples, ripple_sampler, uv_a * 2.1).g;
    let shore_uv = (pos.xz - shore_grid.xy) / max(shore_grid.z, 1.0);
    // How far off the bank is: as it was measured round the village, and elsewhere from how fast the bed rises. Over the
    // last stretch of what was measured the one becomes the other, or there would be a line across the water.
    let across = dpdx(pos.xz);
    let along = dpdy(pos.xz);
    let rise = dpdx(depth) * vec2(along.y, -along.x) - dpdy(depth) * vec2(across.y, -across.x);
    let slope_of_bed = length(rise) / max(abs(across.x * along.y - across.y * along.x), 1e-9);
    let guessed = min(depth / max(slope_of_bed, 1e-3), 6.0);
    let to_edge = min(shore_uv, vec2(1.0) - shore_uv) * shore_grid.z;
    let known = select(0.0, smoothstep(0.0, 60.0, min(to_edge.x, to_edge.y)), shore_grid.z > 0.0);
    let measured = abs(textureSample(shore_distance, shore_sampler, shore_uv).r - 0.5) * 12.0;
    let bank_distance = mix(guessed, measured, known);
    let bank = 1.0 - smoothstep(0.02, 0.22, depth + (coast - 0.5) * 0.12);
    color = mix(color, vec3(0.30, 0.34, 0.27), bank * 0.4 * (1.0 - salt));
    let toward_view = normalize(view.world_position - pos.xyz);
    let reflection = pow(1.0 - clamp(toward_view.y, 0.0, 1.0), 4.0);
    let traced_reflections = map_origin.z > 0.5;
    // Only Ultra has a real sky that lights the water; elsewhere its colour is painted.
    let clear_water = traced_reflections && map_origin.w >= 3.0;
    if !clear_water {
        color = mix(color, vec3(0.42, 0.54, 0.64), reflection * 0.45);
    }
    var alpha = mix(0.985, 0.42, shallow) * smoothstep(0.0, 0.1, depth + 0.05);
    if map_origin.w > 0.5 {
        let ripple = 0.045 * sin(time * 1.4 + world.x * 0.7 + world.y * 0.5);
        let edge_distance = bank_distance * 0.36;
        // (a lake in the middle of the land has no surf: only the water round the land has)
        let surf = select(0.0, smoothstep(860.0, 960.0, max(abs(world.x), abs(world.y))), sea);
        let edge = 1.0 - smoothstep(0.04, mix(0.26, 0.5, surf), edge_distance + (coast - 0.5) * 0.24 + ripple);
        let flecks = smoothstep(0.78, 0.96, crest) * (1.0 - smoothstep(0.4, 2.2, depth)) * 0.35;
        let wake = select(0.0, wake_foam(pos.xz, time), map_origin.w >= 2.0);
        // Still banks have a broken line of foam, the sea a full one.
        let broken = mix(smoothstep(0.55, 0.85, coast + 0.1) * 0.45, smoothstep(0.35, 0.7, coast + 0.25), surf);
        let foam = clamp(edge * broken + flecks * mix(0.5, 1.0, surf) + wake, 0.0, 1.0);
        color = mix(color, vec3(0.93, 0.97, 0.98), foam * 0.54 * coverage);
        alpha = min(alpha + foam * 0.7, 1.0);
    }
    alpha = mix(alpha, 1.0, smoothstep(4.5, 7.5, depth));
    let wave = wave_a + wave_b - vec3(1.0);
    let rain = climate[1].z;
    var slope = wave.xy * select(0.7, 0.26, channel);
    if rain > 0.003 && map_origin.w >= 2.0 {
        slope += rain_rings(world, time) * rain * 0.22;
    }
    var pbr = pbr_input_from_standard_material(vertex, front);
    // By moonlight water is dark and nearly grey; the blue is the day sky's.
    let night = 1.0 - climate[1].y;
    color = mix(color, vec3(dot(color, vec3(0.3, 0.55, 0.15))) * vec3(0.42, 0.55, 0.72), night * 0.8);
    pbr.material.base_color = vec4(color, alpha * coverage);
    pbr.N = normalize(vec3(slope.x, wave.z, slope.y));
    // From afar the ripples are too small to see, but they still scatter the sun: without this a whole river is one white mirror.
    let scatter = smoothstep(120.0, 700.0, length(view.world_position - pos.xyz));
    pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, 0.5, scatter);
    var lit = apply_pbr_lighting(pbr);
    if traced_reflections {
        // Ripples bend the mirror a little; the sky stays with the environment light.
        let bent = normalize(mix(vec3(0.0, 1.0, 0.0), pbr.N, 0.18));
        let ray = reflect(-toward_view, bent);
        let hit = traced(pos.xyz + bent * 0.02, ray, length(view.world_position - pos.xyz));
        let facing = clamp(dot(bent, toward_view), 0.0, 1.0);
        let fresnel = 0.02 + 0.98 * pow(1.0 - facing, 5.0);
        var transmitted = vec4(0.0);
        if clear_water {
            transmitted = refracted(vertex.position, slope, depth);
        }
        var bed = transmitted.rgb * vec3(0.72, 0.88, 0.91);
        if clear_water {
            let caustic = pow(max(1.0 - abs(wave_a.x - wave_b.y) * 9.0, 0.0), 3.0);
            bed *= 1.0 + 0.45 * caustic * (1.0 - rain);
        }
        let water_color = mix(lit.rgb, bed, transmitted.a * (1.0 - fresnel));
        let amount = clamp(fresnel * 1.6 + 0.08, 0.0, 0.85) * hit.a;
        lit = vec4(mix(water_color, hit.rgb, amount), max(lit.a, transmitted.a * coverage));
    }
    var output: FragmentOutput;
    output.color = main_pass_post_lighting_processing(pbr, lit);
    return output;
}

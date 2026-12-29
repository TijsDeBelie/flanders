import flanders_bevy::surface_weather::{cloud_shade, cloud_lighting};

import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    mesh_functions,
    mesh_functions::get_tag,
    mesh_view_bindings::{globals, view},
    view_transformations::position_world_to_clip,
    pbr_bindings,
    pbr_types::{pbr_input_new, STANDARD_MATERIAL_FLAGS_BASE_COLOR_TEXTURE_BIT},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@if(BINDLESS)
import bevy_render::bindless::{bindless_textures_2d, bindless_samplers_filtering};
@if(BINDLESS)
import bevy_pbr::render::mesh_bindings::mesh;
@if(BINDLESS)
import bevy_pbr::render::pbr_bindings::{material_array, material_indices};

// `TreePlace` and `TreeLight` of the game: one of each per material, or shared by all where the card allows it.
struct TreePlace {
    kind: vec4<f32>,
    origin: vec4<f32>,
}

@if(BINDLESS) {
struct TreeBindings {
    place: u32,
    light: u32,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<storage> tree_indices: array<TreeBindings>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<storage> places: array<TreePlace>;
}
@else {
@group(constants::MATERIAL_BIND_GROUP) @binding(50) var<uniform> place: TreePlace;
@group(constants::MATERIAL_BIND_GROUP) @binding(51) var light_picture: texture_2d<f32>;
}

// Autumn, snow, whether its leaves turn, and whether it is lit in the simple way.
var<private> seasons: vec4<f32>;
var<private> map_origin: vec4<f32>;
var<private> sun: vec4<f32>;
var<private> daylight: vec4<f32>;
var<private> sky: vec4<f32>;
// The clock of the wind, daylight for the clouds' shade, and rain.
var<private> elapsed: f32;
var<private> cloud_light: f32;
var<private> rainfall: f32;

fn light_at(slot: u32, texel: i32) -> vec4<f32> {
    @if(BINDLESS)
    return textureLoad(bindless_textures_2d[tree_indices[slot].light], vec2(texel, 0), 0);
    @else
    return textureLoad(light_picture, vec2(texel, 0), 0);
}

fn slot_of(instance: u32) -> u32 {
    @if(BINDLESS)
    return mesh[instance].material_and_lightmap_bind_group_slot & 0xffffu;
    @else
    return 0u;
}

fn look_up(slot: u32) {
    @if(BINDLESS)
    let here = places[tree_indices[slot].place];
    @else
    let here = place;
    map_origin = here.origin;
    let air = light_at(slot, 0);
    elapsed = air.x * 8.0 + air.y;
    cloud_light = air.z;
    rainfall = air.w;
    seasons = vec4(0.0, 0.0, here.kind.xy);
}

// What only the points of a tree need, not its corners.
fn look_up_light(slot: u32) {
    sun = light_at(slot, 1);
    daylight = light_at(slot, 2);
    sky = light_at(slot, 3);
    let turned = light_at(slot, 4);
    seasons = vec4(turned.xy, seasons.zw);
}

fn hash3(p: vec3<f32>) -> f32 {
    var q = fract(p * vec3(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yzx + vec3(33.33));
    return fract((q.x + q.y) * q.z);
}

fn value_noise(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let x0 = mix(
        mix(hash3(i), hash3(i + vec3(1.0, 0.0, 0.0)), u.x),
        mix(hash3(i + vec3(0.0, 1.0, 0.0)), hash3(i + vec3(1.0, 1.0, 0.0)), u.x),
        u.y,
    );
    let x1 = mix(
        mix(hash3(i + vec3(0.0, 0.0, 1.0)), hash3(i + vec3(1.0, 0.0, 1.0)), u.x),
        mix(hash3(i + vec3(0.0, 1.0, 1.0)), hash3(i + vec3(1.0, 1.0, 1.0)), u.x),
        u.y,
    );
    return mix(x0, x1, u.z);
}

// Clumps of leaves: two octaves of noise over the crown's surface, as a height for
// bumping the normal and a shade for the leaves deeper in the clump.
fn leaves(p: vec3<f32>) -> f32 {
    return value_noise(p * 2.7) * 0.65 + value_noise(p * 7.9 + vec3(3.1)) * 0.35;
}

// The pictures of far trees hold plain light, but are marked as colours for the screen, so the
// graphics card darkens them on reading. This takes that back; without it far woods were three
// times as dark as the same trees near by.
fn plain_light(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3(0.0031308));
}

fn flat_hash(p: vec2<f32>) -> f32 {
    var q = fract(vec3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + vec3(33.33));
    return fract((q.x + q.y) * q.z);
}

fn flat_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(flat_hash(i), flat_hash(i + vec2(1.0, 0.0)), u.x),
        mix(flat_hash(i + vec2(0.0, 1.0)), flat_hash(i + vec2(1.0, 1.0)), u.x),
        u.y,
    );
}

fn octahedral_frame(direction: vec3<f32>) -> vec2<f32> {
    let n = direction / max(1e-4, abs(direction.x) + abs(direction.y) + abs(direction.z));
    var xy = vec2(n.x, -n.z);
    if n.y < 0.0 {
        xy = (vec2(1.0) - abs(xy.yx)) * select(vec2(-1.0), vec2(1.0), xy >= vec2(0.0));
    }
    let tile = floor(clamp(xy * 0.5 + 0.5, vec2(0.0), vec2(0.999)) * 4.0);
    return vec2(tile.x, 3.0 - tile.y);
}

// A tree that changes to a simpler one, or back, dissolves into it (`dissolving` of forest.rs). How far it has got goes
// along with its season in the fourth part of the colour: 1 to 16 for one that comes, and below 0 for one that goes.
fn dissolving(tag: u32, seed: f32) -> f32 {
    let moment = (tag >> 23u) & 127u;
    if moment == 0u {
        return seed;
    }
    let since = (globals.time * 16.0 - f32(moment - 1u) + 127.0 * 512.0) % 127.0;
    let part = clamp(since / 9.6, 0.0, 1.0);
    let step = clamp(floor(part * 16.0) + 1.0, 1.0, 16.0);
    return clamp(seed, 0.0, 1.0) + 0.5 + 2.0 * select(step, -step, ((tag >> 30u) & 1u) == 1u);
}

// Leaves out the points of a dissolving tree that belong to the other one, and gives back its season.
fn dissolved(point: vec2<f32>, packed: f32) -> f32 {
    if packed >= 0.0 && packed < 1.75 {
        return packed;
    }
    let step = floor(packed * 0.5);
    let grain = fract(52.9829189 * fract(dot(floor(point), vec2(0.06711056, 0.00583715))));
    if (grain < abs(step) / 16.0) != (step > 0.0) {
        discard;
    }
    return clamp(packed - 2.0 * step - 0.5, 0.0, 1.0);
}

@vertex
fn vertex(input: Vertex) -> VertexOutput {
    let v = decompress_vertex(input, input.instance_index);
    look_up(slot_of(input.instance_index));
    let world = mesh_functions::get_world_from_local(input.instance_index);
    var out: VertexOutput;
    var position = mesh_functions::mesh_position_local_to_world(world, vec4(v.position, 1.0)).xyz;
    var normal = mesh_functions::mesh_normal_local_to_world(v.normal, input.instance_index);
    var color = v.color;
    // A tree by itself has its tint and season in its tag (`Tree::tag`), those far away in their corners.
    let tag = get_tag(input.instance_index);
    if (tag >> 31u) == 1u {
        let tint = vec3(f32(tag & 63u), f32((tag >> 6u) & 63u), f32((tag >> 12u) & 63u)) / 63.0;
        color = vec4(color.rgb * (0.6 + 0.8 * tint), f32((tag >> 18u) & 31u) / 31.0);
    }
    @if(VERTEX_UVS_A)
    var uv = v.uv;
    @if(VERTEX_UVS_A && VERTEX_UVS_B)
    if map_origin.w >= 1.5 {
        let centre = vec3(v.uv_b.x, v.color.a, v.uv_b.y);
        let direction = normalize(view.world_position - centre);
        let axis = cross(vec3(0.0, 1.0, 0.0), direction);
        let right = normalize(select(vec3(1.0, 0.0, 0.0), axis, dot(axis, axis) > 1e-5));
        let upward = cross(direction, right);
        let horizontal = length(position.xz - centre.xz) * select(-1.0, 1.0, uv.x > 0.5);
        position = centre + right * horizontal + upward * (position.y - centre.y);
        // (round like the crown it stands for: lit on the side of the sun, dark below)
        let side = right * (1.0 - 2.0 * uv.x) + upward * (1.0 - 2.0 * uv.y);
        normal = (direction * 0.75 + side * 0.9) / 1.48;
        let tile = octahedral_frame(direction);
        uv = (tile + mix(vec2(0.009), vec2(0.991), uv)) * 0.25;
        color.a = 1.0;
    }
    // Where on the tree a point of a leaf lies, before the wind moves it: `ragged` cuts by it.
    @if(VERTEX_UVS_A && VERTEX_UVS_B)
    if map_origin.w > 0.5 && map_origin.w < 1.5 {
        uv = vec2(position.x + position.y * 0.53, position.z - position.y * 0.47);
    }
    @if(VERTEX_UVS_B)
    if map_origin.w > 0.5 && map_origin.w < 1.5 && map_origin.z > 0.5 {
        let height = v.uv_b.x * length(world[1].xyz);
        let leaf = v.uv_b.y;
        let time = elapsed;
        let seed = color.a * 22.0;
        let wind = vec2(0.9257, 0.3787);
        let strength = pow(smoothstep(0.05, 7.0, height), 1.8);
        let gust = 0.45 + 0.55 * sin(time * 0.8 - dot(position.xz, wind) * 0.11);
        let near = 1.0 - smoothstep(25.0, 115.0, distance(view.world_position, position));
        let rain = rainfall;
        let storm = smoothstep(0.55, 0.92, rain);
        let squall = 0.68 + 0.32 * sin(time * 1.65 + position.x * 0.037);
        let trunk = wind * strength * gust * (0.18 + rain * 0.3 + storm * squall * 0.43);
        let flutter = vec2(sin(time * 4.2 + seed + height * 2.4), cos(time * 3.6 + seed - height))
            * near * strength * leaf * 0.045;
        position += vec3(trunk.x + flutter.x, flutter.y * 0.25, trunk.y + flutter.y);
    }
    color.a = dissolving(tag, color.a);
    out.world_position = vec4(position, 1.0);
    out.position = position_world_to_clip(position);
    out.world_normal = normal;
    out.color = color;
    @if(VERTEX_UVS_A)
    out.uv = uv;
    @if(VERTEX_UVS_B)
    out.uv_b = v.uv_b;
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = input.instance_index;
    @if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(input.instance_index, world[3]);
    return out;
}

fn flags_of(slot: u32) -> u32 {
    @if(BINDLESS)
    return material_array[material_indices[slot].material].flags;
    @else
    return pbr_bindings::material.flags;
}

// The colour of a point of a tree, before its blossom and snow. Most points of a wood far off are holes in the picture of a
// tree, or lie behind another tree: those are thrown out before anything else is worked out for them.
fn plain_colour(vertex: VertexOutput, slot: u32) -> vec3<f32> {
    @if(BINDLESS)
    let base = material_array[material_indices[slot].material].base_color;
    @else
    let base = pbr_bindings::material.base_color;
    var color = vertex.color * base;
    @if(VERTEX_UVS_A)
    if (flags_of(slot) & STANDARD_MATERIAL_FLAGS_BASE_COLOR_TEXTURE_BIT) != 0u {
        @if(BINDLESS)
        color *= textureSampleBias(
            bindless_textures_2d[material_indices[slot].base_color_texture],
            bindless_samplers_filtering[material_indices[slot].base_color_sampler],
            vertex.uv, view.mip_bias,
        );
        @else
        color *= textureSampleBias(pbr_bindings::base_color_texture, pbr_bindings::base_color_sampler, vertex.uv, view.mip_bias);
    }
    if map_origin.w >= 1.5 && color.a < 0.35 {
        discard;
    }
    return color.rgb;
}

// One leaf of a model is as large as a hand of leaves. Near by, its edge is bitten into and it gets light and dark spots, so
// that it reads as a tuft of small ones.
fn dapple(vertex: VertexOutput) -> f32 {
    @if(VERTEX_UVS_A && VERTEX_UVS_B)
    if map_origin.w > 0.5 && map_origin.w < 1.5 && vertex.uv_b.y > 0.5 {
        let near = 1.0 - smoothstep(70.0, 150.0, distance(vertex.world_position.xyz, view.world_position));
        if near > 0.0 {
            let tuft = flat_noise(vertex.uv * 5.3);
            if tuft < 0.33 * near {
                discard;
            }
            return mix(1.0, 0.66 + 0.62 * tuft, near);
        }
    }
    return 1.0;
}

// Blossom, the colours of autumn and snow: how much of it lies here is the fourth part.
fn in_season(plain: vec3<f32>, vertex: VertexOutput, up: f32) -> vec4<f32> {
    var color = plain;
    var seed = vertex.color.a;
    if map_origin.w >= 1.5 {
        let tint = max(vertex.color.rgb, vec3(0.01));
        color = plain_light(color / tint) * tint;
        @if(VERTEX_UVS_B)
        seed = hash3(vec3(round(vertex.uv_b.x * 8.0), 7.0, round(vertex.uv_b.y * 8.0)));
    }
    if map_origin.w > 0.5 && seasons.z > 0.5 && sun.w > 0.001 {
        let foliage = smoothstep(0.015, 0.15, color.g - color.r);
        let clusters = smoothstep(0.64, 0.85, value_noise(vertex.world_position.xyz * 2.0));
        color = mix(color, vec3(0.78, 0.54, 0.50), foliage * clusters * sun.w * 0.68);
    }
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
    var cover = 0.0;
    if seasons.y > 0.001 {
        let flake = fract(seed * 15.83 + 0.31);
        cover = smoothstep(0.05, 0.6, up + (flake - 0.5) * 0.3)
            * smoothstep(0.0, 0.5, seasons.y - flake * 0.3) * 0.85;
        color = mix(color, vec3(0.93, 0.95, 0.98), cover);
    }
    return vec4(color, cover);
}

@fragment
fn fragment(input: VertexOutput, @builtin(front_facing) front: bool) -> FragmentOutput {
    var output: FragmentOutput;
    var vertex = input;
    let slot = slot_of(input.instance_index);
    look_up(slot);
    look_up_light(slot);
    vertex.color.a = dissolved(input.position.xy, input.color.a);
    // Low and Medium: light of its own, without the engine's lamps and shadows.
    if seasons.w > 0.5 {
        let plain = plain_colour(vertex, slot) * dapple(vertex);
        let normal = normalize(vertex.world_normal);
        let color = in_season(plain, vertex, normal.y).rgb;
        let shade = cloud_shade(vertex.world_position.xz + map_origin.xy, globals.time, cloud_light);
        let facing_sun = max(dot(sun.xyz, normal), 0.0) * (1.0 - shade);
        let illumination = (sky.xyz + daylight.xyz * (0.22 + 0.66 * facing_sun)) * (1.0 - 0.5 * shade);
        var far = pbr_input_new();
        far.material.flags = flags_of(slot);
        far.frag_coord = vertex.position;
        far.world_position = vertex.world_position;
        output.color = main_pass_post_lighting_processing(far, vec4(color * illumination, 1.0));
        return output;
    }
    var pbr = pbr_input_from_standard_material(vertex, front);
    if map_origin.w >= 1.5 && pbr.material.base_color.a < 0.35 {
        discard;
    }
    let dressed = in_season(pbr.material.base_color.rgb * dapple(vertex), vertex, pbr.N.y);
    var color = dressed.rgb;
    pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, 0.7, dressed.a);
    if map_origin.z > 0.5 && color.g > color.r + 0.02 {
        // High and Ultra: break each flat crown face into lit and shaded leaf clumps.
        let p = vertex.world_position.xyz;
        let range = length(p - view.world_position);
        let detail = 1.0 - smoothstep(60.0, 260.0, range);
        let h = leaves(p);
        let e = 0.08;
        let gradient = vec3(
            leaves(p + vec3(e, 0.0, 0.0)) - h,
            leaves(p + vec3(0.0, e, 0.0)) - h,
            leaves(p + vec3(0.0, 0.0, e)) - h,
        ) / e;
        let along = gradient - pbr.N * dot(gradient, pbr.N);
        pbr.N = normalize(pbr.N - along * 0.22 * detail);
        color *= mix(1.0, 0.62 + 0.62 * h, detail);
        pbr.diffuse_occlusion *= mix(1.0, 0.55 + 0.45 * smoothstep(0.2, 0.7, h), detail);
    }
    pbr.material.base_color = vec4(color, 1.0);
    let shade = cloud_shade(vertex.world_position.xz + map_origin.xy, globals.time, cloud_light);
    output.color = main_pass_post_lighting_processing(pbr, cloud_lighting(apply_pbr_lighting(pbr), shade));
    return output;
}

import flanders_bevy::surface_weather::{snow_noise, cloud_shade, cloud_lighting};
import bevy_pbr::decal::clustered::apply_decals;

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
@group(constants::MATERIAL_BIND_GROUP) @binding(108)
var shore_distance: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(109)
var shore_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(110)
var<uniform> shore_grid: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(111)
var wear: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(112)
var wear_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(113)
var<uniform> wear_grid: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(114)
var paint: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(115)
var<uniform> painted: Painted;

// The version without paint leaves all of it out (ground_material.rs `GroundKey`).
@if(GROUND_PAINTED)
const PAINTED: bool = true;
@else
const PAINTED: bool = false;

struct Painted {
    grid: vec4<f32>,
    colours: array<vec4<f32>, 9>,
}

// What the player painted here: its colour over the natural one, how much of it is grass, how much
// is bare (earth, gravel, sand and mud apart, for their photos), how thick the flowers stand and
// how much of it is painted at all.
struct Coat {
    colour: vec3<f32>,
    lawn: f32,
    soil: vec4<f32>,
    flowers: f32,
    share: f32,
}

fn paint_kind(cell: vec2<i32>) -> u32 {
    return u32(textureLoad(paint, cell, 0).r * 255.0 + 0.5);
}

fn is_bare(kind: u32) -> bool {
    return (kind >= 3u && kind <= 5u) || kind == 8u;
}

fn coat_at(ground: vec2<f32>, natural: vec3<f32>, middle: vec3<f32>, fine: vec3<f32>) -> Coat {
    var coat = Coat(natural, 0.0, vec4(0.0), 0.0, 0.0);
    if !PAINTED {
        return coat;
    }
    // A ragged edge in place of the map's steps.
    let at = (ground - painted.grid.xy) * painted.grid.z - vec2(0.5)
        + (middle.gb - vec2(0.5)) * 2.2 + (fine.rg - vec2(0.5)) * 0.7;
    if painted.grid.w < 0.5 || any(at < vec2(3.0)) || any(at > vec2(painted.grid.w - 4.0)) {
        return coat;
    }
    let cell = vec2<i32>(floor(at));
    let part = fract(at);
    let kinds = vec4(
        paint_kind(cell), paint_kind(cell + vec2(1, 0)),
        paint_kind(cell + vec2(0, 1)), paint_kind(cell + vec2(1, 1)),
    );
    if all(kinds == vec4(0u)) {
        return coat;
    }
    let shares = vec4(
        (1.0 - part.x) * (1.0 - part.y), part.x * (1.0 - part.y),
        (1.0 - part.x) * part.y, part.x * part.y,
    );
    coat.colour = vec3(0.0);
    for (var i = 0; i < 4; i++) {
        let kind = kinds[i];
        let share = shares[i];
        coat.colour += select(natural, painted.colours[kind].rgb, kind > 0u) * share;
        coat.share += select(0.0, share, kind > 0u);
        switch kind {
            case 0u: {}
            case 3u: { coat.soil.x += share; }
            case 4u: { coat.soil.y += share; }
            case 5u: { coat.soil.z += share; }
            case 8u: { coat.soil.w += share; }
            // needles and dead leaves, with a little green
            case 7u: { coat.soil.x += share * 0.65; coat.lawn += share * 0.35; }
            default: { coat.lawn += share; }
        }
        coat.flowers += share * (select(0.0, 1.0, kind == 6u) + select(0.0, 0.15, kind == 2u));
    }
    // Bare ground is darker along its rim, where it is worn into the ground beside it.
    let nearest = cell + vec2<i32>(step(vec2(0.5), part));
    let own = paint_kind(nearest);
    if is_bare(own) {
        let beside = vec4(
            paint_kind(nearest + vec2(2, 0)), paint_kind(nearest - vec2(2, 0)),
            paint_kind(nearest + vec2(0, 2)), paint_kind(nearest - vec2(0, 2)),
        );
        let others = dot(vec4<f32>(beside != vec4(own)), vec4(1.0));
        let bare = min(dot(coat.soil, vec4(1.0)), 1.0);
        coat.colour *= mix(1.0, 0.72 * (0.8 + 0.25 * middle.g), min(1.0, others * 0.5) * bare);
    }
    return coat;
}

fn scatter_hash(at: vec2<f32>) -> f32 {
    var p = fract(at * vec2(234.34, 435.345));
    p += dot(p, p + 34.23);
    return fract(p.x * p.y);
}

struct Photo {
    albedo: vec3<f32>,
    normal: vec3<f32>,
    arm: vec4<f32>,
}

// Repeat lengths start near each scan's real footprint. A rotated, coarser
// copy breaks up repeating blades and stones and stays readable at map height.
const PHOTO_SCALE = array<f32, 7>(0.40, 0.32, 0.29, 0.43, 0.36, 0.78, 0.32);

// Every sample here is one of eighteen a pixel, over most of the screen: what would not show is not taken. That needs
// the texture's step per pixel (`dx`, `dy`) beforehand, as a shader cannot measure it inside a branch.
fn photo_layer(uv: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, layer: u32, coarse: f32) -> Photo {
    let scale = PHOTO_SCALE[layer];
    let rotation = mat2x2(vec2(0.819152, 0.573576), vec2(-0.573576, 0.819152));
    var result = Photo(vec3(0.0), vec3(0.0), vec4(0.0));
    let near = 1.0 - coarse;
    if near > 0.0 {
        let at = uv * scale;
        let x = dx * scale;
        let y = dy * scale;
        result.albedo = textureSampleGrad(photo_albedo, photo_sampler, at, layer, x, y).rgb * near;
        result.normal = vec3(textureSampleGrad(photo_normal, photo_sampler, at, layer, x, y).xy * 2.0 - vec2(1.0), 0.0) * near;
        result.arm = textureSampleGrad(photo_arm, photo_sampler, at, layer, x, y) * near;
    }
    if coarse > 0.0 {
        let turned = rotation * (scale * 0.38);
        let at = turned * uv + vec2(0.37, 0.11);
        let x = turned * dx;
        let y = turned * dy;
        let normal = textureSampleGrad(photo_normal, photo_sampler, at, layer, x, y).xy * 2.0 - vec2(1.0);
        result.albedo += textureSampleGrad(photo_albedo, photo_sampler, at, layer, x, y).rgb * coarse;
        result.normal += vec3(transpose(rotation) * normal, 0.0) * coarse;
        result.arm += textureSampleGrad(photo_arm, photo_sampler, at, layer, x, y) * coarse;
    }
    return result;
}

fn cliff_photo(pos: vec3<f32>, dx: vec3<f32>, dy: vec3<f32>, normal: vec3<f32>, far: f32) -> Photo {
    // A side that would give less than a fiftieth is left out.
    let weights = max(pow(abs(normal), vec3(4.0)) - vec3(0.01), vec3(0.0));
    let blend = weights / max(dot(weights, vec3(1.0)), 1e-4);
    var result = Photo(vec3(0.0), vec3(0.0), vec4(0.0));
    if blend.x > 0.0 {
        let x = photo_layer(pos.zy, dx.zy, dy.zy, 2u, far);
        result.albedo += x.albedo * blend.x;
        result.arm += x.arm * blend.x;
        result.normal += vec3(0.0, x.normal.y, x.normal.x) * blend.x;
    }
    if blend.y > 0.0 {
        let y = photo_layer(pos.xz, dx.xz, dy.xz, 2u, far);
        result.albedo += y.albedo * blend.y;
        result.arm += y.arm * blend.y;
        result.normal += vec3(y.normal.x, 0.0, y.normal.y) * blend.y;
    }
    if blend.z > 0.0 {
        let z = photo_layer(pos.xy, dx.xy, dy.xy, 2u, far);
        result.albedo += z.albedo * blend.z;
        result.arm += z.arm * blend.z;
        result.normal += vec3(z.normal.x, z.normal.y, 0.0) * blend.z;
    }
    return result;
}

fn mix_photo(a: Photo, b: Photo, amount: f32) -> Photo {
    return Photo(
        mix(a.albedo, b.albedo, amount),
        mix(a.normal, b.normal, amount),
        mix(a.arm, b.arm, amount),
    );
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
    let scan = map_offset.z > 0.5;
    let coat = coat_at(ground, pbr.material.base_color.rgb, middle.rgb, fine.rgb);
    let laid = min(dot(coat.soil, vec4(1.0)), 1.0);
    let base = coat.colour;
    let grain = textureSample(detail, detail_sampler, vec2(ground.x, -ground.y) * 0.22915).a;
    var color = base * mix(grain, 0.76, select(0.0, 0.65, scan));
    var grass = max(
        smoothstep(-0.007, 0.045, base.g - max(base.r, base.b)) * (1.0 - laid), min(coat.lawn, 1.0),
    );
    let patch_strength = (0.9 + 0.2 * broad.g) * (0.94 + 0.12 * middle.g);
    color *= patch_strength * mix(1.0, (0.84 + 0.32 * fine.r) * (0.9 + 0.2 * blades * grass), near);
    color = mix(color, color * vec3(1.12, 1.02, 0.81), grass * smoothstep(0.55, 0.85, middle.g) * 0.57);
    color = mix(color, color * vec3(1.26, 0.98, 0.5), grass * climate[0].z * (0.45 + 0.35 * middle.g));
    color = mix(color, color * vec3(0.84, 0.95, 0.88), grass * (1.0 - smoothstep(0.1, 0.45, middle.g)) * 0.5);
    color *= mix(1.0, 0.8 + 0.3 * fine.b, near * (1.0 - grass) * 0.7);
    let sway = smoothstep(0.25, 0.75, broad.r * 0.6 + middle.g * 0.4);
    color = mix(color, mix(color * vec3(1.07, 1.05, 0.84), color * vec3(0.95, 1.02, 0.98), sway), grass * 0.7);
    color *= mix(1.0, 0.86 + 0.26 * smoothstep(0.35, 0.8, clump), grass * near);
    // Where the villagers walk most the grass gives way to trodden earth, with a ragged edge.
    let trail = (ground - wear_grid.xy) * wear_grid.z + (middle.gb - 0.5) * 0.012;
    if wear_grid.w > 0.5 && all(trail > vec2(0.0)) && all(trail < vec2(1.0)) {
        let trodden = textureSampleLevel(wear, wear_sampler, trail, 0.0).r;
        let worn = smoothstep(0.12, 0.75, trodden + (middle.r - 0.5) * 0.25);
        // (dark, damp earth where nobody ever stops treading)
        let churned = smoothstep(0.50, 0.86, trodden + (middle.g - 0.5) * 0.4);
        let earth = mix(vec3(0.30, 0.22, 0.13), vec3(0.165, 0.108, 0.062), churned);
        color = mix(color, earth * (0.85 + 0.3 * middle.g), grass * worn * 0.85);
        grass *= 1.0 - worn * 0.9;
    }
    // Flowers seen from further off than the grass is drawn: a white, yellow or pink dot in many of
    // the cells of a painted flower meadow.
    if PAINTED && coat.flowers > 0.0 && climate[0].z < 0.5 {
        let cell = floor(ground * 0.75);
        let away = length(
            fract(ground * 0.75) - vec2(0.75)
                + vec2(scatter_hash(cell + 3.0), scatter_hash(cell + 7.0)) * 0.5,
        );
        let pick = scatter_hash(cell + 17.0);
        let bloom = select(
            select(vec3(0.83, 0.26, 0.42), vec3(0.96, 0.64, 0.05), pick < 0.8),
            vec3(0.89, 0.85, 0.69), pick < 0.45,
        );
        let blooms = step(mix(0.93, 0.55, min(coat.flowers, 1.0)), scatter_hash(cell));
        let sharp = clamp(length(dx) * 0.75, 0.02, 0.4);
        color = mix(
            color, bloom * 0.8,
            blooms * grass * (1.0 - smoothstep(0.09 - sharp * 0.5, 0.09 + sharp, away))
                * (1.0 - smoothstep(110.0, 220.0, range)),
        );
    }
    let snow = climate[0].w;
    let wet = climate[1].x;
    let upward = pbr.N.y;
    if scan {
        let far = smoothstep(18.0, 108.0, range);
        let coarse = mix(smoothstep(0.22, 0.79, middle.g) * 0.40, 1.0, far);
        let steep = 1.0 - smoothstep(0.60, 0.84, upward + (middle.b - 0.5) * 0.10);
        let turf = grass * mix(0.68, 0.98, smoothstep(0.25, 0.71, broad.g + (middle.g - 0.5) * 0.42));
        let masks = vec3(turf * (1.0 - steep), (1.0 - turf) * (1.0 - steep), steep);
        // Layers that `surfaces` below brings to nothing whatever their height: 0.22 of height cannot make up for
        // a mask that is this much smaller than the largest.
        let shown = masks * 0.72 + vec3(0.54) > vec3(max(masks.x, max(masks.y, masks.z)) * 0.72);
        let drawn = shown & (masks > vec3(0.0));
        var g = Photo(vec3(0.0), vec3(0.0), vec4(0.0));
        var e = g;
        var r = g;
        if drawn.x {
            g = photo_layer(ground, dx, dy, 0u, coarse);
        }
        if drawn.y {
            if !PAINTED || laid < 0.99 || coat.soil.x > 0.0 {
                e = photo_layer(ground, dx, dy, 1u, coarse);
            }
            if map_offset.w > 0.5 && (!PAINTED || laid < 0.99) {
                let sands = 1.0 - smoothstep(0.65, 1.85, pos.y + broad.r * 0.2);
                let gravel = smoothstep(0.52, 0.82, middle.b) * (1.0 - sands) * 0.72;
                let mud = wet * smoothstep(0.38, 0.72, 1.0 - broad.r) * (1.0 - sands);
                if gravel > 0.0 {
                    e = mix_photo(e, photo_layer(ground, dx, dy, 5u, coarse), gravel);
                }
                if mud > 0.0 {
                    e = mix_photo(e, photo_layer(ground, dx, dy, 3u, coarse), mud);
                }
                if sands > 0.0 {
                    e = mix_photo(e, photo_layer(ground, dx, dy, 4u, coarse), sands);
                }
            }
            // Painted gravel, sand and mud show their own photo, whatever lies there by nature.
            if PAINTED && coat.soil.y > 0.0 {
                let over = max(1.0 - coat.soil.z - coat.soil.w, 0.01);
                e = mix_photo(e, photo_layer(ground, dx, dy, 5u, coarse), min(coat.soil.y / over, 1.0));
            }
            if PAINTED && coat.soil.z > 0.0 {
                let over = max(1.0 - coat.soil.w, 0.01);
                e = mix_photo(e, photo_layer(ground, dx, dy, 4u, coarse), min(coat.soil.z / over, 1.0));
            }
            if PAINTED && coat.soil.w > 0.0 {
                e = mix_photo(e, photo_layer(ground, dx, dy, 3u, coarse), min(coat.soil.w, 1.0));
            }
        }
        if drawn.z {
            if map_offset.w > 0.5 {
                r = cliff_photo(vec3(ground.x, pos.y, ground.y), surface_x, surface_y, pbr.N, coarse);
            } else {
                r = photo_layer(ground, dx, dy, 2u, coarse);
                r.normal = vec3(r.normal.x, 0.0, r.normal.y);
            }
        }
        let height = masks * 0.72 + vec3(g.arm.a, e.arm.a, r.arm.a) * 0.22;
        let crest = max(height.x, max(height.y, height.z));
        let surfaces = max(height - crest + 0.32, vec3(0.0)) * masks;
        let blend = surfaces / max(dot(surfaces, vec3(1.0)), 1e-4);
        let albedo = g.albedo * blend.x + e.albedo * blend.y + r.albedo * blend.z;
        let flat_normal = g.normal * blend.x + e.normal * blend.y;
        let detail_normal = vec3(flat_normal.x, 0.0, flat_normal.y) + r.normal * blend.z;
        let arm = g.arm * blend.x + e.arm * blend.y + r.arm * blend.z;
        let fade = 1.0 - smoothstep(150.0, 420.0, range);
        // (a paint has a colour of its own: from the photo it takes mostly the light and dark)
        let scan_light = vec3(dot(albedo, vec3(0.2126, 0.7152, 0.0722)));
        let scan_tone = mix(albedo, scan_light, 0.8 * coat.share);
        let scan_colour = clamp(scan_tone / 0.214, vec3(0.48), vec3(1.86));
        color *= mix(vec3(1.0), scan_colour, fade * mix(0.83, 0.57, far));
        pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, arm.g, fade);
        pbr.diffuse_occlusion *= mix(1.0, arm.r, fade);
        let tangent = detail_normal - pbr.N * dot(pbr.N, detail_normal);
        pbr.N = normalize(pbr.N + tangent * fade * mix(0.82, 0.31, far));
    }
    if bump > 0.0 && !scan && dot(surface_x, surface_x) > 1e-14 && dot(surface_y, surface_y) > 1e-14 {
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
        var snow_color = vec3(0.95, 0.96, 0.98) * (0.93 + 0.09 * flecks) * baked_tone;
        if scan {
            let detail = textureSample(photo_albedo, photo_sampler, ground * 0.32, 6u).rgb;
            snow_color *= mix(vec3(1.0), detail / 0.214, near * 0.38);
        }
        color = mix(color, snow_color, cover);
        pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, 0.7, cover);
    }
    let up = smoothstep(0.2, 0.9, upward);
    let shore_uv = (pos.xz - shore_grid.xy) / max(shore_grid.z, 1.0);
    let in_grid = shore_grid.z > 0.0 && all(shore_uv >= vec2(0.0)) && all(shore_uv <= vec2(1.0));
    let bank = abs(textureSample(shore_distance, shore_sampler, shore_uv).r - 0.5) * 12.0;
    let shore = select(
        1.0 - smoothstep(0.04, 0.53, abs(pos.y - climate[0].y)),
        1.0 - smoothstep(0.16, 1.5, bank), in_grid,
    );
    let wet_ground = max(wet, shore * 0.58) * (1.0 - snow);
    color *= 1.0 - wet_ground * (0.22 + 0.18 * up);
    pbr.material.perceptual_roughness *= 1.0 - wet_ground * up * 0.65;
    // The rim of a pond or river: a dark, glossy band of mud right at the waterline.
    let rim = select(0.0, 1.0 - smoothstep(0.05, 0.6, bank), in_grid) * (1.0 - snow);
    color = mix(color, color * vec3(0.5, 0.45, 0.37), rim * 0.55 * up);
    pbr.material.perceptual_roughness *= 1.0 - rim * up * 0.3;
    pbr.material.base_color = vec4(color, pbr.material.base_color.a);
    apply_decals(&pbr);
    var output: FragmentOutput;
    let shade = cloud_shade(ground, globals.time, climate[1].y);
    output.color = main_pass_post_lighting_processing(pbr, cloud_lighting(apply_pbr_lighting(pbr), shade));
    return output;
}

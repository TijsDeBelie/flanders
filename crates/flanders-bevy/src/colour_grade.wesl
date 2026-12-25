import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import flanders_bevy::neutral_colour::neutral;

@group(0) @binding(0) var hdr: texture_2d<f32>;
struct Grade {
    multiplier: f32,
    grain: f32,
    tonemap: u32,
    smooth_edges: u32,
    /// How strong the edges are, how wide the clear middle is, and how soft they begin.
    edges: vec4<f32>,
    edge_colour: vec4<f32>,
}
@group(0) @binding(1) var<uniform> grade: Grade;

/// How bright a pixel of the picture looks once it is on the screen.
fn shown(at: vec2<i32>) -> f32 {
    let last = vec2<i32>(textureDimensions(hdr)) - 1;
    return bright(textureLoad(hdr, clamp(at, vec2(0), last), 0).rgb);
}

fn bright(color: vec3<f32>) -> f32 {
    return sqrt(clamp(dot(color, vec3(0.2126, 0.7152, 0.0722)) * grade.multiplier, 0.0, 1.0));
}

/// Fast approximate anti-aliasing (FXAA): where a step in an edge is found, the pixel takes over as much of its
/// neighbour across the edge as the slope there covers of it. Lone bright or dark pixels are toned down a little.
fn smoothed(at: vec2<i32>, own: vec3<f32>) -> vec3<f32> {
    let m = bright(own);
    let n = shown(at + vec2(0, 1));
    let s = shown(at - vec2(0, 1));
    let e = shown(at + vec2(1, 0));
    let w = shown(at - vec2(1, 0));
    let high = max(m, max(max(n, s), max(e, w)));
    let range = high - min(m, min(min(n, s), min(e, w)));
    if range < max(0.05, high * 0.15) {
        return own;
    }
    let ne = shown(at + vec2(1, 1));
    let nw = shown(at + vec2(-1, 1));
    let se = shown(at + vec2(1, -1));
    let sw = shown(at + vec2(-1, -1));
    let around = (2.0 * (n + s + e + w) + ne + nw + se + sw) / 12.0;
    let lone = smoothstep(0.0, 1.0, clamp(abs(around - m) / range, 0.0, 1.0));
    let level = 2.0 * abs(n + s - 2.0 * m) + abs(ne + se - 2.0 * e) + abs(nw + sw - 2.0 * w);
    let upright = 2.0 * abs(e + w - 2.0 * m) + abs(ne + nw - 2.0 * n) + abs(se + sw - 2.0 * s);
    let flat = level >= upright;
    let after = select(e, n, flat);
    let before = select(w, s, flat);
    let forward = abs(after - m) >= abs(before - m);
    let across = select(vec2(1, 0), vec2(0, 1), flat) * select(-1, 1, forward);
    let along = select(vec2(0, 1), vec2(1, 0), flat);
    let beyond = select(before, after, forward);
    let middle = (m + beyond) * 0.5;
    let limit = abs(beyond - m) * 0.25;
    var ends = vec2(12.0);
    var drift = vec2(0.0);
    for (var side = 0; side < 2; side++) {
        var reach = 1;
        for (var step = 0; step < 5; step++) {
            let there = at + along * select(-reach, reach, side == 0);
            let off = (shown(there) + shown(there + across)) * 0.5 - middle;
            if abs(off) >= limit {
                ends[side] = f32(reach);
                drift[side] = off;
                break;
            }
            reach += 1 + step;
        }
    }
    let near = select(1, 0, ends.x <= ends.y);
    var share = 0.0;
    if drift[near] != 0.0 && (drift[near] < 0.0) != (m < middle) {
        share = 0.5 - ends[near] / (ends.x + ends.y);
    }
    share = max(share, lone * lone * 0.35);
    let last = vec2<i32>(textureDimensions(hdr)) - 1;
    return mix(own, textureLoad(hdr, clamp(at + across, vec2(0), last), 0).rgb, share);
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let input = textureLoad(hdr, vec2<i32>(in.position.xy), 0);
    var color = input.rgb;
    if grade.smooth_edges != 0u {
        color = smoothed(vec2<i32>(in.position.xy), color);
    }
    // The darker edges (Bevy's vignette, for a round one in the middle that fits the window).
    if grade.edges.x > 1e-4 {
        let far = (in.uv - 0.5) / grade.edges.y;
        let clear = pow(clamp(1.0 - dot(far, far), 0.0, 1.0), grade.edges.z);
        color = mix(color, grade.edge_colour.rgb, (1.0 - clear) * grade.edges.x);
    }
    if grade.tonemap != 0u {
        color = neutral(max(color, vec3(0.0)) * grade.multiplier);
    let luma = dot(color, vec3(0.2126, 0.7152, 0.0722));
    let saturation = mix(1.08, 0.5, smoothstep(0.42, 0.95, luma));
    let balance = mix(vec3(0.985, 0.995, 1.02), vec3(1.012, 1.0, 0.988), smoothstep(0.0, 0.6, luma));
        color = mix(vec3(luma), color, saturation) * balance;
    }
    let grain = (fract(52.9829189 * fract(dot(in.position.xy, vec2(0.06711056, 0.00583715)))) - 0.5) * grade.grain;
    return vec4(clamp(color + grain, vec3(0.0), vec3(1.0)), input.a);
}

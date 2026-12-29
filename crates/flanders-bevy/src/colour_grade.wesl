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
    /// How many pixels were drawn (in the corner of the picture), or zero where all of them were.
    drawn: vec4<f32>,
}
@group(0) @binding(1) var<uniform> grade: Grade;
@group(0) @binding(2) var between: sampler;

/// How sharp a picture is made that was drawn smaller: 0.5 is the smooth curve through the pixels (Catmull-Rom), more
/// brings out what is small.
const SHARP = 0.6;

fn last_pixel() -> vec2<i32> {
    return select(vec2<i32>(textureDimensions(hdr)), vec2<i32>(grade.drawn.xy), grade.drawn.x > 0.0) - 1;
}

/// How bright a pixel of the picture looks once it is on the screen.
fn shown(at: vec2<i32>) -> f32 {
    return bright(textureLoad(hdr, clamp(at, vec2(0), last_pixel()), 0).rgb);
}

fn bright(color: vec3<f32>) -> f32 {
    return sqrt(clamp(dot(color, vec3(0.2126, 0.7152, 0.0722)) * grade.multiplier, 0.0, 1.0));
}

/// Fast approximate anti-aliasing (FXAA): where a step in an edge is found, the pixel takes over as much of its
/// neighbour across the edge as the slope there covers of it. Lone bright or dark pixels are toned down a little.
/// Tells how far towards which neighbour that is.
fn smoothed(at: vec2<i32>, own: vec3<f32>) -> vec2<f32> {
    let m = bright(own);
    let n = shown(at + vec2(0, 1));
    let s = shown(at - vec2(0, 1));
    let e = shown(at + vec2(1, 0));
    let w = shown(at - vec2(1, 0));
    let high = max(m, max(max(n, s), max(e, w)));
    let range = high - min(m, min(min(n, s), min(e, w)));
    if range < max(0.05, high * 0.15) {
        return vec2(0.0);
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
    return vec2<f32>(across) * share;
}

/// The colour at a place between the pixels, along a curve through the sixteen around it; the four in the corners hardly
/// count and are left out. It stays near what the four closest have, or light edges would get a dark rim.
fn enlarged(place: vec2<f32>) -> vec3<f32> {
    let size = grade.drawn.xy;
    let at = clamp(place, vec2(0.5), size - 0.5);
    let first = floor(at - 0.5) + 0.5;
    let f = at - first;
    let w0 = SHARP * f * (f * (2.0 - f) - 1.0);
    let w1 = 1.0 + f * f * ((SHARP - 3.0) + (2.0 - SHARP) * f);
    let w2 = f * (SHARP + f * ((3.0 - 2.0 * SHARP) + (SHARP - 2.0) * f));
    let w3 = SHARP * f * f * (f - 1.0);
    let middle = w1 + w2;
    let whole = vec2<f32>(textureDimensions(hdr));
    let a = (max(first - 1.0, vec2(0.5))) / whole;
    let b = (first + w2 / middle) / whole;
    let c = (min(first + 2.0, size - 0.5)) / whole;
    var sum = textureSampleLevel(hdr, between, b, 0.0).rgb * (middle.x * middle.y);
    sum += textureSampleLevel(hdr, between, vec2(b.x, a.y), 0.0).rgb * (middle.x * w0.y);
    sum += textureSampleLevel(hdr, between, vec2(a.x, b.y), 0.0).rgb * (w0.x * middle.y);
    sum += textureSampleLevel(hdr, between, vec2(c.x, b.y), 0.0).rgb * (w3.x * middle.y);
    sum += textureSampleLevel(hdr, between, vec2(b.x, c.y), 0.0).rgb * (middle.x * w3.y);
    sum /= middle.x * middle.y + middle.x * (w0.y + w3.y) + middle.y * (w0.x + w3.x);
    let corner = vec2<i32>(first);
    let last = last_pixel();
    let p = textureLoad(hdr, corner, 0).rgb;
    let q = textureLoad(hdr, min(corner + vec2(1, 0), last), 0).rgb;
    let r = textureLoad(hdr, min(corner + vec2(0, 1), last), 0).rgb;
    let s = textureLoad(hdr, min(corner + vec2(1, 1), last), 0).rgb;
    let low = min(min(p, q), min(r, s));
    let high = max(max(p, q), max(r, s));
    let room = (high - low) * 0.05;
    return clamp(sum, max(low - room, vec3(0.0)), high + room);
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let smaller = grade.drawn.x > 0.0;
    let place = select(in.position.xy, in.uv * grade.drawn.xy, smaller);
    let pixel = min(vec2<i32>(place), last_pixel());
    let input = textureLoad(hdr, pixel, 0);
    var color = input.rgb;
    var shift = vec2(0.0);
    if grade.smooth_edges != 0u {
        shift = smoothed(pixel, color);
    }
    if smaller {
        color = enlarged(place + shift);
    } else if any(shift != vec2(0.0)) {
        let next = clamp(pixel + vec2<i32>(sign(shift)), vec2(0), last_pixel());
        color = mix(color, textureLoad(hdr, next, 0).rgb, abs(shift.x) + abs(shift.y));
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

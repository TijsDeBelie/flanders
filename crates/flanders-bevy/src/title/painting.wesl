// The painting behind the title and loading screens, brought to life: clouds drift, chimneys smoke, water and reeds
// move, leaves fall from the oak, and the windows light up one by one while a village loads. `masks.png` tells what
// moves (see tools/title-masks.py). All positions below are pixels of the 1600 x 900 painting.
import bevy_ui_render::ui_vertex_output::UiVertexOutput;

struct Scene {
    // Pointer over the window from -1 to 1, for the parallax.
    pointer: vec2<f32>,
    // Seconds since the picture appeared.
    time: f32,
    // 0 the painted sunset, 1 night has fallen.
    evening: f32,
    // The share of the windows that are lit.
    lights: f32,
    // How far the view has moved in on the village.
    closer: f32,
    // 0 black, 1 fully shown.
    shown: f32,
    // 1 opaque; less lets the village behind through.
    alpha: f32,
};

@group(1) @binding(0) var<uniform> scene: Scene;
@group(1) @binding(1) var cover: texture_2d<f32>;
@group(1) @binding(2) var cover_sampler: sampler;
@group(1) @binding(3) var masks: texture_2d<f32>;
@group(1) @binding(4) var masks_sampler: sampler;

const SIZE = vec2<f32>(1600.0, 900.0);
const SUN = vec2<f32>(1258.0, 168.0);

fn hash(p: vec2<f32>) -> f32 {
    var q = fract(vec3<f32>(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash(i), hash(i + vec2<f32>(1.0, 0.0)), u.x),
        mix(hash(i + vec2<f32>(0.0, 1.0)), hash(i + vec2<f32>(1.0, 1.0)), u.x),
        u.y,
    );
}

fn billows(p: vec2<f32>) -> f32 {
    return noise(p) * 0.55 + noise(p * 2.1 + 7.3) * 0.3 + noise(p * 4.3 + 1.7) * 0.15;
}

fn painted(p: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(cover, cover_sampler, p / SIZE, 0.0).rgb;
}

// Sway, water, sky and nearness at a place of the painting.
fn moving(p: vec2<f32>) -> vec4<f32> {
    let uv = clamp(p / SIZE, vec2<f32>(0.001), vec2<f32>(0.998));
    return textureSampleLevel(masks, masks_sampler, uv * vec2<f32>(1.0, 0.5), 0.0);
}

// Panes, their glow, and when they light.
fn windows(p: vec2<f32>) -> vec3<f32> {
    let uv = clamp(p / SIZE, vec2<f32>(0.002), vec2<f32>(0.998));
    return textureSampleLevel(masks, masks_sampler, uv * vec2<f32>(1.0, 0.5) + vec2<f32>(0.0, 0.5), 0.0).rgb;
}

fn smoke(p: vec2<f32>, source: vec2<f32>, tall: f32, size: f32, seed: f32) -> f32 {
    let up = source.y - p.y;
    if up < 0.0 || up > tall { return 0.0; }
    let t = scene.time;
    let rise = up / tall;
    let lean = 46.0 * rise * rise * size + 9.0 * rise * sin(t * 0.35 + seed + rise * 3.0);
    let wide = (3.0 + 30.0 * rise) * size;
    let off = (p.x - source.x - lean) / wide;
    if abs(off) > 2.2 { return 0.0; }
    let puffs = billows(vec2<f32>(off * 1.3 + seed, (up - t * 13.0) / (17.0 * size)) + vec2<f32>(0.0, seed * 3.1));
    return exp(-off * off * 1.6) * smoothstep(0.26, 0.72, puffs) * smoothstep(0.0, 0.05, rise) * pow(1.0 - rise, 1.3);
}

// Distance to a line from a to b.
fn stroke(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> f32 {
    let along = b - a;
    return length(p - a - along * clamp(dot(p - a, along) / dot(along, along), 0.0, 1.0));
}

fn turned(p: vec2<f32>, angle: f32) -> vec2<f32> {
    let c = cos(angle);
    let s = sin(angle);
    return vec2<f32>(p.x * c + p.y * s, p.y * c - p.x * s);
}

fn birds(p: vec2<f32>, sharp: f32) -> f32 {
    let t = scene.time + 6.0;
    var cover_ = 0.0;
    // Two loose flocks, crossing the sky at their own pace.
    for (var flock = 0; flock < 2; flock++) {
        let k = f32(flock);
        let span = 46.0 + 21.0 * k;
        let part = fract(t / span + k * 0.43);
        let head = vec2<f32>(1660.0 - part * 1150.0, 92.0 + 34.0 * k + 20.0 * sin(part * 7.0 + k));
        if abs(p.x - head.x - 40.0) > 75.0 || abs(p.y - head.y) > 45.0 { continue; }
        for (var i = 0; i < 6; i++) {
            let n = f32(i);
            let side = select(-1.0, 1.0, i % 2 == 0);
            let row = ceil(n * 0.5);
            let wander = vec2<f32>(sin(t * 0.7 + n * 2.1), cos(t * 0.9 + n * 1.3)) * 1.8;
            let at = p - head - vec2<f32>(row * 14.0 + n, side * row * 8.0) - wander;
            let beat = sin(t * (7.5 + n * 0.35) + n * 1.9) * smoothstep(-0.4, 0.5, sin(t * 0.5 + n));
            let reach = 5.2 - k * 1.2;
            let tip = vec2<f32>(reach, -1.4 - 3.4 * beat);
            let elbow = vec2<f32>(reach * 0.45, -1.9 - 1.2 * beat);
            let q = vec2<f32>(abs(at.x), at.y);
            let wing = min(stroke(q, vec2<f32>(0.0), elbow), stroke(q, elbow, tip));
            cover_ = max(cover_, 1.0 - smoothstep(0.35, 0.6 + sharp, wing));
        }
    }
    return cover_ * 0.8;
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let t = scene.time;
    // The painting covers the window, whatever its shape; the parallax and the slow drift need a little to spare.
    let fit = max(in.size.x / SIZE.x, in.size.y / SIZE.y);
    let spare = 1.035 + 0.02 * (1.0 - exp(-t * 0.12)) + 0.16 * scene.closer;
    let scale = 1.0 / (fit * spare);
    let sharp = scale;
    let focus = mix(vec2<f32>(0.5, 0.42), vec2<f32>(0.44, 0.30), smoothstep(0.0, 1.0, scene.closer));
    let shift = scene.pointer * vec2<f32>(9.0, 5.0) + vec2<f32>(sin(t * 0.11), cos(t * 0.083)) * 3.0;
    let margin = max(SIZE * 0.5 - in.size * 0.5 * scale, vec2<f32>(0.0));
    let centre = SIZE * 0.5 + clamp((focus - 0.5) * SIZE * 1.4, -margin, margin);
    var p = centre + (in.uv - 0.5) * in.size * scale;
    let flat_ = p;
    // What hangs in front moves with the pointer, what lies far off stands still.
    p += shift * (moving(p).a - 0.35);

    let here = moving(p);
    var at = p;

    // Leaves and reeds: a slow gust that travels, and a quick flutter.
    let gust = 0.55 + 0.45 * sin(t * 0.5 - p.x * 0.006 + 1.8 * noise(vec2<f32>(t * 0.23, p.x * 0.004)));
    let flutter = noise(p * 0.045 + vec2<f32>(t * 1.1, -t * 0.7)) - 0.5;
    let bend = vec2<f32>(
        sin(t * 1.25 - p.x * 0.021 + p.y * 0.013) * 2.7 * gust + flutter * 3.4,
        cos(t * 1.7 + p.x * 0.031) * 0.9 * gust + flutter * 1.6,
    );
    at += bend * here.r;

    // Water: long ripples that get smaller with the distance.
    let far = clamp((p.y - 296.0) / 240.0, 0.05, 1.0);
    let depth = 1.0 / (far + 0.12);
    let wave = sin(p.y * 0.42 * depth * 0.5 - t * 1.5 + noise(vec2<f32>(p.x * 0.02, p.y * 0.06 - t * 0.2)) * 5.0)
        + 0.6 * sin(p.y * 0.23 * depth + p.x * 0.017 + t * 0.9);
    at += vec2<f32>(wave * 2.6 * far, wave * 0.55 * far) * here.g;

    var colour = painted(at);

    // Clouds: the sky slides by in two takes that fade into each other, so it never jumps.
    if here.b > 0.01 {
        let period = 26.0;
        let a = fract(t / period);
        let b = fract(a + 0.5);
        let along = vec2<f32>(-26.0, 1.6);
        let pa = p + along * (a - 0.5);
        let pb = p + along * (b - 0.5);
        let wa = (1.0 - abs(2.0 * a - 1.0)) * moving(pa).b;
        let wb = (1.0 - abs(2.0 * b - 1.0)) * moving(pb).b;
        let slid = (painted(pa) * wa + painted(pb) * wb + colour * 0.001) / (wa + wb + 0.001);
        colour = mix(colour, slid, here.b);
    }

    let night = smoothstep(0.0, 1.0, scene.evening);
    let sun = distance(p, SUN);
    let breath = 0.85 + 0.15 * sin(t * 0.6);
    colour += vec3<f32>(1.0, 0.52, 0.17) * (0.22 * exp(-sun * sun / 9000.0) + 0.07 * exp(-sun / 190.0)) * breath * (1.0 - night);

    // The sun's path on the water sparkles.
    if here.g > 0.02 {
        // Thin flat streaks: far wider than high, and never where the painting shows a dark bank or a lily pad.
        let cell = vec2<f32>(p.x * 0.085, p.y * 0.62 * (0.35 + 0.65 * min(depth, 2.0)));
        let glint = smoothstep(0.50, 0.86, noise(cell + vec2<f32>(t * 0.5, -t * 1.1)) * 0.55
            + noise(cell * 2.3 + vec2<f32>(-t * 0.8, t * 0.6)) * 0.45);
        let path = exp(-pow((p.x - mix(1290.0, 1100.0, far)) / (110.0 + 120.0 * far), 2.0)) + 0.10;
        let open_ = smoothstep(0.05, 0.22, dot(colour, vec3<f32>(0.33)));
        colour += vec3<f32>(1.0, 0.60, 0.30) * glint * path * here.g * (0.10 + 0.55 * open_) * (1.0 - 0.6 * night);
    }

    let flying = birds(p, sharp) * smoothstep(0.15, 0.7, here.b);
    colour = mix(colour, vec3<f32>(0.035, 0.026, 0.022), flying * (1.0 - 0.7 * night));

    // Dusk to night: cooler and darker, the sky first a deep blue; the fields go before the sky does.
    let grey = dot(colour, vec3<f32>(0.2126, 0.7152, 0.0722));
    let blue = mix(vec3<f32>(grey), colour, 0.42) * mix(vec3<f32>(0.20, 0.27, 0.42), vec3<f32>(0.30, 0.40, 0.72), here.b);
    colour = mix(colour, blue, night * 0.9);

    // Stars come out over the roofs.
    if here.b > 0.05 && night > 0.02 {
        let grid = p / 15.0;
        let cell = floor(grid);
        let pick = hash(cell + 3.7);
        let spot = vec2<f32>(hash(cell + 11.0), hash(cell + 29.0)) * 0.7 + 0.15;
        let twinkle = 0.65 + 0.35 * sin(t * (1.2 + pick * 3.0) + pick * 40.0);
        let point = 1.0 - smoothstep(0.02, 0.055 + sharp * 0.05, distance(grid - cell, spot));
        colour += vec3<f32>(0.80, 0.86, 1.0) * point * step(0.80, pick) * twinkle * here.b * night
            * smoothstep(230.0, 60.0, p.y) * 0.75;
    }

    // Candles: each window lights at its own moment, flickers, and warms the wall round it.
    let lit = windows(p);
    if lit.g > 0.004 {
        let on = smoothstep(lit.b - 0.015, lit.b + 0.05, scene.lights);
        let flicker = 0.86 + 0.14 * noise(vec2<f32>(t * 3.1 + lit.b * 90.0, lit.b * 57.0))
            + 0.05 * sin(t * 11.0 + lit.b * 70.0);
        // The glass is painted darker than its lead and frame, which stay dark against the light.
        let glass = 1.0 - smoothstep(0.035, 0.125, grey);
        let strength = on * flicker;
        colour = mix(colour, vec3<f32>(1.0, 0.47, 0.11) * (0.75 + 0.5 * glass), lit.r * glass * strength * 0.92);
        colour += vec3<f32>(1.0, 0.42, 0.10) * pow(lit.g, 2.2) * strength * (0.05 + 0.10 * night);
    }

    // Hearth smoke, behind the oak's leaves.
    let behind = 1.0 - 0.9 * smoothstep(0.15, 0.6, here.r);
    let plume = (smoke(p, vec2<f32>(232.0, 70.0), 120.0, 0.95, 1.0) + smoke(p, vec2<f32>(590.0, 146.0), 150.0, 0.85, 2.4)
        + smoke(p, vec2<f32>(677.0, 212.0), 170.0, 0.9, 4.1) + smoke(p, vec2<f32>(728.0, 190.0), 130.0, 0.6, 5.7)
        + smoke(p, vec2<f32>(777.0, 183.0), 140.0, 0.65, 7.9)) * behind;
    let haze = mix(vec3<f32>(0.42, 0.33, 0.28), vec3<f32>(0.075, 0.085, 0.115), night);
    colour = mix(colour, haze, clamp(plume, 0.0, 1.0) * 0.62);

    // Mist lies on the river and the far fields.
    let low = exp(-pow((p.y - 318.0) / 44.0, 2.0)) * smoothstep(850.0, 1250.0, p.x);
    let mist = billows(vec2<f32>(p.x * 0.006 - t * 0.022, p.y * 0.02)) * low;
    colour = mix(colour, mix(vec3<f32>(0.50, 0.33, 0.23), vec3<f32>(0.07, 0.09, 0.15), night), mist * 0.36);

    // The ground in front goes dark, so the words on it read well.
    let foot = smoothstep(440.0, 760.0, flat_.y);
    colour *= 1.0 - 0.45 * foot;
    let edge = (in.uv - 0.5) * vec2<f32>(1.0, 0.9);
    colour *= 1.0 - 0.75 * smoothstep(0.32, 0.86, length(edge));

    // Fireflies over the grass.
    for (var i = 0; i < 12; i++) {
        let n = f32(i);
        let home = vec2<f32>(130.0 + hash(vec2<f32>(n, 4.0)) * 1380.0, 455.0 + hash(vec2<f32>(n, 9.0)) * 300.0);
        let spot = home + vec2<f32>(sin(t * 0.21 + n * 2.3) * 44.0 + sin(t * 0.53 + n) * 14.0, cos(t * 0.27 + n * 1.7) * 22.0);
        let d = distance(flat_, spot);
        if d < 26.0 {
            let pulse = pow(max(sin(t * (0.55 + 0.05 * n) + n * 1.9), 0.0), 3.0);
            colour += vec3<f32>(1.0, 0.74, 0.28) * pulse * (0.9 * exp(-d * d / 2.6) + 0.10 * exp(-d * d / 90.0)) * (0.55 + 0.45 * night);
        }
    }

    // Leaves let go of the oak and tumble across on the wind; three depths of them.
    for (var i = 0; i < 16; i++) {
        let n = f32(i);
        let layer = f32(i % 3);
        let life = 9.0 + hash(vec2<f32>(n, 1.0)) * 7.0 - layer * 1.2;
        let turn = t / life + hash(vec2<f32>(n, 2.0));
        let round_ = floor(turn);
        let part = turn - round_;
        let r1 = hash(vec2<f32>(n + 17.0, round_));
        let r2 = hash(vec2<f32>(n + 41.0, round_));
        let start = vec2<f32>(-60.0 + r1 * 760.0, -20.0 + r2 * 130.0 * (1.0 - r1));
        let fall = vec2<f32>(360.0 + 420.0 * r2, 560.0 + 330.0 * r1);
        let swing = sin(part * (13.0 + 6.0 * r1) + n);
        let spot = start + fall * vec2<f32>(part + 0.12 * part * part, pow(part, 1.15)) + vec2<f32>(swing * 26.0, -abs(swing) * 9.0);
        let size = 5.4 + layer * 2.6 + r1 * 1.8;
        var q = flat_ + shift * (0.4 + 0.5 * layer) - spot;
        if dot(q, q) > size * size * 2.6 { continue; }
        q = turned(q, swing * 0.9 + part * (4.0 + 5.0 * r2) + n);
        q.y /= 0.30 + 0.70 * abs(cos(part * (17.0 + 9.0 * r2) + n * 1.3));
        // A pointed leaf with a wavy, oak-like edge and a darker rib.
        let along = clamp(q.x / size, -1.0, 1.0);
        let half_ = size * 0.52 * (1.0 - along * along) * (0.86 + 0.14 * cos(along * 11.0));
        let soft = sharp * 0.9 + layer * 0.55;
        let shape = (1.0 - smoothstep(-soft, soft, abs(q.y) - half_)) * step(abs(q.x), size);
        let rib = 1.0 - 0.35 * (1.0 - smoothstep(0.2, 0.9, abs(q.y)));
        let gold = mix(vec3<f32>(0.42, 0.105, 0.018), vec3<f32>(0.62, 0.29, 0.045), r2);
        let light = mix(1.0, 0.30, smoothstep(300.0, 820.0, spot.y)) * mix(1.0, 0.30, night);
        let fade = smoothstep(0.0, 0.05, part) * (1.0 - smoothstep(0.86, 1.0, part));
        colour = mix(colour, gold * rib * light, shape * fade * (0.94 - 0.10 * layer));
    }

    // The weave of the canvas keeps the picture crisp on screens larger than it.
    let weave = noise(in.position.xy * 0.62) + noise(in.position.xy * vec2<f32>(0.18, 0.95)) - 1.0;
    colour *= 1.0 + weave * 0.05;

    colour = max(colour, vec3<f32>(0.0)) * scene.shown;
    return vec4<f32>(colour, scene.alpha);
}

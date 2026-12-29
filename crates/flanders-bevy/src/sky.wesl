// Atmospheric scattering and cloud equations adapted from three.js Sky.js.
// Copyright © 2010-2026 three.js authors
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
// THE SOFTWARE.

import bevy_pbr::render::mesh_view_bindings::{globals, view};
import flanders_bevy::neutral_colour::{neutral, restore_neutral};

struct SkyLight {
    sun: vec4<f32>,
    moon: vec4<f32>,
    overcast: vec4<f32>,
    clouds: vec4<f32>,
    pixel_scale: f32,
    exposure: f32,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> light: SkyLight;

struct Vertex {
    @location(0) position: vec3<f32>,
    @location(2) corner: vec2<f32>,
    @location(3) star: vec2<f32>,
}

struct Fragment {
    @builtin(position) clip: vec4<f32>,
    @location(0) direction: vec3<f32>,
    @location(1) corner: vec2<f32>,
    @location(2) @interpolate(flat) star: vec2<f32>,
}

@vertex
fn vertex(input: Vertex) -> Fragment {
    if input.star.x == 0.0 {
        let local = view.view_from_clip * vec4(input.position.xy, 1.0, 1.0);
        let direction = (view.world_from_view * vec4(local.xyz, 0.0)).xyz;
        return Fragment(vec4(input.position.xy, 0.0, 1.0), direction, input.corner, input.star);
    }
    let direction = select(input.position, light.moon.xyz, input.star.y < 0.0);
    // Transform vectors to keep the sky centred on the camera during a pan.
    let centre = view.clip_from_world * vec4(direction, 0.0);
    let size = input.star.x * light.pixel_scale / view.main_pass_viewport.zw;
    let clip = vec4(centre.xy + input.corner * size * centre.w, 0.0, centre.w);
    return Fragment(clip, direction, input.corner, input.star);
}

fn gradient(cell: vec2<f32>) -> vec2<f32> {
    var p = fract(cell.xyx * vec3(0.1031, 0.1030, 0.0973));
    p += vec3(dot(p, p.yzx + vec3(33.33)));
    return fract((p.xx + p.yz) * p.zy) * 2.0 - vec2(1.0);
}

fn cloud_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let fade = f * f * f * (f * (f * 6.0 - vec2(15.0)) + vec2(10.0));
    let x = vec2(1.0, 0.0);
    let z = vec2(0.0, 1.0);
    let a = dot(gradient(i), f);
    let b = dot(gradient(i + x), f - x);
    let c = dot(gradient(i + z), f - z);
    let d = dot(gradient(i + x + z), f - x - z);
    return 1.6 * mix(mix(a, b, fade.x), mix(c, d, fade.x), fade.y);
}

fn cloud_field(at: vec2<f32>, drift: f32) -> f32 {
    var p = at;
    var sum = 0.0;
    var weight = 1.0;
    for (var octave = 0u; octave < 4u; octave += 1u) {
        sum += weight * cloud_noise(p);
        weight *= 0.5;
        p = p * 2.0 + vec2(drift);
    }
    return sum;
}

fn to_display(color: vec3<f32>) -> vec3<f32> {
    let linear = clamp(neutral(color * light.exposure), vec3(0.0), vec3(1.0));
    return select(1.055 * pow(linear, vec3(1.0 / 2.4)) - 0.055, 12.92 * linear, linear <= vec3(0.0031308));
}

fn from_display(display: vec3<f32>) -> vec3<f32> {
    let linear = select(pow((display + 0.055) / 1.055, vec3(2.4)), display / 12.92, display <= vec3(0.04045));
    return restore_neutral(linear) / light.exposure;
}

/// The sky while the sun is low or just below the horizon, as it is seen: rose and lilac over the land away from the sun, gold
/// beneath it, deep blue overhead. (The scattering above lets only green and brown through there.)
fn twilight(height: f32, angle: f32, veil: f32) -> vec3<f32> {
    let rim = smoothstep(0.0, 0.20, height);
    let away = mix(vec3(0.74, 0.58, 0.60), vec3(0.47, 0.50, 0.65), rim);
    let gold = mix(vec3(1.0, 0.70, 0.38), vec3(0.82, 0.66, 0.62), rim);
    let low = mix(away, gold, smoothstep(-0.1, 0.95, angle));
    let high = mix(vec3(0.19, 0.29, 0.50), vec3(0.34, 0.46, 0.66), smoothstep(0.1, 0.95, angle));
    let clear = mix(low, high, smoothstep(0.08, 0.72, height));
    return mix(clear, mix(vec3(0.70, 0.52, 0.56), vec3(1.0, 0.76, 0.56), smoothstep(-0.2, 0.9, angle)), vec3(veil * 0.75));
}

fn sky(direction: vec3<f32>) -> vec3<f32> {
    let night = light.moon.w;
    let horizon = pow(max(direction.y, 0.0), 0.35);
    let night_glow = mix(vec3(0.07, 0.105, 0.21), vec3(0.018, 0.034, 0.085), horizon) * night;
    let dark_blue = vec3(0.0, 0.0003, 0.00075);
    let sun = light.sun.xyz;
    // Optical length through clear air and aerosols. The coefficients encode the browser's turbidity 4.5 and Rayleigh 1.7.
    let rayleigh = vec3(5.804543e-6, 1.3562912e-5, 3.0265903e-5) * 1.7;
    let mie = vec3(1.8399919e14, 2.7798024e14, 4.079048e14) * (0.434 * 0.9e-17 * 0.004);
    let elevation = max(direction.y, 0.0);
    let zenith = degrees(acos(elevation));
    let air_mass = 1.0 / (elevation + 0.15 * pow(93.885 - zenith, -1.253));
    let transmission = exp(-(rayleigh * 8400.0 + mie * 1250.0) * air_mass);
    let angle = clamp(dot(direction, sun), -1.0, 1.0);
    let half_angle = angle * 0.5 + 0.5;
    let rayleigh_phase = 0.0596831 * (1.0 + half_angle * half_angle);
    let mie_phase = 0.07957747 * 0.36 / pow(1.64 - 1.6 * angle, 1.5);
    let scattering = light.sun.w * (rayleigh * rayleigh_phase + mie * mie_phase) / (rayleigh + mie);
    let warm = clamp(pow(1.0 - sun.y, 5.0), 0.0, 1.0);
    let air_light = pow(scattering * (vec3(1.0) - transmission), vec3(1.5))
        * mix(vec3(1.0), sqrt(scattering * transmission), vec3(warm));
    let air_glow = 0.1 * transmission;
    let sun_disc = clamp((angle - 0.99995668) * 50000.0, 0.0, 1.0);
    var veil = 0.0;
    var color = (air_light + air_glow) * 0.04 + dark_blue
        + (760.0 * sun_disc) * min(light.sun.w * transmission, vec3(80.0));
    if direction.y > 0.0 && light.sun.w > 0.0 && light.overcast.w < 0.85 {
        // Sample a drifting cloud plane using the same four bands of noise as the browser.
        let drift = globals.time * 0.00002;
        let cloud_uv = direction.xz * (0.0002 / (max(0.001, direction.y) * 0.55)) + vec2(drift);
        let noise = clamp(cloud_field(cloud_uv * 1000.0, drift * 300.0) * 0.7 + 0.5, 0.0, 1.0);
        let threshold = 0.6 - cloud_noise(cloud_uv * 300.0) * 0.222;
        let depth = max(0.0, noise - threshold);
        // A flat cloud layer stretches into streaks toward the horizon; it thins out over the lowest
    // ten degrees instead of stopping at a line.
    let fade = smoothstep(0.015, 0.17, direction.y);
        let cloud_alpha = (1.0 - exp(-4.8 * depth)) * fade;
        let mask = smoothstep(threshold, threshold + 0.3, noise) * fade;
        let beer = exp(-4.0 * depth);
        let shade = mix(0.45, 1.0, clamp(beer * (1.0 - beer * beer) * 2.6, 0.0, 1.0));
        let silver = min(3.0, 0.51 / pow(1.49 - 1.4 * angle, 1.5));
        let sun_color = light.sun.w * transmission * (0.22 * 0.04);
        let cloud_color = (air_light * 0.04 + dark_blue + sun_color * (shade + silver * mask * (1.0 - mask) * 2.4))
            * max(smoothstep(-0.08, 0.3, sun.y), 0.03);
        color -= air_glow * 0.04 * cloud_alpha;
        color = mix(color, cloud_color, transmission * cloud_alpha);
        veil = cloud_alpha;
    }
    let cover = light.overcast.w;
    let dusk = (1.0 - smoothstep(0.06, 0.30, sun.y)) * smoothstep(-0.24, -0.02, sun.y);
    // The land far off is lost in the haze, and so is the sky right above it: seen from high up the map ended in a dark line
    // against a white sky, and at night in a pale one against a black sky. (The light of the evening stays.)
    let low = (1.0 - smoothstep(-0.04, 0.07, direction.y)) * (1.0 - dusk);
    color = mix(color, light.overcast.rgb, low);
    if night > 0.0 || cover > 0.0 || dusk > 0.0 {
        // (round the sun its own glow stays, and where it went down the light lasts longest)
        let share = dusk * (1.0 - 0.55 * smoothstep(0.55, 0.99, angle) * smoothstep(-0.03, 0.05, sun.y));
        let last = 0.06 * smoothstep(-0.1, 0.95, angle);
        let bright = mix(0.05, 1.0, smoothstep(-0.20 - last, 0.07 - last, sun.y));
        let air = mix(to_display(color), twilight(elevation, angle, veil) * bright, vec3(share));
        // WebGL adds the glow and blends the overcast over the tone-mapped sky.
        let display = clamp(air + night_glow * (1.0 - low), vec3(0.0), vec3(1.0));
        return from_display(mix(display, to_display(light.overcast.rgb), vec3(cover)));
    }
    return color;
}

// Optical depth of the air toward a direction (the same fit as the backdrop above).
fn air_transmission(height: f32) -> vec3<f32> {
    let rayleigh = vec3(5.804543e-6, 1.3562912e-5, 3.0265903e-5) * 1.7;
    let mie = vec3(1.8399919e14, 2.7798024e14, 4.079048e14) * (0.434 * 0.9e-17 * 0.004);
    let elevation = max(height, 0.0);
    let zenith = degrees(acos(elevation));
    let air_mass = 1.0 / (elevation + 0.15 * pow(93.885 - zenith, -1.253));
    return exp(-(rayleigh * 8400.0 + mie * 1250.0) * air_mass);
}

// The clouds alone, in physical units, to lay over Bevy's atmosphere (High and Ultra).
fn physical_clouds(direction: vec3<f32>) -> vec4<f32> {
    if direction.y <= 0.0 {
        return vec4(0.0);
    }
    let sun = light.sun.xyz;
    let toward_light = select(light.moon.xyz, sun, sun.y > -0.07);
    let drift = globals.time * 0.00002;
    let cloud_uv = direction.xz * (0.0002 / (max(0.001, direction.y) * 0.55)) + vec2(drift);
    let noise = clamp(cloud_field(cloud_uv * 1000.0, drift * 300.0) * 0.7 + 0.5, 0.0, 1.0);
    let cover = light.overcast.w;
    // Rain spreads the cloud: a lower threshold covers more of the sky.
    let threshold = 0.6 - cloud_noise(cloud_uv * 300.0) * 0.222 - 0.45 * cover;
    let depth = max(0.0, noise - threshold);
    let fade = smoothstep(0.0, 0.06, direction.y);
    let alpha = (1.0 - exp(-4.8 * depth)) * fade;
    let mask = smoothstep(threshold, threshold + 0.3, noise) * fade;
    let beer = exp(-4.0 * depth);
    let shade = mix(0.45, 1.0, clamp(beer * (1.0 - beer * beer) * 2.6, 0.0, 1.0));
    let angle = clamp(dot(direction, toward_light), -1.0, 1.0);
    // The silver lining toward the sun is capped: at 3x it pushed the cloud edges to several times
    // white, and with bloom on Ultra they went to a flat glowing blob.
    let silver = min(1.2, 0.51 / pow(1.49 - 1.4 * angle, 1.5));
    // Light reaching the cloud is reddened by the air it crossed; the cloud scatters it back
    // like a white diffuse surface, with a silver lining toward the sun.
    let incoming = light.clouds.rgb * air_transmission(toward_light.y + 0.02);
    let direct = incoming * (shade + silver * mask * (1.0 - mask) * 1.6) * (0.9 / 3.14159);
    // Skylight on the shaded undersides, and grey rain cloud. The sky dims long before the light that crosses it does: with the
    // sky of noon the clouds of the evening glared.
    let skylight = clamp((toward_light.y + 0.02) / 0.5, 0.02, 1.0);
    let ambient = light.clouds.rgb * vec3(0.10, 0.12, 0.15) * skylight * (1.0 - 0.5 * cover);
    let colour = mix(direct + ambient, (direct + ambient) * 0.35, cover);
    // Far clouds sink into the haze at the horizon.
    let haze = 1.0 - smoothstep(0.0, 0.3, direction.y);
    // The camera's exposure, as for everything else in this light. A cloud is no white wall: most of the light goes on through it,
    // and what the moon lights stays dim beside it.
    let seen = view.exposure * mix(0.10, 0.42, smoothstep(-0.12, 0.05, sun.y));
    return vec4(colour * seen, alpha * (1.0 - 0.7 * haze));
}

fn starlight(input: Fragment) -> vec3<f32> {
    let factor = light.moon.w * (1.0 - light.overcast.w);
    let distance = length(input.corner);
    let height = input.direction.y;
    if input.star.y < 0.0 {
        let disc = 1.0 - smoothstep(0.34, 0.38, distance);
        let spots = input.corner * vec2(0.5, -0.5);
        let seas = (1.0 - smoothstep(0.0, 0.16, length(spots - vec2(-0.05, 0.06)))) * 0.25
            + (1.0 - smoothstep(0.0, 0.1, length(spots - vec2(0.08, -0.05)))) * 0.2;
        let halo = 1.0 - smoothstep(0.3, 1.0, distance);
        let opacity = (disc * (1.0 - seas) * 1.25 + halo * halo * 0.12) * smoothstep(-0.05, 0.12, height);
        return vec3(1.0, 0.97, 0.88) * (factor * opacity);
    }
    let tone = input.star.y;
    let twinkle = 0.75 + 0.25 * sin(globals.time * (1.3 + tone * 2.0) + tone * 60.0);
    let haze = clamp(height * 6.0, 0.0, 1.0);
    let opacity = (1.0 - smoothstep(0.0, 1.0, distance)) * 1.6 * haze * haze * twinkle;
    return mix(vec3(0.75, 0.85, 1.0), vec3(1.0, 0.9, 0.75), vec3(tone)) * (factor * opacity);
}

@fragment
fn fragment(input: Fragment) -> @location(0) vec4<f32> {
    if input.star.x == 0.0 {
        if light.clouds.w > 0.5 {
            return physical_clouds(normalize(input.direction));
        }
        return vec4(sky(normalize(input.direction)), 1.0);
    }
    // Bevy uses premultiplied blending for additive materials, so preserve the destination with zero alpha.
    return vec4(starlight(input), 0.0);
}

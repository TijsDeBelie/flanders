fn snow_hash(point: vec2<f32>) -> f32 {
    var p = fract(point * vec2(127.1, 311.7));
    p += vec2(dot(p, p + vec2(19.19)));
    return fract(p.x * p.y);
}

fn snow_noise(point: vec2<f32>) -> f32 {
    let cell = floor(point);
    let f = smoothstep(vec2(0.0), vec2(1.0), fract(point));
    return mix(
        mix(snow_hash(cell), snow_hash(cell + vec2(1.0, 0.0)), f.x),
        mix(snow_hash(cell + vec2(0.0, 1.0)), snow_hash(cell + vec2(1.0, 1.0)), f.x),
        f.y,
    );
}

fn cloud_hash(point: vec2<f32>) -> f32 {
    var p = fract(point * vec2(234.34, 435.345));
    p += vec2(dot(p, p + vec2(34.23)));
    return fract(p.x * p.y);
}

fn cloud_shade(world: vec2<f32>, time: f32, strength: f32) -> f32 {
    if strength <= 0.001 {
        return 0.0;
    }
    var q = (world - time * vec2(2.2, 0.9)) * 0.008 + vec2(37.2, 81.9);
    var n = 0.0;
    var amplitude = 0.62;
    for (var layer = 0u; layer < 3u; layer++) {
        let i = floor(q);
        let f = smoothstep(vec2(0.0), vec2(1.0), fract(q));
        n += amplitude * mix(
            mix(cloud_hash(i), cloud_hash(i + vec2(1.0, 0.0)), f.x),
            mix(cloud_hash(i + vec2(0.0, 1.0)), cloud_hash(i + vec2(1.0, 1.0)), f.x),
            f.y,
        );
        q = q * 2.03 + vec2(17.1, 9.3);
        amplitude *= 0.45;
    }
    return smoothstep(0.54, 0.68, n) * strength * 0.6;
}

fn cloud_lighting(color: vec4<f32>, shade: f32) -> vec4<f32> {
    // Forward PBR has already combined direct and ambient light at this point.
    return vec4(color.rgb * (1.0 - 0.72 * shade), color.a);
}

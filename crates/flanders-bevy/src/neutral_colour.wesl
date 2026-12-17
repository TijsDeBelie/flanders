// Khronos PBR Neutral as used by web/src/render/look.ts.
fn neutral(input: vec3<f32>) -> vec3<f32> {
    let low = min(input.r, min(input.g, input.b));
    let offset = select(0.04, low - 6.25 * low * low, low < 0.08);
    let color = input - vec3(offset);
    let peak = max(color.r, max(color.g, color.b));
    if peak < 0.76 {
        return color;
    }
    let new_peak = 1.0 - 0.24 * 0.24 / (peak + 0.24 - 0.76);
    let desaturate = 1.0 - 1.0 / (0.15 * (peak - new_peak) + 1.0);
    return mix(color * (new_peak / peak), vec3(new_peak), desaturate);
}

// Recover the HDR input for a display-space sky composite. Its final grade still runs
// in the normal colour pass, along with everything else in the camera.
fn restore_neutral(display: vec3<f32>) -> vec3<f32> {
    var rgb = display;
    let peak = max(rgb.r, max(rgb.g, rgb.b));
    if peak >= 0.76 {
        let source_peak = 0.52 + 0.24 * 0.24 / max(0.0001, 1.0 - peak);
        let restore_saturation = 1.0 + 0.15 * (source_peak - peak);
        rgb = (vec3(peak) + (rgb - vec3(peak)) * restore_saturation) * (source_peak / peak);
    }
    let low = min(rgb.r, min(rgb.g, rgb.b));
    let offset = select(0.04, sqrt(max(0.0, low) / 6.25) - low, low < 0.04);
    return rgb + vec3(offset);
}

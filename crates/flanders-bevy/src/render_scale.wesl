import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var<uniform> size: vec2<u32>;

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let sample_point = in.uv * vec2<f32>(size) - 0.5;
    let ix = vec2<i32>(floor(sample_point));
    let upper = vec2<i32>(size) - 1;
    let low = clamp(ix, vec2(0), upper);
    let high = clamp(ix + 1, vec2(0), upper);
    let weight = fract(sample_point);
    let top = mix(textureLoad(source, low, 0), textureLoad(source, vec2(high.x, low.y), 0), weight.x);
    let bottom = mix(textureLoad(source, vec2(low.x, high.y), 0), textureLoad(source, high, 0), weight.x);
    return mix(top, bottom, weight.y);
}

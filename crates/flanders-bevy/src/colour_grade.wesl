import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import flanders_bevy::neutral_colour::neutral;

@group(0) @binding(0) var hdr: texture_2d<f32>;
@group(0) @binding(1) var<uniform> exposure: f32;

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let input = textureLoad(hdr, vec2<i32>(in.position.xy), 0);
    let color = neutral(max(input.rgb, vec3(0.0)) * exposure);
    let luma = dot(color, vec3(0.2126, 0.7152, 0.0722));
    let saturation = mix(1.08, 0.5, smoothstep(0.42, 0.95, luma));
    let balance = mix(vec3(0.985, 0.995, 1.02), vec3(1.012, 1.0, 0.988), smoothstep(0.0, 0.6, luma));
    return vec4(clamp(mix(vec3(luma), color, saturation) * balance, vec3(0.0), vec3(1.0)), input.a);
}

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import flanders_bevy::neutral_colour::neutral;

@group(0) @binding(0) var hdr: texture_2d<f32>;
struct Grade {
    multiplier: f32,
    grain: f32,
    tonemap: u32,
    /// How strong the edges are, how wide the clear middle is, and how soft they begin.
    edges: vec4<f32>,
    edge_colour: vec4<f32>,
}
@group(0) @binding(1) var<uniform> grade: Grade;

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let input = textureLoad(hdr, vec2<i32>(in.position.xy), 0);
    var color = input.rgb;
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

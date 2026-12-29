import bevy_pbr::render::mesh_view_bindings::view;

@group(constants::MATERIAL_BIND_GROUP) @binding(0)
var<uniform> colour: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1)
var<uniform> place: vec4<f32>;

struct MistVertex {
    @location(0) position: vec3<f32>,
    // How deep the mist is here, and which sheet this is.
    @location(2) depth: vec2<f32>,
}

struct MistFragment {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) depth: vec2<f32>,
}

@vertex
fn vertex(corner: MistVertex) -> MistFragment {
    var output: MistFragment;
    output.clip = view.clip_from_world * vec4(corner.position, 1.0);
    output.world = corner.position;
    output.depth = corner.depth;
    return output;
}

fn speck(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2(0.1271, 0.3117));
    q += dot(q, q + 19.19);
    return fract(q.x * q.y);
}

fn eddies(p: vec2<f32>) -> f32 {
    let cell = floor(p);
    let part = fract(p);
    let f = part * part * (3.0 - 2.0 * part);
    return mix(
        mix(speck(cell), speck(cell + vec2(1.0, 0.0)), f.x),
        mix(speck(cell + vec2(0.0, 1.0)), speck(cell + vec2(1.0, 1.0)), f.x), f.y,
    );
}

@fragment
fn fragment(at: MistFragment) -> @location(0) vec4<f32> {
    let layer = at.depth.y;
    let away = length(at.world.xz - place.xy);
    let edge = 1.0 - smoothstep(place.z * 0.62, place.z * 0.97, away);
    // (nothing right before the camera, which would wipe out the picture)
    let sight = at.world - view.world_position;
    let far = length(sight);
    let near = smoothstep(4.0, 26.0, far);
    // (a sheet is flat: for who walks beside it, its side was a pale stripe with a hard edge over the houses)
    let above = smoothstep(0.02, 0.14, abs(sight.y) / max(far, 0.001));
    let most = colour.a * at.depth.x * edge * near * above * (0.3 - layer * 0.07);
    if most < 0.004 {
        discard;
    }
    let p = at.world.xz - vec2(0.92, 0.38) * place.w * (0.6 + layer * 0.35)
        + vec2(91.0, 47.0) + layer * 13.0;
    let m = eddies(p * 0.035) * 0.55 + eddies(p * 0.09 + 3.1) * 0.3 + eddies(p * 0.23 + 7.7) * 0.15;
    return vec4(colour.rgb, most * smoothstep(0.3, 0.78, m));
}

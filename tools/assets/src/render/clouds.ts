/** Cloud shadows: big soft patches of shade that drift over the land with the wind. The same noise darkens the ground (`patchGround`), everything with the snow
 *  patch (buildings, walls, props, near trees: snow.ts), the roads, the distant crowns and the grass tufts, so a cloud's shadow passes over all of them alike.
 *  Nothing here is game state. */
import type * as THREE from 'three';

/** Which way the wind blows over the land (x, z, a unit vector): the clouds drift with it, and chimney and fire smoke leans with it. */
export const WIND = { x: 2.2 / Math.hypot(2.2, 0.9), z: 0.9 / Math.hypot(2.2, 0.9) };

/** `time` in seconds; `strength` 0..1 (none at night, when there is no sun to shade). */
export const cloudShadows = { time: { value: 0 }, strength: { value: 1 } };

/** The uniforms and the noise; `cloudShade(world xz)` is how much of the sunlight a cloud takes there (0 .. 0.5). */
export const CLOUD_DECL = `uniform float uCloudT, uCloudK;
float cloudHash(vec2 p) { p = fract(p * vec2(234.34, 435.345)); p += dot(p, p + 34.23); return fract(p.x * p.y); }
float cloudShade(vec2 wp) {
  // smooth value noise, three octaves, patches a hundred-odd units across sliding with the wind (offset from the origin, where the hash is nearly flat and the
  // first village stands)
  vec2 q = (wp - vec2(uCloudT * 2.2, uCloudT * 0.9)) * 0.008 + vec2(37.2, 81.9);
  float n = 0.0, amp = 0.62;
  for (int i = 0; i < 3; i++) {
    vec2 i0 = floor(q), f = q - i0; f = f * f * (3.0 - 2.0 * f);
    n += amp * mix(mix(cloudHash(i0), cloudHash(i0 + vec2(1.0, 0.0)), f.x), mix(cloudHash(i0 + vec2(0.0, 1.0)), cloudHash(i0 + vec2(1.0, 1.0)), f.x), f.y);
    q = q * 2.03 + vec2(17.1, 9.3); amp *= 0.45;
  }
  return smoothstep(0.54, 0.68, n) * uCloudK * 0.6;   // (about a third of the land lies in shade)
}`;

/** Dim a lit material under a cloud by `shade` (a GLSL float): put in place of three's aomap chunk, after the lights are summed. The sun is cut by the full
 *  amount and the sky's light by half of it: most of the daylight here is the sky's (the environment map and the hemisphere light), so a cloud that took
 *  only the sun would hardly show, while one that took it all would turn the shade grey. */
export const cloudApply = (shade: string) => `{ float cloudS = ${shade}; reflectedLight.directDiffuse *= 1.0 - cloudS; reflectedLight.directSpecular *= 1.0 - cloudS; reflectedLight.indirectDiffuse *= 1.0 - cloudS * 0.5; reflectedLight.indirectSpecular *= 1.0 - cloudS * 0.5; }
#include <aomap_fragment>`;

export function cloudUniforms(sh: { uniforms: Record<string, THREE.IUniform> }) { sh.uniforms.uCloudT = cloudShadows.time; sh.uniforms.uCloudK = cloudShadows.strength; }

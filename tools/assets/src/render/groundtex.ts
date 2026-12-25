import * as THREE from 'three';
import { tileableNoise } from './water';
import { CLOUD_DECL, cloudApply, cloudUniforms } from './clouds';
import { autumnUniform, type PatchFn } from './snow';
export { cloudShadows } from './clouds';
import { WEAR_BODY, WEAR_HEAD, type WearMap } from './wear';
import { GROUND_COLOURS, PAINT_BODY, PAINT_HEAD, type GroundPaint } from './groundpaint';

/** A small seamless detail texture for the ground: R is fine grain (grass blades, grit), G is mid-size patchiness, B is ridged cracks. R doubles as the bump height. */
export function groundDetailTexture(size = 512): THREE.DataTexture {
  const norm = (a: Float32Array) => { let lo = 1e9, hi = -1e9; for (const v of a) { if (v < lo) lo = v; if (v > hi) hi = v; } const k = 1 / Math.max(1e-6, hi - lo); return a.map(v => (v - lo) * k); };
  const fine = norm(tileableNoise(size, [[64, 1, false], [128, 0.6, false], [256, 0.35, false]], 9151)), mid = norm(tileableNoise(size, [[6, 1, false], [12, 0.6, false], [24, 0.3, false]], 4421)), crack = norm(tileableNoise(size, [[10, 1, true], [20, 0.5, true]], 777));
  const data = new Uint8Array(size * size * 4);
  for (let i = 0; i < size * size; i++) data.set([fine[i] * 255, mid[i] * 255, crack[i] * 255, 255], i * 4);
  const t = new THREE.DataTexture(data, size, size, THREE.RGBAFormat);
  t.wrapS = t.wrapT = THREE.RepeatWrapping; t.magFilter = THREE.LinearFilter; t.minFilter = THREE.LinearMipmapLinearFilter; t.generateMipmaps = true; t.anisotropy = 8; t.needsUpdate = true;
  return t;
}

/** Give the ground fine detail close up that fades out with distance: three layers of the detail texture sampled in world space (so there is no repeating grid and no seams between
 *  terrain chunks), grass blades on green ground, grit and cracks on dirt and rock, and a bump on the light so the surface catches the sun. Beyond about 150 units it is the
 *  plain ground colour again, so a zoomed-out view is not noisy and costs nothing extra to look at. */
export function patchGround(mat: THREE.MeshStandardMaterial, detail: THREE.Texture, paint?: GroundPaint, wear?: WearMap) {
  mat.bumpMap = detail; mat.bumpScale = 0.9;
  mat.onBeforeCompile = sh => {
    sh.uniforms.uDetail = { value: detail }; sh.uniforms.uAutumn = autumnUniform; cloudUniforms(sh);
    if (paint) Object.assign(sh.uniforms, paint.uniforms, { uGroundCol: { value: GROUND_COLOURS } });
    if (wear) Object.assign(sh.uniforms, wear.uniforms);
    sh.vertexShader = sh.vertexShader.replace('#include <common>', '#include <common>\nvarying vec3 vWP;').replace('#include <begin_vertex>', '#include <begin_vertex>\n vWP = (modelMatrix * vec4(transformed, 1.0)).xyz;');
    const bump = THREE.ShaderChunk.bumpmap_pars_fragment.replaceAll('vBumpMapUv', '(vWP.xz * 1.15)').replace('return vec2( dBx, dBy );', 'return vec2( dBx, dBy ) * (1.0 - smoothstep(30.0, 120.0, length(vViewPosition)));')
      // three's version divides by nothing where a face is seen edge-on or a pixel's neighbours do not move (a small lawn box in a building model): the normal
      // becomes NaN, and the glow smears that one pixel into a white cloud across the screen. Keep the surface's own normal there instead.
      .replace(/vec3 vSigmaX = normalize\( dFdx\( surf_pos\.xyz \) \);[\s\S]*?return normalize\( abs\( fDet \) \* surf_norm - vGrad \);/, `vec3 dX = dFdx( surf_pos.xyz ), dY = dFdy( surf_pos.xyz );
		if ( dot( dX, dX ) < 1e-14 || dot( dY, dY ) < 1e-14 ) return surf_norm;
		vec3 vSigmaX = normalize( dX ), vSigmaY = normalize( dY ), vN = surf_norm;
		vec3 R1 = cross( vSigmaY, vN ), R2 = cross( vN, vSigmaX );
		float fDet = dot( vSigmaX, R1 ) * faceDirection;
		vec3 vGrad = sign( fDet ) * ( dHdxy.x * R1 + dHdxy.y * R2 ), bent = abs( fDet ) * surf_norm - vGrad;
		return dot( bent, bent ) > 1e-12 ? normalize( bent ) : surf_norm;`);
    sh.fragmentShader = sh.fragmentShader
      .replace('#include <common>', '#include <common>\nvarying vec3 vWP; uniform sampler2D uDetail; uniform float uAutumn;\n' + CLOUD_DECL + '\nfloat gHash(vec2 p) { p = fract(p * vec2(234.34, 435.345)); p += dot(p, p + 34.23); return fract(p.x * p.y); }' + (paint ? PAINT_HEAD : '') + (wear ? WEAR_HEAD : ''))
      .replace('#include <bumpmap_pars_fragment>', bump)
      .replace('#include <color_fragment>', `#include <color_fragment>
        {
          float near = 1.0 - smoothstep(25.0, 150.0, length(vViewPosition));
          vec3 d1 = texture2D(uDetail, vWP.xz * 1.15).rgb;
          vec3 d2 = texture2D(uDetail, vWP.xz * 0.31 + vec2(0.37, 0.61)).rgb;
          vec3 d3 = texture2D(uDetail, vWP.xz * 0.065 + vec2(0.71, 0.13)).rgb;
          float blades = texture2D(uDetail, vec2(vWP.x * 3.4 + vWP.z * 0.5, vWP.z * 0.42)).r;
          vec3 c = diffuseColor.rgb;
          ${paint ? PAINT_BODY : 'float pGrass = 0.0, pBare = 0.0, pFlowers = 0.0;'}
          float grass = max(smoothstep(0.0, 0.05, c.g - max(c.r, c.b) + 0.02) * (1.0 - pBare), pGrass);
          // worn ground (wear.ts): where people walk most the grass gives way to trodden earth, and its blades and flowers with it
          ${wear ? WEAR_BODY + `
          c = mix(c, vec3(0.30, 0.22, 0.13) * (0.85 + 0.3 * d2.g), grass * worn * 0.85);
          grass *= 1.0 - worn * 0.9;` : ''}
          // patchiness at three scales is always there (it breaks the flat look from far away); the fine grain only up close
          float broad = (0.9 + 0.2 * d3.g) * (0.94 + 0.12 * d2.g);
          float fineAmt = (0.84 + 0.32 * d1.r) * (0.9 + 0.2 * blades * grass);
          c *= broad * mix(1.0, fineAmt, near);
          // grass leans to yellow-green in dry patches and deep green in damp ones; bare ground gets grit and cracks
          c = mix(c, c * vec3(1.08, 1.04, 0.82), grass * smoothstep(0.55, 0.85, d2.g) * 0.6);
          // autumn: the grass dries towards straw, more in the dry patches (snow.ts)
          c = mix(c, c * vec3(1.26, 0.98, 0.5), grass * uAutumn * (0.45 + 0.35 * d2.g));
          c = mix(c, c * vec3(0.84, 0.95, 0.88), grass * (1.0 - smoothstep(0.1, 0.45, d2.g)) * 0.5);
          c *= mix(1.0, 0.8 + 0.3 * d1.b, near * (1.0 - grass) * 0.7);
          // painted grass: big soft swathes of warmer and cooler green (seen from any distance), and close up, clumps: lit tops and shaded hollows
          float sway = smoothstep(0.25, 0.75, d3.r * 0.6 + d2.g * 0.4);
          c = mix(c, mix(c * vec3(1.07, 1.05, 0.84), c * vec3(0.95, 1.02, 0.98), sway), grass * 0.7);
          float clump = smoothstep(0.35, 0.8, texture2D(uDetail, vWP.xz * 0.55 + vec2(0.19, 0.83)).g);
          c *= mix(1.0, 0.86 + 0.26 * clump, grass * near);
          // flowers: about one cell in fifteen of a 1.3-unit grid holds a small white, yellow or pink dot (close up only, and only on grass)
          {
            vec2 cell = floor(vWP.xz * 0.75), f = fract(vWP.xz * 0.75) - 0.5;
            float h = gHash(cell), pick = gHash(cell + 17.0);
            vec2 o = vec2(gHash(cell + 3.0), gHash(cell + 7.0)) * 0.5 - 0.25;
            float dot1 = 1.0 - smoothstep(0.07, 0.11, length(f - o));
            vec3 bloom = pick < 0.45 ? vec3(0.95, 0.93, 0.85) : pick < 0.8 ? vec3(0.98, 0.82, 0.25) : vec3(0.92, 0.55, 0.68);
            float show = step(mix(0.93, 0.62, pFlowers), h) * dot1 * grass * smoothstep(0.0, 0.4, near) * mix(smoothstep(0.3, 0.6, d2.g), 1.0, pFlowers);
            c = mix(c, bloom * 0.85, show);
          }
          diffuseColor.rgb = c;
        }`)
      // the cloud shadows (clouds.ts)
      .replace('#include <aomap_fragment>', cloudApply('cloudShade(vWP.xz)'));
  };
  mat.needsUpdate = true;
  if (!paint && !wear) (mat.onBeforeCompile as PatchFn).patchTag = 'ground';   // (every plain ground patch does the same: see `PatchFn`)
}

let sharedDetail: THREE.DataTexture | null = null;
/** A lawn, pasture or gravel walk inside a building model, painted like the open ground (`patchGround`): swathes, clumps, flowers on grass, grit on gravel and
 *  earth, all in world space so a lawn meets the meadow round it without a seam in the pattern. One detail texture is shared by all of them. */
export function groundMaterial(color: number, extra: THREE.MeshStandardMaterialParameters = {}): THREE.MeshStandardMaterial {
  const mat = new THREE.MeshStandardMaterial({ color, roughness: 1, metalness: 0, ...extra });
  patchGround(mat, sharedDetail ??= groundDetailTexture());
  return mat;
}

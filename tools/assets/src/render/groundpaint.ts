import * as THREE from 'three';

/** Painted ground (the core's paint.rs): every stroke the player laid, drawn into a map of ground kinds round your village that the ground shader reads (`patchGround`),
 *  so a patch of packed earth or gravel has a crisp edge, finer than the ground's 2.5-unit grid. One byte a cell: the ground kind, 0 the natural ground.
 *  Strokes outside the map (another village's, or far out along a road) are tinted into the ground's vertex colours instead (`paintTint`), softer but seen. */

/** The ground kinds, in the order of their numbers in a stroke (1..8). `bare`: no grass grows there (grit and cracks, and a darker rim where it meets other ground). */
export const GROUNDS = [
  { name: 'Lush grass', hex: 0x4c8a30, bare: false, flowers: 0 },
  { name: 'Dry meadow', hex: 0xa9a24a, bare: false, flowers: 0.15 },
  { name: 'Packed earth', hex: 0xc99a64, bare: true, flowers: 0 },
  { name: 'Gravel', hex: 0x9c968b, bare: true, flowers: 0 },
  { name: 'Sand', hex: 0xdcc58e, bare: true, flowers: 0 },
  { name: 'Flower meadow', hex: 0x6a9a3a, bare: false, flowers: 1 },
  { name: 'Forest floor', hex: 0x5b5330, bare: false, flowers: 0 },
  { name: 'Mud', hex: 0x6a4f34, bare: true, flowers: 0 },
] as const;

/** Cells per side, and the size of a cell in world units: the map covers 640 x 640 units round your village's hall (its land reaches at most about 150 from it,
 *  roads further). One byte a cell: 1 MB. */
export const PAINT_N = 1024;
export const PAINT_CELL = 0.625;

/** Is the point inside the stroke [x, z, half_w, half_h, rot (degrees), kind] (half_h 0: a disc of radius half_w)? */
export function inStroke(s: ArrayLike<number>, o: number, x: number, z: number): boolean {
  const dx = x - s[o], dz = z - s[o + 1];
  if (s[o + 3] <= 0) return dx * dx + dz * dz <= s[o + 2] * s[o + 2];
  const a = s[o + 4] * Math.PI / 180, c = Math.cos(a), sn = Math.sin(a);
  return Math.abs(dx * c + dz * sn) <= s[o + 2] && Math.abs(-dx * sn + dz * c) <= s[o + 3];
}

/** The square round a stroke: [x0, z0, x1, z1]. */
export function strokeBox(s: ArrayLike<number>, o: number): [number, number, number, number] {
  const r = s[o + 3] <= 0 ? s[o + 2] : Math.hypot(s[o + 2], s[o + 3]);
  return [s[o] - r, s[o + 1] - r, s[o] + r, s[o + 1] + r];
}

export class GroundPaint {
  readonly data = new Uint8Array(PAINT_N * PAINT_N);
  readonly tex: THREE.DataTexture;
  /** The map's lowest corner in the world (x, z), and how many cells to a unit. */
  readonly uniforms = { uPaint: { value: null as unknown as THREE.DataTexture }, uPaintMin: { value: new THREE.Vector2(-1e6, -1e6) }, uPaintRes: { value: 1 / PAINT_CELL }, uPaintN: { value: PAINT_N } };
  private x0 = -1e6; private z0 = -1e6;
  /** The strokes drawn into the map now (to skip redrawing the same list). */
  private drawn: Float32Array = new Float32Array(0);

  constructor() {
    this.tex = new THREE.DataTexture(this.data, PAINT_N, PAINT_N, THREE.RedFormat, THREE.UnsignedByteType);
    this.tex.magFilter = this.tex.minFilter = THREE.NearestFilter; this.tex.generateMipmaps = false; this.tex.needsUpdate = true;
    this.uniforms.uPaint.value = this.tex;
  }

  /** Is the world point inside the map (well inside: the shader reads a cell or two round it)? */
  covers(x: number, z: number) {
    const i = (x - this.x0) / PAINT_CELL, j = (z - this.z0) / PAINT_CELL;
    return i > 3 && j > 3 && i < PAINT_N - 4 && j < PAINT_N - 4;
  }

  /** Centre the map on (x, z) (your village's hall) and draw `strokes` into it. Returns true when the map changed. */
  set(strokes: Float32Array, x: number, z: number): boolean {
    const x0 = Math.round(x - PAINT_N * PAINT_CELL / 2), z0 = Math.round(z - PAINT_N * PAINT_CELL / 2);
    if (x0 === this.x0 && z0 === this.z0 && sameList(strokes, this.drawn)) return false;
    const moved = x0 !== this.x0 || z0 !== this.z0;
    this.x0 = x0; this.z0 = z0; this.uniforms.uPaintMin.value.set(x0, z0);
    // a stroke added at the end: draw only it; anything else (a stroke covered and dropped, a new village): draw them all again
    const appended = !moved && strokes.length === this.drawn.length + 6 && sameList(strokes.subarray(0, this.drawn.length), this.drawn);
    if (appended) this.draw(strokes, strokes.length - 6);
    else { this.data.fill(0); for (let o = 0; o + 5 < strokes.length; o += 6) this.draw(strokes, o); }
    this.drawn = strokes.slice();
    this.tex.needsUpdate = true;
    return true;
  }

  /** The ground kind painted at a world point (0: natural ground, or outside the map). */
  kindAt(x: number, z: number) {
    const i = Math.floor((x - this.x0) / PAINT_CELL), j = Math.floor((z - this.z0) / PAINT_CELL);
    return i >= 0 && j >= 0 && i < PAINT_N && j < PAINT_N ? this.data[j * PAINT_N + i] : 0;
  }

  private draw(s: Float32Array, o: number) {
    const [bx0, bz0, bx1, bz1] = strokeBox(s, o), kind = Math.max(0, Math.min(GROUNDS.length, Math.round(s[o + 5])));
    const i0 = Math.max(0, Math.floor((bx0 - this.x0) / PAINT_CELL)), i1 = Math.min(PAINT_N - 1, Math.ceil((bx1 - this.x0) / PAINT_CELL));
    const j0 = Math.max(0, Math.floor((bz0 - this.z0) / PAINT_CELL)), j1 = Math.min(PAINT_N - 1, Math.ceil((bz1 - this.z0) / PAINT_CELL));
    for (let j = j0; j <= j1; j++) {
      const z = this.z0 + (j + 0.5) * PAINT_CELL;
      for (let i = i0; i <= i1; i++) if (inStroke(s, o, this.x0 + (i + 0.5) * PAINT_CELL, z)) this.data[j * PAINT_N + i] = kind;
    }
  }
}

function sameList(a: Float32Array, b: Float32Array) {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) if (a[i] !== b[i]) return false;
  return true;
}

/** The ground kind the strokes give a point (the last stroke over it wins), 0 for none. For the vertex-colour tint outside the map. */
export function paintAt(strokes: ArrayLike<number>, x: number, z: number): number {
  for (let o = strokes.length - 6; o >= 0; o -= 6) if (inStroke(strokes, o, x, z)) return Math.round(strokes[o + 5]);
  return 0;
}

/** The colours of the ground kinds, linear, index 0 unused. */
export const GROUND_COLOURS = [new THREE.Color(0), ...GROUNDS.map(g => new THREE.Color(g.hex))];

/** GLSL for `patchGround`: uniforms and helpers (in the fragment shader's head). */
export const PAINT_HEAD = `
uniform sampler2D uPaint; uniform vec2 uPaintMin; uniform float uPaintRes; uniform float uPaintN;
uniform vec3 uGroundCol[${GROUNDS.length + 1}];
float paintKind(ivec2 c) { return floor(texelFetch(uPaint, c, 0).r * 255.0 + 0.5); }
vec3 paintCol(float k, vec3 natural) { return k < 0.5 ? natural : uGroundCol[int(k)]; }
float paintBare(float k) { return (k > 2.5 && k < 5.5) || k > 7.5 ? 1.0 : 0.0; }
`;

/** GLSL for `patchGround`, run with the natural ground colour in `c`: puts the painted colour in it, and sets `pGrass` (painted grass: blades and clumps),
 *  `pBare` (painted bare ground: no grass) and `pFlowers` (how thick the flowers grow). */
export const PAINT_BODY = `
float pGrass = 0.0, pBare = 0.0, pFlowers = 0.0;
{
  vec2 pt = (vWP.xz - uPaintMin) * uPaintRes - 0.5;
  pt += (texture2D(uDetail, vWP.xz * 0.21).gb - 0.5) * 2.2 + (texture2D(uDetail, vWP.xz * 0.9).rg - 0.5) * 0.7;   // a ragged, hand-painted edge instead of the map's steps
  if (pt.x > 3.0 && pt.y > 3.0 && pt.x < uPaintN - 4.0 && pt.y < uPaintN - 4.0) {
    ivec2 b = ivec2(floor(pt)); vec2 f = fract(pt);
    float k00 = paintKind(b), k10 = paintKind(b + ivec2(1, 0)), k01 = paintKind(b + ivec2(0, 1)), k11 = paintKind(b + ivec2(1, 1));
    if (k00 + k10 + k01 + k11 > 0.0) {
      vec4 w = vec4((1.0 - f.x) * (1.0 - f.y), f.x * (1.0 - f.y), (1.0 - f.x) * f.y, f.x * f.y);
      vec3 natural = c;
      c = paintCol(k00, natural) * w.x + paintCol(k10, natural) * w.y + paintCol(k01, natural) * w.z + paintCol(k11, natural) * w.w;
      vec4 k = vec4(k00, k10, k01, k11);
      vec4 painted = step(0.5, k);
      vec4 bare = vec4(paintBare(k00), paintBare(k10), paintBare(k01), paintBare(k11));
      pBare = dot(w, bare);
      pGrass = dot(w, painted * (1.0 - bare));
      pFlowers = dot(w, vec4(equal(k, vec4(6.0)))) + 0.15 * dot(w, vec4(equal(k, vec4(2.0))));
      // a darker rim where bare ground meets other ground (a worn edge), a unit wide, ragged
      float kc = f.x < 0.5 ? (f.y < 0.5 ? k00 : k01) : (f.y < 0.5 ? k10 : k11);
      if (paintBare(kc) > 0.5) {
        ivec2 n = ivec2(floor(pt + 0.5));
        float diff = 0.0;
        diff += step(0.5, abs(paintKind(n + ivec2(2, 0)) - kc)); diff += step(0.5, abs(paintKind(n - ivec2(2, 0)) - kc));
        diff += step(0.5, abs(paintKind(n + ivec2(0, 2)) - kc)); diff += step(0.5, abs(paintKind(n - ivec2(0, 2)) - kc));
        float ragged = 0.75 + 0.25 * texture2D(uDetail, vWP.xz * 0.9).g;
        c *= mix(1.0, 0.7 * ragged, min(1.0, diff * 0.5) * pBare);
      }
    }
  }
}
`;

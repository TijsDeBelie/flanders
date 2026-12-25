import * as THREE from 'three';

/** Worn ground: where your villagers walk most, the grass wears to trodden earth. A map round your village's hall counts the treading (each walker adds a little
 *  to the cell under its feet every frame) and lets it fade slowly, so a short cut taken once leaves nothing, while the way between the houses and the well
 *  wears in over a few minutes and grows back after a while unused. The ground shader reads it (`WEAR_HEAD` / `WEAR_BODY` in `patchGround`).
 *  Only a look: nothing here is game state, and a loaded game starts with fresh grass. */

/** Cells per side and the size of a cell: the map covers 640 x 640 units, as the paint map does. */
export const WEAR_N = 256;
export const WEAR_CELL = 2.5;
/** What one second of walking adds to a cell, and how much of the wear is left after a second (about six minutes to fade by half). */
const TREAD = 0.1, FADE = 0.998;

export class WearMap {
  private acc = new Float32Array(WEAR_N * WEAR_N);
  private bytes = new Uint8Array(WEAR_N * WEAR_N);
  readonly tex: THREE.DataTexture;
  readonly uniforms = { uWear: { value: null as unknown as THREE.DataTexture }, uWearMin: { value: new THREE.Vector2(-1e6, -1e6) }, uWearRes: { value: 1 / (WEAR_CELL * WEAR_N) } };
  private x0 = -1e6; private z0 = -1e6;
  private since = 0;
  private touched = false;

  constructor() {
    this.tex = new THREE.DataTexture(this.bytes, WEAR_N, WEAR_N, THREE.RedFormat, THREE.UnsignedByteType);
    this.tex.magFilter = this.tex.minFilter = THREE.LinearFilter; this.tex.generateMipmaps = false; this.tex.needsUpdate = true;
    this.uniforms.uWear.value = this.tex;
  }

  /** Centre the map on (x, z) (your village's hall); a new centre starts it afresh. */
  centre(x: number, z: number) {
    const x0 = Math.round(x - (WEAR_N * WEAR_CELL) / 2), z0 = Math.round(z - (WEAR_N * WEAR_CELL) / 2);
    if (x0 === this.x0 && z0 === this.z0) return;
    this.x0 = x0; this.z0 = z0; this.uniforms.uWearMin.value.set(x0, z0);
    this.acc.fill(0); this.bytes.fill(0); this.tex.needsUpdate = true;
  }

  /** Someone walked at (x, z) for `dt` seconds. */
  tread(x: number, z: number, dt: number) {
    const i = Math.floor((x - this.x0) / WEAR_CELL), j = Math.floor((z - this.z0) / WEAR_CELL);
    if (i < 0 || j < 0 || i >= WEAR_N || j >= WEAR_N) return;
    const k = j * WEAR_N + i; this.acc[k] = Math.min(1.5, this.acc[k] + TREAD * dt); this.touched = true;
  }

  /** How worn a world point is (0..1). */
  at(x: number, z: number) {
    const i = Math.floor((x - this.x0) / WEAR_CELL), j = Math.floor((z - this.z0) / WEAR_CELL);
    return i >= 0 && j >= 0 && i < WEAR_N && j < WEAR_N ? Math.min(1, this.acc[j * WEAR_N + i]) : 0;
  }

  /** Let the wear fade, and hand the map to the GPU about once a second (only while it changes). `dt` in seconds of game time (nothing fades while paused). */
  update(dt: number) {
    this.since += dt;
    if (this.since < 1) return;
    const f = Math.pow(FADE, this.since); this.since = 0;
    if (!this.touched) { let any = false; for (let k = 0; k < this.acc.length; k++) if (this.acc[k] > 0.004) { any = true; break; } if (!any) return; }
    this.touched = false;
    for (let k = 0; k < this.acc.length; k++) {
      const v = this.acc[k] * f; this.acc[k] = v < 0.002 ? 0 : v;
      this.bytes[k] = Math.min(255, Math.round(Math.min(1, v) * 255));
    }
    this.tex.needsUpdate = true;
  }
}

/** GLSL for `patchGround`: the map and its corner. */
export const WEAR_HEAD = `uniform sampler2D uWear; uniform vec2 uWearMin; uniform float uWearRes;`;

/** GLSL for `patchGround`, after the paint: wears grass (`grass` > 0) towards trodden earth where the map says people walk, with a ragged edge; returns in
 *  `worn` how far (0..1) so the grass detail can step back too. */
export const WEAR_BODY = `
float worn = 0.0;
{
  vec2 wt = (vWP.xz - uWearMin) * uWearRes + (texture2D(uDetail, vWP.xz * 0.17).gb - 0.5) * 0.012;   // (a ragged edge: the map is only 2.5 units a cell)
  if (wt.x > 0.0 && wt.y > 0.0 && wt.x < 1.0 && wt.y < 1.0) {
    float w = texture2D(uWear, wt).r;
    worn = smoothstep(0.12, 0.75, w + (texture2D(uDetail, vWP.xz * 0.6).r - 0.5) * 0.25);
  }
}`;

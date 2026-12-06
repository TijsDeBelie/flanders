import * as THREE from 'three';
import type { Terrain } from './terrain';

/** How the pen's preview draws what it would build: `wall` a see-through run of wall joining the pieces (height and thickness of the piece that is laid),
 *  `ditch` a flat band on the ground as wide as the cut, `boxes` the footprint of each building (houses, farms, gardens: `w` across by `d` deep and `h` tall,
 *  its middle `ox`, `oz` off the piece's spot before the turn), `posts` (roads, earthworks) a small post at every piece. */
export type PenLook = { kind: 'wall'; h: number; thick: number } | { kind: 'ditch'; width: number } | { kind: 'boxes'; w: number; d: number; h: number; ox: number; oz: number } | { kind: 'posts' };
/** One piece of a stroke: where it stands, whether it can be laid, and (for footprints) its turn in eighths of a circle, as the building is turned. */
export interface PenPiece { x: number; z: number; ok: boolean; rot?: number }
/** A box standing on the ground, turned: its middle, the unit direction of its length, half its length and half its width, its foot and its top. */
export interface OBox { cx: number; cz: number; ux: number; uz: number; hl: number; hw: number; y0: number; y1: number }

const OK = new THREE.Color(0x55e07a), BAD = new THREE.Color(0xe0503a);
/** The ghost wall is cut into steps this long, so it hugs the ground over bumps and down slopes like the wall that is built. */
const STEP = 1.0;
/** Pieces further apart than this are not joined (the pen spaces them closer; a gap means the run is broken there, e.g. at the map edge). */
const JOIN = 6.5;

/** The vertices, colours and triangles of a ghost, and its outline (line segments). */
class GhostBuf {
  pos: number[] = []; col: number[] = []; idx: number[] = []; ep: number[] = []; ec: number[] = [];
  quad(a: number, b: number, c: number, d: number) { this.idx.push(a, b, c, a, c, d); }
  v(x: number, y: number, z: number, c: THREE.Color) { this.pos.push(x, y, z); this.col.push(c.r, c.g, c.b); }
  line(x0: number, y0: number, z0: number, x1: number, y1: number, z1: number, c: THREE.Color) { this.ep.push(x0, y0, z0, x1, y1, z1); for (let q = 0; q < 2; q++) this.ec.push(c.r, c.g, c.b); }
  /** A turned box: its five visible faces, and the edges of its top and its upright corners. */
  box(b: OBox, c: THREE.Color) {
    const nx = -b.uz, nz = b.ux, base = this.pos.length / 3, corners: [number, number][] = [];
    for (const [s, t] of [[-1, -1], [1, -1], [1, 1], [-1, 1]] as const) corners.push([b.cx + b.ux * b.hl * s + nx * b.hw * t, b.cz + b.uz * b.hl * s + nz * b.hw * t]);
    for (const [x, z] of corners) this.v(x, b.y0, z, c);
    for (const [x, z] of corners) this.v(x, b.y1, z, c);
    this.quad(base + 4, base + 5, base + 6, base + 7);
    for (let k = 0; k < 4; k++) { const k1 = (k + 1) % 4; this.quad(base + k, base + k1, base + 4 + k1, base + 4 + k); }
    for (let k = 0; k < 4; k++) {
      const [x0, z0] = corners[k], [x1, z1] = corners[(k + 1) % 4];
      this.line(x0, b.y1 + 0.02, z0, x1, b.y1 + 0.02, z1, c);
      this.line(x0, b.y0 + 0.25, z0, x0, b.y1 + 0.02, z0, c);
    }
  }
  /** Fill a body mesh and its outline. */
  apply(body: THREE.Mesh, edges: THREE.LineSegments) {
    const g = body.geometry; g.setAttribute('position', new THREE.Float32BufferAttribute(this.pos, 3)); g.setAttribute('color', new THREE.Float32BufferAttribute(this.col, 3)); g.setIndex(this.idx); g.computeBoundingSphere();
    const e = edges.geometry; e.setAttribute('position', new THREE.Float32BufferAttribute(this.ep, 3)); e.setAttribute('color', new THREE.Float32BufferAttribute(this.ec, 3)); e.computeBoundingSphere();
    body.visible = this.idx.length > 0; edges.visible = this.ep.length > 0;
  }
}

const ghostBody = () => new THREE.Mesh(new THREE.BufferGeometry(), new THREE.MeshBasicMaterial({ vertexColors: true, transparent: true, opacity: 0.42, depthWrite: false, side: THREE.DoubleSide }));
const ghostEdges = () => new THREE.LineSegments(new THREE.BufferGeometry(), new THREE.LineBasicMaterial({ vertexColors: true, transparent: true, opacity: 0.95 }));

/** The pen's preview: the outline of the building that would be laid along the stroke, green where it can go and red where it cannot. */
export class PenPreview {
  mesh: THREE.InstancedMesh;
  line = new THREE.Line(new THREE.BufferGeometry(), new THREE.LineBasicMaterial({ color: 0xffe08a, depthTest: false, transparent: true, opacity: 0.9 }));
  /** The ghost of the run itself (walls, fences, ditches) or of the footprints: one mesh rebuilt for each change of the stroke (at most a few thousand triangles). */
  body = ghostBody();
  /** The top edges of the ghost, so the shape reads clearly over grass and other buildings. */
  edges = ghostEdges();
  private m = new THREE.Matrix4(); private c = new THREE.Color();

  constructor(private terrain: Terrain, max = 400) {
    this.mesh = new THREE.InstancedMesh(new THREE.BoxGeometry(0.7, 1.9, 0.7).translate(0, 0.95, 0), new THREE.MeshBasicMaterial({ transparent: true, opacity: 0.8 }), max);
    this.mesh.count = 0; this.mesh.frustumCulled = false; this.mesh.renderOrder = 9;
    this.line.renderOrder = 10; this.line.frustumCulled = false; this.line.visible = false;
    for (const o of [this.body, this.edges]) { o.frustumCulled = false; o.renderOrder = 9; o.visible = false; }
  }

  get objects() { return [this.mesh, this.body, this.edges, this.line]; }

  private ground(x: number, z: number) { return Math.max(0, this.terrain.heightAt(x, z)); }

  /** `path` is the outline drawn as a line (a closed figure repeats its first point at the end); `closed` joins the last piece back to the first. */
  set(pieces: PenPiece[], path: { x: number; z: number }[], look: PenLook = { kind: 'posts' }, closed = false) {
    const runs = look.kind === 'wall' || look.kind === 'ditch', boxes = look.kind === 'boxes' && pieces.length > 0;
    // posts: every piece for roads and earthworks; for a run only small markers where pieces stand, so the joined shape is what you see; none for footprints
    const n = boxes ? 0 : Math.min(pieces.length, this.mesh.instanceMatrix.count), post = look.kind === 'wall' ? Math.max(0.5, look.h / 1.9 + 0.15) : look.kind === 'ditch' ? 0.25 : 1;
    for (let i = 0; i < n; i++) {
      const p = pieces[i]; this.m.makeScale(look.kind === 'wall' ? 0.55 : 1, post, look.kind === 'wall' ? 0.55 : 1).setPosition(p.x, this.ground(p.x, p.z), p.z); this.mesh.setMatrixAt(i, this.m);
      this.mesh.setColorAt(i, this.c.setHex(p.ok ? 0x55e07a : 0xe0503a));
    }
    this.mesh.count = n; this.mesh.instanceMatrix.needsUpdate = true; if (this.mesh.instanceColor) this.mesh.instanceColor.needsUpdate = true;
    const y = (x: number, z: number) => this.ground(x, z) + 0.3;
    this.line.geometry.setFromPoints(path.map(q => new THREE.Vector3(q.x, y(q.x, q.z), q.z))); this.line.visible = path.length > 1 && !(runs && pieces.length > 0);
    if (runs && pieces.length > 0) {
      const ps = pieces.slice(0, 400), pairs: [PenPiece, PenPiece][] = [];
      for (let i = 0; i + 1 < ps.length; i++) pairs.push([ps[i], ps[i + 1]]);
      if (closed && ps.length > 2) pairs.push([ps[ps.length - 1], ps[0]]);
      if (ps.length === 1) pairs.push([ps[0], ps[0]]);
      this.buildRun(pairs.map(([A, B]) => ({ ax: A.x, az: A.z, bx: B.x, bz: B.z, ok: A.ok && B.ok })), look);
    } else if (boxes) this.buildBoxes(pieces.slice(0, 400), look);
    else { this.body.visible = false; this.edges.visible = false; }
  }

  /** Separate stretches of wall, each from (ax, az) to (bx, bz): the short joining spans of a tower or gate dropped onto a wall run (nothing else is shown). */
  setSpans(spans: { ax: number; az: number; bx: number; bz: number; ok: boolean }[], look: Extract<PenLook, { kind: 'wall' }>, boxes: OBox[] = [], boxOk = true) {
    this.mesh.count = 0; this.line.visible = false;
    this.buildRun(spans, look, false, boxes, boxOk);
  }

  /** The footprint of each building of the stroke: a see-through box as wide, deep and tall as the building, turned as it will be built. */
  private buildBoxes(pieces: PenPiece[], look: Extract<PenLook, { kind: 'boxes' }>) {
    const g = new GhostBuf();
    for (const p of pieces) {
      const a = (p.rot ?? 0) * Math.PI / 4, c = Math.cos(a), s = Math.sin(a);
      // the model's +x turns to (cos, -sin) and its +z to (sin, cos) (three.js turns about the vertical)
      const cx = p.x + look.ox * c + look.oz * s, cz = p.z - look.ox * s + look.oz * c, gy = this.ground(cx, cz);
      g.box({ cx, cz, ux: c, uz: -s, hl: look.w / 2, hw: look.d / 2, y0: gy - 0.3, y1: gy + look.h }, p.ok ? OK : BAD);
    }
    g.apply(this.body, this.edges);
  }

  /** The ghost of the joined run: a wall is a box between each pair of neighbouring pieces, cut into short steps that follow the ground (its foot a little below it,
   *  its top at the wall's height above the ground there); a ditch is a flat band laid on the ground. A span is red if either of its pieces cannot be laid.
   *  `single`: the stroke is one piece alone (a span of no length, drawn as a stub). */
  private buildRun(spans: { ax: number; az: number; bx: number; bz: number; ok: boolean }[], look: Extract<PenLook, { kind: 'wall' | 'ditch' }>, single = spans.length === 1, boxes: OBox[] = [], boxOk = true) {
    const g = new GhostBuf();
    for (const b of boxes) g.box(b, boxOk ? OK : BAD);   // (the wall base under a tower dropped onto a run)
    const wall = look.kind === 'wall', half = (wall ? look.thick : look.width) / 2, h = wall ? look.h : 0;
    for (const sp of spans) {
      let dx = sp.bx - sp.ax, dz = sp.bz - sp.az; const L = Math.hypot(dx, dz);
      if (L > JOIN) continue;
      const stub = L < 1e-3, k = stub && single ? 1 : Math.max(1, Math.ceil(L / STEP)), color = sp.ok ? OK : BAD;
      // a single piece is drawn as a short stub of wall, as long as it is thick
      let ax = sp.ax, az = sp.az; if (stub) { dx = 1; dz = 0; ax -= half; }
      const len = stub ? half * 2 : L, ux = dx / (stub ? 1 : L), uz = dz / (stub ? 1 : L), nx = -uz * half, nz = ux * half;
      for (let s = 0; s < k; s++) {
        const t0 = s / k * len, t1 = (s + 1) / k * len, x0 = ax + ux * t0, z0 = az + uz * t0, x1 = ax + ux * t1, z1 = az + uz * t1;
        const g0 = this.ground(x0, z0), g1 = this.ground(x1, z1), base = g.pos.length / 3;
        if (wall) {
          // the four bottom corners (a little sunk, so a slope never shows light under the ghost) and the four top ones; one step of the wall stands on its own ground
          const b0 = g0 - 0.25, b1 = g1 - 0.25, top0 = g0 + h, top1 = g1 + h;
          g.v(x0 - nx, b0, z0 - nz, color); g.v(x0 + nx, b0, z0 + nz, color); g.v(x1 + nx, b1, z1 + nz, color); g.v(x1 - nx, b1, z1 - nz, color);
          g.v(x0 - nx, top0, z0 - nz, color); g.v(x0 + nx, top0, z0 + nz, color); g.v(x1 + nx, top1, z1 + nz, color); g.v(x1 - nx, top1, z1 - nz, color);
          g.quad(base + 4, base + 5, base + 6, base + 7);                 // top
          g.quad(base + 0, base + 3, base + 7, base + 4);                 // one face
          g.quad(base + 1, base + 5, base + 6, base + 2);                 // the other face
          if (s === 0) g.quad(base + 0, base + 4, base + 5, base + 1);    // the end caps of the span
          if (s === k - 1) g.quad(base + 3, base + 2, base + 6, base + 7);
          for (const sd of [-1, 1]) g.line(x0 + nx * sd, top0 + 0.02, z0 + nz * sd, x1 + nx * sd, top1 + 0.02, z1 + nz * sd, color);
        } else {
          const y0 = g0 + 0.12, y1 = g1 + 0.12;
          g.v(x0 - nx, y0, z0 - nz, color); g.v(x0 + nx, y0, z0 + nz, color); g.v(x1 + nx, y1, z1 + nz, color); g.v(x1 - nx, y1, z1 - nz, color);
          g.quad(base, base + 1, base + 2, base + 3);
          for (const sd of [-1, 1]) g.line(x0 + nx * sd, y0 + 0.03, z0 + nz * sd, x1 + nx * sd, y1 + 0.03, z1 + nz * sd, color);
        }
      }
    }
    g.apply(this.body, this.edges);
  }

  clear() { this.mesh.count = 0; this.line.visible = false; this.body.visible = false; this.edges.visible = false; }
}

/** A see-through ghost made of boxes, green or red: the wall designer's stair flight before it is built (render/walls.ts `stairGhost` gives the boxes). */
export class BoxGhost {
  body = ghostBody();
  edges = ghostEdges();
  private key = '';
  constructor() { for (const o of [this.body, this.edges]) { o.frustumCulled = false; o.renderOrder = 9; o.visible = false; } }
  get objects() { return [this.body, this.edges]; }
  /** Show `boxes` (rebuilt only when `key` changes: the pointer moved onto another piece, or the answer there changed). */
  set(key: string, boxes: OBox[], ok: boolean) {
    if (key === this.key && this.body.visible) return;
    this.key = key; const g = new GhostBuf();
    for (const b of boxes) g.box(b, ok ? OK : BAD);
    g.apply(this.body, this.edges);
  }
  clear() { this.key = ''; this.body.visible = false; this.edges.visible = false; }
}

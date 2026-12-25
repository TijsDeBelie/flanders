import * as THREE from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import type { BuildingParts } from '../src/render/buildings';
import { layTexture, type Lengths } from '../src/render/laytexture';

type Material = THREE.Material;

export async function loadBuildingParts(file: File) {
  const { scene } = await new GLTFLoader().parseAsync(await file.arrayBuffer(), '');
  const parts = new Map<string, THREE.BufferGeometry>();
  scene.traverse(node => {
    if (!(node instanceof THREE.Mesh)) return;
    const color = node.geometry.getAttribute('color');
    if (color?.itemSize === 4) {
      const rgb = new Float32Array(color.count * 3);
      for (let i = 0; i < color.count; i++) rgb.set([color.getX(i), color.getY(i), color.getZ(i)], i * 3);
      node.geometry.setAttribute('color', new THREE.BufferAttribute(rgb, 3));
    }
    parts.set(node.name, node.geometry);
  });
  for (const name of ['ashlar-0', 'ashlar-1', 'ashlar-2', 'ashlar-3', 'timber', 'daub', 'shingle', 'thatch', 'iron', 'glass', 'tile', 'ridge']) {
    if (!parts.has(name)) throw new Error(`The Blender kit is missing ${name}`);
  }
  return parts;
}

/** Metres that one repeat of a texture covers, as on the walls and roofs that the parts are put on (buildings.ts `TILE`). */
const TILE = 2;

/** Level 0 draws the finest details. Level 1 leaves some of them out. */
export class NativeBuildingKit implements BuildingParts {
  constructor(private parts: Map<string, THREE.BufferGeometry>, readonly level: 0 | 1) {}

  /** A part of a window: the bars are too thin for their bevels to show, so the light model makes them of plain boxes. */
  private pane(name: string) { return this.level ? new THREE.BoxGeometry(1, 1, 1) : this.parts.get(name)!.clone(); }

  private mount(parent: THREE.Object3D, name: string, material: Material, size: Lengths, at: Lengths, rotation?: THREE.Quaternion, geometry = this.parts.get(name)!.clone()) {
    // The existing building batch owns and disposes geometries once it merges them.
    layTexture(geometry, TILE, size, at, true, size, rotation);   // a part is one unit in each direction
    const mesh = new THREE.Mesh(geometry, material);
    mesh.userData.kitDetail = true;
    mesh.position.set(...at);
    mesh.scale.set(...size);
    if (rotation) mesh.quaternion.copy(rotation);
    mesh.castShadow = true;
    mesh.receiveShadow = true;
    parent.add(mesh);
    return mesh;
  }

  /** The wall itself shows its stones and bricks: the photographed textures have their joints and relief, and separate
   *  blocks laid over them would cut through the stones of the picture. */
  masonry() {}

  halfTimber(parent: THREE.Object3D, w: number, h: number, d: number, panel: Material, beam: Material) {
    for (const [face, angle] of [0, Math.PI / 2, Math.PI, -Math.PI / 2].entries()) {
      const length = face % 2 ? d : w, depth = face % 2 ? w : d;
      const frame = new THREE.Group();
      frame.rotation.y = angle;
      parent.add(frame);
      const bays = Math.max(1, Math.min(12, Math.round(length / 1.5)));
      const pitch = length / bays;
      for (let bay = 0; bay < bays; bay++) {
        const x = (bay + 0.5) * pitch - length / 2;
        this.mount(frame, 'daub', panel, [pitch - 0.13, h - 0.13, 0.035], [x, 0, depth / 2]);
        this.mount(frame, 'timber', beam, [0.105, h, 0.09], [x - pitch / 2 + 0.04, 0, depth / 2]);
      }
      for (const y of [-h / 2 + 0.07, h / 2 - 0.07]) {
        this.mount(frame, 'timber', beam, [length, 0.13, 0.10], [0, y, depth / 2]);
      }
    }
  }

  /** What finishes a pitched roof: a board under the eaves, one along each gable edge, and the ridge. The slates, tiles and
   *  straw are the texture of the roof itself. */
  roof(parent: THREE.Object3D, length: number, halfSpan: number, rise: number, material: Material, edge: Material, finish: 'thatch' | 'tile' | 'shingle') {
    const slope = Math.hypot(halfSpan, rise);
    for (const side of [-1, 1]) {
      this.mount(parent, 'timber', edge, [length, 0.15, 0.15], [0, -0.15, side * halfSpan]);
      const x = new THREE.Vector3(side, 0, 0);
      const up = new THREE.Vector3(0, rise, -side * halfSpan).normalize();
      const rotation = new THREE.Quaternion().setFromRotationMatrix(
        new THREE.Matrix4().makeBasis(x, up, new THREE.Vector3().crossVectors(x, up)));
      for (const end of [-1, 1]) {
        this.mount(parent, 'timber', edge, [0.07, slope, 0.2], [end * (length / 2 + 0.02), rise / 2 - 0.04, side * halfSpan / 2], rotation);
      }
    }
    // The caps reach down to the roof on both sides, however steep it is.
    const width = finish === 'thatch' ? 0.62 : 0.4, steep = rise / halfSpan;
    const proud = finish === 'thatch' ? 0.2 : 0.13, foot = rise - width / 2 * steep + 0.02;
    const height = 2 * (rise + proud - foot);
    const count = finish === 'thatch' ? 1 : Math.max(1, Math.round(length / (this.level ? 0.8 : 0.4)));
    const lie = new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0, 1, 0), Math.PI / 2)
      .multiply(new THREE.Quaternion().setFromEuler(new THREE.Euler(-Math.PI / 2, 0, 0)));
    for (let i = 0; i < count; i++) {
      this.mount(parent, 'ridge', material, [width, length / count * 1.05, height], [(i + 0.5) * length / count - length / 2, foot, 0], lie);
    }
  }

  door(parent: THREE.Object3D, w: number, h: number, d: number, frame: Material, iron: Material) {
    const sideways = w < d;
    const group = new THREE.Group();
    if (sideways) group.rotation.y = Math.PI / 2;
    parent.add(group);
    const width = sideways ? d : w, thickness = sideways ? w : d;
    for (const side of [-1, 1]) {
      for (const x of [-width / 2, width / 2]) {
        this.mount(group, 'timber', frame, [0.095, h, 0.08], [x, 0, side * thickness / 2]);
      }
      this.mount(group, 'timber', frame, [width + 0.11, 0.10, 0.08], [0, h / 2, side * thickness / 2]);
      for (const y of [-0.29, 0.28]) {
        this.mount(group, 'iron', iron, [width * 0.32, 0.06, 0.035], [-width * 0.33, h * y, side * (thickness / 2 + 0.025)]);
      }
    }
  }

  window(parent: THREE.Object3D, w: number, h: number, frame: Material) {
    if (parent instanceof THREE.Mesh) {
      parent.geometry.dispose();
      parent.geometry = this.pane('glass').scale(w, h, 0.12);
    }
    this.mount(parent, 'timber', frame, [0.045, h, 0.055], [0, 0, 0.09], undefined, this.pane('timber'));
    this.mount(parent, 'timber', frame, [w, 0.045, 0.055], [0, 0, 0.09], undefined, this.pane('timber'));
  }
}

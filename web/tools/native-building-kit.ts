import * as THREE from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import type { BuildingParts } from '../src/render/buildings';

type Material = THREE.Material;
type Lengths = readonly [number, number, number];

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

/** Level 0 draws each overlapping part. Level 1 spaces the smallest details farther apart. */
export class NativeBuildingKit implements BuildingParts {
  constructor(private parts: Map<string, THREE.BufferGeometry>, readonly level: 0 | 1) {}

  private mount(parent: THREE.Object3D, name: string, material: Material, size: Lengths, at: Lengths, rotation?: THREE.Quaternion) {
    // The existing building batch owns and disposes geometries once it merges them.
    const geometry = this.parts.get(name)!.clone();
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

  masonry(parent: THREE.Object3D, w: number, h: number, d: number, material: Material, brick: boolean) {
    const nominalCourse = brick ? 0.26 : 0.51;
    const rows = Math.min(this.level ? 5 : 11, Math.max(1, Math.round(h / (nominalCourse * (this.level ? 2 : 1)))));
    const course = h / rows;
    const turns = [0, Math.PI / 2, Math.PI, -Math.PI / 2];
    for (const [face, angle] of turns.entries()) {
      const length = face % 2 ? d : w;
      if (length < 0.42) continue;
      const depth = face % 2 ? w : d;
      const rotation = new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0, 1, 0), angle);
      const maxBlocks = (this.level ? 20 : 88) / rows;
      const width = Math.max(course * 1.6, length / maxBlocks);
      for (let row = 0; row < rows; row++) {
        let edge = -length / 2 + 0.04;
        const end = length / 2 - 0.04;
        let col = 0;
        while (edge < end - 0.08) {
          const variation = ((row * 47 + col * 29 + face * 11) % 17) / 17;
          const block = Math.min(end - edge, width * (col === 0 && row % 2 ? 0.55 : 0.78 + variation * 0.38));
          const at = new THREE.Vector3(edge + block / 2, (row + 0.5) * course - h / 2, depth / 2 + 0.008)
            .applyQuaternion(rotation);
          const stone = 'ashlar-' + (row * 13 + col * 7 + face) % 4;
          this.mount(parent, stone, material, [block - 0.022, course - 0.027, 0.065], at.toArray(), rotation);
          edge += block;
          col++;
        }
      }
    }
  }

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

  roof(parent: THREE.Object3D, length: number, halfSpan: number, rise: number, material: Material, edge: Material, finish: 'thatch' | 'tile' | 'shingle') {
    const slope = Math.hypot(halfSpan, rise);
    const pitch = finish === 'thatch' ? 0.6 : this.level === 0 ? 0.33 : 0.66;
    const rows = Math.max(1, Math.min(this.level ? 6 : 12, Math.round(slope / pitch)));
    const cols = Math.max(1, Math.min(this.level ? 10 : 24, Math.round(length / (finish === 'thatch' ? 1.05 : pitch))));
    for (const side of [-1, 1]) {
      const x = new THREE.Vector3(side, 0, 0);
      const up = new THREE.Vector3(0, rise, -side * halfSpan).normalize();
      const normal = new THREE.Vector3().crossVectors(x, up);
      const rotation = new THREE.Quaternion().setFromRotationMatrix(new THREE.Matrix4().makeBasis(x, up, normal));
      for (let row = 0; row < rows; row++) {
        const slopeAt = (row + 0.45) / rows;
        for (let col = 0; col < cols; col++) {
          const stagger = row % 2 === 0 ? 0.0 : (col / Math.max(1, cols - 1) - 0.5) * 0.7;
          const pos = new THREE.Vector3(
            ((col + 0.5 + stagger) / cols - 0.5) * length,
            slopeAt * rise,
            (1 - slopeAt) * side * halfSpan,
          ).addScaledVector(normal, finish === 'thatch' ? 0.065 : 0.04);
          this.mount(parent, finish, material, [
            length / cols * 0.98, slope / rows * 1.09, finish === 'thatch' ? 0.18 : 0.095,
          ], pos.toArray(), rotation);
        }
      }
      this.mount(parent, 'timber', edge, [length, 0.15, 0.15], [0, -0.15, side * halfSpan]);
    }
    const ridgeCount = Math.max(1, Math.ceil(length / 0.85));
    const turn = new THREE.Quaternion().setFromAxisAngle(new THREE.Vector3(0, 1, 0), Math.PI / 2);
    for (let i = 0; i < ridgeCount; i++) {
      this.mount(parent, 'ridge', material, [0.32, length / ridgeCount * 1.05, 0.22], [
        (i + 0.5) * length / ridgeCount - length / 2, rise + 0.12, 0,
      ], new THREE.Quaternion().setFromEuler(new THREE.Euler(-Math.PI / 2, 0, 0)).premultiply(turn));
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
      parent.geometry = this.parts.get('glass')!.clone().scale(w, h, 0.12);
    }
    this.mount(parent, 'timber', frame, [0.045, h, 0.055], [0, 0, 0.09]);
    this.mount(parent, 'timber', frame, [w, 0.045, 0.055], [0, 0, 0.09]);
  }
}

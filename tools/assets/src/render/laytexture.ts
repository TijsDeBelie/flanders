import * as THREE from 'three';

export type Lengths = readonly [number, number, number];

/** Lays a repeating texture over a box-like part at its real size (one repeat per `tile` metres), on from the parts beside it: courses of stone run
 *  through from one box to the next, and two equal panels do not show the same stain.
 *  @param size the lengths of the part's sides
 *  @param at its middle within the building
 *  @param grain turn the texture on a long, low face, such as the side of a beam: the grain of wood runs up the texture
 *  @param scale what its vertices are still to be multiplied by
 *  @param rotation how it is turned */
export function layTexture(geometry: THREE.BufferGeometry, tile: number, size: Lengths, at: Lengths, grain: boolean, scale: Lengths = [1, 1, 1], rotation?: THREE.Quaternion) {
  const { position, normal, uv } = geometry.attributes;
  const offset = new THREE.Vector3(...at);
  if (rotation) offset.applyQuaternion(rotation.clone().invert());
  for (let i = 0; i < uv.count; i++) {
    const facing = [normal.getX(i), normal.getY(i), normal.getZ(i)].map(Math.abs);
    const axis = facing.indexOf(Math.max(...facing));
    const along = [position.getX(i), position.getY(i), position.getZ(i)].map((p, k) => p * scale[k] + offset.getComponent(k));
    let [u, v] = axis === 0 ? [2, 1] : axis === 1 ? [0, 2] : [0, 1];
    if (grain && size[u] > 4 * size[v]) [u, v] = [v, u];
    uv.setXY(i, along[u] / tile, along[v] / tile);
  }
}

import * as THREE from 'three';
import { mergeVertices } from 'three/addons/utils/BufferGeometryUtils.js';
import { MeshoptSimplifier } from 'meshoptimizer';

export async function buildingSimplifier() {
  await MeshoptSimplifier.ready;
  const indexed = new Map<THREE.BufferGeometry, THREE.BufferGeometry>();
  const simplified = new Map<THREE.BufferGeometry, THREE.BufferGeometry>();

  function index(source: THREE.BufferGeometry) {
    if (source.index) return source;
    let geometry = indexed.get(source);
    if (!geometry) {
      geometry = mergeVertices(source, 1e-6);
      indexed.set(source, geometry);
    }
    return geometry;
  }

  function reduce(geometry: THREE.BufferGeometry) {
    const cached = simplified.get(geometry);
    if (cached) return cached;
    const positions = geometry.getAttribute('position');
    const indices = geometry.index;
    if (!(positions instanceof THREE.BufferAttribute) || !indices || indices.count < 90 || indices.count % 3 !== 0) return geometry;

    // Preserve texture seams, baked paint, open borders and hard creases. The error limit
    // is in model units so a tiny roof ornament and a castle use the same screen tolerance.
    const channels = [
      { name: 'normal', weight: 0.45 },
      { name: 'uv', weight: 0.65 },
      { name: 'color', weight: 0.65 },
    ].flatMap(({ name, weight }) => {
      const row = geometry.getAttribute(name);
      return row ? [{ row, weight }] : [];
    });
    const weights = channels.flatMap(({ row, weight }) => Array<number>(row.itemSize).fill(weight));
    const attributes = new Float32Array(positions.count * weights.length);
    for (let i = 0; i < positions.count; i++) {
      let j = i * weights.length;
      for (const { row } of channels) {
        for (let k = 0; k < row.itemSize; k++) attributes[j++] = row.getComponent(i, k);
      }
    }
    const [indicesForLod] = MeshoptSimplifier.simplifyWithAttributes(
      Uint32Array.from(indices.array), Float32Array.from(positions.array), 3,
      attributes, weights.length, weights, null,
      Math.floor(indices.count * 0.46 / 3) * 3, 0.075,
      ['LockBorder', 'ErrorAbsolute'],
    );
    if (!indicesForLod.length || indicesForLod.length > indices.count * 0.9) {
      simplified.set(geometry, geometry);
      return geometry;
    }

    // Both variants can share attribute accessors in glTF. The distant mesh needs only
    // a smaller index buffer, and still samples the same normal maps and base colors.
    const lod = new THREE.BufferGeometry();
    for (const [name, attribute] of Object.entries(geometry.attributes)) lod.setAttribute(name, attribute);
    lod.setIndex(new THREE.BufferAttribute(
      positions.count <= 65536 ? Uint16Array.from(indicesForLod) : indicesForLod, 1,
    ));
    simplified.set(geometry, lod);
    return lod;
  }

  return (model: THREE.Group): THREE.Group | undefined => {
    model.traverse(node => {
      if (node instanceof THREE.Mesh) node.geometry = index(node.geometry);
    });
    let fullIndices = 0;
    let reducedIndices = 0;
    const lod = model.clone();
    lod.traverse(node => {
      if (!(node instanceof THREE.Mesh)) return;
      fullIndices += node.geometry.index?.count ?? 0;
      if (!Array.isArray(node.material) && !node.material.transparent) node.geometry = reduce(node.geometry);
      reducedIndices += node.geometry.index?.count ?? 0;
    });
    return reducedIndices < fullIndices * 0.92 ? lod : undefined;
  };
}

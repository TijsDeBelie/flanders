export function checkModelLibrary(bytes) {
  if (bytes.length < 20 || bytes.toString('ascii', 0, 4) !== 'glTF'
    || bytes.readUInt32LE(4) !== 2 || bytes.readUInt32LE(8) !== bytes.length
    || bytes.toString('ascii', 16, 20) !== 'JSON'
    || bytes.readUInt32LE(12) > bytes.length - 20) {
    throw new Error('The model export is not a complete glTF binary');
  }
  const manifest = JSON.parse(bytes.toString('utf8', 20, 20 + bytes.readUInt32LE(12)));
  const scenes = new Set((manifest.scenes ?? []).map(scene => scene.name));
  if (!scenes.has('building-0-0-0-0-0') || ![0, 1].every(side =>
    Array.from({ length: 8 }, (_, kind) => scenes.has(`unit-${side}-${kind}`)).every(Boolean))) {
    throw new Error('The export is missing building or army templates');
  }
  const trees = new Set((manifest.nodes ?? []).filter(node => Number.isInteger(node.mesh)).map(node => node.name));
  for (const kind of [0, 1, 2]) for (const level of [0, 1, 2]) {
    if (!trees.has(`tree-${kind}-${level}`)) {
      throw new Error('The export is missing tree mesh templates');
    }
  }
  return scenes.size;
}

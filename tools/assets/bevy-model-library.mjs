function modelManifest(bytes) {
  if (bytes.length < 20 || bytes.toString('ascii', 0, 4) !== 'glTF'
    || bytes.readUInt32LE(4) !== 2 || bytes.readUInt32LE(8) !== bytes.length
    || bytes.toString('ascii', 16, 20) !== 'JSON'
    || bytes.readUInt32LE(12) > bytes.length - 20) {
    throw new Error('The model export is not a complete glTF binary');
  }
  return JSON.parse(bytes.toString('utf8', 20, 20 + bytes.readUInt32LE(12)));
}

export function checkModelLibrary(bytes) {
  const manifest = modelManifest(bytes);
  const scenes = new Set((manifest.scenes ?? []).map(scene => scene.name));
  if (!scenes.has('extra-0-1-1')) throw new Error('The export is missing the extras of the buildings');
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

export function checkNativeBuildings(bytes) {
  const manifest = modelManifest(bytes);
  const kinds = new Set();
  const scenes = new Set((manifest.scenes ?? []).map(scene => scene.name));
  if (!scenes.has('extra-0-1-1-kit-0')) throw new Error('The native kit is missing the extras of the buildings');
  for (const name of scenes) {
    if (/^extra-.*-kit-0$/.test(name) && !scenes.has(`${name.slice(0, -1)}1`)) throw new Error(`The native kit is missing a reduced model for ${name}`);
    const base = /^building-(\d+)-\d+-0-0-0-kit-0$/.exec(name);
    if (!base) continue;
    if (!scenes.has(`${name.slice(0, -1)}1`)) throw new Error(`The native kit is missing a reduced model for ${name}`);
    kinds.add(Number(base[1]));
  }
  if (!Array.from({ length: 52 }, (_, id) => id).every(id => kinds.has(id))) {
    throw new Error('The native kit is missing a building kind');
  }
  requireNativeLandmarks(scenes);
  return scenes.size;
}

export function checkNativeLandmarks(bytes) {
  const scenes = new Set((modelManifest(bytes).scenes ?? []).map(scene => scene.name));
  requireNativeLandmarks(scenes);
  return scenes.size;
}

export function checkNativeBuildingKind(bytes, kind) {
  const scenes = new Set((modelManifest(bytes).scenes ?? []).map(scene => scene.name));
  for (const suffix of ['0', '1', 'far']) {
    if (!scenes.has(`building-${kind}-0-0-0-0-kit-${suffix}`)) {
      throw new Error(`The preview export is missing detail level ${suffix} for building ${kind}`);
    }
  }
  return scenes.size;
}

function requireNativeLandmarks(scenes) {
  for (const level of [0, 1]) {
    for (const name of [`landmark-stone-ruin-${level}`, `building-31-0-0-0-0-kit-${level}`, `building-15-2-0-0-0-kit-${level}`]) {
      if (!scenes.has(name)) throw new Error(`The landmark export is missing ${name}`);
    }
  }
}

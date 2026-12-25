const CHANNEL = 2;
const TIDE_MARGIN = 1;

/** Sample a grid cell split along its north-east to south-west diagonal. */
export function triangleHeight(a: number, b: number, c: number, d: number, dx: number, dz: number) {
  return dx + dz <= 1 ? a + (b - a) * dx + (c - a) * dz : d + (c - d) * (1 - dx) + (b - d) * (1 - dz);
}

// The grids are `size` vertices from north to south and `cols` from west to east (as many unless said: the old square map), with the west and north edges at
// -(size - 1) * step / 2. Cells are (cols - 1) to a row.
function riverVertex(stages: ArrayLike<number>, cells: Uint8Array, size: number, i: number, j: number, cols = size) {
  const stride = cols - 1;
  if (i === 0 || j === 0 || i === stride || j === size - 1) return 0;
  const cell = (x: number, y: number) => cells[y * stride + x];
  if (![cell(i, j), cell(i - 1, j), cell(i, j - 1), cell(i - 1, j - 1)].every(Boolean)) return 0;
  const current = stages[j * cols + i];
  if (current > 0) return current;
  // Extend the surface across the bank at nearby channel heights. The terrain clips the surface.
  let sum = 0, weight = 0;
  for (let y = Math.max(0, j - 2); y <= Math.min(size - 1, j + 2); y++) {
    for (let x = Math.max(0, i - 2); x <= Math.min(cols - 1, i + 2); x++) {
      const level = stages[y * cols + x], distance = (x - i) ** 2 + (y - j) ** 2;
      if (level <= 0 || distance === 0 || distance > 5) continue;
      const influence = 1 / distance ** 2;
      sum += level * influence; weight += influence;
    }
  }
  return weight ? sum / weight : 0;
}

/** Partition the grid into river and sea. One ring of cells lets the river meet the flat tide before the seam. */
export function riverFootprint(stages: ArrayLike<number>, size: number, cols = size) {
  const stride = cols - 1, cells = new Uint8Array(stride * (size - 1));
  for (let j = 0; j < size; j++) for (let i = 0; i < cols; i++) {
    if (!(stages[j * cols + i] > 0)) continue;
    for (let y = Math.max(0, j - 2); y < Math.min(size - 1, j + 2); y++) {
      for (let x = Math.max(0, i - 2); x < Math.min(stride, i + 2); x++) {
        const at = y * stride + x;
        const channel = x >= i - 1 && x <= i && y >= j - 1 && y <= j;
        if (channel) cells[at] = CHANNEL;
        else if (!cells[at]) cells[at] = TIDE_MARGIN;
      }
    }
  }
  return cells;
}

/** Cover the river and its margin. The outer vertices sit exactly on the sea surface. */
export function riverGrid(stages: ArrayLike<number>, cells: Uint8Array, size: number, step: number, i0: number, j0: number, i1: number, j1: number, cols = size) {
  const positions: number[] = [], indices: number[] = [];
  const w = i1 - i0 + 1, rows = j1 - j0 + 1, half = (size - 1) * step / 2;
  const stride = cols - 1;
  const vertices = new Int32Array(w * rows).fill(-1);
  const vertex = (i: number, j: number) => {
    const at = (j - j0) * w + i - i0;
    if (vertices[at] < 0) {
      vertices[at] = positions.length / 3;
      positions.push(i * step - half, riverVertex(stages, cells, size, i, j, cols), j * step - half);
    }
    return vertices[at];
  };
  for (let j = j0; j < j1; j++) for (let i = i0; i < i1; i++) {
    if (!cells[j * stride + i]) continue;
    const nw = vertex(i, j), sw = vertex(i, j + 1), ne = vertex(i + 1, j), se = vertex(i + 1, j + 1);
    indices.push(nw, sw, ne, sw, se, ne);
  }
  return { positions, indices };
}

export function renderedRiverAt(stages: ArrayLike<number>, cells: Uint8Array, size: number, step: number, x: number, z: number, tide: number, cols = size) {
  const stride = cols - 1, half = (size - 1) * step / 2;
  const gx = (x + half) / step, gz = (z + half) / step, i = Math.floor(gx), j = Math.floor(gz);
  if (i < 0 || j < 0 || i >= stride || j >= size - 1 || !cells[j * stride + i]) return tide;
  const at = (a: number, b: number) => {
    const stage = riverVertex(stages, cells, size, a, b, cols);
    const f = Math.min(1, stage / 1.2);
    return Math.max(tide, stage + tide * (1 - f * f * (3 - 2 * f)));
  };
  return triangleHeight(at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1), gx - i, gz - j);
}

/** Combine adjacent sea cells into rectangles, and close the four offshore strips beyond the terrain. */
export function seaGrid(cells: Uint8Array, size: number, step: number, extent: number, cols = size) {
  const positions: number[] = [], indices: number[] = [];
  const stride = cols - 1, rowsN = size - 1, half = rowsN * step / 2, east = stride * step - half;
  const rect = (x0: number, z0: number, x1: number, z1: number) => {
    const a = positions.length / 3;
    positions.push(x0, 0, z0, x0, 0, z1, x1, 0, z0, x1, 0, z1);
    indices.push(a, a + 1, a + 2, a + 1, a + 3, a + 2);
  };
  const withGrid = (i0: number, j0: number, i1: number, j1: number) =>
    rect(i0 * step - half, j0 * step - half, i1 * step - half, j1 * step - half);
  let spans = new Map<number, number>();
  for (let j = 0; j <= rowsN; j++) {
    const next = new Map<number, number>();
    if (j < rowsN) for (let i = 0; i < stride;) {
      if (cells[j * stride + i]) { i++; continue; }
      const start = i++;
      while (i < stride && !cells[j * stride + i]) i++;
      const key = start * cols + i;
      next.set(key, spans.get(key) ?? j);
      spans.delete(key);
    }
    for (const [key, top] of spans) withGrid(Math.floor(key / cols), top, key % cols, j);
    spans = next;
  }
  const farEast = extent + east - half;   // (the sea reaches as far past the east edge as past the others)
  rect(-extent, -extent, farEast, -half);
  rect(-extent, half, farEast, extent);
  rect(-extent, -half, -half, half);
  rect(east, -half, farEast, half);
  return { positions, indices };
}

export function riverStageAt(stages: ArrayLike<number>, size: number, step: number, x: number, z: number, cols = size) {
  const half = (size - 1) * step / 2, east = (cols - 1) * step - half;
  if (!(x > -half && x < east && Math.abs(z) < half)) return 0;
  const fx = (x + half) / step, fz = (z + half) / step;
  const i = Math.min(cols - 2, Math.floor(fx)), j = Math.min(size - 2, Math.floor(fz)), k = j * cols + i;
  const tx = fx - i, tz = fz - j, b = stages[k + 1], c = stages[k + cols];
  if (tx + tz <= 1) return stageInTriangle(stages[k], b, c, tx, tz);
  return stageInTriangle(stages[k + cols + 1], c, b, 1 - tx, 1 - tz);
}

function stageInTriangle(a: number, b: number, c: number, tx: number, tz: number) {
  if (a <= 0 && b <= 0 && c <= 0) return 0;
  const stage = Math.abs(a);
  return stage + (Math.abs(b) - stage) * tx + (Math.abs(c) - stage) * tz;
}

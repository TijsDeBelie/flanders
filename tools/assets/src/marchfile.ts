/** A point on a core march track packed as [x, z, mode, distance] per waypoint. */
export function marchPoint(points: ArrayLike<number>, distance: number) {
  const last = points.length - 4;
  if (last < 0) return null;
  let low = 0, high = last / 4;
  while (low < high) {
    const mid = (low + high) >>> 1;
    if (points[mid * 4 + 3] < distance) low = mid + 1;
    else high = mid;
  }
  const b = low * 4, a = Math.max(0, b - 4);
  const dx = points[b] - points[a], dz = points[b + 1] - points[a + 1];
  const length = points[b + 3] - points[a + 3];
  const t = length > 0 ? Math.min(1, Math.max(0, (distance - points[a + 3]) / length)) : 0;
  return { x: points[a] + dx * t, z: points[a + 1] + dz * t, mode: points[b + 2], yaw: length > 0 ? Math.atan2(dx, dz) : undefined };
}

/** Only soldiers released from the muster point and still travelling occupy a slot behind the leader. */
export function marchSlot(points: ArrayLike<number>, dispatch: number, rank: number, gap: number) {
  const distance = dispatch - rank * gap;
  if (rank > 0 && (distance <= 0 || distance >= points[points.length - 1])) return null;
  return marchPoint(points, distance);
}

/** A final slot follows an individual approach in reverse, after the head of the march has stopped. */
export function arrivalSlot(points: ArrayLike<number>, dispatch: number, rank: number, troops: number, heading: number, settled: boolean) {
  const distance = dispatch - rank * Math.min(0.45, 4 / Math.max(1, troops));
  if (!settled && distance < 0) return null;
  const at = marchPoint(points, settled ? -Infinity : -distance);
  return at && { ...at, yaw: at.yaw === undefined ? heading : at.yaw + Math.PI };
}

/** Room across one soldier marching abreast. */
export const LANE = 0.9;

/** How many soldiers march side by side in a column of `n`: a crowd walks two or three abreast, a handful in single file. */
export function marchLanes(n: number) { return n >= 24 ? 3 : n >= 8 ? 2 : 1; }

/** The free room beside each point of a track (half the width a column may use there): `reach(x, z, nx, nz)` says how far one may stand that way from the point. Only walking legs
 *  (mode 0) have room: on water, a felling leg or a bridge the column goes in single file. */
export function trackRooms(points: ArrayLike<number>, reach: (x: number, z: number, nx: number, nz: number) => number): Float32Array {
  const n = points.length >> 2, out = new Float32Array(n);
  for (let i = 0; i < n; i++) {
    if (points[i * 4 + 2] !== 0) continue;
    const a = Math.max(0, i - 1), b = Math.min(n - 1, i + 1);
    const dx = points[b * 4] - points[a * 4], dz = points[b * 4 + 1] - points[a * 4 + 1], l = Math.hypot(dx, dz);
    if (!(l > 1e-6)) continue;
    const nx = dz / l, nz = -dx / l, x = points[i * 4], z = points[i * 4 + 1];
    out[i] = Math.min(reach(x, z, nx, nz), reach(x, z, -nx, -nz));
  }
  return out;
}

/** Like `marchSlot`, but `lanes` abreast: soldier `rank` walks in row rank / lanes, beside the line by his lane, where the track has the room for him there (`rooms`, from `trackRooms`).
 *  Where it has not (a narrow street, a bridge, water) the row files through one behind another. */
export function abreastSlot(points: ArrayLike<number>, dispatch: number, rank: number, gap: number, lanes: number, rooms: ArrayLike<number>) {
  if (lanes <= 1) return marchSlot(points, dispatch, rank, gap);
  const row = Math.floor(rank / lanes), lane = rank % lanes, end = points[points.length - 1];
  let distance = dispatch - row * gap;
  if (rank > 0 && (distance <= 0 || distance >= end)) return null;
  const off = (lane - (lanes - 1) / 2) * LANE;
  const room = roomAt(points, rooms, distance);
  if ((lanes - 1) / 2 * LANE + 0.35 > room) {   // no room for the row abreast: it goes through in single file
    distance -= gap * lane / lanes;
    if (rank > 0 && distance <= 0) return null;
    return marchPoint(points, distance);
  }
  const at = marchPoint(points, distance);
  if (!at || at.yaw === undefined) return at;
  return { ...at, x: at.x + Math.cos(at.yaw) * off, z: at.z - Math.sin(at.yaw) * off };
}

/** The room at a distance along a track: the smaller of the two points it lies between. */
function roomAt(points: ArrayLike<number>, rooms: ArrayLike<number>, distance: number) {
  const n = points.length >> 2;
  if (!n || rooms.length < n) return 0;
  let low = 0, high = n - 1;
  while (low < high) { const mid = (low + high) >>> 1; if (points[mid * 4 + 3] < distance) low = mid + 1; else high = mid; }
  return Math.min(rooms[low], rooms[Math.max(0, low - 1)]);
}

// Where your own village's signed history is kept: IndexedDB, one record per command, so a save writes only the commands that are new (it used to be the whole history as
// one JSON string in localStorage after every action: slow in a long game, and silently lost once the 5 MB of localStorage were full). An old save in localStorage is moved
// over on load. When IndexedDB cannot be used at all (some private modes), the game keeps saving to localStorage as before. See docs/AUDIT-FIXES.md (top-10 #5).
// No imports from the game, so it runs under plain node (tests/savestore.test.mjs, with fake-indexeddb).

export interface SavedEntry { cmd: string; sig: string }
/** Everything a save holds: the history and what goes with it. */
export interface SaveData {
  site: number; name: string; log: SavedEntry[]; savedAt: number; tick: number;
  steward?: string; paused?: boolean; v?: number; rules?: string; epoch?: number; restartedAt?: number | null;
  /** Army orders the core does not keep (armyorders.ts). Local only: never sent, and never part of the history. */
  orders?: unknown;
}
/** What is kept next to the records: everything but the history, plus how many records there are and the first one (to tell a new history from a longer one). */
interface Meta extends Omit<SaveData, 'log'> { count: number; first: string }

const META = 'meta', LOG = 'log';

export class SaveStore {
  /** IndexedDB could not be opened: the caller keeps using localStorage. */
  broken = false;
  /** For tests: the next write fails as if the disk were full. */
  failNext = false;
  /** How many history records were written in all (to check that saves only append). */
  stats = { written: 0 };
  private known = new Map<string, { count: number; first: string }>();
  private chain: Promise<unknown> = Promise.resolve();
  private conn: Promise<IDBDatabase> | null = null;
  readonly db: string;
  constructor(db = 'flanders-saves') { this.db = db; }

  private open(): Promise<IDBDatabase> {
    if (this.broken) return Promise.reject(new Error('IndexedDB is not available'));
    return this.conn ??= new Promise<IDBDatabase>((res, rej) => {
      let r: IDBOpenDBRequest;
      try { r = indexedDB.open(this.db, 1); } catch (e) { rej(e); return; }
      r.onupgradeneeded = () => { r.result.createObjectStore(META); r.result.createObjectStore(LOG); };
      r.onsuccess = () => res(r.result); r.onerror = () => rej(r.error); r.onblocked = () => rej(new Error('blocked'));
    }).catch(e => { this.conn = null; throw e; });
  }

  /** Is IndexedDB there? (Opens it.) */
  async available(): Promise<boolean> { try { await this.open(); return true; } catch { this.broken = true; return false; } }

  /** The save under `key`, or null when there is none (or IndexedDB cannot be read). */
  async load(key: string): Promise<SaveData | null> {
    try {
      const db = await this.open();
      return await new Promise<SaveData | null>(res => {
        const t = db.transaction([META, LOG]);
        const q = t.objectStore(META).get(key);
        q.onsuccess = () => {
          const m = q.result as Meta | undefined; if (!m) { res(null); return; }
          const all = t.objectStore(LOG).getAll(IDBKeyRange.bound([key, 0], [key, Number.MAX_SAFE_INTEGER]));
          all.onsuccess = () => {
            const log = (all.result as SavedEntry[]).slice(0, m.count);
            this.known.set(key, { count: log.length, first: log[0]?.cmd ?? '' });
            const { count: _c, first: _f, ...rest } = m; void _c; void _f;
            res({ ...rest, log });
          };
          all.onerror = () => res(null);
        };
        q.onerror = () => res(null);
      });
    } catch { return null; }
  }

  /** Save. Only the commands after those already written are written, unless the history was replaced (a restart) or shortened: then it is written whole.
   *  Resolves to whether it was kept. Writes run one after another, in the order they were asked for. */
  write(key: string, d: SaveData): Promise<boolean> {
    const run = this.chain.then(() => this.writeNow(key, d));
    this.chain = run.catch(() => false);
    return run;
  }

  private async writeNow(key: string, d: SaveData): Promise<boolean> {
    try {
      const db = await this.open();
      if (!this.known.has(key)) await this.load(key);
      const k = this.known.get(key), first = d.log[0]?.cmd ?? '';
      const whole = !k || k.first !== first || k.count > d.log.length;
      const from = whole ? 0 : k.count;
      const fail = this.failNext; this.failNext = false;
      const ok = await new Promise<boolean>(res => {
        const t = db.transaction([META, LOG], 'readwrite');
        const log = t.objectStore(LOG);
        if (whole) log.delete(IDBKeyRange.bound([key, 0], [key, Number.MAX_SAFE_INTEGER]));
        for (let i = from; i < d.log.length; i++) log.put({ cmd: d.log[i].cmd, sig: d.log[i].sig }, [key, i]);
        const { log: _l, ...rest } = d; void _l;
        t.objectStore(META).put({ ...rest, count: d.log.length, first } satisfies Meta, key);
        t.oncomplete = () => res(true); t.onerror = () => res(false); t.onabort = () => res(false);
        if (fail) t.abort();
      });
      if (ok) { this.known.set(key, { count: d.log.length, first }); this.stats.written += d.log.length - from; }
      else this.known.delete(key);   // (what was written is not known any more: read it again before the next save)
      return ok;
    } catch { return false; }
  }

  /** Forget the save under `key`. */
  async remove(key: string): Promise<void> {
    this.known.delete(key);
    try {
      const db = await this.open();
      await new Promise<void>(res => { const t = db.transaction([META, LOG], 'readwrite'); t.objectStore(META).delete(key); t.objectStore(LOG).delete(IDBKeyRange.bound([key, 0], [key, Number.MAX_SAFE_INTEGER])); t.oncomplete = () => res(); t.onerror = () => res(); t.onabort = () => res(); });
    } catch { /* nothing to remove */ }
  }

  /** Every key that has a save (for backups). */
  async keys(): Promise<string[]> {
    try {
      const db = await this.open();
      return await new Promise<string[]>(res => { const q = db.transaction(META).objectStore(META).getAllKeys(); q.onsuccess = () => res(q.result.map(String)); q.onerror = () => res([]); });
    } catch { return []; }
  }
}

interface KV { getItem(k: string): string | null; setItem(k: string, v: string): void; removeItem(k: string): void }

/** Read the save under `key`: a copy in localStorage (an older build's save, or a backup just restored) wins and is moved into IndexedDB, then removed from localStorage
 *  (only once IndexedDB has it). Without IndexedDB, the localStorage copy is what there is. */
export async function migrateSave(store: SaveStore, ls: KV, key: string): Promise<SaveData | null> {
  let old: SaveData | null = null;
  try { old = JSON.parse(ls.getItem(key) ?? 'null'); } catch { old = null; }
  if (!(await store.available())) return old;
  if (old && Array.isArray(old.log)) {
    if (await store.write(key, old)) { try { ls.removeItem(key); } catch { /* it stays: harmless, and moved again next time */ } }
    return old;
  }
  return store.load(key);
}

// ---------- what was not saved yet when the page went away ----------
// A pagehide cannot wait for IndexedDB or for a signature, so whatever is not in the store yet goes into localStorage at once: the signed commands after the last
// write, and the commands applied to the village whose signature was still being made. The next visit adds them to the history (and signs the unsigned ones with
// your own key). Before, those were applied to the village but never saved.

export const pendingKey = (key: string) => key + ':pending';
interface Pending { base: number; anchor: string; signed: SavedEntry[]; unsigned: { n: number; tick: number }[] }

/** `base`: how many commands of `log` the store has. */
export function writePending(ls: KV, key: string, base: number, log: readonly SavedEntry[], unsigned: readonly { n: number; tick: number }[]) {
  const signed = log.slice(base);
  try {
    if (!signed.length && !unsigned.length) { ls.removeItem(pendingKey(key)); return; }
    ls.setItem(pendingKey(key), JSON.stringify({ base, anchor: base > 0 ? log[base - 1].cmd : '', signed, unsigned: unsigned.slice() } satisfies Pending));
  } catch { /* nothing more can be done as the page goes */ }
}

/** The history `loaded` plus what a pagehide left pending for it (when it belongs to this very history). Clears the pending record. */
export async function takePending<C extends { n: number; tick: number }>(ls: KV, key: string, loaded: readonly SavedEntry[], sign: (c: C) => Promise<SavedEntry>): Promise<SavedEntry[]> {
  let p: Pending | null = null;
  try { p = JSON.parse(ls.getItem(pendingKey(key)) ?? 'null'); } catch { p = null; }
  try { ls.removeItem(pendingKey(key)); } catch { /* blocked */ }
  const out = loaded.slice();
  if (!p || !Number.isInteger(p.base) || p.base < 0 || p.base > loaded.length || !Array.isArray(p.signed) || !Array.isArray(p.unsigned)) return out;
  if (p.base > 0 && loaded[p.base - 1]?.cmd !== p.anchor) return out;   // written for another history
  for (let i = 0; i < p.signed.length; i++) {
    const at = p.base + i, e = p.signed[i];
    if (!e || typeof e.cmd !== 'string' || typeof e.sig !== 'string') return out;
    if (at < out.length) { if (out[at].cmd !== e.cmd) return out; continue; }   // (already saved after all)
    out.push({ cmd: e.cmd, sig: e.sig });
  }
  let last: { n: number; tick: number } | null = null;
  try { last = out.length ? JSON.parse(out[out.length - 1].cmd) : null; } catch { last = null; }
  for (const c of p.unsigned) {
    if (!c || !Number.isInteger(c.n) || (last && (c.n !== last.n + 1 || c.tick < last.tick))) break;
    out.push(await sign(c as C)); last = c;
  }
  return out;
}

/** Is `key` a saved village of a map version older than `current` (`flanders:save:v<N>:...`)? Only those may be cleared away: a newer version's save is a newer
 *  build's, and anything that is not a save key at all is left alone. */
export function saveIsOlderMap(key: string, current: number): boolean {
  const m = /^flanders:save:v(\d+):/.exec(key);
  if (m) return Number(m[1]) < current;
  return key.startsWith('flanders:save:') && !key.startsWith('flanders:save:v');   // (the earliest saves carried no version at all)
}

/** The store the game uses. */
export const saveStore = new SaveStore();

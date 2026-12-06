// The command screen: while a battle is on, the interface can be swapped for an army view: the strength of both sides, each troop type with its hit points and morale,
// and the orders at hand. The numbers come from `World.battle_roster()` (stride ROSTER_STRIDE: alive, hit points, most hit points, running, steady, veterans, morale).
export const ROSTER_STRIDE = 7;
export const ROSTER_KINDS = 8;   // spearman, archer, swordsman, knight, catapult, ram, militia, crossbowman (N_UNITS in military.rs)
export const KIND_NAMES = ['Spearmen', 'Archers', 'Swordsmen', 'Knights', 'Catapults', 'Rams', 'Militia', 'Crossbowmen'] as const;

export interface RosterRow { kind: number; name: string; alive: number; hp: number; maxHp: number; running: number; steady: number; veterans: number; morale: number }
export interface SideSummary { rows: RosterRow[]; alive: number; hp: number; maxHp: number; running: number; morale: number }

/** One side's troop types that still have men in the field, with the side's totals (morale is the average over its men). */
export function sideSummary(flat: ArrayLike<number>, side: number): SideSummary {
  const rows: RosterRow[] = [];
  let alive = 0, hp = 0, maxHp = 0, running = 0, moraleSum = 0;
  for (let kind = 0; kind < ROSTER_KINDS; kind++) {
    const o = (side * ROSTER_KINDS + kind) * ROSTER_STRIDE;
    if (o + ROSTER_STRIDE > flat.length || !(flat[o] > 0)) continue;
    const row: RosterRow = { kind, name: KIND_NAMES[kind], alive: flat[o], hp: flat[o + 1], maxHp: flat[o + 2], running: flat[o + 3], steady: flat[o + 4], veterans: flat[o + 5], morale: flat[o + 6] };
    rows.push(row);
    alive += row.alive; hp += row.hp; maxHp += row.maxHp; running += row.running; moraleSum += row.morale * row.alive;
  }
  return { rows, alive, hp, maxHp, running, morale: alive > 0 ? moraleSum / alive : 0 };
}

const pct = (n: number) => Math.round(Math.max(0, Math.min(1, n)) * 100);
const tone = (f: number) => f > 0.6 ? 'ok' : f > 0.3 ? 'warn' : 'bad';
const bar = (label: string, f: number) => `<span class="cs-bar ${tone(f)}" title="${label} ${pct(f)}%"><i style="width:${pct(f)}%"></i></span>`;

/** The roster of one side as HTML (the caller supplies a unit icon; every other string here is ours). */
export function rosterHtml(s: SideSummary, icon: (kind: number) => string): string {
  if (!s.rows.length) return '<p class="cs-empty">No soldiers in the field.</p>';
  return s.rows.map(r => `<div class="cs-row" data-kind="${r.kind}">
    <span class="cs-name">${icon(r.kind)} ${r.name}${r.veterans ? ` <small title="Veterans">★${r.veterans}</small>` : ''}</span>
    <b class="cs-n">${r.alive}</b>
    <span class="cs-meters">${bar('Health', r.maxHp > 0 ? r.hp / r.maxHp : 0)}${bar('Morale', r.morale)}</span>
    <small class="cs-flags">${r.running ? `${r.running} fleeing` : r.steady ? `${r.steady} rallied` : ''}</small>
  </div>`).join('');
}

/** The strength line: both sides' men, health and morale. Labels are escaped by the caller. */
export function strengthHtml(mine: SideSummary, theirs: SideSummary, myLabel: string, theirLabel: string): string {
  const side = (label: string, s: SideSummary, cls: string) => `<div class="cs-side ${cls}"><b>${label}</b><span>${s.alive} men</span>${bar('Health', s.maxHp > 0 ? s.hp / s.maxHp : 0)}${bar('Morale', s.morale)}${s.running ? `<small>${s.running} fleeing</small>` : ''}</div>`;
  return `${side(myLabel, mine, 'mine')}<span class="cs-vs">vs</span>${side(theirLabel, theirs, 'theirs')}`;
}

/** One company in the command screen's list (from companies.ts). */
export interface CompanyRow { id: number; kind: number; alive: number; hp: number; morale: number; order: string }

/** How many companies (of at most 30 soldiers of one kind, see company.rs) an army of these soldiers forms in a battle. Engines stand apart. */
export function companiesOf(units: number[]): number { return units.slice(0, 4).reduce((n, k) => n + Math.ceil(k / 30), 0); }

/** Our companies in the fight, one row each: click one to select it and look at it (shift adds it to the selection). */
export function companiesHtml(rows: CompanyRow[], selected: number[], icon: (kind: number) => string): string {
  if (!rows.length) return '';
  return `<h3 class="cs-co-head">Companies</h3>` + rows.map(r => `<button type="button" class="cs-row cs-co${selected.includes(r.id) ? ' sel' : ''}" data-co="${r.id}" aria-pressed="${selected.includes(r.id)}">
    <span class="cs-name">${icon(r.kind)} ${KIND_NAMES[r.kind]} <small>${r.order}</small></span>
    <b class="cs-n">${r.alive}</b>
    <span class="cs-meters">${bar('Health', r.hp)}${bar('Morale', r.morale)}</span>
  </button>`).join('');
}

export interface ArmyCardInfo { title: string; units: number[]; state: string; armies: number }

/** The card for the armies selected on the map: what they are made of, and what they are doing. */
export function armyCardHtml(a: ArmyCardInfo, icon: (kind: number) => string): string {
  const total = a.units.reduce((x, y) => x + y, 0);
  const rows = a.units.map((n, kind) => n > 0 ? `<div class="cs-row" data-kind="${kind}"><span class="cs-name">${icon(kind)} ${KIND_NAMES[kind]}</span><b class="cs-n">${n}</b></div>` : '').join('');
  const cos = companiesOf(a.units);
  return `<h3>${a.title}</h3><p class="cs-state">${total} soldiers${a.state ? ` · ${a.state}` : ''}${cos ? ` · fights as ${cos} ${cos === 1 ? 'company' : 'companies'}` : ''}</p>${rows}
    <div class="cs-acts"><button type="button" class="pbtn" data-army="halt" title="Stop where they stand (G)">Halt</button><button type="button" class="pbtn" data-army="recall" title="Send them home (B)">Home</button>${a.armies === 1 ? '<button type="button" class="pbtn" data-army="split" title="Split the army in two">Split</button>' : '<button type="button" class="pbtn" data-army="merge" title="Make one army of them: the others march to the first and join it">Merge</button>'}</div>`;
}

/** The command screen: a layer over the battlefield. Everything but its panels lets clicks through to the field, so orders are still given there. */
export class CommandScreen {
  private el: HTMLElement;
  private on = false;
  private icon: (kind: number) => string;
  constructor(icon: (kind: number) => string, leave: () => void) {
    this.icon = icon;
    this.el = document.createElement('div');
    this.el.id = 'cmd-screen'; this.el.hidden = true;
    this.el.innerHTML = '<header><div id="cs-top"></div><button id="cs-leave" class="tool-action" type="button">Village view</button></header><div class="cs-rosters"><div id="cs-left"><h3>Your troops</h3><div id="cs-mine"></div><div id="cs-cos"></div></div><div id="cs-right"><h3>The enemy</h3><div id="cs-theirs"></div></div></div>';
    this.el.querySelector<HTMLElement>('#cs-cos')!.onclick = e => { const b = (e.target as HTMLElement).closest<HTMLElement>('[data-co]'); if (b) this.pickCo?.(Number(b.dataset.co), e.shiftKey || e.ctrlKey); };
    this.el.querySelector<HTMLButtonElement>('#cs-leave')!.onclick = leave;
    document.body.appendChild(this.el);
  }
  private card: HTMLElement | null = null;
  /** The card of the selected armies (null hides it). `act` is called with halt, recall or split when a button is pressed. */
  setSelection(a: ArmyCardInfo | null, act: (action: string) => void) {
    if (!a) { if (this.card) this.card.hidden = true; return; }
    if (!this.card) {
      this.card = document.createElement('aside'); this.card.id = 'cs-sel';
      this.card.onclick = e => { const b = (e.target as HTMLElement).closest<HTMLElement>('[data-army]'); if (b) this.cardAct?.(b.dataset.army!); };
      document.body.appendChild(this.card);
    }
    this.cardAct = act; this.card.hidden = false;
    const html = armyCardHtml(a, this.icon);
    if (this.card.innerHTML !== html) this.card.innerHTML = html;
  }
  private cardAct: ((action: string) => void) | null = null;
  private pickCo: ((id: number, add: boolean) => void) | null = null;
  /** Our companies, below the roster. `pick` is called with a company's number when its row is clicked. */
  companies(rows: CompanyRow[], selected: number[], pick: (id: number, add: boolean) => void) {
    if (!this.on) return;
    this.pickCo = pick;
    const e = this.el.querySelector<HTMLElement>('#cs-cos')!, html = companiesHtml(rows, selected, this.icon);
    if (e.innerHTML !== html) e.innerHTML = html;
  }
  get active() { return this.on; }
  set(on: boolean) {
    if (on === this.on) return;
    const controls = document.getElementById('battle-controls')!;
    (on ? this.el : document.getElementById('tool-dock')!).appendChild(controls);
    this.on = on;
    this.el.hidden = !on;
    document.body.classList.toggle('cmd-mode', on);
    if (on) this.el.querySelector<HTMLButtonElement>('#cs-leave')!.focus();
  }
  /** Redraw from a roster (`battle_roster`). `mySide` is 0 when we defend and 1 when we attack. */
  update(flat: ArrayLike<number>, mySide: number, labels: { mine: string; theirs: string }) {
    if (!this.on) return;
    const mine = sideSummary(flat, mySide), theirs = sideSummary(flat, 1 - mySide);
    const put = (id: string, html: string) => { const e = this.el.querySelector<HTMLElement>(id)!; if (e.innerHTML !== html) e.innerHTML = html; };
    put('#cs-top', strengthHtml(mine, theirs, labels.mine, labels.theirs));
    put('#cs-mine', rosterHtml(mine, this.icon));
    put('#cs-theirs', rosterHtml(theirs, this.icon));
  }
}

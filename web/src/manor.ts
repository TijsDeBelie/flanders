// The manor (the core's manor.rs, docs/FEUDAL-PLAN.md 3.8): what World.manor_flat says, the status of each named villager, the manor's events, and the Manor section
// of the Courthouse and town hall cards. No imports, so it can be tested under plain node (tests/manor.test.mjs).

/** The dues as the core numbers them (bits of the mask): merchet, heriot, mill fee, oven fee. */
export const DUES = [
  { bit: 1, name: 'Merchet', what: 'a coin when a villein\'s child is born', happy: 2 },
  { bit: 2, name: 'Heriot', what: 'a coin when a villein dies', happy: 3 },
  { bit: 4, name: 'Mill fee', what: 'a toll a day from the villeins at each staffed waterwheel', happy: 2 },
  { bit: 8, name: 'Oven fee', what: 'a toll a day from the villeins at each staffed bakery', happy: 2 },
] as const;
/** The demands of a peasants' revolt (bits). */
export const DEMANDS = [
  { bit: 1, text: 'the dues and the demesne back to the custom of the manor' },
  { bit: 2, text: 'taxes back to normal' },
  { bit: 4, text: 'week-work commuted to rent' },
  { bit: 8, text: 'a tenth of the villeins freed' },
] as const;
/** The core's journey kind of a bailiff sent for runaway villeins (JK_RECLAIM), and the decisions of the manor (CH_COMMUTATION, CH_REVOLT). */
export const JK_RECLAIM = 10, CH_COMMUTATION = 9, CH_REVOLT = 10;
/** The realm_act numbers of the manor's decrees. */
export const ACT = { DEMESNE: 6, DUES: 7, BOON: 8, MANUMIT: 9 } as const;
/** The manor op's kinds (validate.ts): 1 runaways went to a town, 2 our town took them in, 3 we gave runaways back, 4 ours came back, 5 we kept them. */
export const MANOR_OP = { FLEE: 1, HARBOUR: 2, GIVE_BACK: 3, GOT_BACK: 4, KEEP: 5 } as const;

export interface Manor {
  villeinPct: number; villeins: number; free: number; demesne: number; dues: number; customSet: boolean; customDemesne: number; customDues: number; customIn: number;
  above: number; grievances: number; goodLord: number; boonDays: number; boons: number; court: boolean; courtIn: number; fines: number; manumitWait: number; manumitN: number;
  manumitPrice: number; runaways: number; inTowns: number; gotBack: number; harboured: number; labour: number; labourDays: number; commuted: boolean; revolt: boolean;
  rebels: number; demands: number; happy: number; pace: number; rent: number; duesDay: number; revolts: number; revoltAt: number; fadeIn: number;
}
/** World.manor_flat(), named. */
export function parseManor(f: ArrayLike<number>): Manor {
  const v = (i: number) => Number(f[i] ?? 0);
  return {
    villeinPct: v(0), villeins: v(1), free: v(2), demesne: v(3), dues: v(4), customSet: v(5) === 1, customDemesne: v(6), customDues: v(7), customIn: v(8), above: v(9), grievances: v(10),
    goodLord: v(11), boonDays: v(12), boons: v(13), court: v(14) === 1, courtIn: v(15), fines: v(16), manumitWait: v(17), manumitN: v(18), manumitPrice: v(19), runaways: v(20),
    inTowns: v(21), gotBack: v(22), harboured: v(23), labour: v(24), labourDays: v(25), commuted: v(26) === 1, revolt: v(27) === 1, rebels: v(28), demands: v(29), happy: v(30),
    pace: v(31), rent: v(32), duesDay: v(33), revolts: v(34), revoltAt: v(35), fadeIn: v(36),
  };
}

/** A fixed hash of a villager's id (and the village, so neighbours differ): where it stands in the line from the most to the least bound. */
export function statusRank(id: number, salt = 0): number {
  let h = (Math.imul(id + 1, 0x9e3779b1) ^ Math.imul(salt | 0, 0x85ebca77)) >>> 0;
  h ^= h >>> 15; h = Math.imul(h, 0x2c1b3c6d) >>> 0; h ^= h >>> 12; h = Math.imul(h, 0x297a2d39) >>> 0; h ^= h >>> 15;
  return h >>> 0;
}
/** The villagers (ids) who are villeins when `share` percent of them are: the ones with the lowest ranks, so the number matches the share exactly, and a villager keeps
 *  their status unless the share changes (then only those nearest the line change). */
export function villeinsAmong(ids: readonly number[], share: number, salt = 0): Set<number> {
  const n = Math.round(ids.length * Math.max(0, Math.min(100, share)) / 100);
  return new Set([...ids].sort((a, b) => statusRank(a, salt) - statusRank(b, salt) || a - b).slice(0, n));
}
/** Pick the villager an event is about: a villein (the one nearest the line, the first to go) or a free tenant. */
export function villagerFor(rows: readonly { id: number; name: string }[], share: number, villein: boolean, salt = 0): string | null {
  const ids = rows.map(r => r.id), v = villeinsAmong(ids, share, salt);
  const pool = rows.filter(r => v.has(r.id) === villein).sort((a, b) => (villein ? 1 : -1) * (statusRank(b.id, salt) - statusRank(a.id, salt)));
  return pool[0]?.name ?? null;
}

/** The chartered town runaways go to: the nearest village with the market charter within `reach`. */
export function nearestTown<T extends { tag: number; x: number; z: number; market: boolean }>(towns: readonly T[], x: number, z: number, reach = 1500): T | null {
  let best: T | null = null, bd = reach;
  for (const t of towns) { if (!t.market) continue; const d = Math.hypot(t.x - x, t.z - z); if (d < bd) { bd = d; best = t; } }
  return best;
}

/** The manor's events (EV_MANOR = 32, the core's M_*). `who` names the villager an event is about (see villagerFor). */
export function manorEventText(a: number, b: number, who: string | null = null): { text: string; tone: 'good' | 'bad' | 'info' } {
  const one = who ?? 'A villein';
  switch (a) {
    case 1: return { text: b ? `The custom of the manor is fixed: what the villeins owe today is what they will always owe. Raising it now breeds grievances.` : 'The custom of the manor is fixed: no dues and no demesne. Anything you levy from now on is above custom and breeds grievances.', tone: 'info' };
    case 2: return { text: `${one} ran away from the manor to seek freedom in a chartered town.`, tone: 'bad' };
    case 3: return { text: `The manor court sat: ${b} coin in fines, and a grievance was settled.`, tone: 'good' };
    case 4: return { text: `${b} villein${b === 1 ? '' : 's'} bought ${b === 1 ? 'his' : 'their'} freedom at the manor court${who ? `, ${who} among them` : ''}.`, tone: 'good' };
    case 5: return { text: `The villeins grumble: ${b} grievance${b === 1 ? '' : 's'} against you. Grievances fade slowly; the manor court settles one a week.`, tone: 'bad' };
    case 6: return b ? { text: 'The boon-work is called: the villeins bring in the harvest for three days, twice as fast.', tone: 'info' } : { text: 'The boon-work is over.', tone: 'info' };
    case 7: return { text: 'The plague has thinned the village and labour is scarce. The villeins ask for their services to be commuted to rent, the free tenants for higher wages.', tone: 'info' };
    case 8: return { text: 'You commuted the villeins\' week-work to rent and granted the free tenants their wages. The people praise a good lord.', tone: 'good' };
    case 9: return { text: 'A Statute of Labourers: wages are held down and services enforced. The villeins seethe.', tone: 'bad' };
    case 10: return { text: `Peasants' revolt! ${b} rebels${who ? ` led by ${who}` : ''} have taken up pitchforks and scythes inside the village, with demands.`, tone: 'bad' };
    case 11: return { text: 'You met the rebels\' demands: they lay down their arms and go home. Nobody was hurt.', tone: 'good' };
    case 12: return { text: `The revolt is crushed${b ? `: ${b} rebel${b === 1 ? '' : 's'} fell` : ''}. Fear quiets half the grievances, for now.`, tone: 'bad' };
    case 13: return { text: 'The rebels plundered the stores before they scattered.', tone: 'bad' };
    case 14: return { text: `${b} runaway villein${b === 1 ? '' : 's'} from another manor came to your chartered town and settled as free folk.`, tone: 'good' };
    case 15: return { text: `${b} runaway villein${b === 1 ? '' : 's'} ${b === 1 ? 'was' : 'were'} sent back to your manor${who ? `: ${who} is home again` : ''}.`, tone: 'good' };
    case 16: return { text: `You sent ${b} runaway villein${b === 1 ? '' : 's'} back to their lord.`, tone: 'info' };
    case 17: return { text: `You kept ${b || 'the'} runaway villein${b === 1 ? '' : 's'} another lord demanded back. He will not forget it.`, tone: 'info' };
    case 18: return { text: 'You lowered the villeins\' burden below the custom of the manor: they call you a good lord.', tone: 'good' };
    case 19: return { text: 'You ignored the labourers\' petition. They grumble.', tone: 'bad' };
    default: return { text: 'News from the manor.', tone: 'info' };
  }
}

/** The rebels' demands as a line. */
export const demandsText = (mask: number) => DEMANDS.filter(d => mask & d.bit).map(d => d.text).join('; ') || 'nothing';

/** A demand for runaways that reached our town (a bailiff from another lord), waiting for our word. */
export interface Reclaim { from: string; tag: number; name: string; n: number }
/** A town that holds runaways of ours: its tag, name, how many are there now, whether a bailiff is on the way. */
export interface TownHeld { tag: number; name: string; n: number; riding: boolean }

/** The Manor section (Courthouse and town hall). Buttons carry `data-act`: realm:6:n (demesne), realm:7:mask (dues), realm:8:1 (boon-work), realm:9:0 (manumission),
 *  manor:reclaim:tag:n (send a bailiff), manor:give:tag:n and manor:keep:tag:n (answer another lord's bailiff). */
export function manorHtml(m: Manor, o: { season: number; towns: TownHeld[]; reclaims: Reclaim[]; coin?: string } = { season: 0, towns: [], reclaims: [] }): string {
  const coin = o.coin ?? '';
  const pct = (n: number) => `${n * 25}%`;
  const customMark = (above: boolean) => above ? ' <b class="bad" title="Above the custom of the manor: costs 3 more happiness and breeds a grievance every five days">above custom</b>' : '';
  let h = `<div class="act-sec" id="manor-card"><h3>The manor</h3>`;
  h += `<p><b>${m.villeins}</b> villein${m.villeins === 1 ? '' : 's'} (${m.villeinPct}%) and <b>${m.free}</b> free tenant${m.free === 1 ? '' : 's'}. Villeins owe week-work and dues; free tenants pay rent and may leave.</p>`;
  h += `<p>${m.customSet ? `Custom of the manor: demesne ${pct(m.customDemesne)}, dues: ${DUES.filter(d => m.customDues & d.bit).map(d => d.name.toLowerCase()).join(', ') || 'none'}.` : `What is in force on day 10 becomes the <b>custom of the manor</b> (in ${m.customIn} day${m.customIn === 1 ? '' : 's'}): raising anything above it later costs extra happiness and breeds grievances; lowering it is remembered.`}`
    + `${m.above ? ` <b class="bad">${m.above} step${m.above === 1 ? '' : 's'} above custom.</b>` : ''}</p>`;
  // the demesne
  const dAbove = (n: number) => m.customSet && n > m.customDemesne;
  h += `<p>Demesne (villeins' week-work on the lord's land) <span class="muted">(each step: farms and workshops faster, rent lower, villeins less happy)</span></p><div class="btnrow wrap">`
    + [0, 1, 2, 3].map(n => `<button class="pbtn${n === m.demesne ? ' primary' : ''}${dAbove(n) ? ' warn' : ''}" aria-pressed="${n === m.demesne}"${n === m.demesne ? '' : ` data-act="realm:6:${n}"`}>${pct(n)}${m.customSet && n === m.customDemesne ? ' ✓' : ''}</button>`).join('') + `</div>`;
  if (m.demesne) h += `<p class="muted">Week-work: farms and workshops +${m.pace}%, rent ${m.rent}% of the usual${m.commuted ? ' (commuted: half the service)' : ''}.${customMark(dAbove(m.demesne))}</p>`;
  // the dues
  h += `<p>Dues <span class="muted">(each costs a little happiness among the villeins; ✓ is custom)</span></p><div class="btnrow wrap">`;
  for (const d of DUES) {
    const on = (m.dues & d.bit) !== 0, custom = m.customSet && (m.customDues & d.bit) !== 0, above = m.customSet && on && !custom;
    h += `<button class="pbtn${on ? ' primary' : ''}${above ? ' warn' : ''}" data-act="realm:7:${m.dues ^ d.bit}" title="${d.name}: ${d.what}. ${on ? 'Click to waive it.' : 'Click to levy it.'}">${on ? 'Levied' : 'Waived'}: ${d.name}${custom ? ' ✓' : ''}</button>`;
  }
  h += `</div>${m.dues ? `<p class="muted">Dues bring about ${coin}${m.duesDay} a day.</p>` : ''}`;
  // boon-work
  const harvest = o.season === 1 || o.season === 2;
  h += `<p>Boon-work <span class="muted">(summer and autumn: the farms work twice as fast for three days; the villeins hate it; one a year is custom)</span></p><div class="btnrow"><button class="pbtn" data-act="realm:8:1" ${harvest && !m.boonDays ? '' : 'disabled'}>${m.boonDays ? `Boon-work: ${m.boonDays} day${m.boonDays === 1 ? '' : 's'} left` : harvest ? `Call the boon-work${m.boons >= 1 ? ' (above custom this year)' : ''}` : 'Not before the summer'}</button></div>`;
  // grievances and the mood
  h += `<p>Grievances: <b class="${m.grievances ? 'bad' : ''}">${m.grievances}</b>${m.grievances ? ` (one fades in ${m.fadeIn} day${m.fadeIn === 1 ? '' : 's'}; a revolt may start at ${m.revoltAt} with high taxes and a plague)` : ''}. The manor's burden on happiness: <b class="${m.happy < 0 ? 'bad' : ''}">${m.happy > 0 ? '+' : ''}${m.happy}</b>${m.goodLord ? ` <b>(a good lord: ${m.goodLord} more day${m.goodLord === 1 ? '' : 's'})</b>` : ''}.</p>`;
  // the court
  h += `<p>Manor court: ${m.court ? `sits ${m.courtIn ? `in ${m.courtIn} day${m.courtIn === 1 ? '' : 's'}` : 'today'} (fines a coin for every four people, and one grievance settled)${m.fines ? `; the last brought ${coin}${m.fines}` : ''}.` : 'build a Courthouse: every week it fines, settles a grievance, and frees villeins for coin.'}</p>`;
  if (m.court) h += `<div class="btnrow"><button class="pbtn" data-act="realm:9:0" ${m.manumitWait || !m.villeins ? 'disabled' : ''} title="Free tenants are 10% more productive and pay rent instead of service">${m.manumitWait ? `Manumission again in ${m.manumitWait} day${m.manumitWait === 1 ? '' : 's'}` : `Free ${m.manumitN} villein${m.manumitN === 1 ? '' : 's'} (they pay ${coin}${m.manumitN * m.manumitPrice})`}</button></div>`;
  // after a plague
  if (m.labour && m.labourDays) h += `<p>${m.labour === 1 ? '<b>The labourers ask for commutation and higher wages</b> (answer in the decision box).' : m.labour === 2 ? 'Commutation granted: the free tenants are paid higher wages' : m.labour === 3 ? '<b class="bad">The Statute of Labourers is in force</b>' : 'You ignored the labourers'} · labour is scarce for ${m.labourDays} more day${m.labourDays === 1 ? '' : 's'}.</p>`;
  else if (m.commuted) h += `<p class="muted">Week-work is commuted to rent.</p>`;
  // the revolt
  if (m.revolt) h += `<p class="bad"><b>Peasants' revolt:</b> ${m.rebels} rebels demand ${demandsText(m.demands)}. Meet them in the decision box and they go home without blood.</p>`;
  // runaways
  if (m.runaways) h += `<p>${m.runaways} runaway${m.runaways === 1 ? '' : 's'} not yet settled in a chartered town.</p>`;
  for (const t of o.towns) if (t.n > 0) h += `<p>${t.n} of your villeins live free in ${t.name}. ${t.riding ? '<span class="muted">Your bailiff is on his way.</span>' : `<button class="pbtn" data-act="manor:reclaim:${t.tag}:${t.n}">Demand them back</button>`}</p>`;
  if (m.harboured) h += `<p class="muted">${m.harboured} runaway${m.harboured === 1 ? '' : 's'} from other manors found freedom here.</p>`;
  for (const r of o.reclaims) h += `<p><b>${r.name}</b>'s bailiff demands ${r.n} runaway villein${r.n === 1 ? '' : 's'} back. <button class="pbtn" data-act="manor:give:${r.tag}:${r.n}">Send them back</button> <button class="pbtn" data-act="manor:keep:${r.tag}:${r.n}" title="${r.name} will resent it">Keep them</button></p>`;
  return h + `</div>`;
}

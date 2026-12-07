import { DAY_TICKS } from './daycycle.ts';

import lessons from './realm-lessons.json' with { type: 'json' };

export const REALM_LESSONS = lessons;

export type RealmChapter = keyof typeof REALM_LESSONS;

export const realmDay = (tick: number) => Math.floor(Math.max(0, tick) / DAY_TICKS) + 1;
export const realmAvailable = (chapter: RealmChapter, tick: number, all: boolean) => all || realmDay(tick) >= REALM_LESSONS[chapter].day;
export const realmUnlockText = (chapter: RealmChapter) => `${REALM_LESSONS[chapter].title} · opens on day ${REALM_LESSONS[chapter].day}.`;

/** Check new actions initiated by the player. Replies and existing obligations stay available. */
export function realmActionChapter(action: string): RealmChapter | undefined {
  const [op, kind] = action.split(':');
  switch (op) {
    case 'crown':
      return kind === 'attack' ? 'siege' : kind === 'tribute' || kind === 'turnback' ? undefined : 'crown';
    case 'homage':
      return [16, 17, 25].includes(Number(kind)) ? 'fiefs'
        : [3, 4, 6, 7, 13, 19, 29, 30, 31].includes(Number(kind)) ? undefined : 'homage';
    case 'arbitrate':
    case 'marriage':
    case 'defy':
      return 'homage';
    case 'bishop':
    case 'fief':
      return 'fiefs';
    case 'realm':
      return Number(kind) >= 6 ? 'manor' : undefined;
    case 'manor':
      return kind === 'reclaim' ? 'manor' : undefined;
    default:
      return undefined;
  }
}

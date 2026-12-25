// The extras of a building (a second chimney, flower boxes, banners ...: the option bits of the catalogue) as models of their
// own. The pack has every building plain and every extra once, and the game hangs what was bought on the building
// (`BuildingArt::extras` in crates/flanders-bevy/src/scene.rs). A model for each combination would be up to 256 of each house.
import { DEPENDS, REPLACES } from './src/render/extras.ts';

/** An extra: its option bit, the extras it is drawn beside (a bit mask) because it looks different with them, and the name of its scene. */
export interface Extra { bit: number; beside: number; scene: string }

/** What the catalogue tells of a building. `t` is the lowest tier an extra can be had at. */
export interface Definition { id: number; maxTier: number; opts: { t: number }[] }

/** Every extra that a building of this tier can have, once: `extra-KIND-TIER-BIT`, with `+OTHER` for the look beside another one. */
export function extrasOf({ id, opts }: Definition, tier: number): Extra[] {
  const open = (bit: number) => opts[bit] !== undefined && opts[bit].t <= tier;
  return opts.flatMap((_, bit) => {
    if (!open(bit)) return [];
    const scene = `extra-${id}-${tier}-${bit}`;
    const others = (DEPENDS[id]?.[bit] ?? []).filter(open);
    return [{ bit, beside: 0, scene }, ...others.map(other => ({ bit, beside: 1 << other, scene: `${scene}+${other}` }))];
  });
}

/** The name for a part of a bare building that makes way for an extra (the game hides it then), if it is one. */
export function makesWay(kind: number, slot: string): string | undefined {
  const bit = Object.entries(REPLACES[kind] ?? {}).find(([, name]) => name === slot)?.[0];
  return bit === undefined ? undefined : `native-until:${bit}`;
}

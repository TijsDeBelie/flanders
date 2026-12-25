// Which designs of a building (a second chimney, flower boxes, banners ...: the option bits of the catalogue) have models of
// their own in the asset pack. The export takes them from the royal city, where nearly every house has another one. Each
// costs every player download, memory and loading time, so only these get in; the game shows the plain building for the rest
// (`BuildingArt::select` in crates/flanders-bevy/src/scene.rs).

/** `kind-tier-options` */
const CARRIED = new Set([
  '0-3-65', '0-3-83',   // the houses of the rich
  '3-2-51', '3-3-51',   // towers
  '15-3-7', '16-1-3', '17-2-7', '17-3-15', '19-3-7', '23-0-3', '25-3-3', '26-3-15', '27-3-3', '28-3-7', '39-3-3', '44-0-15',
]);

/** Whether the pack has a model for this design. The plain building (no options) always has one. */
export function carried(kind: number, tier: number, options: number): boolean {
  return options === 0 || CARRIED.has(`${kind}-${tier}-${options}`);
}

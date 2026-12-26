// How the extras of a building (a second chimney, flower boxes, banners ...: the option bits of the catalogue) go together.
// Every extra stands on the bare building by itself, whatever else was bought, but for these two cases.

/** Which part of the bare building an extra takes the place of: by kind and option bit, the name of a slot of the model. */
export const REPLACES: Record<number, Record<number, string>> = { 3: { 2: 'roof' }, 35: { 3: 'warehouseFooting' } };

/** Which other extras an extra looks different with: a tower's banner flies from the tip of its spire when it has one. */
export const DEPENDS: Record<number, Record<number, number[]>> = { 3: { 0: [2] } };

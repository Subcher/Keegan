// Géométrie de la grille : hexagones à sommet pointu, largeur 1 (comme le cœur).

export const ROW_HEIGHT = Math.sqrt(3) / 2;
/** Rayon circonscrit d'un hexagone de largeur 1. */
export const HEX_RADIUS = 1 / Math.sqrt(3);

export function hexCenter(i: number, width: number): [number, number] {
  const row = Math.floor(i / width);
  const col = i - row * width;
  return [col + (row & 1 ? 0.5 : 0), row * ROW_HEIGHT];
}

/** Hauteur visuelle du dessus d'une tuile (unités de monde). */
export function tileHeight(terrain: number, altitude: number): number {
  if (terrain === 0) return 0.06 + 0.06 * (1 + altitude); // océan : quasi plat
  const a = Math.max(0, altitude);
  return 0.22 + a * 1.1 + (terrain === 2 ? 0.35 + a * 0.6 : 0);
}

/** Petit hachage entier stable (positions et orientations des individus). */
export function hash32(x: number): number {
  x = Math.imul(x ^ (x >>> 16), 0x7feb352d);
  x = Math.imul(x ^ (x >>> 15), 0x846ca68b);
  return (x ^ (x >>> 16)) >>> 0;
}

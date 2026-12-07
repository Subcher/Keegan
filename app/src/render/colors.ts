// Palettes : biomes, espèces, gradients.

import { Color } from "three";

/** Codes de biome du cœur (biome.rs) : couleur et nom. */
export const BIOMES: { name: string; color: number }[] = [
  { name: "Océan", color: 0x2f6f9f },
  { name: "Glace", color: 0xe8f0f4 },
  { name: "Toundra", color: 0x9fa58a },
  { name: "Forêt boréale", color: 0x3f6b4a },
  { name: "Prairie", color: 0x8fb35a },
  { name: "Forêt tempérée", color: 0x4f8a3c },
  { name: "Désert", color: 0xd9c38a },
  { name: "Savane", color: 0xc2b45e },
  { name: "Forêt tropicale", color: 0x2e7a35 },
  { name: "Montagne", color: 0x8a8379 },
];

export const OCEAN_DEEP = new Color(0x1d4a72);
export const OCEAN_SHALLOW = new Color(0x4a8fbf);

export function biomeColor(code: number, out: Color): Color {
  return out.setHex((BIOMES[code] ?? BIOMES[0]).color);
}

/** Couleur stable d'une espèce (angle d'or sur la teinte). */
export function speciesColor(id: number, out: Color): Color {
  const h = (id * 0.618033988749895 + 0.11) % 1;
  const s = 0.62 + 0.25 * (((id * 7) % 5) / 4);
  const l = 0.48 + 0.1 * (((id * 3) % 4) / 3);
  return out.setHSL(h, s, l);
}

export function speciesCss(id: number): string {
  const c = speciesColor(id, new Color());
  return `#${c.getHexString()}`;
}

const tmp = new Color();
const stops = (out: Color, t: number, cols: number[]) => {
  const x = Math.min(1, Math.max(0, t)) * (cols.length - 1);
  const i = Math.min(cols.length - 2, Math.floor(x));
  out.setHex(cols[i]);
  return out.lerp(tmp.setHex(cols[i + 1]), x - i);
};

/** Biomasse : sol nu → vert profond. */
export function biomassColor(t: number, out: Color): Color {
  return stops(out, t, [0x8a6b4a, 0xb8a65a, 0x7fae4e, 0x2f7a32, 0x1a5224]);
}

/** Température : −30 °C → +40 °C. */
export function temperatureColor(celsius: number, out: Color): Color {
  return stops(out, (celsius + 30) / 70, [0x2b3d9e, 0x4f8fd6, 0xd8e8e0, 0xf0c050, 0xd2452a, 0x7a1420]);
}

/** Densité (heatmaps d'analyse) : transparent → jaune → rouge. */
export function heatColor(t: number, out: Color): Color {
  return stops(out, t, [0x1b1f3a, 0x4b2a7a, 0xb53a6a, 0xf08a3a, 0xf8e070]);
}

/** Couleur « naturelle » d'un individu selon son régime (herbivore → carnivore). */
export function dietColor(diet: number, out: Color): Color {
  return stops(out, diet, [0xd8b98a, 0xb98a5a, 0x8a5a3a, 0x5a3a3a, 0x3a2a30]);
}

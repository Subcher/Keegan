// Palette des graphiques (thème sombre) : 8 teintes catégorielles dans un ordre
// fixe validé pour les daltonismes (paires adjacentes), rampe séquentielle bleue,
// seconde rampe orange pour un second contexte séquentiel.

export const SERIES = ["#338ced", "#e76624", "#00a888", "#d28e05", "#e24d8b", "#0aac23", "#9887ef", "#eb6263"];
export const OTHER = "#6b6b6b";

export const TEXT = "#efefef";
export const TEXT_2 = "#9c9c9c";
export const GRID = "#2c2f36";
export const SURFACE = "#191919";

/** Rampe bleue (100 → 700), de l'aigu (clair) au grave (sombre). */
export const BLUE_RAMP = ["#cce3fd", "#9dc8f7", "#6aabf1", "#338ced", "#2370cd", "#1757ac", "#0e3d7e"];
export const ORANGE_RAMP = ["#fde0cf", "#f9b994", "#f2925c", "#e76624", "#c4521a", "#9a3f12", "#6e2c0c"];

function hexToRgb(h: string): [number, number, number] {
  const n = parseInt(h.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/**
 * Couleur séquentielle sur fond sombre : 0 se fond dans la surface, 1 est l'étape la
 * plus claire de la rampe (sur fond sombre, « plus » = plus lumineux).
 */
export function sequential(t: number, ramp = BLUE_RAMP): [number, number, number] {
  const stops = [SURFACE, ...ramp.slice().reverse()].map(hexToRgb);
  const x = Math.min(1, Math.max(0, t)) * (stops.length - 1);
  const i = Math.min(stops.length - 2, Math.floor(x));
  const f = x - i;
  const a = stops[i];
  const b = stops[i + 1];
  return [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f];
}

export function sequentialCss(t: number, ramp = BLUE_RAMP): string {
  const [r, g, b] = sequential(t, ramp);
  return `rgb(${r | 0},${g | 0},${b | 0})`;
}

/** Classes de régime (ordre fixe : herbivores, omnivores, carnivores). */
export const DIET_COLORS = [SERIES[0], SERIES[1], SERIES[2]];
export const DIET_LABELS = ["Herbivores", "Omnivores", "Carnivores"];

/**
 * Couleur d'espèce dans les graphiques : les 8 espèces retenues (par pic
 * d'effectif) reçoivent les teintes dans l'ordre de leur identifiant, les autres
 * sont regroupées en « autres ». La couleur suit l'espèce, pas son rang du moment.
 */
export function speciesSlots(ids: number[]): Map<number, string> {
  const sorted = ids.slice(0, 8).sort((a, b) => a - b);
  return new Map(sorted.map((id, k) => [id, SERIES[k]]));
}

export function fmt(n: number, digits = 0): string {
  if (!isFinite(n)) return "–";
  const a = Math.abs(n);
  if (a >= 1e6) return (n / 1e6).toFixed(1) + " M";
  if (a >= 1e4) return (n / 1e3).toFixed(1) + " k";
  return n.toLocaleString("fr-FR", { maximumFractionDigits: digits, minimumFractionDigits: digits });
}

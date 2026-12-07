// Miroir de `keegan_view::analysis::HistoryView`.

import type { SimParams } from "../backend/types";

export interface SampleColumns {
  tick: number[];
  population: number[];
  herbivores: number[];
  omnivores: number[];
  carnivores: number[];
  biomass: number[];
  biomass_capacity: number[];
  mean_temperature: number[];
  season: number[];
  global_offset: number[];
  births: number[];
  deaths_starvation: number[];
  deaths_old_age: number[];
  deaths_predation: number[];
  deaths_catastrophe: number[];
  attacks: number[];
  species_alive: number[];
}

export interface SpeciesView {
  id: number;
  parent: number | null;
  born: number;
  extinct: number | null;
  peak: number;
  centroid: number[];
}

export interface EventView {
  tick: number;
  kind: "founded" | "split" | "extinct";
  species: number;
  parent: number | null;
}

export interface HistoryView {
  seed: number;
  params: SimParams;
  interval: number;
  map_every: number;
  bins: number;
  traits: string[];
  samples: SampleColumns;
  species_counts: [number, number][][];
  species_genes: number[][][];
  histograms: number[][][];
  species: SpeciesView[];
  events: EventView[];
  maps: number[];
}

/** Série d'effectif d'une espèce, alignée sur les échantillons. */
export function speciesSeries(h: HistoryView, id: number): number[] {
  return h.species_counts.map((row) => {
    for (const [s, c] of row) if (s === id) return c;
    return 0;
  });
}

/** Les espèces au plus grand pic d'effectif (au plus `n`). */
export function topSpecies(h: HistoryView, n = 8): number[] {
  return h.species
    .slice()
    .sort((a, b) => b.peak - a.peak || a.id - b.id)
    .slice(0, n)
    .map((s) => s.id);
}

export function nearestIndex(xs: number[], v: number): number {
  let best = 0;
  for (let i = 1; i < xs.length; i++) if (Math.abs(xs[i] - v) < Math.abs(xs[best] - v)) best = i;
  return best;
}

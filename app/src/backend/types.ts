// Types miroirs des structures JSON du cœur (keegan-view).

export type ClimateMode = "fixed" | "seasonal" | "drift";

export type Section = Record<string, number | boolean | string>;

export interface SimParams {
  world: Section & { width: number; height: number; wrap_x: boolean };
  climate: Section & { mode: ClimateMode; global_offset: number };
  plants: Section & { max_biomass: number };
  creatures: Section & {
    initial_count: number;
    max_population: number;
    initial_carnivore_fraction: number;
  };
  behavior: Section;
  species: Section;
}

export interface Status {
  generation: number;
  has_world: boolean;
  seed: number;
  tick: number;
  playing: boolean;
  speed: number;
  measured_tps: number;
  population: number;
  recording: string | null;
  params: SimParams | null;
  error: string | null;
}

export interface Preset {
  key: string;
  name: string;
  description: string;
  seed: number;
  params: SimParams;
}

/** Documentation des paramètres : section → champ → texte. */
export type ParamDocs = Record<string, Record<string, string>>;

export const TRAITS = [
  "size",
  "speed",
  "vision",
  "diet",
  "temperature_pref",
  "reproduction",
  "aggression",
  "camouflage",
] as const;

export const TRAIT_LABELS: Record<string, string> = {
  size: "Taille",
  speed: "Vitesse",
  vision: "Vision",
  diet: "Régime",
  temperature_pref: "T° préférée",
  reproduction: "Reproduction",
  aggression: "Agressivité",
  camouflage: "Camouflage",
};

export const GENE_COUNT = 8;

// Décodage des messages binaires du cœur (voir crates/keegan-view/src/snapshot.rs).

import { GENE_COUNT } from "./types";

export interface PlanetData {
  generation: number;
  width: number;
  height: number;
  wrap: boolean;
  maxBiomass: number;
  terrain: Uint8Array; // 0 océan, 1 plaine, 2 montagne
  biome: Uint8Array;
  altitude: Float32Array; // [-1, 1]
}

export interface SpeciesStat {
  id: number;
  parent: number | null;
  count: number;
  genes: Float32Array; // [0, 1]
}

export interface Counters {
  births: number;
  deathsStarvation: number;
  deathsOldAge: number;
  deathsPredation: number;
  deathsCatastrophe: number;
  attacks: number;
}

export interface FrameData {
  seq: number;
  generation: number;
  tick: number;
  population: number;
  herbivores: number;
  omnivores: number;
  carnivores: number;
  speciesAlive: number;
  biomass: number;
  biomassCapacity: number;
  meanTemperature: number;
  season: number;
  globalOffset: number;
  counters: Counters;
  /** Biomasse par hexagone, fraction de max_biomass × 255. */
  biomass8: Uint8Array;
  /** Température par hexagone, °C. */
  temperature: Int8Array;
  species: SpeciesStat[];
  /** Créatures : hex, espèce, id (32 bits bas). */
  hex: Uint32Array;
  speciesOf: Uint32Array;
  id: Uint32Array;
  /** Gènes : GENE_COUNT octets par créature (× 1/255). */
  genes: Uint8Array;
  /** Énergie : fraction de la réserve × 255. */
  energy: Uint8Array;
}

function magic(v: DataView, off: number, m: string) {
  for (let i = 0; i < 4; i++) {
    if (v.getUint8(off + i) !== m.charCodeAt(i)) throw new Error(`message ${m} attendu`);
  }
}

export function decodePlanet(buf: ArrayBuffer): PlanetData | null {
  if (buf.byteLength === 0) return null;
  const v = new DataView(buf);
  magic(v, 0, "KGP1");
  const generation = v.getUint32(4, true);
  const width = v.getUint32(8, true);
  const height = v.getUint32(12, true);
  const wrap = v.getUint8(16) !== 0;
  const maxBiomass = v.getFloat32(17, true);
  const n = width * height;
  const terrain = new Uint8Array(n);
  const biome = new Uint8Array(n);
  const altitude = new Float32Array(n);
  let o = 21;
  for (let i = 0; i < n; i++) {
    terrain[i] = v.getUint8(o);
    biome[i] = v.getUint8(o + 1);
    altitude[i] = v.getInt16(o + 2, true) / 32767;
    o += 4;
  }
  return { generation, width, height, wrap, maxBiomass, terrain, biome, altitude };
}

const u64 = (v: DataView, o: number) => Number(v.getBigUint64(o, true));

/** Décode la réponse de `frame` : `seq u64` suivi d'un message KGF1 (vide si rien de neuf). */
export function decodeFrame(buf: ArrayBuffer): FrameData | null {
  if (buf.byteLength === 0) return null;
  const v = new DataView(buf);
  const seq = u64(v, 0);
  let o = 8;
  magic(v, o, "KGF1");
  o += 4;
  const generation = v.getUint32(o, true);
  const tick = u64(v, o + 4);
  o += 12;
  const population = v.getUint32(o, true);
  const herbivores = v.getUint32(o + 4, true);
  const omnivores = v.getUint32(o + 8, true);
  const carnivores = v.getUint32(o + 12, true);
  const speciesAlive = v.getUint32(o + 16, true);
  o += 20;
  const f = () => {
    const x = v.getFloat32(o, true);
    o += 4;
    return x;
  };
  const biomass = f();
  const biomassCapacity = f();
  const meanTemperature = f();
  const season = f();
  const globalOffset = f();
  const c: number[] = [];
  for (let i = 0; i < 6; i++) {
    c.push(u64(v, o));
    o += 8;
  }
  const counters: Counters = {
    births: c[0],
    deathsStarvation: c[1],
    deathsOldAge: c[2],
    deathsPredation: c[3],
    deathsCatastrophe: c[4],
    attacks: c[5],
  };
  const nHex = v.getUint32(o, true);
  o += 4;
  const biomass8 = new Uint8Array(buf, o, nHex);
  o += nHex;
  const temperature = new Int8Array(buf, o, nHex);
  o += nHex;
  const nSpecies = v.getUint32(o, true);
  o += 4;
  const species: SpeciesStat[] = [];
  for (let i = 0; i < nSpecies; i++) {
    const id = v.getUint32(o, true);
    const parent = v.getUint32(o + 4, true);
    const count = v.getUint32(o + 8, true);
    o += 12;
    const genes = new Float32Array(GENE_COUNT);
    for (let k = 0; k < GENE_COUNT; k++) genes[k] = v.getUint8(o + k) / 255;
    o += GENE_COUNT;
    species.push({ id, parent: parent === 0xffffffff ? null : parent, count, genes });
  }
  const n = v.getUint32(o, true);
  o += 4;
  const hex = new Uint32Array(n);
  const speciesOf = new Uint32Array(n);
  const id = new Uint32Array(n);
  const genes = new Uint8Array(n * GENE_COUNT);
  const energy = new Uint8Array(n);
  for (let i = 0; i < n; i++) {
    hex[i] = v.getUint32(o, true);
    speciesOf[i] = v.getUint32(o + 4, true);
    id[i] = v.getUint32(o + 8, true);
    o += 12;
    genes.set(new Uint8Array(buf, o, GENE_COUNT), i * GENE_COUNT);
    o += GENE_COUNT;
    energy[i] = v.getUint8(o);
    o += 1;
  }
  return {
    seq,
    generation,
    tick,
    population,
    herbivores,
    omnivores,
    carnivores,
    speciesAlive,
    biomass,
    biomassCapacity,
    meanTemperature,
    season,
    globalOffset,
    counters,
    biomass8,
    temperature,
    species,
    hex,
    speciesOf,
    id,
    genes,
    energy,
  };
}

export interface MapData {
  tick: number;
  density: Uint16Array;
  biomass: Uint16Array; // fraction × 65535
}

export function decodeMap(buf: ArrayBuffer): MapData {
  const v = new DataView(buf);
  magic(v, 0, "KGM1");
  const tick = u64(v, 4);
  const n = v.getUint32(12, true);
  const density = new Uint16Array(n);
  const biomass = new Uint16Array(n);
  let o = 16;
  for (let i = 0; i < n; i++, o += 2) density[i] = v.getUint16(o, true);
  for (let i = 0; i < n; i++, o += 2) biomass[i] = v.getUint16(o, true);
  return { tick, density, biomass };
}

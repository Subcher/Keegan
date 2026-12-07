// Modèles low poly des individus, générés à partir du génome.
//
// Un individu est assemblé de pièces (corps, tête, museau, pattes, yeux, crocs,
// cornes). Chaque pièce est un InstancedMesh partagé par tous les individus ; la
// forme de chaque individu vient de la transformation de ses instances :
//
// * taille      → échelle générale ;
// * vitesse     → longueur des pattes, corps plus effilé ;
// * vision      → taille des yeux ;
// * régime      → museau court et plat (herbivore) ou mâchoire longue et crocs
//                 (carnivore) ;
// * agressivité → cornes ;
// * camouflage  → couleur rapprochée de celle du sol où se trouve l'individu.
//
// Repère local : l'individu regarde vers +x, y vers le haut, pieds en y = 0.

import {
  BufferGeometry,
  ConeGeometry,
  BoxGeometry,
  Color,
  DynamicDrawUsage,
  IcosahedronGeometry,
  InstancedBufferAttribute,
  InstancedMesh,
  Material,
  MeshLambertMaterial,
  OctahedronGeometry,
  Object3D,
} from "three";

export const Gene = {
  Size: 0,
  Speed: 1,
  Vision: 2,
  Diet: 3,
  TemperaturePref: 4,
  Reproduction: 5,
  Aggression: 6,
  Camouflage: 7,
} as const;

/** Forme d'un individu dérivée de ses gènes (valeurs dans [0, 1]). */
export interface Morph {
  scale: number;
  leg: number;
  bodyLen: number;
  bodyHeight: number;
  eye: number;
  diet: number;
  fang: number;
  horn: number;
}

export function morphOf(g: ArrayLike<number>, o: number, out: Morph): Morph {
  const size = g[o + Gene.Size] / 255;
  const speed = g[o + Gene.Speed] / 255;
  const vision = g[o + Gene.Vision] / 255;
  const diet = g[o + Gene.Diet] / 255;
  const aggr = g[o + Gene.Aggression] / 255;
  out.scale = 0.15 + 0.2 * size;
  out.leg = 0.22 + 0.55 * speed;
  out.bodyLen = 0.62 + 0.2 * speed;
  out.bodyHeight = 0.5 - 0.12 * speed + 0.06 * size;
  out.eye = 0.05 + 0.1 * vision;
  out.diet = diet;
  out.fang = Math.max(0, (diet - 0.45) / 0.55);
  out.horn = Math.max(0, (aggr - 0.35) / 0.65);
  return out;
}

interface Part {
  mesh: InstancedMesh;
  /** Instances par individu. */
  per: number;
  tinted: boolean;
}

function prep(g: BufferGeometry): BufferGeometry {
  g.computeVertexNormals();
  return g;
}

export class CreatureMeshes {
  readonly group = new Object3D();
  private parts: Record<string, Part> = {};
  private capacity = 0;
  private counts: Record<string, number> = {};

  constructor() {
    const skin = new MeshLambertMaterial({ flatShading: true });
    const legs = new MeshLambertMaterial({ flatShading: true, color: 0xa0a0a0 });
    const dark = new MeshLambertMaterial({ flatShading: true, color: 0x111111 });
    const ivory = new MeshLambertMaterial({ flatShading: true, color: 0xf2ead8 });
    const body = prep(new IcosahedronGeometry(1, 0));
    const head = prep(new IcosahedronGeometry(1, 0));
    const snout = prep(new BoxGeometry(1, 1, 1).translate(0.5, 0, 0));
    const leg = prep(new BoxGeometry(1, 1, 1).translate(0, -0.5, 0));
    const eye = prep(new OctahedronGeometry(1, 0));
    const fang = prep(new ConeGeometry(1, 1, 4).rotateX(Math.PI).translate(0, -0.5, 0));
    const horn = prep(new ConeGeometry(1, 1, 5).rotateZ(-0.5).translate(0.15, 0.45, 0));
    this.add("body", body, skin, 1, true);
    this.add("head", head, skin, 1, true);
    this.add("snout", snout, skin, 1, true);
    this.add("leg", leg, legs, 4, true);
    this.add("eye", eye, dark, 2, false);
    this.add("fang", fang, ivory, 2, false);
    this.add("horn", horn, ivory, 2, false);
    this.ensure(1024);
  }

  private add(name: string, g: BufferGeometry, m: Material, per: number, tinted: boolean) {
    const mesh = new InstancedMesh(g, m, 1);
    mesh.frustumCulled = false;
    this.parts[name] = { mesh, per, tinted };
  }

  /** Corps : InstancedMesh dont l'instance i est l'individu i (sélection). */
  get bodyMesh(): InstancedMesh {
    return this.parts.body.mesh;
  }

  ensure(n: number) {
    if (n <= this.capacity) return;
    let cap = Math.max(1024, this.capacity);
    while (cap < n) cap *= 2;
    for (const p of Object.values(this.parts)) {
      const old = p.mesh;
      const mesh = new InstancedMesh(old.geometry, old.material, cap * p.per);
      mesh.instanceMatrix.setUsage(DynamicDrawUsage);
      if (p.tinted) {
        mesh.instanceColor = new InstancedBufferAttribute(new Float32Array(cap * p.per * 3), 3);
        mesh.instanceColor.setUsage(DynamicDrawUsage);
      }
      mesh.frustumCulled = false;
      mesh.count = 0;
      this.group.remove(old);
      old.dispose();
      this.group.add(mesh);
      p.mesh = mesh;
    }
    this.capacity = cap;
  }

  begin() {
    for (const k of Object.keys(this.parts)) this.counts[k] = 0;
  }

  /**
   * Écrit une instance de pièce : transformation T(P) Ry(θ) S(s) T(o) S(q),
   * composée directement dans le tampon (pas d'objets intermédiaires).
   */
  private put(
    name: string,
    px: number,
    py: number,
    pz: number,
    c: number,
    sn: number,
    s: number,
    ox: number,
    oy: number,
    oz: number,
    qx: number,
    qy: number,
    qz: number,
    color: Color | null,
  ) {
    const p = this.parts[name];
    const i = this.counts[name]++;
    const e = p.mesh.instanceMatrix.array as Float32Array;
    const k = i * 16;
    const sx = s * qx;
    const sy = s * qy;
    const sz = s * qz;
    e[k] = c * sx;
    e[k + 1] = 0;
    e[k + 2] = -sn * sx;
    e[k + 3] = 0;
    e[k + 4] = 0;
    e[k + 5] = sy;
    e[k + 6] = 0;
    e[k + 7] = 0;
    e[k + 8] = sn * sz;
    e[k + 9] = 0;
    e[k + 10] = c * sz;
    e[k + 11] = 0;
    e[k + 12] = px + s * (c * ox + sn * oz);
    e[k + 13] = py + s * oy;
    e[k + 14] = pz + s * (-sn * ox + c * oz);
    e[k + 15] = 1;
    if (color && p.mesh.instanceColor) {
      const a = p.mesh.instanceColor.array as Float32Array;
      a[i * 3] = color.r;
      a[i * 3 + 1] = color.g;
      a[i * 3 + 2] = color.b;
    }
  }

  /** Ajoute un individu. Le corps doit être ajouté dans l'ordre des individus. */
  addCreature(x: number, y: number, z: number, heading: number, m: Morph, color: Color) {
    const c = Math.cos(heading);
    const sn = Math.sin(heading);
    const s = m.scale;
    const L = m.leg;
    const bh = m.bodyHeight;
    const bodyY = L + bh * 0.8;
    this.put("body", x, y, z, c, sn, s, 0, bodyY, 0, m.bodyLen, bh, 0.42, color);
    const hx = m.bodyLen * 0.9;
    const hy = bodyY + bh * 0.55;
    this.put("head", x, y, z, c, sn, s, hx, hy, 0, 0.3, 0.27, 0.27, color);
    // Museau : court et haut (herbivore) → long et fin (carnivore).
    const snLen = 0.16 + 0.24 * m.diet;
    const snH = 0.18 - 0.06 * m.diet;
    this.put("snout", x, y, z, c, sn, s, hx + 0.2, hy - 0.06, 0, snLen, snH, 0.2 - 0.04 * m.diet, color);
    const lx = m.bodyLen * 0.55;
    const lz = 0.24;
    const legW = 0.1 + 0.05 * (1 - m.diet * 0.3);
    for (const [ax, az] of [
      [lx, lz],
      [lx, -lz],
      [-lx, lz],
      [-lx, -lz],
    ]) {
      this.put("leg", x, y, z, c, sn, s, ax, bodyY, az, legW, bodyY, legW, color);
    }
    for (const ez of [0.13, -0.13]) {
      this.put("eye", x, y, z, c, sn, s, hx + 0.2, hy + 0.1, ez, m.eye, m.eye, m.eye, null);
    }
    if (m.fang > 0.02) {
      const f = 0.05 + 0.1 * m.fang;
      for (const fz of [0.07, -0.07]) {
        this.put("fang", x, y, z, c, sn, s, hx + 0.2 + snLen * 0.85, hy - 0.06 - snH * 0.4, fz, f * 0.35, f, f * 0.35, null);
      }
    }
    if (m.horn > 0.02) {
      const h = 0.1 + 0.3 * m.horn;
      for (const hz of [0.14, -0.14]) {
        this.put("horn", x, y, z, c, sn, s, hx - 0.05, hy + 0.18, hz, h * 0.25, h, h * 0.25, null);
      }
    }
  }

  end() {
    for (const [name, p] of Object.entries(this.parts)) {
      p.mesh.count = this.counts[name];
      p.mesh.instanceMatrix.needsUpdate = true;
      if (p.mesh.instanceColor) p.mesh.instanceColor.needsUpdate = true;
    }
  }

  dispose() {
    for (const p of Object.values(this.parts)) {
      p.mesh.geometry.dispose();
      (p.mesh.material as Material).dispose();
      p.mesh.dispose();
    }
  }
}

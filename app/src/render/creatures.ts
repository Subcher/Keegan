// Modèles low poly des individus, générés à partir du génome.
//
// Un individu est assemblé de pièces (corps, tête, museau, pattes, yeux, crocs,
// cornes, oreilles, queue, ventre). Chaque pièce est un InstancedMesh partagé par tous les individus ; la
// forme de chaque individu vient de la transformation de ses instances :
//
// * taille      → échelle générale ;
// * vitesse     → longueur des pattes, corps plus effilé ;
// * vision      → taille des yeux ;
// * régime      → museau court et plat (herbivore) ou mâchoire longue et crocs
//                 (carnivore) ;
// * température préférée → adaptation au climat : un animal des pays froids est
//                 trapu et arrondi, avec de petites oreilles et une queue courte
//                 (règles de Bergmann et d'Allen) ; un animal des pays chauds est
//                 élancé, avec de grandes oreilles et une longue queue ;
// * investissement reproductif → ventre (poche) plus ou moins gros, plus clair :
//                 peu de petits bien dotés, ou beaucoup de petits ;
// * agressivité → cornes ;
// * camouflage  → couleur rapprochée de celle du sol où se trouve l'individu.
//
// Animations (sans effet sur la simulation) : trot avec rebond, pattes qui se
// lèvent par paires diagonales, respiration, tête qui regarde autour ou broute
// (herbivores), queue qui remue, oreilles qui frémissent, clignement des yeux.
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
  /** Largeur du corps (trapu par temps froid). */
  bodyWidth: number;
  /** Hauteur des oreilles. */
  ear: number;
  /** Longueur de la queue. */
  tail: number;
  /** Taille du ventre. */
  belly: number;
}

export function morphOf(g: ArrayLike<number>, o: number, out: Morph): Morph {
  const size = g[o + Gene.Size] / 255;
  const speed = g[o + Gene.Speed] / 255;
  const vision = g[o + Gene.Vision] / 255;
  const diet = g[o + Gene.Diet] / 255;
  const aggr = g[o + Gene.Aggression] / 255;
  const warm = g[o + Gene.TemperaturePref] / 255;
  const repro = g[o + Gene.Reproduction] / 255;
  const cold = 1 - warm;
  out.scale = 0.15 + 0.2 * size;
  out.leg = (0.22 + 0.55 * speed) * (1 - 0.18 * cold);
  out.bodyLen = 0.62 + 0.2 * speed - 0.06 * cold;
  out.bodyHeight = 0.5 - 0.12 * speed + 0.06 * size + 0.08 * cold;
  out.bodyWidth = 0.36 + 0.16 * cold + 0.04 * (1 - diet);
  out.ear = 0.06 + 0.3 * warm;
  out.tail = 0.12 + 0.55 * warm;
  out.belly = 0.08 + 0.3 * repro;
  out.eye = 0.05 + 0.1 * vision;
  out.diet = diet;
  out.fang = Math.max(0, (diet - 0.45) / 0.55);
  out.horn = Math.max(0, (aggr - 0.35) / 0.65);
  return out;
}

/** Pose du moment d'un individu. */
export interface Anim {
  /** Phase du cycle de marche (radians), avance avec la distance parcourue. */
  phase: number;
  /** Allure, 0 (immobile) à 1 (en marche). */
  move: number;
  /** Temps, en secondes. */
  time: number;
  /** Décalage propre à l'individu, pour qu'ils ne bougent pas en cadence. */
  seed: number;
}

function smooth(v: number): number {
  const x = Math.min(1, Math.max(0, v));
  return x * x * (3 - 2 * x);
}

interface Part {
  mesh: InstancedMesh;
  /** Instances par individu. */
  per: number;
  tinted: boolean;
  /** Instances écrites depuis `begin()`. */
  count: number;
  m: Float32Array;
  c: Float32Array | null;
}

const LEG_SIGNS = [1, 1, 1, -1, -1, 1, -1, -1];
const WHITE = new Color(1, 1, 1);

function prep(g: BufferGeometry): BufferGeometry {
  g.computeVertexNormals();
  return g;
}

export class CreatureMeshes {
  readonly group = new Object3D();
  private parts: Record<string, Part> = {};
  private all: Part[] = [];
  private capacity = 0;
  private body!: Part;
  private head!: Part;
  private snout!: Part;
  private leg!: Part;
  private eye!: Part;
  private fang!: Part;
  private horn!: Part;
  private ear!: Part;
  private tail!: Part;
  private belly!: Part;
  private light = new Color();
  private yawC = 1;
  private yawS = 0;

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
    // Oreille : pyramide aplatie, base à l'origine, inclinée vers l'arrière.
    const ear = prep(new ConeGeometry(1, 1, 4).translate(0, 0.5, 0).rotateZ(0.35));
    // Queue : cône couché vers −x, base à l'origine, relevé de 20°.
    const tail = prep(new ConeGeometry(1, 1, 4).rotateZ(Math.PI / 2).translate(-0.5, 0, 0).rotateZ(-0.35));
    const belly = prep(new IcosahedronGeometry(1, 0));
    this.add("body", body, skin, 1, true);
    this.add("head", head, skin, 1, true);
    this.add("snout", snout, skin, 1, true);
    this.add("leg", leg, legs, 4, true);
    this.add("eye", eye, dark, 2, false);
    this.add("fang", fang, ivory, 2, false);
    this.add("horn", horn, ivory, 2, false);
    this.add("ear", ear, skin, 2, true);
    this.add("tail", tail, skin, 1, true);
    this.add("belly", belly, skin, 1, true);
    const p = this.parts;
    [this.body, this.head, this.snout, this.leg, this.eye, this.fang, this.horn] = [p.body, p.head, p.snout, p.leg, p.eye, p.fang, p.horn];
    [this.ear, this.tail, this.belly] = [p.ear, p.tail, p.belly];
    this.all = Object.values(p);
    this.ensure(1024);
  }

  private add(name: string, g: BufferGeometry, m: Material, per: number, tinted: boolean) {
    const mesh = new InstancedMesh(g, m, 1);
    mesh.frustumCulled = false;
    this.parts[name] = { mesh, per, tinted, count: 0, m: new Float32Array(0), c: null };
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
      p.m = mesh.instanceMatrix.array as Float32Array;
      p.c = mesh.instanceColor ? (mesh.instanceColor.array as Float32Array) : null;
    }
    this.capacity = cap;
  }

  begin() {
    for (const p of this.all) p.count = 0;
  }

  /**
   * Écrit une instance de pièce : transformation T(P) Ry(θ) S(s) T(o) Ry(φ) S(q)
   * (φ : `yawC`, `yawS`, nul par défaut),
   * composée directement dans le tampon (pas d'objets intermédiaires).
   */
  private put(
    p: Part,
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
    const i = p.count++;
    const e = p.m;
    const k = i * 16;
    const sx = s * qx;
    const sy = s * qy;
    const sz = s * qz;
    // Rotation propre de la pièce (`yawC`, `yawS`), ajoutée au cap.
    const lc = c * this.yawC - sn * this.yawS;
    const ls = sn * this.yawC + c * this.yawS;
    e[k] = lc * sx;
    e[k + 1] = 0;
    e[k + 2] = -ls * sx;
    e[k + 3] = 0;
    e[k + 4] = 0;
    e[k + 5] = sy;
    e[k + 6] = 0;
    e[k + 7] = 0;
    e[k + 8] = ls * sz;
    e[k + 9] = 0;
    e[k + 10] = lc * sz;
    e[k + 11] = 0;
    e[k + 12] = px + s * (c * ox + sn * oz);
    e[k + 13] = py + s * oy;
    e[k + 14] = pz + s * (-sn * ox + c * oz);
    e[k + 15] = 1;
    const a = p.c;
    if (color && a) {
      a[i * 3] = color.r;
      a[i * 3 + 1] = color.g;
      a[i * 3 + 2] = color.b;
    }
  }

  /**
   * Ajoute un individu. Le corps doit être ajouté dans l'ordre des individus.
   * `anim` donne la pose du moment (marche, respiration, broutage…).
   */
  addCreature(x: number, y: number, z: number, c: number, sn: number, m: Morph, color: Color, anim: Anim) {
    const s = m.scale;
    const bh = m.bodyHeight;
    const mv = anim.move;
    const ph = anim.phase;
    const t = anim.time;
    const sd = anim.seed;
    // Rebond de la marche (deux appuis par cycle) et respiration au repos.
    const bob = 0.06 * mv * Math.abs(Math.sin(ph));
    const breath = 1 + 0.035 * (1 - mv) * Math.sin(t * 2.4 + sd);
    const bodyY = m.leg + bh * 0.8 + bob;
    const bw = m.bodyWidth;
    this.put(this.body, x, y, z, c, sn, s, 0, bodyY, 0, m.bodyLen, bh * breath, bw * breath, color);
    // Ventre : sous le corps, plus clair.
    const light = this.light.copy(color).lerp(WHITE, 0.35);
    const b = m.belly;
    this.put(this.belly, x, y, z, c, sn, s, -0.05, bodyY - bh * 0.55, 0, b * 1.6, b, bw * 0.75, light);
    // Queue : remue, plus vite en marche.
    const wag = Math.sin(t * (2.5 + 6 * mv) + sd * 3) * (0.25 + 0.2 * mv);
    this.yawC = Math.cos(wag);
    this.yawS = Math.sin(wag);
    const tw = 0.05 + 0.03 * (1 - m.tail);
    this.put(this.tail, x, y, z, c, sn, s, -m.bodyLen * 0.88, bodyY + bh * 0.2, 0, m.tail, tw, tw, color);
    this.yawC = 1;
    this.yawS = 0;
    // Tête : à l'arrêt, un herbivore baisse la tête pour brouter de temps en temps ;
    // sinon elle regarde un peu à droite et à gauche.
    const grazeWave = Math.sin(t * 0.45 + sd * 5);
    const graze = (1 - mv) * (1 - m.diet) * smooth((grazeWave - 0.3) / 0.4);
    const nod = 0.03 * mv * Math.sin(ph * 2);
    const hx = m.bodyLen * 0.9 + 0.12 * graze;
    const hy = bodyY + bh * 0.55 - (bodyY + bh * 0.2) * 0.55 * graze + nod;
    const look = (1 - graze) * (1 - mv) * 0.35 * Math.sin(t * 0.7 + sd * 11);
    this.yawC = Math.cos(look);
    this.yawS = Math.sin(look);
    this.put(this.head, x, y, z, c, sn, s, hx, hy, 0, 0.3, 0.27, 0.27, color);
    // Pièces de la tête : décalées avec elle (rotation autour de son centre).
    const hc = this.yawC;
    const hs = this.yawS;
    const at = (dx: number, dz: number, out: number[]) => {
      out[0] = hx + hc * dx + hs * dz;
      out[1] = -hs * dx + hc * dz;
    };
    const q = this.tmp;
    // Museau : court et haut (herbivore) → long et fin (carnivore).
    const snLen = 0.16 + 0.24 * m.diet;
    const snH = 0.18 - 0.06 * m.diet;
    at(0.2, 0, q);
    this.put(this.snout, x, y, z, c, sn, s, q[0], hy - 0.06, q[1], snLen, snH, 0.2 - 0.04 * m.diet, color);
    // Oreilles : en arrière des cornes ; un frémissement de temps en temps.
    const flick = Math.pow(Math.max(0, Math.sin(t * 1.3 + sd * 7)), 24);
    const ew = 0.05 + 0.25 * m.ear;
    const eh = m.ear * (1 - 0.35 * flick);
    at(-0.12, 0.16, q);
    this.put(this.ear, x, y, z, c, sn, s, q[0], hy + 0.16, q[1], ew, eh, ew * 0.35, color);
    at(-0.12, -0.16, q);
    this.put(this.ear, x, y, z, c, sn, s, q[0], hy + 0.16, q[1], ew, m.ear, ew * 0.35, color);
    // Yeux : clignement.
    const blink = Math.sin(t * 0.9 + sd * 13) > 0.985 ? 0.15 : 1;
    at(0.2, 0.13, q);
    this.put(this.eye, x, y, z, c, sn, s, q[0], hy + 0.1, q[1], m.eye, m.eye * blink, m.eye, null);
    at(0.2, -0.13, q);
    this.put(this.eye, x, y, z, c, sn, s, q[0], hy + 0.1, q[1], m.eye, m.eye * blink, m.eye, null);
    if (m.fang > 0.02) {
      const f = 0.05 + 0.1 * m.fang;
      const fx = 0.2 + snLen * 0.85;
      const fy = hy - 0.06 - snH * 0.4;
      at(fx, 0.07, q);
      this.put(this.fang, x, y, z, c, sn, s, q[0], fy, q[1], f * 0.35, f, f * 0.35, null);
      at(fx, -0.07, q);
      this.put(this.fang, x, y, z, c, sn, s, q[0], fy, q[1], f * 0.35, f, f * 0.35, null);
    }
    if (m.horn > 0.02) {
      const h = 0.1 + 0.3 * m.horn;
      at(-0.05, 0.14, q);
      this.put(this.horn, x, y, z, c, sn, s, q[0], hy + 0.18, q[1], h * 0.25, h, h * 0.25, null);
      at(-0.05, -0.14, q);
      this.put(this.horn, x, y, z, c, sn, s, q[0], hy + 0.18, q[1], h * 0.25, h, h * 0.25, null);
    }
    this.yawC = 1;
    this.yawS = 0;
    // Pattes : trot, les pattes opposées en diagonale avancent ensemble. Une
    // patte levée est raccourcie (le pied quitte le sol) et balancée vers l'avant.
    const lx = m.bodyLen * 0.55;
    const legW = 0.1 + 0.05 * (1 - m.diet * 0.3);
    const stride = 0.35 * m.leg * mv;
    for (let k = 0; k < 4; k++) {
      const off = k === 0 || k === 3 ? 0 : Math.PI;
      const swing = Math.sin(ph + off);
      const lift = Math.max(0, Math.cos(ph + off)) * 0.25 * m.leg * mv;
      const len = bodyY - lift;
      this.put(this.leg, x, y, z, c, sn, s, LEG_SIGNS[2 * k] * lx + stride * swing, bodyY, LEG_SIGNS[2 * k + 1] * bw * 0.6, legW, len, legW, color);
    }
  }

  private tmp = [0, 0];

  end() {
    for (const p of this.all) {
      p.mesh.count = p.count;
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

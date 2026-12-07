// Rendu 3D low poly de la planète : tuiles hexagonales en prismes (hauteur =
// altitude), arbres sur les biomes forestiers, individus générés à partir du
// génome. Caméra orthographique isométrique à angle fixe : déplacement et zoom
// seulement, aucune rotation.

import {
  AmbientLight,
  BufferGeometry,
  Color,
  ConeGeometry,
  CylinderGeometry,
  DirectionalLight,
  DynamicDrawUsage,
  Float32BufferAttribute,
  HemisphereLight,
  IcosahedronGeometry,
  InstancedBufferAttribute,
  InstancedMesh,
  Matrix4,
  MeshBasicMaterial,
  MeshLambertMaterial,
  OrthographicCamera,
  Plane,
  Raycaster,
  RingGeometry,
  Mesh,
  Scene,
  Vector2,
  Vector3,
  WebGLRenderer,
} from "three";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";

import type { FrameData, PlanetData } from "../backend/snapshot";
import { GENE_COUNT } from "../backend/types";
import {
  OCEAN_DEEP,
  OCEAN_SHALLOW,
  biomassColor,
  biomeColor,
  dietColor,
  speciesColor,
  temperatureColor,
} from "./colors";
import { CreatureMeshes, Gene, morphOf, type Anim, type Morph } from "./creatures";
import { HEX_RADIUS, ROW_HEIGHT, hash32, hexCenter, tileHeight } from "./hex";

export type ColorMode = "natural" | "species" | "biome" | "biomass" | "temperature";

/** Élévation de la caméra isométrique (arctan(1/√2) ≈ 35,26°) et azimut (45°). */
const ELEVATION = Math.atan(1 / Math.SQRT2);
const AZIMUTH = Math.PI / 4;
const VIEW_DIR = new Vector3(
  Math.cos(ELEVATION) * Math.sin(AZIMUTH),
  Math.sin(ELEVATION),
  Math.cos(ELEVATION) * Math.cos(AZIMUTH),
);

const FOREST: Record<number, "conifer" | "broadleaf" | "tropical" | "savanna"> = {
  3: "conifer",
  5: "broadleaf",
  7: "savanna",
  8: "tropical",
};

interface Track {
  /** Cosinus et sinus du cap (calculés quand le cap change). */
  cos: number;
  sin: number;
  x: number;
  y: number;
  z: number;
  tx: number;
  ty: number;
  tz: number;
  heading: number;
  /** Cap affiché, qui tourne progressivement vers `heading`. */
  shown: number;
  /** Phase du cycle de marche et allure lissée (0 à 1). */
  phase: number;
  move: number;
  /** Décalage d'animation propre à l'individu. */
  seed: number;
  seen: number;
}

export interface PickInfo {
  index: number;
  id: number;
}

export class WorldRenderer {
  private renderer: WebGLRenderer;
  private scene = new Scene();
  private camera: OrthographicCamera;
  private target = new Vector3();
  private viewSize = 40;
  private tiles: InstancedMesh | null = null;
  private trees: { mesh: InstancedMesh; hexes: Uint32Array; base: Float32Array }[] = [];
  private creatures = new CreatureMeshes();
  private marker: Mesh;
  private planet: PlanetData | null = null;
  private frame: FrameData | null = null;
  private heights = new Float32Array(0);
  private centers = new Float32Array(0);
  private tileColors = new Float32Array(0);
  private tracks = new Map<number, Track>();
  private mode: ColorMode = "natural";
  private selectedId: number | null = null;
  private raf = 0;
  private last = performance.now();
  private dragging: { x: number; y: number; moved: boolean } | null = null;
  private resizeObs: ResizeObserver;
  private frameCount = 0;
  private fpsWindow = performance.now();
  /** Images par seconde du rendu (mesurées). */
  fps = 0;
  /** Temps processeur moyen par image (préparation des individus + envoi au GPU), en ms. */
  cpuMs = 0;
  /** Dont préparation des individus (JavaScript seul), en ms. */
  creaturesMs = 0;
  onPick: ((p: PickInfo | null) => void) | null = null;

  constructor(private canvas: HTMLCanvasElement) {
    this.renderer = new WebGLRenderer({ canvas, antialias: true, powerPreference: "high-performance" });
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    this.renderer.setClearColor(0x1a2330);
    this.camera = new OrthographicCamera(-1, 1, 1, -1, -500, 500);
    this.scene.add(new HemisphereLight(0xe6eeff, 0x5a4a38, 1.4));
    this.scene.add(new AmbientLight(0xffffff, 0.25));
    const sun = new DirectionalLight(0xfff4e0, 2.2);
    sun.position.set(-0.6, 1.2, 0.5);
    this.scene.add(sun);
    this.scene.add(this.creatures.group);
    this.marker = new Mesh(
      new RingGeometry(0.32, 0.42, 6).rotateX(-Math.PI / 2).rotateY(Math.PI / 6),
      new MeshBasicMaterial({ color: 0xffe14a, depthTest: false, transparent: true }),
    );
    this.marker.renderOrder = 10;
    this.marker.visible = false;
    this.scene.add(this.marker);

    canvas.addEventListener("pointerdown", this.onDown);
    canvas.addEventListener("pointermove", this.onMove);
    canvas.addEventListener("pointerup", this.onUp);
    canvas.addEventListener("wheel", this.onWheel, { passive: false });
    this.resizeObs = new ResizeObserver(() => this.resize());
    this.resizeObs.observe(canvas);
    this.resize();
    this.raf = requestAnimationFrame(this.loop);
  }

  dispose() {
    cancelAnimationFrame(this.raf);
    this.resizeObs.disconnect();
    this.canvas.removeEventListener("pointerdown", this.onDown);
    this.canvas.removeEventListener("pointermove", this.onMove);
    this.canvas.removeEventListener("pointerup", this.onUp);
    this.canvas.removeEventListener("wheel", this.onWheel);
    this.clearPlanet();
    this.creatures.dispose();
    this.renderer.dispose();
  }

  // ---------------------------------------------------------------- planète

  private clearPlanet() {
    if (this.tiles) {
      this.scene.remove(this.tiles);
      this.tiles.geometry.dispose();
      this.tiles.dispose();
      this.tiles = null;
    }
    for (const t of this.trees) {
      this.scene.remove(t.mesh);
      t.mesh.geometry.dispose();
      t.mesh.dispose();
    }
    this.trees = [];
    this.tracks.clear();
  }

  setPlanet(p: PlanetData) {
    this.clearPlanet();
    this.planet = p;
    this.frame = null;
    const n = p.width * p.height;
    this.heights = new Float32Array(n);
    this.centers = new Float32Array(n * 2);
    this.tileColors = new Float32Array(n * 3);
    const geo = new CylinderGeometry(HEX_RADIUS, HEX_RADIUS, 1, 6, 1).translate(0, 0.5, 0);
    const tiles = new InstancedMesh(geo, new MeshLambertMaterial({ flatShading: true }), n);
    const m = new Matrix4();
    const gap = 0.965;
    for (let i = 0; i < n; i++) {
      const [x, z] = hexCenter(i, p.width);
      const h = tileHeight(p.terrain[i], p.altitude[i]);
      this.heights[i] = h;
      this.centers[i * 2] = x;
      this.centers[i * 2 + 1] = z;
      m.makeScale(gap, h, gap).setPosition(x, 0, z);
      tiles.setMatrixAt(i, m);
    }
    tiles.instanceColor = new InstancedBufferAttribute(new Float32Array(n * 3), 3);
    tiles.instanceColor.setUsage(DynamicDrawUsage);
    tiles.computeBoundingSphere();
    this.tiles = tiles;
    this.scene.add(tiles);
    this.buildTrees();
    this.updateTileColors();
    // Caméra : vue d'ensemble centrée.
    const w = p.width;
    const d = p.height * ROW_HEIGHT;
    this.target.set(w / 2, 0, d / 2);
    this.viewSize = Math.max(w, d) * 0.62;
    this.camera.zoom = 1;
    this.updateCamera();
  }

  private buildTrees() {
    const p = this.planet!;
    const kinds = { conifer: [] as number[], broadleaf: [] as number[], tropical: [] as number[], savanna: [] as number[] };
    for (let i = 0; i < p.terrain.length; i++) {
      const k = FOREST[p.biome[i]];
      if (!k || p.terrain[i] !== 1) continue;
      const count = k === "savanna" ? (hash32(i) % 3 === 0 ? 1 : 0) : 2;
      for (let j = 0; j < count; j++) kinds[k].push(i);
    }
    const trunkCol = new Color(0x6b4a2e);
    const white = new Color(1, 1, 1);
    const paint = (g: BufferGeometry, c: Color) => {
      const n = g.getAttribute("position").count;
      const a = new Float32Array(n * 3);
      for (let i = 0; i < n; i++) a.set([c.r, c.g, c.b], i * 3);
      g.setAttribute("color", new Float32BufferAttribute(a, 3));
      return g;
    };
    const trunk = () => paint(new CylinderGeometry(0.05, 0.07, 0.3, 5).translate(0, 0.15, 0).toNonIndexed(), trunkCol);
    const geos: Record<string, BufferGeometry> = {
      conifer: mergeGeometries([
        trunk(),
        paint(new ConeGeometry(0.22, 0.55, 6).translate(0, 0.5, 0).toNonIndexed(), white),
        paint(new ConeGeometry(0.16, 0.4, 6).translate(0, 0.78, 0).toNonIndexed(), white),
      ])!,
      broadleaf: mergeGeometries([
        trunk(),
        paint(new IcosahedronGeometry(0.26, 0).translate(0, 0.5, 0), white),
      ])!,
      tropical: mergeGeometries([
        trunk(),
        paint(new IcosahedronGeometry(0.3, 0).scale(1, 0.8, 1).translate(0, 0.55, 0), white),
      ])!,
      savanna: mergeGeometries([
        trunk(),
        paint(new CylinderGeometry(0.32, 0.22, 0.14, 6).translate(0, 0.38, 0).toNonIndexed(), white),
      ])!,
    };
    const colors: Record<string, number> = {
      conifer: 0x2f5a3a,
      broadleaf: 0x4f8f3a,
      tropical: 0x2a7a30,
      savanna: 0x7a8a3a,
    };
    for (const [k, list] of Object.entries(kinds)) {
      if (list.length === 0) continue;
      const g = geos[k];
      g.computeVertexNormals();
      const mesh = new InstancedMesh(g, new MeshLambertMaterial({ flatShading: true, vertexColors: true }), list.length);
      mesh.instanceMatrix.setUsage(DynamicDrawUsage);
      const c = new Color(colors[k]);
      const base = new Float32Array(list.length * 4);
      list.forEach((hex, j) => {
        const h = hash32(hex * 7 + j * 131);
        const ang = (h % 6283) / 1000;
        const r = 0.12 + ((h >>> 13) % 100) / 100 * 0.18;
        base[j * 4] = this.centers[hex * 2] + Math.cos(ang) * r;
        base[j * 4 + 1] = this.centers[hex * 2 + 1] + Math.sin(ang) * r;
        base[j * 4 + 2] = 0.75 + ((h >>> 7) % 50) / 100;
        base[j * 4 + 3] = ang;
        mesh.setColorAt(j, c);
      });
      mesh.frustumCulled = false;
      this.trees.push({ mesh, hexes: Uint32Array.from(list), base });
      this.scene.add(mesh);
    }
    this.updateTrees();
  }

  /** Taille des arbres selon la biomasse de leur tuile (arbres broutés = plus petits). */
  private updateTrees() {
    const b = this.frame?.biomass8;
    for (const t of this.trees) {
      const e = t.mesh.instanceMatrix.array as Float32Array;
      for (let j = 0; j < t.hexes.length; j++) {
        const hex = t.hexes[j];
        const frac = b ? b[hex] / 255 : 0.6;
        const s = t.base[j * 4 + 2] * Math.min(1, 0.15 + Math.sqrt(frac) * 1.1);
        const a = t.base[j * 4 + 3];
        const c = Math.cos(a) * s;
        const sn = Math.sin(a) * s;
        // Rotation autour de y puis échelle uniforme, écrite directement.
        const k = j * 16;
        e[k] = c;
        e[k + 1] = 0;
        e[k + 2] = -sn;
        e[k + 3] = 0;
        e[k + 4] = 0;
        e[k + 5] = s;
        e[k + 6] = 0;
        e[k + 7] = 0;
        e[k + 8] = sn;
        e[k + 9] = 0;
        e[k + 10] = c;
        e[k + 11] = 0;
        e[k + 12] = t.base[j * 4];
        e[k + 13] = this.heights[hex];
        e[k + 14] = t.base[j * 4 + 1];
        e[k + 15] = 1;
      }
      t.mesh.instanceMatrix.needsUpdate = true;
    }
  }

  private updateTileColors() {
    const p = this.planet;
    const tiles = this.tiles;
    if (!p || !tiles) return;
    const n = p.terrain.length;
    const c = new Color();
    const soil = new Color(0x9a8564);
    const grey = new Color(0xb4b4b0);
    const f = this.frame;
    for (let i = 0; i < n; i++) {
      const ocean = p.terrain[i] === 0;
      const bio = f ? f.biomass8[i] / 255 : 0.5;
      if (ocean && this.mode !== "temperature") {
        c.copy(OCEAN_DEEP).lerp(OCEAN_SHALLOW, Math.min(1, 1 + p.altitude[i] * 1.6));
      } else {
        switch (this.mode) {
          case "biome":
            biomeColor(p.biome[i], c);
            break;
          case "biomass":
            biomassColor(bio * 1.4, c);
            break;
          case "temperature":
            temperatureColor(f ? f.temperature[i] : 10, c);
            break;
          case "species":
            biomeColor(p.biome[i], c).lerp(grey, 0.65);
            break;
          default: {
            biomeColor(p.biome[i], c);
            const code = p.biome[i];
            if (code !== 1 && code !== 6 && code !== 9) {
              c.lerp(soil, Math.max(0, 0.7 - bio * 1.8));
            }
          }
        }
      }
      this.tileColors[i * 3] = c.r;
      this.tileColors[i * 3 + 1] = c.g;
      this.tileColors[i * 3 + 2] = c.b;
    }
    (tiles.instanceColor!.array as Float32Array).set(this.tileColors);
    tiles.instanceColor!.needsUpdate = true;
  }

  setColorMode(mode: ColorMode) {
    this.mode = mode;
    this.updateTileColors();
  }

  setSelected(id: number | null) {
    this.selectedId = id;
  }

  setFrame(f: FrameData) {
    if (!this.planet || f.generation !== this.planet.generation) return;
    const first = this.frame === null;
    this.frame = f;
    this.updateTileColors();
    this.updateTrees();
    const n = f.hex.length;
    const w = this.planet.width;
    const halfW = w / 2;
    for (let i = 0; i < n; i++) {
      const id = f.id[i];
      const hex = f.hex[i];
      const h = hash32(id);
      const ang = (h % 6283) / 1000;
      const r = 0.08 + ((h >>> 12) % 100) / 100 * 0.2;
      const tx = this.centers[hex * 2] + Math.cos(ang) * r;
      const tz = this.centers[hex * 2 + 1] + Math.sin(ang) * r;
      const ty = this.heights[hex];
      let t = this.tracks.get(id);
      if (!t) {
        const heading = ((h >>> 5) % 6283) / 1000;
        const seed = ((h >>> 9) % 1000) / 1000 * 6.283;
        t = { x: tx, y: ty, z: tz, tx, ty, tz, heading, shown: heading, cos: Math.cos(heading), sin: Math.sin(heading), phase: seed, move: 0, seed, seen: f.seq };
        this.tracks.set(id, t);
      } else {
        const dx = tx - t.tx;
        const dz = tz - t.tz;
        if (Math.abs(dx) > halfW || first) {
          // Bouclage horizontal ou téléportation : pas d'interpolation.
          t.x = tx;
          t.z = tz;
          t.y = ty;
        } else if (dx * dx + dz * dz > 0.04) {
          t.heading = Math.atan2(-dz, dx);
        }
        t.tx = tx;
        t.ty = ty;
        t.tz = tz;
        t.seen = f.seq;
      }
    }
    if (this.tracks.size > n * 1.5 + 64) {
      for (const [id, t] of this.tracks) if (t.seen !== f.seq) this.tracks.delete(id);
    }
  }

  // ---------------------------------------------------------------- rendu

  private loop = (now: number) => {
    this.raf = requestAnimationFrame(this.loop);
    const dt = Math.min(0.1, (now - this.last) / 1000);
    this.last = now;
    const t0 = performance.now();
    this.drawCreatures(dt);
    this.creaturesMs += (performance.now() - t0 - this.creaturesMs) * 0.05;
    this.renderer.render(this.scene, this.camera);
    this.cpuMs += (performance.now() - t0 - this.cpuMs) * 0.05;
    this.frameCount++;
    if (now - this.fpsWindow >= 1000) {
      this.fps = (this.frameCount * 1000) / (now - this.fpsWindow);
      this.frameCount = 0;
      this.fpsWindow = now;
    }
  };

  private morph: Morph = { scale: 0, leg: 0, bodyLen: 0, bodyHeight: 0, eye: 0, diet: 0, fang: 0, horn: 0, bodyWidth: 0, ear: 0, tail: 0, belly: 0 };
  private col = new Color();
  private anim: Anim = { phase: 0, move: 0, time: 0, seed: 0 };

  private drawCreatures(dt: number) {
    const f = this.frame;
    const cm = this.creatures;
    if (!f || !this.planet) {
      cm.begin();
      cm.end();
      this.marker.visible = false;
      return;
    }
    const n = f.hex.length;
    cm.ensure(n);
    cm.begin();
    const k = 1 - Math.exp(-dt * 10);
    const kMove = 1 - Math.exp(-dt * 6);
    const kTurn = 1 - Math.exp(-dt * 8);
    const anim = this.anim;
    anim.time = performance.now() / 1000;
    const g = f.genes;
    let marked = false;
    for (let i = 0; i < n; i++) {
      const t = this.tracks.get(f.id[i])!;
      const mx = (t.tx - t.x) * k;
      const mz = (t.tz - t.z) * k;
      t.x += mx;
      t.y += (t.ty - t.y) * k;
      t.z += mz;
      // Animation : la phase de marche avance avec la distance parcourue (une
      // foulée ≈ la longueur du corps), l'allure suit la vitesse affichée.
      const dist = Math.sqrt(mx * mx + mz * mz);
      const scale = 0.15 + 0.2 * (g[i * GENE_COUNT + Gene.Size] / 255);
      t.phase += (dist / (scale * 0.9)) * Math.PI;
      const speed = dt > 0 ? dist / dt : 0;
      t.move += (Math.min(1, speed / 0.25) - t.move) * kMove;
      // Virage progressif vers le cap.
      let dh = t.heading - t.shown;
      if (dh > Math.PI) dh -= 2 * Math.PI;
      else if (dh < -Math.PI) dh += 2 * Math.PI;
      if (Math.abs(dh) > 1e-3) {
        t.shown += dh * kTurn;
        t.cos = Math.cos(t.shown);
        t.sin = Math.sin(t.shown);
      }
      anim.phase = t.phase;
      anim.move = t.move;
      anim.seed = t.seed;
      const o = i * GENE_COUNT;
      morphOf(g, o, this.morph);
      const hex = f.hex[i];
      if (this.mode === "species") {
        speciesColor(f.speciesOf[i], this.col);
      } else {
        dietColor(g[o + Gene.Diet] / 255, this.col);
        const camo = g[o + Gene.Camouflage] / 255;
        const w = camo * 0.85;
        const tc = this.tileColors;
        const col = this.col;
        col.r += (tc[hex * 3] - col.r) * w;
        col.g += (tc[hex * 3 + 1] - col.g) * w;
        col.b += (tc[hex * 3 + 2] - col.b) * w;
      }
      cm.addCreature(t.x, t.y, t.z, t.cos, t.sin, this.morph, this.col, anim);
      if (f.id[i] === this.selectedId) {
        this.marker.position.set(t.x, t.y + 0.02, t.z);
        marked = true;
      }
    }
    cm.end();
    this.marker.visible = marked;
  }

  // ---------------------------------------------------------------- caméra

  private resize() {
    const w = this.canvas.clientWidth || 1;
    const h = this.canvas.clientHeight || 1;
    this.renderer.setSize(w, h, false);
    this.updateCamera();
  }

  private updateCamera() {
    const w = this.canvas.clientWidth || 1;
    const h = this.canvas.clientHeight || 1;
    const aspect = w / h;
    const v = this.viewSize / 2;
    this.camera.left = -v * aspect;
    this.camera.right = v * aspect;
    this.camera.top = v;
    this.camera.bottom = -v;
    this.camera.position.copy(this.target).addScaledVector(VIEW_DIR, 200);
    this.camera.lookAt(this.target);
    this.camera.updateProjectionMatrix();
  }

  /** Unités de monde par pixel d'écran. */
  private worldPerPixel(): number {
    return this.viewSize / this.camera.zoom / (this.canvas.clientHeight || 1);
  }

  private ground = new Plane(new Vector3(0, 1, 0), -0.3);
  private ray = new Raycaster();

  private groundPoint(clientX: number, clientY: number): Vector3 | null {
    const r = this.canvas.getBoundingClientRect();
    const ndc = new Vector2(((clientX - r.left) / r.width) * 2 - 1, -((clientY - r.top) / r.height) * 2 + 1);
    this.ray.setFromCamera(ndc, this.camera);
    return this.ray.ray.intersectPlane(this.ground, new Vector3());
  }

  private onDown = (e: PointerEvent) => {
    this.canvas.setPointerCapture(e.pointerId);
    this.dragging = { x: e.clientX, y: e.clientY, moved: false };
  };

  private onMove = (e: PointerEvent) => {
    const d = this.dragging;
    if (!d) return;
    const dx = e.clientX - d.x;
    const dy = e.clientY - d.y;
    if (!d.moved && Math.abs(dx) + Math.abs(dy) < 4) return;
    d.moved = true;
    d.x = e.clientX;
    d.y = e.clientY;
    const wpp = this.worldPerPixel();
    // Droite de l'écran et « haut » de l'écran projeté sur le sol.
    const right = new Vector3(Math.cos(AZIMUTH), 0, -Math.sin(AZIMUTH));
    const fwd = new Vector3(-Math.sin(AZIMUTH), 0, -Math.cos(AZIMUTH));
    this.target.addScaledVector(right, -dx * wpp);
    this.target.addScaledVector(fwd, (dy * wpp) / Math.sin(ELEVATION));
    this.updateCamera();
  };

  private onUp = (e: PointerEvent) => {
    const d = this.dragging;
    this.dragging = null;
    if (d && !d.moved) this.pick(e.clientX, e.clientY);
  };

  private onWheel = (e: WheelEvent) => {
    e.preventDefault();
    const before = this.groundPoint(e.clientX, e.clientY);
    const factor = Math.exp(-e.deltaY * 0.0015);
    this.camera.zoom = Math.min(30, Math.max(0.3, this.camera.zoom * factor));
    this.updateCamera();
    const after = this.groundPoint(e.clientX, e.clientY);
    if (before && after) {
      this.target.add(before.sub(after));
      this.updateCamera();
    }
  };

  zoomBy(factor: number) {
    this.camera.zoom = Math.min(30, Math.max(0.3, this.camera.zoom * factor));
    this.updateCamera();
  }

  resetView() {
    if (this.planet) {
      this.target.set(this.planet.width / 2, 0, (this.planet.height * ROW_HEIGHT) / 2);
    }
    this.camera.zoom = 1;
    this.updateCamera();
  }

  private pick(clientX: number, clientY: number) {
    const f = this.frame;
    if (!f) return;
    const r = this.canvas.getBoundingClientRect();
    const ndc = new Vector2(((clientX - r.left) / r.width) * 2 - 1, -((clientY - r.top) / r.height) * 2 + 1);
    this.ray.setFromCamera(ndc, this.camera);
    const body = this.creatures.bodyMesh;
    body.computeBoundingSphere();
    const hits = this.ray.intersectObject(body, false);
    const hit = hits.find((h) => h.instanceId !== undefined && h.instanceId < f.hex.length);
    if (hit && hit.instanceId !== undefined) {
      const idx = hit.instanceId;
      this.selectedId = f.id[idx];
      this.onPick?.({ index: idx, id: f.id[idx] });
    } else {
      this.selectedId = null;
      this.onPick?.(null);
    }
  }
}

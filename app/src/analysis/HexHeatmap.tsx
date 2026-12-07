// Carte de chaleur hexagonale vue de dessus (densité ou biomasse d'un échantillon).

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { MapData, PlanetData } from "../backend/snapshot";
import { BLUE_RAMP, ORANGE_RAMP, fmt, sequential, sequentialCss } from "../ui/palette";

interface Props {
  planet: PlanetData;
  map: MapData;
  kind: "density" | "biomass";
}

const OCEAN = "#0d2940";

export function HexHeatmap({ planet, map, kind }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const [width, setWidth] = useState(600);
  const [hover, setHover] = useState<{ i: number; x: number; y: number } | null>(null);
  useLayoutEffect(() => {
    const el = box.current!;
    const ro = new ResizeObserver(() => setWidth(el.clientWidth || 600));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const { width: w, height: h } = planet;
  // Largeur d'un hexagone en pixels (la carte fait w + 0,5 hexagones de large).
  const hw = width / (w + 0.5);
  const rowH = (hw * Math.sqrt(3)) / 2;
  const height = Math.ceil(rowH * (h - 1) + hw / Math.sqrt(3) * 2);
  const max = kind === "density" ? Math.max(1, ...map.density) : 65535;
  const ramp = kind === "density" ? BLUE_RAMP : ORANGE_RAMP;

  useEffect(() => {
    const c = canvas.current!;
    const dpr = window.devicePixelRatio || 1;
    c.width = Math.round(width * dpr);
    c.height = Math.round(height * dpr);
    const ctx = c.getContext("2d")!;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, width, height);
    const r = hw / Math.sqrt(3);
    const pts: [number, number][] = [];
    for (let k = 0; k < 6; k++) {
      const a = (Math.PI / 180) * (60 * k - 90);
      pts.push([Math.cos(a) * r * 1.02, Math.sin(a) * r * 1.02]);
    }
    const vals = kind === "density" ? map.density : map.biomass;
    for (let i = 0; i < w * h; i++) {
      const row = Math.floor(i / w);
      const col = i - row * w;
      const cx = (col + (row & 1 ? 0.5 : 0) + 0.5) * hw;
      const cy = r + row * rowH;
      if (planet.terrain[i] === 0) ctx.fillStyle = OCEAN;
      else {
        const [R, G, B] = sequential(Math.sqrt(vals[i] / max), ramp);
        ctx.fillStyle = `rgb(${R | 0},${G | 0},${B | 0})`;
      }
      ctx.beginPath();
      ctx.moveTo(cx + pts[0][0], cy + pts[0][1]);
      for (let k = 1; k < 6; k++) ctx.lineTo(cx + pts[k][0], cy + pts[k][1]);
      ctx.fill();
    }
  }, [planet, map, kind, width, height, hw, rowH, w, h, max, ramp]);

  const onMove = (e: React.PointerEvent) => {
    const rect = box.current!.getBoundingClientRect();
    const x = e.clientX - rect.left;
    const y = e.clientY - rect.top;
    const row = Math.round((y - hw / Math.sqrt(3)) / rowH);
    if (row < 0 || row >= h) return setHover(null);
    const col = Math.floor(x / hw - (row & 1 ? 0.5 : 0));
    if (col < 0 || col >= w) return setHover(null);
    setHover({ i: row * w + col, x, y });
  };

  const legend = [0, 0.25, 0.5, 0.75, 1];
  return (
    <div>
      <div ref={box} className="chart" onPointerMove={onMove} onPointerLeave={() => setHover(null)}>
        <canvas ref={canvas} style={{ width, height, display: "block" }} />
        {hover && (
          <div className="tooltip" style={{ left: Math.min(hover.x + 12, width - 180), top: hover.y + 12 }}>
            <div className="tt-head">hexagone {hover.i}</div>
            {planet.terrain[hover.i] === 0 ? (
              <span className="muted">océan</span>
            ) : (
              <>
                <div>
                  <b>{map.density[hover.i]}</b> <span className="muted">individus</span>
                </div>
                <div>
                  <b>{((100 * map.biomass[hover.i]) / 65535).toFixed(0)} %</b> <span className="muted">de la biomasse maximale</span>
                </div>
              </>
            )}
          </div>
        )}
      </div>
      <div className="ramp-legend">
        <span>{kind === "density" ? "individus par hexagone" : "biomasse (% du maximum)"}</span>
        {legend.map((f) => (
          <span key={f}>
            <i style={{ background: sequentialCss(Math.sqrt(f), ramp) }} />
            {kind === "density" ? fmt(f * max) : `${Math.round(f * 100)} %`}
          </span>
        ))}
        <span>
          <i style={{ background: OCEAN }} /> océan
        </span>
      </div>
    </div>
  );
}

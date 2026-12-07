// Distribution d'un gène au cours du temps : x = échantillon, y = classe de
// valeur (0 en bas, 1 en haut), couleur = part de la population dans la classe.

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { fmt, sequential } from "../ui/palette";

interface Props {
  ticks: number[];
  /** hist[échantillon][classe] */
  hist: number[][];
  height?: number;
  marker?: number | null;
  onPickX?: (tick: number) => void;
}

const M = { l: 34, r: 8, t: 6, b: 22 };

export function TraitHeatmap({ ticks, hist, height = 170, marker, onPickX }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const [width, setWidth] = useState(600);
  const [hover, setHover] = useState<{ i: number; b: number; x: number; y: number } | null>(null);
  useLayoutEffect(() => {
    const el = box.current!;
    const ro = new ResizeObserver(() => setWidth(el.clientWidth || 600));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const n = hist.length;
  const bins = n ? hist[0].length : 0;
  const W = width - M.l - M.r;
  const H = height - M.t - M.b;

  useEffect(() => {
    const c = canvas.current!;
    const dpr = window.devicePixelRatio || 1;
    c.width = Math.max(1, Math.round(W * dpr));
    c.height = Math.max(1, Math.round(H * dpr));
    const ctx = c.getContext("2d")!;
    if (!n || !bins) {
      ctx.clearRect(0, 0, c.width, c.height);
      return;
    }
    // Image n × bins, puis mise à l'échelle sans lissage.
    const img = new ImageData(n, bins);
    for (let i = 0; i < n; i++) {
      const row = hist[i];
      let total = 0;
      for (const v of row) total += v;
      for (let b = 0; b < bins; b++) {
        const f = total > 0 ? row[b] / total : 0;
        // Racine : les petites parts restent visibles.
        const [r, g, bl] = sequential(Math.sqrt(f));
        const k = ((bins - 1 - b) * n + i) * 4;
        img.data[k] = r;
        img.data[k + 1] = g;
        img.data[k + 2] = bl;
        img.data[k + 3] = 255;
      }
    }
    const tmp = document.createElement("canvas");
    tmp.width = n;
    tmp.height = bins;
    tmp.getContext("2d")!.putImageData(img, 0, 0);
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(tmp, 0, 0, c.width, c.height);
  }, [hist, n, bins, W, H]);

  const t0 = n ? ticks[0] : 0;
  const t1 = n ? ticks[n - 1] : 1;
  const px = (t: number) => M.l + (t1 > t0 ? ((t - t0) / (t1 - t0)) * W : 0);

  const onMove = (e: React.PointerEvent) => {
    const r = box.current!.getBoundingClientRect();
    const x = e.clientX - r.left - M.l;
    const y = e.clientY - r.top - M.t;
    if (x < 0 || x > W || y < 0 || y > H || !n) return setHover(null);
    setHover({ i: Math.min(n - 1, Math.floor((x / W) * n)), b: Math.min(bins - 1, Math.floor(((H - y) / H) * bins)), x: x + M.l, y: y + M.t });
  };

  return (
    <div
      ref={box}
      className="chart"
      style={{ height }}
      onPointerMove={onMove}
      onPointerLeave={() => setHover(null)}
      onClick={() => hover && onPickX?.(ticks[hover.i])}
    >
      <canvas ref={canvas} style={{ position: "absolute", left: M.l, top: M.t, width: W, height: H }} />
      <svg width={width} height={height} style={{ position: "absolute", left: 0, top: 0 }}>
        {[0, 0.5, 1].map((v) => (
          <text key={v} x={M.l - 6} y={M.t + H - v * H + 4} textAnchor="end" className="axis">
            {v}
          </text>
        ))}
        {[0, 0.25, 0.5, 0.75, 1].map((f) => {
          const t = t0 + f * (t1 - t0);
          return (
            <text key={f} x={px(t)} y={height - 6} textAnchor="middle" className="axis">
              {fmt(t)}
            </text>
          );
        })}
        {marker != null && <line x1={px(marker)} x2={px(marker)} y1={M.t} y2={M.t + H} stroke="#efefef" strokeDasharray="3 3" />}
        {hover && <rect x={M.l + (hover.i / n) * W} y={M.t + H - ((hover.b + 1) / bins) * H} width={Math.max(2, W / n)} height={H / bins} fill="none" stroke="#efefef" />}
      </svg>
      {hover && (
        <div className="tooltip" style={{ left: Math.min(hover.x + 12, width - 170), top: 4 }}>
          <div className="tt-head">tick {fmt(ticks[hover.i])}</div>
          <div>
            <b>
              {(() => {
                const row = hist[hover.i];
                const tot = row.reduce((a, b) => a + b, 0);
                return tot ? `${((100 * row[hover.b]) / tot).toFixed(1)} %` : "–";
              })()}
            </b>{" "}
            <span className="muted">
              de la population entre {(hover.b / bins).toFixed(2)} et {((hover.b + 1) / bins).toFixed(2)}
            </span>
          </div>
        </div>
      )}
    </div>
  );
}

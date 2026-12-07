// Courbes multi-séries en SVG : un seul axe, réticule qui suit le pointeur et
// infobulle listant toutes les séries, légende, étiquettes directes (≤ 4 séries).

import { useLayoutEffect, useMemo, useRef, useState } from "react";
import { GRID, TEXT_2, fmt } from "./palette";

export interface Series {
  key: string;
  label: string;
  color: string;
  values: ArrayLike<number>;
  dashed?: boolean;
}

interface Props {
  x: ArrayLike<number>;
  series: Series[];
  height?: number;
  xLabel?: string;
  yLabel?: string;
  /** Repère vertical (ex. tick courant). */
  marker?: number | null;
  onPickX?: (x: number) => void;
  stacked?: boolean;
  yMin?: number;
}

const MARGIN = { l: 46, r: 84, t: 10, b: 26 };

function niceTicks(lo: number, hi: number, n = 4): number[] {
  if (!(hi > lo)) return [lo];
  const raw = (hi - lo) / n;
  const p = Math.pow(10, Math.floor(Math.log10(raw)));
  const step = [1, 2, 2.5, 5, 10].map((k) => k * p).find((s) => s >= raw) ?? raw;
  const out: number[] = [];
  for (let v = Math.ceil(lo / step) * step; v <= hi + 1e-9; v += step) out.push(v);
  return out;
}

export function LineChart({ x, series, height = 180, xLabel, yLabel, marker, onPickX, stacked, yMin }: Props) {
  const ref = useRef<SVGSVGElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(320);
  useLayoutEffect(() => {
    const el = box.current!;
    const ro = new ResizeObserver(() => setWidth(el.clientWidth || 320));
    ro.observe(el);
    setWidth(el.clientWidth || 320);
    return () => ro.disconnect();
  }, []);
  const [hover, setHover] = useState<number | null>(null);
  const n = x.length;
  // Étiquettes directes pour 2 à 4 séries ; une seule série est nommée par le titre.
  const direct = series.length >= 2 && series.length <= 4;
  const M = direct ? MARGIN : { ...MARGIN, r: 12 };

  const layers = useMemo(() => {
    if (!stacked) return series.map((s) => ({ s, lo: null as Float64Array | null, hi: Float64Array.from(s.values) }));
    const acc = new Float64Array(n);
    return series.map((s) => {
      const lo = Float64Array.from(acc);
      for (let i = 0; i < n; i++) acc[i] += s.values[i] ?? 0;
      return { s, lo, hi: Float64Array.from(acc) };
    });
  }, [series, stacked, n]);

  const [y0, y1] = useMemo(() => {
    let lo = yMin ?? Infinity;
    let hi = -Infinity;
    for (const l of layers)
      for (let i = 0; i < n; i++) {
        const v = l.hi[i];
        if (isFinite(v)) {
          if (v < lo) lo = v;
          if (v > hi) hi = v;
        }
      }
    if (!isFinite(lo)) return [0, 1];
    if (stacked || yMin !== undefined) lo = Math.min(lo, yMin ?? 0);
    if (hi === lo) hi = lo + 1;
    return [lo, hi + (hi - lo) * 0.05];
  }, [layers, n, stacked, yMin]);

  const xs0 = n ? x[0] : 0;
  const xs1 = n ? x[n - 1] : 1;
  const W = width - M.l - M.r;
  const H = height - M.t - M.b;
  const px = (v: number) => M.l + (xs1 > xs0 ? ((v - xs0) / (xs1 - xs0)) * W : W / 2);
  const py = (v: number) => M.t + H - ((v - y0) / (y1 - y0)) * H;

  const paths = layers.map(({ s, lo, hi }) => {
    let d = "";
    for (let i = 0; i < n; i++) d += `${i ? "L" : "M"}${px(x[i]).toFixed(1)},${py(hi[i]).toFixed(1)}`;
    let area = "";
    if (lo && n) {
      area = d;
      for (let i = n - 1; i >= 0; i--) area += `L${px(x[i]).toFixed(1)},${py(lo[i]).toFixed(1)}`;
      area += "Z";
    }
    return { s, d, area, last: n ? hi[n - 1] : 0 };
  });

  const onMove = (e: React.PointerEvent) => {
    const r = ref.current!.getBoundingClientRect();
    const v = xs0 + ((e.clientX - r.left - M.l) / W) * (xs1 - xs0);
    let best = 0;
    for (let i = 1; i < n; i++) if (Math.abs(x[i] - v) < Math.abs(x[best] - v)) best = i;
    setHover(n ? best : null);
  };

  const yt = niceTicks(y0, y1);
  const xt = niceTicks(xs0, xs1, 5);
  // Étiquettes directes : décalées pour ne pas se chevaucher.
  const labelY: number[] = [];
  if (direct) {
    const order = paths.map((p, i) => ({ i, y: py(p.last) })).sort((a, b) => a.y - b.y);
    let prev = -Infinity;
    for (const o of order) {
      const y = Math.max(o.y, prev + 12);
      labelY[o.i] = y;
      prev = y;
    }
  }

  if (n < 2) {
    return (
      <div className="chart empty-chart" ref={box} style={{ height }}>
        <span className="muted">En attente de données…</span>
      </div>
    );
  }

  return (
    <div className="chart" ref={box}>
      {series.length >= 2 && (
        <div className="legend">
          {series.map((s) => (
            <span key={s.key}>
              <i style={{ background: s.color }} className={stacked ? "box" : "line"} />
              {s.label}
            </span>
          ))}
        </div>
      )}
      <svg
        ref={ref}
        width={width}
        height={height}
        onPointerMove={onMove}
        onPointerLeave={() => setHover(null)}
        onClick={() => hover !== null && onPickX?.(x[hover])}
        role="img"
        aria-label={yLabel}
      >
        <rect x={0} y={0} width="100%" height={height} fill="transparent" />
        {yt.map((v) => (
          <g key={v}>
            <line x1={M.l} x2={M.l + W} y1={py(v)} y2={py(v)} stroke={GRID} strokeWidth={1} />
            <text x={M.l - 6} y={py(v) + 4} textAnchor="end" className="axis">
              {fmt(v, Math.abs(y1 - y0) < 5 ? 1 : 0)}
            </text>
          </g>
        ))}
        {xt.map((v) => (
          <text key={v} x={px(v)} y={height - 8} textAnchor="middle" className="axis">
            {fmt(v)}
          </text>
        ))}
        {paths.map(({ s, d, area }) =>
          stacked ? (
            <path key={s.key} d={area} fill={s.color} stroke="#191919" strokeWidth={1} />
          ) : (
            <path
              key={s.key}
              d={d}
              fill="none"
              stroke={s.color}
              strokeWidth={2}
              strokeLinejoin="round"
              strokeDasharray={s.dashed ? "5 4" : undefined}
            />
          ),
        )}
        {direct &&
          paths.map(({ s }, i) => (
            <text key={s.key} x={M.l + W + 6} y={labelY[i] + 4} className="direct">
              {s.label}
            </text>
          ))}
        {marker != null && marker >= xs0 && marker <= xs1 && (
          <line x1={px(marker)} x2={px(marker)} y1={M.t} y2={M.t + H} stroke="#efefef" strokeDasharray="3 3" strokeWidth={1} />
        )}
        {hover !== null && (
          <g pointerEvents="none">
            <line x1={px(x[hover])} x2={px(x[hover])} y1={M.t} y2={M.t + H} stroke={TEXT_2} strokeWidth={1} />
            {layers.map(({ s, hi }) => (
              <circle key={s.key} cx={px(x[hover])} cy={py(hi[hover])} r={4} fill={s.color} stroke="#191919" strokeWidth={2} />
            ))}
          </g>
        )}
      </svg>
      {hover !== null && (
        <div
          className="tooltip"
          style={{ left: Math.min(px(x[hover]) + 12, width - 170), top: 24 }}
        >
          <div className="tt-head">
            {xLabel ?? "x"} {fmt(x[hover])}
          </div>
          {series.map((s) => (
            <div key={s.key} className="tt-row">
              <i style={{ background: s.color }} />
              <b>{fmt(s.values[hover] ?? NaN, Number.isInteger(s.values[hover]) ? 0 : 1)}</b> <span>{s.label}</span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

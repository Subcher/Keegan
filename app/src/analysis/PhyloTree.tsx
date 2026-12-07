// Arbre phylogénétique interactif : une ligne horizontale par espèce, de sa
// naissance à son extinction (ou à la fin du run), reliée à son espèce mère au
// moment de la scission. Survol : infobulle ; clic : sélection.

import { useLayoutEffect, useMemo, useRef, useState } from "react";
import { GRID, OTHER, TEXT_2, fmt } from "../ui/palette";
import type { SpeciesView } from "./types";

interface Props {
  species: SpeciesView[];
  end: number;
  colors: Map<number, string>;
  selected: number | null;
  onSelect: (id: number | null) => void;
  marker?: number | null;
}

const ROW = 16;
const M = { l: 54, r: 16, t: 8, b: 24 };

export function PhyloTree({ species, end, colors, selected, onSelect, marker }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(600);
  const [hover, setHover] = useState<{ s: SpeciesView; x: number; y: number } | null>(null);
  useLayoutEffect(() => {
    const el = box.current!;
    const ro = new ResizeObserver(() => setWidth(el.clientWidth || 600));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // Ordre en profondeur : chaque espèce suivie de ses descendantes.
  const order = useMemo(() => {
    const kids = new Map<number | null, SpeciesView[]>();
    for (const s of species) {
      const k = kids.get(s.parent) ?? [];
      k.push(s);
      kids.set(s.parent, k);
    }
    const out: SpeciesView[] = [];
    const visit = (s: SpeciesView) => {
      out.push(s);
      for (const c of (kids.get(s.id) ?? []).sort((a, b) => a.born - b.born)) visit(c);
    };
    for (const r of (kids.get(null) ?? []).sort((a, b) => a.id - b.id)) visit(r);
    return out;
  }, [species]);
  const row = new Map(order.map((s, i) => [s.id, i]));
  const height = M.t + M.b + Math.max(1, order.length) * ROW;
  const W = width - M.l - M.r;
  const px = (t: number) => M.l + (end > 0 ? (t / end) * W : 0);
  const py = (id: number) => M.t + (row.get(id)! + 0.5) * ROW;
  const ticks = [0, 0.25, 0.5, 0.75, 1].map((f) => Math.round(f * end));

  return (
    <div ref={box} className="chart tree">
      <svg width={width} height={height} onPointerLeave={() => setHover(null)} onClick={() => onSelect(null)}>
        {ticks.map((t) => (
          <g key={t}>
            <line x1={px(t)} x2={px(t)} y1={M.t} y2={height - M.b} stroke={GRID} />
            <text x={px(t)} y={height - 8} textAnchor="middle" className="axis">
              {fmt(t)}
            </text>
          </g>
        ))}
        {marker != null && <line x1={px(marker)} x2={px(marker)} y1={M.t} y2={height - M.b} stroke="#efefef" strokeDasharray="3 3" />}
        {order.map((s) => {
          const y = py(s.id);
          const x0 = px(s.born);
          const x1 = px(s.extinct ?? end);
          const c = colors.get(s.id) ?? OTHER;
          const sel = selected === s.id;
          const dim = selected !== null && !sel;
          return (
            <g
              key={s.id}
              opacity={dim ? 0.45 : 1}
              onPointerMove={(e) => setHover({ s, x: e.nativeEvent.offsetX, y })}
              onClick={(e) => {
                e.stopPropagation();
                onSelect(sel ? null : s.id);
              }}
              style={{ cursor: "pointer" }}
            >
              {s.parent !== null && row.has(s.parent) && (
                <line x1={x0} x2={x0} y1={py(s.parent)} y2={y} stroke={TEXT_2} strokeWidth={1} />
              )}
              <rect x={M.l} y={y - ROW / 2} width={W} height={ROW} fill="transparent" />
              <line x1={x0} x2={Math.max(x0 + 2, x1)} y1={y} y2={y} stroke={c} strokeWidth={sel ? 5 : 3} strokeLinecap="round" />
              {s.extinct !== null && <line x1={x1} x2={x1} y1={y - 4} y2={y + 4} stroke={TEXT_2} strokeWidth={1.5} />}
              <text x={M.l - 6} y={y + 4} textAnchor="end" className="axis">
                sp{s.id}
              </text>
            </g>
          );
        })}
      </svg>
      {hover && (
        <div className="tooltip" style={{ left: Math.min(hover.x + 12, width - 180), top: hover.y + 8 }}>
          <div className="tt-head">Espèce {hover.s.id}</div>
          <div>
            <b>{fmt(hover.s.born)}</b> <span className="muted">naissance</span>
          </div>
          <div>
            <b>{hover.s.extinct === null ? "vivante" : fmt(hover.s.extinct)}</b> <span className="muted">extinction</span>
          </div>
          <div>
            <b>{hover.s.parent === null ? "fondatrice" : `sp${hover.s.parent}`}</b> <span className="muted">mère</span>
          </div>
          <div>
            <b>{fmt(hover.s.peak)}</b> <span className="muted">effectif maximal</span>
          </div>
        </div>
      )}
    </div>
  );
}

// Barres horizontales des 8 gènes (valeurs normalisées dans [0, 1]).

import { TRAITS, TRAIT_LABELS } from "../backend/types";

export function GeneBars({ genes, color = "#338ced" }: { genes: ArrayLike<number>; color?: string }) {
  return (
    <div className="genes">
      {TRAITS.map((t, k) => (
        <div key={t} className="gene" title={`${TRAIT_LABELS[t]} : ${genes[k].toFixed(2)}`}>
          <span>{TRAIT_LABELS[t]}</span>
          <div className="bar">
            <div style={{ width: `${Math.round(genes[k] * 100)}%`, background: color }} />
          </div>
          <em>{genes[k].toFixed(2)}</em>
        </div>
      ))}
    </div>
  );
}

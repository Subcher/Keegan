// ADN d'un individu : gènes lus à la transcription et séquence annotée.

import { useEffect, useMemo, useState } from "react";
import { callJson, errorText } from "../backend/api";
import { TRAITS, TRAIT_LABELS } from "../backend/types";

interface GeneView {
  start: number;
  code: number;
  coding: number;
  end: number;
  target: number;
  codons: number;
  weight: number;
  activity: number;
}

interface Inspection {
  id: number;
  parent: number | null;
  birth_tick: number;
  age: number;
  species: number;
  dna: string;
  genes: GeneView[];
  traits: number[];
}

// Classes de bases : 0 hors gène, 1 promoteur, 2 code du trait, 3 et 4 codons
// (alternés), 5 stop.
const CLASS_NAMES = ["nc", "prom", "code", "cod-a", "cod-b", "stop"];
const LEGEND: [number, string][] = [
  [1, "promoteur"],
  [2, "code du trait"],
  [3, "codons"],
  [5, "stop"],
  [0, "hors gène"],
];

function runs(dna: string, genes: GeneView[]): { cls: number; text: string }[] {
  const cls = new Uint8Array(dna.length);
  for (const g of genes) {
    cls.fill(1, g.start, g.code);
    cls.fill(2, g.code, g.coding);
    for (let k = 0; k < g.codons; k++) cls.fill(k % 2 ? 4 : 3, g.coding + 3 * k, g.coding + 3 * k + 3);
    cls.fill(5, g.end - 3, g.end);
  }
  const out: { cls: number; text: string }[] = [];
  let i = 0;
  while (i < dna.length) {
    let j = i + 1;
    while (j < dna.length && cls[j] === cls[i]) j++;
    out.push({ cls: cls[i], text: dna.slice(i, j) });
    i = j;
  }
  return out;
}

export function DnaPanel({ id, tick }: { id: number; tick: number }) {
  const [data, setData] = useState<Inspection | null | undefined>(undefined);
  const [error, setError] = useState<string | null>(null);

  // L'ADN ne change pas au cours d'une vie : une seule lecture par individu.
  useEffect(() => {
    let live = true;
    setData(undefined);
    setError(null);
    callJson<Inspection | null>("creature", { id })
      .then((d) => live && setData(d))
      .catch((e) => live && setError(errorText(e)));
    return () => {
      live = false;
    };
  }, [id]);

  const seq = useMemo(() => (data ? runs(data.dna, data.genes) : []), [data]);
  const copies = useMemo(() => {
    const n = new Array(TRAITS.length).fill(0);
    data?.genes.forEach((g) => n[g.target]++);
    return n;
  }, [data]);

  if (error) return <p className="error">{error}</p>;
  if (data === undefined) return <p className="muted">Lecture de l'ADN…</p>;
  if (data === null) return <p className="muted">ADN indisponible (individu mort).</p>;

  const age = tick - data.birth_tick;
  return (
    <div className="dna">
      <p className="muted">
        {data.dna.length} bases · {data.genes.length} gènes · né au tick {data.birth_tick} ({age} ticks)
        {data.parent !== null && <> · parent #{data.parent}</>}
      </p>
      <table className="genes-table">
        <thead>
          <tr>
            <th>Gène</th>
            <th>Position</th>
            <th>Codons</th>
            <th>Activité</th>
          </tr>
        </thead>
        <tbody>
          {data.genes.map((g, k) => (
            <tr key={k}>
              <td>{TRAIT_LABELS[TRAITS[g.target]]}</td>
              <td>{g.start}</td>
              <td>{g.codons}</td>
              <td>{g.activity.toFixed(2)}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {copies.some((n) => n !== 1) && (
        <p className="muted">
          {TRAITS.map((t, k) =>
            copies[k] === 1 ? null : (
              <span key={t}>
                {TRAIT_LABELS[t]} : {copies[k] === 0 ? "aucun gène (valeur 0)" : `${copies[k]} copies`}.{" "}
              </span>
            ),
          )}
        </p>
      )}
      <details>
        <summary>Séquence</summary>
        <div className="legend">
          {LEGEND.map(([c, label]) => (
            <span key={c}>
              <i className={`b-${CLASS_NAMES[c]}`}>■</i> {label}
            </span>
          ))}
        </div>
        <pre className="sequence">
          {seq.map((r, k) => (
            <span key={k} className={`b-${CLASS_NAMES[r.cls]}`}>
              {r.text}
            </span>
          ))}
        </pre>
      </details>
    </div>
  );
}

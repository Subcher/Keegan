// Comparaison de runs (étape 6) : jusqu'à 4 runs enregistrés, une même mesure
// superposée, et les paramètres qui les distinguent.

import { useMemo, useState } from "react";
import { callJson, errorText, pickDirectory } from "../backend/api";
import { TRAIT_LABELS } from "../backend/types";
import { LineChart, type Series } from "../ui/LineChart";
import { SERIES, fmt } from "../ui/palette";
import type { HistoryView } from "./types";

interface Run {
  dir: string;
  h: HistoryView;
}

const MAX_RUNS = 4;

type Metric = { key: string; label: string; values: (h: HistoryView) => number[] };

function meanTrait(h: HistoryView, k: number): number[] {
  return h.histograms[k].map((row) => {
    let n = 0;
    let s = 0;
    row.forEach((c, b) => {
      n += c;
      s += c * ((b + 0.5) / row.length);
    });
    return n ? s / n : NaN;
  });
}

const METRICS: Metric[] = [
  { key: "population", label: "Population", values: (h) => h.samples.population },
  { key: "herbivores", label: "Herbivores", values: (h) => h.samples.herbivores },
  { key: "carnivores", label: "Carnivores", values: (h) => h.samples.carnivores },
  { key: "species", label: "Espèces vivantes", values: (h) => h.samples.species_alive },
  {
    key: "biomass",
    label: "Biomasse (% capacité)",
    values: (h) => h.samples.biomass.map((b, i) => (100 * b) / Math.max(1e-9, h.samples.biomass_capacity[i])),
  },
  { key: "temperature", label: "Température moyenne (°C)", values: (h) => h.samples.mean_temperature },
  {
    key: "predation",
    label: "Morts par prédation (cumul)",
    values: (h) => h.samples.deaths_predation,
  },
  ...["size", "speed", "vision", "diet", "temperature_pref", "reproduction", "aggression", "camouflage"].map((t, k) => ({
    key: `trait-${t}`,
    label: `Gène moyen : ${TRAIT_LABELS[t]}`,
    values: (h: HistoryView) => meanTrait(h, k),
  })),
];

function flatten(o: unknown, prefix = "", out: Record<string, string> = {}): Record<string, string> {
  if (o && typeof o === "object") {
    for (const [k, v] of Object.entries(o)) flatten(v, prefix ? `${prefix}.${k}` : k, out);
  } else out[prefix] = String(o);
  return out;
}

/** Réunit les séries sur une grille de ticks commune (union des ticks). */
function align(runs: Run[], metric: Metric): { x: number[]; series: Series[] } {
  const ticks = [...new Set(runs.flatMap((r) => r.h.samples.tick))].sort((a, b) => a - b);
  const series = runs.map((r, k) => {
    const v = metric.values(r.h);
    const at = new Map(r.h.samples.tick.map((t, i) => [t, v[i]]));
    return {
      key: r.dir,
      label: `run ${k + 1}`,
      color: SERIES[k],
      values: ticks.map((t) => at.get(t) ?? NaN),
    };
  });
  return { x: ticks, series };
}

export function CompareView() {
  const [runs, setRuns] = useState<Run[]>([]);
  const [metric, setMetric] = useState(METRICS[0].key);
  const [err, setErr] = useState<string | null>(null);

  const add = async () => {
    const dir = await pickDirectory("Ajouter un run à comparer");
    if (!dir) return;
    if (runs.some((r) => r.dir === dir)) return;
    try {
      const h = await callJson<HistoryView>("history", { dir });
      setRuns((rs) => [...rs, { dir, h }].slice(0, MAX_RUNS));
      setErr(null);
    } catch (e) {
      setErr(errorText(e));
    }
  };

  const m = METRICS.find((x) => x.key === metric)!;
  const { x, series } = useMemo(() => align(runs, m), [runs, m]);

  const diffs = useMemo(() => {
    if (runs.length < 2) return [];
    const flat: Record<string, string>[] = runs.map((r) => ({ seed: String(r.h.seed), ...flatten(r.h.params) }));
    const keys = Object.keys(flat[0]);
    return keys.filter((k) => flat.some((f) => f[k] !== flat[0][k])).map((k) => ({ k, vals: flat.map((f) => f[k] ?? "–") }));
  }, [runs]);

  return (
    <div className="compare">
      <div className="toolbar">
        <button className="primary" disabled={runs.length >= MAX_RUNS} onClick={add}>
          Ajouter un run…
        </button>
        <label className="row">
          Mesure
          <select value={metric} onChange={(e) => setMetric(e.target.value)}>
            {METRICS.map((mm) => (
              <option key={mm.key} value={mm.key}>
                {mm.label}
              </option>
            ))}
          </select>
        </label>
        <span className="muted">Jusqu'à {MAX_RUNS} runs. Comparer des graines différentes ou des paramètres différents.</span>
      </div>
      {err && <p className="error pad">{err}</p>}
      <div className="cards">
        <section className="card span2">
          <h3>{m.label}</h3>
          {runs.length ? (
            <LineChart x={x} xLabel="tick" height={300} series={series} />
          ) : (
            <p className="muted">Ajoutez au moins un run enregistré.</p>
          )}
        </section>
        <section className="card span2">
          <h3>Runs</h3>
          <table className="species compare-table">
            <thead>
              <tr>
                <th />
                <th>run</th>
                <th>dossier</th>
                <th>graine</th>
                <th>ticks</th>
                <th>espèces</th>
                <th>pop. finale</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {runs.map((r, k) => {
                const n = r.h.samples.tick.length;
                return (
                  <tr key={r.dir}>
                    <td>
                      <i className="swatch" style={{ background: SERIES[k] }} />
                    </td>
                    <td>run {k + 1}</td>
                    <td>
                      <code>{r.dir}</code>
                    </td>
                    <td>{r.h.seed}</td>
                    <td>{fmt(n ? r.h.samples.tick[n - 1] : 0)}</td>
                    <td>{r.h.species.length}</td>
                    <td>{fmt(n ? r.h.samples.population[n - 1] : 0)}</td>
                    <td>
                      <button className="link" onClick={() => setRuns(runs.filter((x) => x !== r))} title="Retirer">
                        ✕
                      </button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
          {runs.length >= 2 && (
            <>
              <h4>Différences de paramètres</h4>
              {diffs.length ? (
                <table className="species compare-table">
                  <thead>
                    <tr>
                      <th>paramètre</th>
                      {runs.map((_, k) => (
                        <th key={k}>run {k + 1}</th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {diffs.map((d) => (
                      <tr key={d.k}>
                        <td>
                          <code>{d.k}</code>
                        </td>
                        {d.vals.map((v, k) => (
                          <td key={k}>{v}</td>
                        ))}
                      </tr>
                    ))}
                  </tbody>
                </table>
              ) : (
                <p className="muted">Paramètres et graine identiques.</p>
              )}
            </>
          )}
        </section>
      </div>
    </div>
  );
}

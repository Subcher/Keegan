// Vue de simulation en direct : barre de commandes, rendu 3D, panneaux latéraux.

import { useMemo, useState } from "react";
import { pickDirectory } from "../backend/api";
import { DnaPanel } from "./DnaPanel";
import type { Simulation } from "../backend/useSimulation";
import { GENE_COUNT, type SimParams } from "../backend/types";
import { BIOMES, speciesCss } from "../render/colors";
import type { ColorMode, WorldRenderer } from "../render/WorldRenderer";
import { GeneBars } from "./GeneBars";
import { LineChart } from "./LineChart";
import { NewWorldDialog } from "./NewWorldDialog";
import { DIET_COLORS, DIET_LABELS, fmt } from "./palette";
import { Viewport } from "./Viewport";

const MODES: { key: ColorMode; label: string }[] = [
  { key: "natural", label: "Naturel" },
  { key: "species", label: "Espèces" },
  { key: "biome", label: "Biomes" },
  { key: "biomass", label: "Biomasse" },
  { key: "temperature", label: "Température" },
];

/** Vitesses proposées (ticks par seconde ; 0 = maximum). */
const SPEEDS = [1, 5, 15, 30, 60, 120, 250, 500, 1000, 2000, 0];

export function LiveView({ sim, onAnalyze }: { sim: Simulation; onAnalyze: (dir: string) => void }) {
  const { status, frame, series, run } = sim;
  const [mode, setMode] = useState<ColorMode>("natural");
  const [dialog, setDialog] = useState(false);
  const [selected, setSelected] = useState<number | null>(null);
  const [renderer, setRenderer] = useState<WorldRenderer | null>(null);
  const [offset, setOffset] = useState(0);
  const [catFrac, setCatFrac] = useState(0.5);
  const [recordDir, setRecordDir] = useState("");
  const [panel, setPanel] = useState<"stats" | "events" | "record">("stats");

  const playing = status?.playing ?? false;
  const has = status?.has_world ?? false;
  const speedIdx = Math.max(0, SPEEDS.indexOf(status?.speed ?? 60));

  const sel = useMemo(() => {
    if (!frame || selected === null) return null;
    let i = -1;
    for (let k = 0; k < frame.id.length; k++)
      if (frame.id[k] === selected) {
        i = k;
        break;
      }
    if (i < 0) return { gone: true as const };
    const genes = Array.from(frame.genes.subarray(i * GENE_COUNT, (i + 1) * GENE_COUNT), (g) => g / 255);
    return { gone: false as const, genes, species: frame.speciesOf[i], energy: frame.energy[i] / 255, hex: frame.hex[i] };
  }, [frame, selected]);

  const topSpecies = useMemo(
    () => (frame ? frame.species.slice().sort((a, b) => b.count - a.count).slice(0, 12) : []),
    [frame],
  );

  const create = async (seed: number, params: SimParams) => {
    setSelected(null);
    const ok = await run("new", { seed, params });
    if (ok) setOffset(params.climate.global_offset as number);
    return ok;
  };

  return (
    <div className="live">
      <div className="toolbar">
        <button className="primary" onClick={() => setDialog(true)}>
          Nouvelle planète…
        </button>
        <span className="sep" />
        <button disabled={!has} onClick={() => run(playing ? "pause" : "play")} className="play" title="Lecture / pause (espace)">
          {playing ? "⏸ Pause" : "▶ Lecture"}
        </button>
        <button disabled={!has || playing} onClick={() => run("step", { n: 1 })} title="Un tick">
          +1
        </button>
        <button disabled={!has || playing} onClick={() => run("step", { n: 100 })} title="100 ticks">
          +100
        </button>
        <label className="speed" title="Vitesse cible">
          Vitesse
          <input
            type="range"
            min={0}
            max={SPEEDS.length - 1}
            value={speedIdx}
            onChange={(e) => run("speed", { tps: SPEEDS[Number(e.target.value)] })}
          />
          <span>{SPEEDS[speedIdx] === 0 ? "max" : `${SPEEDS[speedIdx]} t/s`}</span>
        </label>
        <span className="sep" />
        <span className="kpi">
          <small>tick</small>
          <b>{fmt(status?.tick ?? 0)}</b>
        </span>
        <span className="kpi">
          <small>population</small>
          <b>{fmt(status?.population ?? 0)}</b>
        </span>
        <span className="kpi">
          <small>ticks/s</small>
          <b>{fmt(status?.measured_tps ?? 0)}</b>
        </span>
        <span className="kpi" title={`${(renderer?.cpuMs ?? 0).toFixed(1)} ms de calcul par image`}>
          <small>images/s</small>
          <b>{fmt(renderer?.fps ?? 0)}</b>
        </span>
        {status?.recording && <span className="rec" title={status.recording}>● REC</span>}
        <span className="grow" />
        <div className="modes" role="group" aria-label="Couleurs">
          {MODES.map((m) => (
            <button key={m.key} className={mode === m.key ? "on" : ""} onClick={() => setMode(m.key)}>
              {m.label}
            </button>
          ))}
        </div>
      </div>

      <div className="stage">
        <Viewport sim={sim} mode={mode} selectedId={selected} onPick={(p) => setSelected(p ? p.id : null)} onRenderer={setRenderer} />
        {!has && (
          <div className="empty">
            <p>Aucune planète.</p>
            <button className="primary" onClick={() => setDialog(true)}>
              Créer une planète
            </button>
          </div>
        )}
        <div className="zoom">
          <button onClick={() => renderer?.zoomBy(1.25)} title="Zoom avant">
            +
          </button>
          <button onClick={() => renderer?.zoomBy(0.8)} title="Zoom arrière">
            −
          </button>
          <button onClick={() => renderer?.resetView()} title="Vue d'ensemble">
            ⌂
          </button>
        </div>
        {(mode === "biome" || mode === "natural") && (
          <div className="biome-legend">
            {BIOMES.map((b) => (
              <span key={b.name}>
                <i style={{ background: `#${b.color.toString(16).padStart(6, "0")}` }} />
                {b.name}
              </span>
            ))}
          </div>
        )}
      </div>

      <aside className="side">
        <div className="tabs">
          <button className={panel === "stats" ? "on" : ""} onClick={() => setPanel("stats")}>
            Statistiques
          </button>
          <button className={panel === "events" ? "on" : ""} onClick={() => setPanel("events")}>
            Événements
          </button>
          <button className={panel === "record" ? "on" : ""} onClick={() => setPanel("record")}>
            Enregistrement
          </button>
        </div>

        {panel === "stats" && (
          <div className="panel">
            {sel && (
              <section className="card">
                <h3>
                  Individu #{selected}
                  <button className="link" onClick={() => setSelected(null)}>
                    ✕
                  </button>
                </h3>
                {sel.gone ? (
                  <p className="muted">Mort ou hors de vue.</p>
                ) : (
                  <>
                    <p>
                      <i className="swatch" style={{ background: speciesCss(sel.species) }} /> Espèce {sel.species} · énergie{" "}
                      {Math.round(sel.energy * 100)} % · hexagone {sel.hex}
                    </p>
                    <GeneBars genes={sel.genes} color={speciesCss(sel.species)} />
                    <DnaPanel id={selected!} tick={status?.tick ?? 0} />
                  </>
                )}
              </section>
            )}
            <section>
              <h3>Population par régime</h3>
              <LineChart
                x={series.tick}
                xLabel="tick"
                height={170}
                stacked
                series={[
                  { key: "h", label: DIET_LABELS[0], color: DIET_COLORS[0], values: series.herbivores },
                  { key: "o", label: DIET_LABELS[1], color: DIET_COLORS[1], values: series.omnivores },
                  { key: "c", label: DIET_LABELS[2], color: DIET_COLORS[2], values: series.carnivores },
                ]}
              />
            </section>
            <section>
              <h3>Biomasse végétale (% de la capacité)</h3>
              <LineChart x={series.tick} xLabel="tick" height={110} yMin={0} series={[{ key: "b", label: "Biomasse", color: DIET_COLORS[0], values: series.biomass }]} />
            </section>
            {frame && (
              <section className="kv">
                <div>
                  <small>Température moyenne</small>
                  <b>{frame.meanTemperature.toFixed(1)} °C</b>
                </div>
                <div>
                  <small>Facteur saisonnier (−1 … 1)</small>
                  <b>{frame.season.toFixed(2)}</b>
                </div>
                <div>
                  <small>Naissances</small>
                  <b>{fmt(frame.counters.births)}</b>
                </div>
                <div>
                  <small>Morts : faim / âge / prédation</small>
                  <b>
                    {fmt(frame.counters.deathsStarvation)} / {fmt(frame.counters.deathsOldAge)} / {fmt(frame.counters.deathsPredation)}
                  </b>
                </div>
              </section>
            )}
            <section>
              <h3>Espèces vivantes ({frame?.speciesAlive ?? 0})</h3>
              <table className="species">
                <thead>
                  <tr>
                    <th />
                    <th>id</th>
                    <th>mère</th>
                    <th>effectif</th>
                    <th>taille</th>
                    <th>vitesse</th>
                    <th>régime</th>
                    <th>camo.</th>
                  </tr>
                </thead>
                <tbody>
                  {topSpecies.map((s) => (
                    <tr key={s.id}>
                      <td>
                        <i className="swatch" style={{ background: speciesCss(s.id) }} />
                      </td>
                      <td>{s.id}</td>
                      <td>{s.parent ?? "–"}</td>
                      <td>{fmt(s.count)}</td>
                      <td>{s.genes[0].toFixed(2)}</td>
                      <td>{s.genes[1].toFixed(2)}</td>
                      <td>{s.genes[3].toFixed(2)}</td>
                      <td>{s.genes[7].toFixed(2)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
              <p className="muted">Cliquer sur un individu dans la vue pour voir ses gènes.</p>
            </section>
          </div>
        )}

        {panel === "events" && (
          <div className="panel">
            <section>
              <h3>Changement climatique</h3>
              <p className="muted">Écart de température appliqué à toute la planète (°C). Actuel : {fmt(frame?.globalOffset ?? 0, 1)} °C.</p>
              <div className="row">
                <input type="range" min={-15} max={15} step={0.5} value={offset} onChange={(e) => setOffset(Number(e.target.value))} />
                <b>{offset > 0 ? "+" : ""}{offset.toFixed(1)} °C</b>
              </div>
              <div className="row">
                <button disabled={!has} onClick={() => run("temperature", { offset })}>
                  Appliquer
                </button>
                <button disabled={!has} onClick={() => { setOffset(-8); void run("temperature", { offset: -8 }); }}>
                  Glaciation (−8 °C)
                </button>
                <button disabled={!has} onClick={() => { setOffset(6); void run("temperature", { offset: 6 }); }}>
                  Réchauffement (+6 °C)
                </button>
              </div>
            </section>
            <section>
              <h3>Catastrophe</h3>
              <p className="muted">Tue chaque individu avec cette probabilité et détruit la même fraction de la végétation.</p>
              <div className="row">
                <input type="range" min={0.05} max={0.95} step={0.05} value={catFrac} onChange={(e) => setCatFrac(Number(e.target.value))} />
                <b>{Math.round(catFrac * 100)} %</b>
              </div>
              <button disabled={!has} className="danger" onClick={() => run("catastrophe", { fraction: catFrac })}>
                Déclencher
              </button>
            </section>
          </div>
        )}

        {panel === "record" && (
          <div className="panel">
            <section>
              <h3>Enregistrer ce run</h3>
              <p className="muted">
                Écrit une sauvegarde complète (toutes les 5 000 ticks et à chaque pause) et un historique échantillonné tous les
                100 ticks dans le dossier choisi. Le run peut être fermé, rouvert et analysé.
              </p>
              {status?.recording ? (
                <>
                  <p>
                    Enregistrement dans <code>{status.recording}</code>
                  </p>
                  <div className="row">
                    <button onClick={() => run("stop_record")}>Arrêter l'enregistrement</button>
                    <button onClick={() => onAnalyze(status.recording!)}>Analyser</button>
                  </div>
                </>
              ) : (
                <div className="row">
                  <input placeholder="dossier du run" value={recordDir} onChange={(e) => setRecordDir(e.target.value)} />
                  <button onClick={async () => setRecordDir((await pickDirectory("Dossier du run", recordDir)) ?? recordDir)}>…</button>
                  <button disabled={!has || !recordDir} className="primary" onClick={() => run("record", { dir: recordDir })}>
                    Enregistrer
                  </button>
                </div>
              )}
            </section>
            <section>
              <h3>Rouvrir un run</h3>
              <p className="muted">Recharge la dernière sauvegarde d'un dossier de run et continue l'enregistrement.</p>
              <button
                onClick={async () => {
                  const d = await pickDirectory("Ouvrir un run");
                  if (d && (await run("open", { dir: d }))) setSelected(null);
                }}
              >
                Ouvrir un dossier de run…
              </button>
            </section>
            {status?.error && <p className="error">{status.error}</p>}
          </div>
        )}
      </aside>

      {dialog && (
        <NewWorldDialog current={status?.params ?? null} seed={status?.seed ?? 1} onCreate={create} onClose={() => setDialog(false)} />
      )}
    </div>
  );
}

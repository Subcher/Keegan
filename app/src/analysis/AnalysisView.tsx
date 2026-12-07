// Analyse après coup d'un run enregistré : courbes par espèce, arbre
// phylogénétique, distributions de gènes, cartes de chaleur, événements, export.

import { useCallback, useEffect, useMemo, useState } from "react";
import { callBytes, callJson, errorText, pickDirectory } from "../backend/api";
import { decodeMap, decodePlanet, type MapData, type PlanetData } from "../backend/snapshot";
import { TRAIT_LABELS } from "../backend/types";
import { GeneBars } from "../ui/GeneBars";
import { LineChart, type Series } from "../ui/LineChart";
import { DIET_COLORS, DIET_LABELS, OTHER, fmt, speciesSlots } from "../ui/palette";
import { HexHeatmap } from "./HexHeatmap";
import { PhyloTree } from "./PhyloTree";
import { TraitHeatmap } from "./TraitHeatmap";
import { nearestIndex, speciesSeries, topSpecies, type HistoryView } from "./types";

const EVENT_LABELS = { founded: "fondation", split: "scission", extinct: "extinction" };

export function AnalysisView({ dir, onDir }: { dir: string; onDir: (d: string) => void }) {
  const [h, setH] = useState<HistoryView | null>(null);
  const [planet, setPlanet] = useState<PlanetData | null>(null);
  const [mapIdx, setMapIdx] = useState(0);
  const [map, setMap] = useState<MapData | null>(null);
  const [mapKind, setMapKind] = useState<"density" | "biomass">("density");
  const [trait, setTrait] = useState(0);
  const [selected, setSelected] = useState<number | null>(null);
  const [marker, setMarker] = useState<number | null>(null);
  const [popMode, setPopMode] = useState<"species" | "diet">("species");
  const [loading, setLoading] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const [exported, setExported] = useState<string[] | null>(null);

  const load = useCallback(async (d: string) => {
    if (!d) return;
    setLoading(true);
    setErr(null);
    setExported(null);
    try {
      const view = await callJson<HistoryView>("history", { dir: d });
      const p = decodePlanet(await callBytes("history_planet", { dir: d }));
      setH(view);
      setPlanet(p);
      setSelected(null);
      setMarker(null);
      setMapIdx(Math.max(0, view.maps.length - 1));
    } catch (e) {
      setErr(errorText(e));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load(dir);
  }, [dir, load]);

  useEffect(() => {
    if (!h || !h.maps.length) {
      setMap(null);
      return;
    }
    let alive = true;
    callBytes("history_map", { dir, index: mapIdx })
      .then((b) => alive && setMap(decodeMap(b)))
      .catch((e) => alive && setErr(errorText(e)));
    return () => {
      alive = false;
    };
  }, [h, dir, mapIdx]);

  const ticks = h?.samples.tick ?? [];
  const end = ticks.length ? ticks[ticks.length - 1] : 0;
  const top = useMemo(() => (h ? topSpecies(h, 8) : []), [h]);
  const colors = useMemo(() => speciesSlots(top), [top]);

  const popSeries: Series[] = useMemo(() => {
    if (!h) return [];
    if (popMode === "diet") {
      return [
        { key: "h", label: DIET_LABELS[0], color: DIET_COLORS[0], values: h.samples.herbivores },
        { key: "o", label: DIET_LABELS[1], color: DIET_COLORS[1], values: h.samples.omnivores },
        { key: "c", label: DIET_LABELS[2], color: DIET_COLORS[2], values: h.samples.carnivores },
      ];
    }
    const ids = [...colors.keys()];
    const out: Series[] = ids.map((id) => ({ key: `s${id}`, label: `sp${id}`, color: colors.get(id)!, values: speciesSeries(h, id) }));
    if (h.species.length > ids.length) {
      const others = h.species_counts.map((row) => row.reduce((a, [s, c]) => a + (colors.has(s) ? 0 : c), 0));
      out.push({ key: "other", label: "Autres", color: OTHER, values: others });
    }
    return out;
  }, [h, popMode, colors]);

  const pick = (t: number) => {
    setMarker(t);
    if (h && h.maps.length) setMapIdx(nearestIndex(h.maps, t));
  };

  const sel = h && selected !== null ? h.species.find((s) => s.id === selected) : null;

  const open = async () => {
    const d = await pickDirectory("Ouvrir un run enregistré", dir);
    if (d) onDir(d);
  };

  const exportCsv = async () => {
    try {
      setExported(await callJson<string[]>("export", { dir }));
    } catch (e) {
      setErr(errorText(e));
    }
  };

  return (
    <div className="analysis">
      <div className="toolbar">
        <button className="primary" onClick={open}>
          Ouvrir un run…
        </button>
        <button disabled={!dir || loading} onClick={() => load(dir)}>
          Recharger
        </button>
        <button disabled={!h} onClick={exportCsv}>
          Exporter CSV + Newick
        </button>
        <span className="sep" />
        {h ? (
          <span className="muted">
            <code>{dir}</code> · graine {h.seed} · {fmt(end)} ticks · {ticks.length} échantillons · {h.species.length} espèces ·{" "}
            {h.maps.length} cartes
          </span>
        ) : (
          <span className="muted">{loading ? "Chargement…" : "Aucun run chargé. Enregistrez un run dans l'onglet Simulation, ou ouvrez un dossier."}</span>
        )}
      </div>
      {err && <p className="error pad">{err}</p>}
      {exported && (
        <p className="pad muted">
          Fichiers écrits : {exported.map((f) => <code key={f}>{f} </code>)}
        </p>
      )}
      {h && (
        <div className="cards">
          <section className="card span2">
            <h3>
              Population
              <span className="seg">
                <button className={popMode === "species" ? "on" : ""} onClick={() => setPopMode("species")}>
                  par espèce
                </button>
                <button className={popMode === "diet" ? "on" : ""} onClick={() => setPopMode("diet")}>
                  par régime
                </button>
              </span>
            </h3>
            <LineChart x={ticks} xLabel="tick" height={240} series={popSeries} marker={marker} onPickX={pick} stacked={popMode === "diet"} yMin={0} />
            {popMode === "species" && <p className="muted">Les 8 espèces au plus grand effectif maximal ; les autres sont regroupées.</p>}
          </section>

          <section className="card span2">
            <h3>Arbre phylogénétique</h3>
            <div className="tree-row">
              <PhyloTree species={h.species} end={end} colors={colors} selected={selected} onSelect={setSelected} marker={marker} />
              <div className="tree-side">
                {sel ? (
                  <>
                    <h4>Espèce {sel.id}</h4>
                    <p className="muted">
                      {sel.parent === null ? "Fondatrice" : `Issue de sp${sel.parent}`} · née au tick {fmt(sel.born)} ·{" "}
                      {sel.extinct === null ? "vivante" : `éteinte au tick ${fmt(sel.extinct)}`} · effectif max {fmt(sel.peak)}
                    </p>
                    <p className="muted">Génome moyen (dernier recensement) :</p>
                    <GeneBars genes={sel.centroid} color={colors.get(sel.id) ?? OTHER} />
                    <LineChart x={ticks} xLabel="tick" height={110} yMin={0} series={[{ key: "p", label: `Effectif sp${sel.id}`, color: colors.get(sel.id) ?? OTHER, values: speciesSeries(h, sel.id) }]} />
                  </>
                ) : (
                  <p className="muted">Cliquer sur une espèce de l'arbre pour voir son génome moyen et son effectif.</p>
                )}
              </div>
            </div>
          </section>

          <section className="card">
            <h3>
              Distribution d'un gène
              <select value={trait} onChange={(e) => setTrait(Number(e.target.value))}>
                {h.traits.map((t, k) => (
                  <option key={t} value={k}>
                    {TRAIT_LABELS[t] ?? t}
                  </option>
                ))}
              </select>
            </h3>
            <TraitHeatmap ticks={ticks} hist={h.histograms[trait]} marker={marker} onPickX={pick} />
            <p className="muted">Valeur normalisée du gène (0 à 1) ; plus clair = plus d'individus.</p>
          </section>

          <section className="card">
            <h3>Climat et végétation</h3>
            <LineChart x={ticks} xLabel="tick" height={110} series={[{ key: "t", label: "Température moyenne (°C)", color: DIET_COLORS[1], values: h.samples.mean_temperature }]} marker={marker} onPickX={pick} />
            <LineChart
              x={ticks}
              xLabel="tick"
              height={110}
              yMin={0}
              series={[{ key: "b", label: "Biomasse (% capacité)", color: DIET_COLORS[0], values: h.samples.biomass.map((b, i) => (100 * b) / Math.max(1e-9, h.samples.biomass_capacity[i])) }]}
              marker={marker}
              onPickX={pick}
            />
          </section>

          <section className="card">
            <h3>
              Carte
              <span className="seg">
                <button className={mapKind === "density" ? "on" : ""} onClick={() => setMapKind("density")}>
                  densité
                </button>
                <button className={mapKind === "biomass" ? "on" : ""} onClick={() => setMapKind("biomass")}>
                  biomasse
                </button>
              </span>
            </h3>
            {h.maps.length && planet && map ? (
              <>
                <div className="row">
                  <input type="range" min={0} max={h.maps.length - 1} value={mapIdx} onChange={(e) => setMapIdx(Number(e.target.value))} style={{ flex: 1 }} />
                  <b>tick {fmt(map.tick)}</b>
                </div>
                <HexHeatmap planet={planet} map={map} kind={mapKind} />
              </>
            ) : (
              <p className="muted">Aucune carte enregistrée.</p>
            )}
          </section>

          <section className="card">
            <h3>Événements ({h.events.length})</h3>
            <div className="events">
              <table className="species">
                <thead>
                  <tr>
                    <th>tick</th>
                    <th>événement</th>
                    <th>espèce</th>
                    <th>mère</th>
                  </tr>
                </thead>
                <tbody>
                  {h.events.map((e, k) => (
                    <tr
                      key={k}
                      className={`clickable ${selected === e.species ? "sel" : ""}`}
                      onClick={() => {
                        pick(e.tick);
                        setSelected(e.species);
                      }}
                    >
                      <td>{fmt(e.tick)}</td>
                      <td>{EVENT_LABELS[e.kind]}</td>
                      <td>sp{e.species}</td>
                      <td>{e.parent === null ? "–" : `sp${e.parent}`}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </section>
        </div>
      )}
    </div>
  );
}

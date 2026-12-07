// Création d'une planète : préréglage, graine, réglages principaux et éditeur complet.

import { useEffect, useState } from "react";
import { callJson, errorText } from "../backend/api";
import type { ParamDocs, Preset, SimParams } from "../backend/types";
import { ParamsEditor } from "./ParamsEditor";

interface Props {
  current: SimParams | null;
  seed: number;
  onCreate: (seed: number, params: SimParams) => Promise<boolean>;
  onClose: () => void;
}

const clone = <T,>(x: T): T => JSON.parse(JSON.stringify(x));

export function NewWorldDialog({ current, seed: seed0, onCreate, onClose }: Props) {
  const [presets, setPresets] = useState<Preset[]>([]);
  const [defaults, setDefaults] = useState<SimParams | null>(null);
  const [docs, setDocs] = useState<ParamDocs>({});
  const [params, setParams] = useState<SimParams | null>(current ? clone(current) : null);
  const [seed, setSeed] = useState(String(seed0 || 1));
  const [preset, setPreset] = useState("");
  const [advanced, setAdvanced] = useState(false);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    Promise.all([callJson<Preset[]>("presets"), callJson<SimParams>("default_params"), callJson<ParamDocs>("param_docs")])
      .then(([p, d, docs]) => {
        setPresets(p);
        setDefaults(d);
        setDocs(docs);
        setParams((cur) => cur ?? clone(d));
      })
      .catch((e) => setErr(errorText(e)));
  }, []);

  if (!params || !defaults) {
    return (
      <div className="modal-back">
        <div className="modal">{err ?? "Chargement…"}</div>
      </div>
    );
  }

  const choose = (key: string) => {
    setPreset(key);
    const p = presets.find((x) => x.key === key);
    if (p) {
      setParams(clone(p.params));
      setSeed(String(p.seed));
    }
  };
  const upd = (sec: keyof SimParams, field: string, v: number | boolean | string) =>
    setParams({ ...params, [sec]: { ...params[sec], [field]: v } });
  const num = (sec: keyof SimParams, field: string, label: string, step = 1, title?: string) => (
    <label className="field" title={title ?? docs[sec]?.[field]}>
      <span>{label}</span>
      <input
        type="number"
        step={step}
        value={String(params[sec][field])}
        onChange={(e) => e.target.value !== "" && upd(sec, field, Number(e.target.value))}
      />
    </label>
  );

  const create = async () => {
    const s = seed.trim();
    if (!/^\d+$/.test(s)) {
      setErr("La graine doit être un entier positif.");
      return;
    }
    setBusy(true);
    setErr(null);
    const ok = await onCreate(Number(s), params);
    setBusy(false);
    if (ok) onClose();
  };

  return (
    <div className="modal-back" onClick={onClose}>
      <div className="modal wide" onClick={(e) => e.stopPropagation()}>
        <h2>Nouvelle planète</h2>
        <div className="presets">
          {presets.map((p) => (
            <button key={p.key} className={`preset ${preset === p.key ? "on" : ""}`} onClick={() => choose(p.key)}>
              <b>{p.name}</b>
              <span>{p.description}</span>
            </button>
          ))}
        </div>
        <div className="grid2">
          <label className="field" title="Graine du générateur : même graine + mêmes paramètres = même histoire.">
            <span>Graine</span>
            <span className="row">
              <input value={seed} onChange={(e) => setSeed(e.target.value)} />
              <button onClick={() => setSeed(String(Math.floor(Math.random() * 1e9)))} title="Graine aléatoire">
                🎲
              </button>
            </span>
          </label>
          {num("world", "width", "Largeur (hexagones)")}
          {num("world", "height", "Hauteur (hexagones)")}
          <label className="field" title={docs.world?.wrap_x}>
            <span>Bouclage horizontal</span>
            <input type="checkbox" checked={params.world.wrap_x} onChange={(e) => upd("world", "wrap_x", e.target.checked)} />
          </label>
          <label className="field" title={docs.climate?.mode}>
            <span>Climat</span>
            <select value={params.climate.mode} onChange={(e) => upd("climate", "mode", e.target.value)}>
              <option value="fixed">fixe</option>
              <option value="seasonal">saisonnier</option>
              <option value="drift">dérivant</option>
            </select>
          </label>
          {num("creatures", "initial_count", "Individus initiaux")}
          {num("creatures", "initial_carnivore_fraction", "Fraction de carnivores", 0.01)}
          {num("creatures", "max_population", "Plafond de population")}
        </div>
        <button className="link" onClick={() => setAdvanced(!advanced)}>
          {advanced ? "▾" : "▸"} Tous les paramètres (documentés)
        </button>
        {advanced && <ParamsEditor value={params} defaults={defaults} docs={docs} onChange={setParams} />}
        {err && <p className="error">{err}</p>}
        <div className="actions">
          <button onClick={() => setParams(clone(defaults))}>Paramètres par défaut</button>
          <span className="grow" />
          <button onClick={onClose}>Annuler</button>
          <button className="primary" disabled={busy} onClick={create}>
            {busy ? "Génération…" : "Créer la planète"}
          </button>
        </div>
      </div>
    </div>
  );
}

// Éditeur de paramètres généré à partir des valeurs par défaut du cœur ; chaque
// champ affiche sa documentation (nom, unité, défaut, effet), extraite de params.rs.

import { useState } from "react";
import type { ParamDocs, SimParams } from "../backend/types";

const SECTION_LABELS: Record<string, string> = {
  world: "Planète",
  climate: "Climat",
  plants: "Végétation",
  creatures: "Créatures",
  behavior: "Comportement",
  species: "Espèces",
};

const ENUMS: Record<string, string[]> = {
  "climate.mode": ["fixed", "seasonal", "drift"],
};

interface Props {
  value: SimParams;
  defaults: SimParams;
  docs: ParamDocs;
  onChange: (p: SimParams) => void;
}

export function ParamsEditor({ value, defaults, docs, onChange }: Props) {
  const [open, setOpen] = useState<string>("world");
  const [filter, setFilter] = useState("");
  const sections = Object.keys(defaults) as (keyof SimParams)[];
  const set = (sec: keyof SimParams, field: string, v: number | boolean | string) => {
    onChange({ ...value, [sec]: { ...value[sec], [field]: v } });
  };
  const q = filter.trim().toLowerCase();
  return (
    <div className="params">
      <input
        className="search"
        placeholder="Filtrer les paramètres…"
        value={filter}
        onChange={(e) => setFilter(e.target.value)}
      />
      {sections.map((sec) => {
        const fields = Object.keys(defaults[sec]).filter(
          (f) => !q || f.includes(q) || (docs[sec]?.[f] ?? "").toLowerCase().includes(q),
        );
        if (q && fields.length === 0) return null;
        const expanded = q !== "" || open === sec;
        return (
          <section key={sec}>
            <h4 onClick={() => setOpen(open === sec ? "" : sec)} className="clickable">
              {expanded ? "▾" : "▸"} {SECTION_LABELS[sec] ?? sec}
            </h4>
            {expanded &&
              fields.map((f) => {
                const def = defaults[sec][f];
                const cur = value[sec][f];
                const changed = cur !== def;
                const id = `${sec}.${f}`;
                let input;
                if (ENUMS[id]) {
                  input = (
                    <select value={String(cur)} onChange={(e) => set(sec, f, e.target.value)}>
                      {ENUMS[id].map((o) => (
                        <option key={o}>{o}</option>
                      ))}
                    </select>
                  );
                } else if (typeof def === "boolean") {
                  input = <input type="checkbox" checked={Boolean(cur)} onChange={(e) => set(sec, f, e.target.checked)} />;
                } else {
                  input = (
                    <input
                      type="number"
                      step="any"
                      value={String(cur)}
                      onChange={(e) => {
                        const v = Number(e.target.value);
                        if (e.target.value !== "" && isFinite(v)) set(sec, f, v);
                      }}
                    />
                  );
                }
                return (
                  <div key={f} className={`param ${changed ? "changed" : ""}`}>
                    <label htmlFor={id}>
                      <code>{f}</code>
                      {changed && (
                        <button className="link" title="Revenir au défaut" onClick={() => set(sec, f, def)}>
                          ↺
                        </button>
                      )}
                    </label>
                    {input}
                    <p className="doc">{docs[sec]?.[f]}</p>
                  </div>
                );
              })}
          </section>
        );
      })}
    </div>
  );
}

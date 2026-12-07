// Boucle d'interrogation du cœur : images (~30 Hz), état (~4 Hz), planète à chaque
// nouveau monde. Les images vont directement au moteur de rendu ; React n'est
// rafraîchi qu'à quelques hertz pour les panneaux.

import { useCallback, useEffect, useRef, useState } from "react";
import { callBytes, callJson, errorText } from "./api";
import { decodeFrame, decodePlanet, type FrameData, type PlanetData } from "./snapshot";
import type { Status } from "./types";

export interface LiveSeries {
  tick: number[];
  population: number[];
  herbivores: number[];
  omnivores: number[];
  carnivores: number[];
  biomass: number[];
  species: number[];
}

const MAX_POINTS = 800;

function emptySeries(): LiveSeries {
  return { tick: [], population: [], herbivores: [], omnivores: [], carnivores: [], biomass: [], species: [] };
}

export interface Simulation {
  status: Status | null;
  planet: PlanetData | null;
  frame: FrameData | null;
  series: LiveSeries;
  error: string | null;
  setError: (e: string | null) => void;
  /** Appel avec gestion d'erreur ; renvoie false en cas d'échec. */
  run: (name: string, args?: Record<string, unknown>) => Promise<boolean>;
  subscribe: (f: (frame: FrameData, planet: PlanetData) => void) => () => void;
}

export function useSimulation(): Simulation {
  const [status, setStatus] = useState<Status | null>(null);
  const [planet, setPlanet] = useState<PlanetData | null>(null);
  const [frame, setFrame] = useState<FrameData | null>(null);
  const [series, setSeries] = useState<LiveSeries>(emptySeries);
  const [error, setError] = useState<string | null>(null);
  const planetRef = useRef<PlanetData | null>(null);
  const frameRef = useRef<FrameData | null>(null);
  const seriesRef = useRef<LiveSeries>(emptySeries());
  const listeners = useRef(new Set<(f: FrameData, p: PlanetData) => void>());
  const seen = useRef(0);

  const refreshStatus = useCallback(async () => {
    try {
      setStatus(await callJson<Status>("status"));
    } catch (e) {
      setError(errorText(e));
    }
  }, []);

  const run = useCallback(
    async (name: string, args?: Record<string, unknown>) => {
      try {
        await callJson(name, args);
        await refreshStatus();
        return true;
      } catch (e) {
        setError(errorText(e));
        return false;
      }
    },
    [refreshStatus],
  );

  useEffect(() => {
    let alive = true;
    let inflight = false;
    let lastFrameAt = 0;
    let lastUi = 0;
    let lastStatus = 0;
    let raf = 0;

    const fetchFrame = async () => {
      inflight = true;
      try {
        const f = decodeFrame(await callBytes("frame", { seen: seen.current }));
        if (f && alive) {
          seen.current = f.seq;
          if (!planetRef.current || planetRef.current.generation !== f.generation) {
            const p = decodePlanet(await callBytes("planet"));
            if (p && p.generation === f.generation) {
              planetRef.current = p;
              seriesRef.current = emptySeries();
              setPlanet(p);
            }
          }
          const p = planetRef.current;
          if (p && p.generation === f.generation) {
            frameRef.current = f;
            for (const l of listeners.current) l(f, p);
            const s = seriesRef.current;
            const lastTick = s.tick.length ? s.tick[s.tick.length - 1] : -1;
            if (f.tick < lastTick) seriesRef.current = emptySeries();
            if (f.tick !== lastTick) {
              const t = seriesRef.current;
              t.tick.push(f.tick);
              t.population.push(f.population);
              t.herbivores.push(f.herbivores);
              t.omnivores.push(f.omnivores);
              t.carnivores.push(f.carnivores);
              t.biomass.push(f.biomassCapacity > 0 ? (100 * f.biomass) / f.biomassCapacity : 0);
              t.species.push(f.speciesAlive);
              if (t.tick.length > MAX_POINTS) {
                for (const k of Object.keys(t) as (keyof LiveSeries)[]) t[k] = t[k].filter((_, i) => i % 2 === 0);
              }
            }
          }
        }
      } catch (e) {
        if (alive) setError(errorText(e));
      } finally {
        inflight = false;
      }
    };

    const loop = (now: number) => {
      raf = requestAnimationFrame(loop);
      if (!inflight && now - lastFrameAt >= 33) {
        lastFrameAt = now;
        void fetchFrame();
      }
      if (now - lastStatus >= 250) {
        lastStatus = now;
        void refreshStatus();
      }
      if (now - lastUi >= 200 && frameRef.current) {
        lastUi = now;
        setFrame(frameRef.current);
        const s = seriesRef.current;
        setSeries({ ...s });
      }
    };
    raf = requestAnimationFrame(loop);
    return () => {
      alive = false;
      cancelAnimationFrame(raf);
    };
  }, [refreshStatus]);

  const subscribe = useCallback((f: (frame: FrameData, planet: PlanetData) => void) => {
    listeners.current.add(f);
    if (frameRef.current && planetRef.current) f(frameRef.current, planetRef.current);
    return () => {
      listeners.current.delete(f);
    };
  }, []);

  return { status, planet, frame, series, error, setError, run, subscribe };
}

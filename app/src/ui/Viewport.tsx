// Canevas WebGL : relie le moteur de rendu aux images reçues.

import { useEffect, useRef } from "react";
import type { Simulation } from "../backend/useSimulation";
import type { PlanetData } from "../backend/snapshot";
import { WorldRenderer, type ColorMode, type PickInfo } from "../render/WorldRenderer";

interface Props {
  sim: Simulation;
  mode: ColorMode;
  selectedId: number | null;
  onPick: (p: PickInfo | null) => void;
  onRenderer?: (r: WorldRenderer | null) => void;
}

export function Viewport({ sim, mode, selectedId, onPick, onRenderer }: Props) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const renderer = useRef<WorldRenderer | null>(null);
  const pickRef = useRef(onPick);
  pickRef.current = onPick;

  useEffect(() => {
    const r = new WorldRenderer(canvas.current!);
    renderer.current = r;
    r.onPick = (p) => pickRef.current(p);
    onRenderer?.(r);
    // Accès pour les mesures automatisées (tests de performance du rendu).
    (window as unknown as { __keeganRenderer?: WorldRenderer }).__keeganRenderer = r;
    let planet: PlanetData | null = null;
    const unsub = sim.subscribe((f, p) => {
      if (p !== planet) {
        planet = p;
        r.setPlanet(p);
      }
      r.setFrame(f);
    });
    return () => {
      unsub();
      onRenderer?.(null);
      r.dispose();
      renderer.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sim.subscribe]);

  useEffect(() => renderer.current?.setColorMode(mode), [mode]);
  useEffect(() => renderer.current?.setSelected(selectedId), [selectedId]);

  return <canvas ref={canvas} className="viewport" />;
}

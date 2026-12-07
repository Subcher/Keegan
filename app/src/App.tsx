import { useEffect, useState } from "react";
import { useSimulation } from "./backend/useSimulation";
import { AnalysisView } from "./analysis/AnalysisView";
import { CompareView } from "./analysis/CompareView";
import { LiveView } from "./ui/LiveView";

type Tab = "live" | "analysis" | "compare";

export function App() {
  const sim = useSimulation();
  const [tab, setTab] = useState<Tab>("live");
  const [runDir, setRunDir] = useState("");

  // Espace : lecture / pause.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement;
      if (e.code === "Space" && !["INPUT", "SELECT", "TEXTAREA"].includes(t.tagName) && sim.status?.has_world) {
        e.preventDefault();
        void sim.run(sim.status.playing ? "pause" : "play");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [sim]);

  return (
    <div className="app">
      <header>
        <h1>Keegan</h1>
        <nav>
          <button className={tab === "live" ? "on" : ""} onClick={() => setTab("live")}>
            Simulation
          </button>
          <button className={tab === "analysis" ? "on" : ""} onClick={() => setTab("analysis")}>
            Analyse
          </button>
          <button className={tab === "compare" ? "on" : ""} onClick={() => setTab("compare")}>
            Comparaison
          </button>
        </nav>
      </header>
      <main>
        {/* La vue en direct reste montée pour garder le rendu 3D. */}
        <div style={{ display: tab === "live" ? "contents" : "none" }}>
          <LiveView
            sim={sim}
            onAnalyze={(d) => {
              setRunDir(d);
              setTab("analysis");
            }}
          />
        </div>
        {tab === "analysis" && <AnalysisView dir={runDir} onDir={setRunDir} />}
        {tab === "compare" && <CompareView />}
      </main>
      {sim.error && (
        <div className="toast" role="alert">
          {sim.error}
          <button className="link" onClick={() => sim.setError(null)}>
            ✕
          </button>
        </div>
      )}
    </div>
  );
}

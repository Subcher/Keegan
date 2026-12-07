import { useEffect } from "react";
import { useSimulation } from "./backend/useSimulation";
import { LiveView } from "./ui/LiveView";

export function App() {
  const sim = useSimulation();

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
          <button className="on">Simulation</button>
        </nav>
      </header>
      <main>
        <LiveView sim={sim} onAnalyze={() => undefined} />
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

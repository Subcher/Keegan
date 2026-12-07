// Transport vers le cœur : Tauri (`invoke("call")`) dans l'application, HTTP vers
// `keegan-serve` dans un navigateur. Toutes les réponses sont des octets : JSON
// UTF-8 ou format binaire (voir snapshot.ts).

type Args = Record<string, unknown> | undefined;

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export const inTauri = typeof window !== "undefined" && !!window.__TAURI_INTERNALS__;

function httpBase(): string {
  const q = new URLSearchParams(window.location.search).get("api");
  if (q) return q.replace(/\/$/, "");
  const env = import.meta.env.VITE_KEEGAN_API as string | undefined;
  if (env) return env.replace(/\/$/, "");
  // Servi par keegan-serve lui-même.
  return window.location.origin;
}

let tauriInvoke: ((cmd: string, args: Record<string, unknown>) => Promise<unknown>) | null = null;

async function rawCall(name: string, args?: Args): Promise<ArrayBuffer> {
  if (inTauri) {
    if (!tauriInvoke) tauriInvoke = (await import("@tauri-apps/api/core")).invoke;
    const r = await tauriInvoke("call", { name, args: args ?? null });
    if (r instanceof ArrayBuffer) return r;
    if (ArrayBuffer.isView(r)) return r.buffer.slice(r.byteOffset, r.byteOffset + r.byteLength) as ArrayBuffer;
    if (Array.isArray(r)) return new Uint8Array(r).buffer;
    throw new Error("réponse inattendue");
  }
  const res = await fetch(`${httpBase()}/api/${name}`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify(args ?? null),
  });
  if (!res.ok) throw new Error(await res.text());
  return res.arrayBuffer();
}

const decoder = new TextDecoder();

export async function callBytes(name: string, args?: Args): Promise<ArrayBuffer> {
  return rawCall(name, args);
}

export async function callJson<T = unknown>(name: string, args?: Args): Promise<T> {
  const buf = await rawCall(name, args);
  return JSON.parse(decoder.decode(buf)) as T;
}

/** Choix d'un dossier : dialogue natif dans Tauri, saisie de chemin sinon. */
export async function pickDirectory(title: string, initial = ""): Promise<string | null> {
  if (inTauri) {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const r = await open({ directory: true, title, defaultPath: initial || undefined });
    return typeof r === "string" ? r : null;
  }
  const r = window.prompt(`${title} (chemin sur la machine du serveur)`, initial);
  return r && r.trim() ? r.trim() : null;
}

export function errorText(e: unknown): string {
  if (e instanceof Error) return e.message;
  return String(e);
}

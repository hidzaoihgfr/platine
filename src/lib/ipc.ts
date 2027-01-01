import { invoke } from "@tauri-apps/api/core";

interface Internals {
  convertFileSrc(path: string, protocol: string): string;
}
const internals = (window as unknown as { __TAURI_INTERNALS__?: Internals }).__TAURI_INTERNALS__;

/** Faux dans un simple navigateur : c'est ainsi que les essais pilotent l'écran, avec le vrai cœur derrière. */
export const isTauri = !!internals;

/** Demande quelque chose au cœur. Une erreur est toujours une phrase à montrer. */
export async function call<T = void>(name: string, args: Record<string, unknown> = {}): Promise<T> {
  if (isTauri) return invoke<T>("core", { name, args });
  const r = await fetch(`/commande/${name}`, { method: "POST", body: JSON.stringify(args) });
  const answer = (await r.json()) as { ok: T } | { error: string };
  if ("error" in answer) throw answer.error;
  return answer.ok;
}

let line: Promise<unknown> = Promise.resolve();
/** Pour tout ce qui s'enregistre : chaque demande attend la précédente. Deux changements très rapprochés ne peuvent pas s'écrire à l'envers. */
export function write<T = void>(name: string, args: Record<string, unknown> = {}): Promise<T> {
  const job = line.then(() => call<T>(name, args));
  line = job.catch(() => {});
  return job;
}
/** Quand tout ce qui était demandé est enregistré. */
export const written = () => line;

// « http://musique.localhost/ » sous Windows, « musique://localhost/ » ailleurs.
const media = internals ? internals.convertFileSrc("", "musique") : "/musique/";

export const soundUrl = (id: number) => `${media}audio/${id}`;
/** La petite suffit aux lignes des listes, la grande sert aux albums. */
export const pictureUrl = (name: string, small = false) => `${media}pochette/${name}${small ? "-p" : ""}`;

export const message = (e: unknown) => (typeof e === "string" ? e : e instanceof Error ? e.message : "Quelque chose n’a pas marché.");

/** La file d'attente. Rien ici ne joue de son : que des listes, faciles à vérifier. */
export interface Entry {
  /** Unique dans la file : le même morceau peut y être deux fois. */
  key: number;
  id: number;
}

/** D'où vient la file : ce que « reprendre » rouvre. */
export interface Source {
  kind: "album" | "artist" | "playlist" | "favorites" | "library" | "search";
  id?: string | number;
  name: string;
}

export type Repeat = "off" | "all" | "one";

export interface Queue {
  entries: Entry[];
  /** Le morceau en cours. -1 : rien. */
  at: number;
  /** L'ordre d'avant le mélange. Nul sans mélange. */
  order: Entry[] | null;
  source: Source | null;
  repeat: Repeat;
}

export const EMPTY: Queue = { entries: [], at: -1, order: null, source: null, repeat: "off" };

let last = 0;
const entry = (id: number): Entry => ({ key: ++last, id });

function mixed<T>(list: T[], random: () => number): T[] {
  const a = [...list];
  for (let i = a.length - 1; i > 0; i--) {
    const j = Math.floor(random() * (i + 1));
    [a[i], a[j]] = [a[j], a[i]];
  }
  return a;
}

/** Une nouvelle file. `start` : le morceau choisi ; sans lui, le mélange décide du premier. */
export function fill(q: Queue, ids: number[], start: number | null, source: Source, shuffle: boolean, random = Math.random): Queue {
  const order = ids.map(entry);
  if (!shuffle) return { ...q, entries: order, at: ids.length ? (start ?? 0) : -1, order: null, source };
  const first = start === null ? [] : [order[start]];
  const entries = [...first, ...mixed(start === null ? order : order.filter((_, i) => i !== start), random)];
  return { ...q, entries, at: ids.length ? 0 : -1, order, source };
}

export function setShuffle(q: Queue, on: boolean, random = Math.random): Queue {
  if (on === !!q.order) return q;
  if (!on) {
    const now = q.entries[q.at];
    return { ...q, entries: q.order!, at: now ? q.order!.indexOf(now) : -1, order: null };
  }
  const now = q.entries[q.at];
  return { ...q, entries: [...(now ? [now] : []), ...mixed(q.entries.filter((e) => e !== now), random)], at: now ? 0 : -1, order: q.entries };
}

/** Le suivant. `auto` : le morceau s'est terminé tout seul. Nul : la file est finie. */
export function next(q: Queue, auto: boolean): number | null {
  if (q.at < 0) return null;
  if (auto && q.repeat === "one") return q.at;
  if (q.at + 1 < q.entries.length) return q.at + 1;
  return q.repeat === "off" ? null : 0;
}

export function previous(q: Queue): number | null {
  if (q.at < 0) return null;
  return q.at > 0 ? q.at - 1 : q.repeat === "all" ? q.entries.length - 1 : 0;
}

/** Glisse des morceaux juste après celui en cours, ou tout à la fin. */
export function insert(q: Queue, ids: number[], where: "next" | "end"): Queue {
  const added = ids.map(entry);
  const put = (list: Entry[], at: number) => (where === "end" ? [...list, ...added] : [...list.slice(0, at + 1), ...added, ...list.slice(at + 1)]);
  return { ...q, entries: put(q.entries, q.at), order: q.order && put(q.order, q.order.indexOf(q.entries[q.at])), at: q.at < 0 && added.length ? 0 : q.at };
}

/** Retire un morceau à venir ou déjà passé. Celui en cours ne se retire pas. */
export function remove(q: Queue, key: number): Queue {
  const i = q.entries.findIndex((e) => e.key === key);
  if (i < 0 || i === q.at) return q;
  const without = (list: Entry[]) => list.filter((e) => e.key !== key);
  return { ...q, entries: without(q.entries), order: q.order && without(q.order), at: i < q.at ? q.at - 1 : q.at };
}

export function moved<T>(list: T[], from: number, to: number): T[] {
  const a = [...list];
  a.splice(to, 0, ...a.splice(from, 1));
  return a;
}

/** Déplace un morceau. Sans mélange, l'ordre change pour de bon ; avec, celui d'avant le mélange ne bouge pas. */
export function move(q: Queue, from: number, to: number): Queue {
  const now = q.entries[q.at];
  const entries = moved(q.entries, from, to);
  return { ...q, entries, at: entries.indexOf(now) };
}

/** Oublie les morceaux qui ne sont plus dans la bibliothèque, sauf celui en cours. */
export function keep(q: Queue, exists: (id: number) => boolean): Queue {
  const now = q.entries[q.at];
  const ok = (e: Entry) => e === now || exists(e.id);
  if (q.entries.every(ok)) return q;
  const entries = q.entries.filter(ok);
  return { ...q, entries, order: q.order && q.order.filter(ok), at: now ? entries.indexOf(now) : -1 };
}

/** Ce qui suffit à retrouver la file au prochain lancement. */
export interface Saved {
  ids: number[];
  at: number;
  /** Place de chaque morceau dans l'ordre d'avant le mélange. */
  order: number[] | null;
  source: Source | null;
  repeat: Repeat;
}

export function save(q: Queue): Saved {
  const place = new Map(q.entries.map((e, i) => [e, i]));
  return { ids: q.entries.map((e) => e.id), at: q.at, order: q.order && q.order.map((e) => place.get(e)!), source: q.source, repeat: q.repeat };
}

/** Une note abîmée donne une file vide, jamais une erreur. */
export function restore(s: Partial<Saved> | null, exists: (id: number) => boolean): Queue {
  if (!s || !Array.isArray(s.ids) || !s.ids.every((i) => typeof i === "number")) return EMPTY;
  const entries = s.ids.map(entry);
  const at = typeof s.at === "number" && entries[s.at] ? s.at : entries.length ? 0 : -1;
  const whole = Array.isArray(s.order) && s.order.length === entries.length && new Set(s.order).size === entries.length && s.order.every((i) => entries[i]);
  const q: Queue = { entries, at, order: whole ? s.order!.map((i) => entries[i]) : null, source: s.source ?? null, repeat: s.repeat === "all" || s.repeat === "one" ? s.repeat : "off" };
  // Au lancement rien ne joue encore : un morceau disparu n'a pas à rester, même s'il était en cours.
  if (at >= 0 && !exists(entries[at].id)) {
    const after = entries.findIndex((e, i) => i > at && exists(e.id));
    const other = after >= 0 ? after : entries.findIndex((e) => exists(e.id));
    return other < 0 ? { ...EMPTY, repeat: q.repeat } : keep({ ...q, at: other }, exists);
  }
  return keep(q, exists);
}

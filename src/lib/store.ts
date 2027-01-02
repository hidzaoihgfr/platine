import type { LucideIcon } from "lucide-react";
import { useSyncExternalStore } from "react";
import { create } from "zustand";
import { call, message, write, written } from "./ipc";
import { build, type AlbumSort, type Index, type TrackSort } from "./library";
import type { Aside, Folder, Library, Links, News, Playlist, Route, ScanStatus } from "./types";

export interface MenuItem {
  label: string;
  icon?: LucideIcon;
  checked?: boolean;
  danger?: boolean;
  /** Une fine ligne avant celui-ci. */
  apart?: boolean;
  run: () => void;
}
export interface MenuState {
  x: number;
  y: number;
  title?: string;
  items: MenuItem[];
}
export type Ask =
  /** Un nom de playlist, ou un lien. `notes` : ce qu'il faut savoir avant de valider. */
  | { kind: "name"; title: string; value: string; confirm: string; label?: string; placeholder?: string; long?: number; notes?: string[]; done: (name: string) => Promise<void> }
  | { kind: "sure"; title: string; text: string; confirm: string; done: () => Promise<void> };
export interface Toast {
  id: number;
  text: string;
  bad?: boolean;
  /** Un message remplace celui qui a le même sujet, au lieu de s'empiler. */
  about?: string;
  action?: { label: string; run: () => void };
}
export type Tab = "albums" | "artists" | "tracks";

interface App {
  /** Faux tant que la bibliothèque n'a pas été lue une première fois. */
  ready: boolean;
  index: Index;
  folders: Folder[];
  aside: Aside;
  playlists: Playlist[];
  /** Morceau → date d'ajout aux favoris. */
  favorites: Map<number, number>;
  scan: ScanStatus | null;
  news: News | null;
  links: Links | null;
  /** Le chemin parcouru ; la page affichée est la dernière. */
  routes: Route[];
  query: string;
  /** Augmente à chaque Ctrl + F : la recherche prend alors le clavier. */
  searching: number;
  tab: Tab;
  albumSort: AlbumSort;
  trackSort: TrackSort;
  queueOpen: boolean;
  /** Dans une fenêtre étroite, la file se pose par-dessus la page : seulement quand on la demande. */
  queueOver: boolean;
  menu: MenuState | null;
  ask: Ask | null;
  toasts: Toast[];
}

export const useApp = create<App>(() => ({
  ready: false,
  index: build([]),
  folders: [],
  aside: { unreadable: 0, format: 0, noise: 0, cloud: 0 },
  playlists: [],
  favorites: new Map(),
  scan: null,
  news: null,
  links: null,
  routes: [{ page: "library" }],
  query: "",
  searching: 0,
  tab: "albums",
  albumSort: "recent",
  trackSort: "recent",
  queueOpen: true,
  queueOver: false,
  menu: null,
  ask: null,
  toasts: [],
}));
const { getState: get, setState: set } = useApp;

/* ---------- Bibliothèque ---------- */

/** Ceux qui veulent savoir que la bibliothèque a changé (la file d'attente). */
const listeners = new Set<(index: Index) => void>();
export const onLibrary = (f: (index: Index) => void) => void listeners.add(f);

/** Compte les changements : une lecture commencée avant l'un d'eux ne dit plus la vérité. */
let edits = 0;
function edit<T = void>(name: string, args: Record<string, unknown>): Promise<T> {
  edits++;
  return write<T>(name, args);
}

let loading: Promise<void> | null = null;
let loadedAt = 0;
export function load(): Promise<void> {
  return (loading ??= (async () => {
    try {
      let l: Library;
      let at: number;
      do {
        await written();
        at = edits;
        l = await call<Library>("library");
      } while (at !== edits);
      const index = build(l.tracks);
      set({ ready: true, index, folders: l.folders, aside: l.aside, playlists: l.playlists, favorites: new Map(l.tracks.filter((t) => t.favorite).map((t) => [t.id, t.favorite!])) });
      listeners.forEach((f) => f(index));
    } finally {
      loading = null;
      loadedAt = Date.now();
    }
  })());
}

let seen = 0;
let following = false;
let more = false;
/** Suit la recherche de musique jusqu'au bout. La bibliothèque se remplit en chemin, sans clignoter. */
async function follow() {
  // Une nouvelle recherche, demandée pendant qu'on finit de suivre la précédente.
  more = true;
  if (following) return;
  following = true;
  const startedAt = Date.now();
  try {
    for (;;) {
      more = false;
      const scan = await call<ScanStatus>("scan_status");
      set({ scan });
      if (scan.changes !== seen && (!scan.running || Date.now() - loadedAt > 1500)) {
        seen = scan.changes;
        await load();
      }
      if (!scan.running) {
        if (scan.error) toast(scan.error, { bad: true });
        if (more) continue;
        break;
      }
      await new Promise((r) => setTimeout(r, 250));
    }
  } catch (e) {
    toast(message(e), { bad: true });
  } finally {
    following = false;
    // Revenir dans Platine relance une recherche, mais d'autant plus rarement qu'elle est longue.
    nextVisit = Date.now() + Math.max(15_000, (Date.now() - startedAt) * 40);
  }
}

/** Un iPhone relié peut ajouter un favori ou une playlist : l'écran du PC le montre quelques secondes après. */
export function watch() {
  setInterval(() => {
    if (document.hidden || following) return;
    call<ScanStatus>("scan_status")
      .then((s) => void ((s.changes !== seen || s.running) && follow()))
      .catch(() => {});
  }, 3000);
}

let nextVisit = 0;
export async function rescan() {
  await call("rescan");
  await follow();
}
/** Un morceau ajouté pendant qu'on était ailleurs apparaît en revenant. */
export function visit() {
  if (get().folders.length && Date.now() > nextVisit) rescan().catch(() => {});
}

export async function addFolder(path: string): Promise<boolean> {
  try {
    await edit("add_folder", { path });
  } catch (e) {
    toast(message(e), { bad: true });
    return false;
  }
  await load();
  void follow();
  return true;
}
export async function pickFolder() {
  const path = await call<string | null>("pick_folder");
  if (path) await addFolder(path);
}
export async function removeFolder(path: string) {
  await edit("remove_folder", { path });
  await load();
}

/* ---------- Favoris et playlists ---------- */

/** Change l'écran tout de suite ; si le cœur refuse, l'écran revient à la vérité, et cela rend faux. */
async function change(patch: Partial<App>, job: () => Promise<unknown>): Promise<boolean> {
  set(patch);
  try {
    await job();
    return true;
  } catch (e) {
    toast(message(e), { bad: true });
    await load();
    return false;
  }
}

export function toggleFavorite(id: number) {
  const favorites = new Map(get().favorites);
  const on = !favorites.delete(id);
  if (on) favorites.set(id, Date.now());
  return change({ favorites }, () => edit("set_favorite", { id, on }));
}

export async function createPlaylist(name: string, tracks: number[]) {
  const id = await edit<number>("create_playlist", { name, tracks });
  await load();
  return id;
}
export const renamePlaylist = async (id: number, name: string) => {
  await edit("rename_playlist", { id, name });
  await load();
};
export async function deletePlaylist(id: number) {
  await edit("delete_playlist", { id });
  set({ routes: get().routes.filter((r) => !(r.page === "playlist" && r.id === id)) });
  if (!get().routes.length) set({ routes: [{ page: "playlists" }] });
  await load();
}
export function setPlaylist(id: number, tracks: number[]) {
  return change({ playlists: get().playlists.map((p) => (p.id === id ? { ...p, tracks } : p)) }, () => edit("set_playlist", { id, tracks }));
}
export async function addToPlaylist(p: Playlist, tracks: number[]) {
  const ok = await change({ playlists: get().playlists.map((x) => (x.id === p.id ? { ...x, tracks: [...x.tracks, ...tracks] } : x)) }, () => edit("add_to_playlist", { id: p.id, tracks }));
  if (ok) toast(`Ajouté à « ${p.name} »`);
}

/* ---------- Les habitudes ---------- */

/** Ce que l'on retrouve d'un lancement à l'autre, et ce que chacun a le droit d'être. */
const HABITS = { tab: ["albums", "artists", "tracks"], albumSort: ["recent", "title", "artist", "year"], trackSort: ["recent", "title", "artist", "plays"], queueOpen: [true, false] } as const;
type Habit = keyof typeof HABITS;
const habits = Object.keys(HABITS) as Habit[];

export async function restoreHabits() {
  const note = (await call<Partial<Record<Habit, unknown>> | null>("get_note", { key: "habits" })) ?? {};
  set(Object.fromEntries(habits.filter((h) => (HABITS[h] as readonly unknown[]).includes(note[h])).map((h) => [h, note[h]])));
  useApp.subscribe((s, old) => {
    if (habits.some((h) => s[h] !== old[h])) write("set_note", { key: "habits", value: Object.fromEntries(habits.map((h) => [h, s[h]])) }).catch(() => {});
  });
}

/* ---------- Aller et venir ---------- */

const slim = typeof matchMedia === "undefined" ? null : matchMedia("(max-width: 1120px)");
export function useNarrow(): boolean {
  return useSyncExternalStore(
    (f) => (slim?.addEventListener("change", f), () => slim?.removeEventListener("change", f)),
    () => !!slim?.matches,
  );
}

export const here = (s: App) => s.routes[s.routes.length - 1];
export const sameRoute = (a: Route, b: Route) => routeKey(a) === routeKey(b);

/** Où en était chaque page, pour la retrouver au même endroit en revenant. */
export const scrolls = new Map<string, number>();
export const routeKey = (r: Route) => r.page + ("id" in r ? ":" + r.id : "");

const ROOTS = ["library", "favorites", "playlists", "settings"];
export function go(to: Route) {
  const { routes } = get();
  // Déjà là : le bouton ramène en haut.
  if (sameRoute(here(get()), to)) return document.querySelector(".page")?.scrollTo({ top: 0, behavior: "smooth" });
  if ("id" in to) scrolls.delete(routeKey(to));
  // Un bouton de la barre repart de zéro : « retour » ne fait pas remonter toute la soirée.
  set({ routes: ROOTS.includes(to.page) ? [to] : [...routes, to].slice(-30), menu: null, queueOver: false });
}
export function back() {
  const { routes, query } = get();
  if (routes.length > 1) set({ routes: routes.slice(0, -1) });
  else if (query) set({ query: "" });
  else if (routes[0].page !== "library") set({ routes: [{ page: "library" }] });
}

/* ---------- Petites fenêtres ---------- */

let toastId = 0;
export function toast(text: string, more: Pick<Toast, "bad" | "about" | "action"> = {}) {
  const t: Toast = { id: ++toastId, text, ...more };
  set({ toasts: [...get().toasts.filter((x) => x.text !== text && (!x.about || x.about !== more.about)), t].slice(-3) });
  setTimeout(() => closeToast(t.id), more.action || more.bad ? 7000 : 3200);
}
export const closeToast = (id: number) => set({ toasts: get().toasts.filter((t) => t.id !== id) });

/** Ouvre un menu sous un bouton, ou là où l'on a fait un clic droit. */
export function openMenu(at: React.MouseEvent | { x: number; y: number }, items: MenuItem[], title?: string) {
  if (!("currentTarget" in at)) return set({ menu: { ...at, items, title } });
  at.preventDefault();
  at.stopPropagation();
  // Au clavier, un clic n'a pas d'endroit : le menu s'ouvre sous le bouton.
  const r = at.currentTarget.getBoundingClientRect();
  const button = at.type === "click";
  set({ menu: { x: button ? r.left : at.clientX, y: button ? r.bottom + 6 : at.clientY, items, title } });
}

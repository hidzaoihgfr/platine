import { listen } from "@tauri-apps/api/event";
import { create } from "zustand";
import { call, isTauri, pictureUrl, soundUrl, write } from "./ipc";
import { artistName, type Index } from "./library";
import * as Q from "./queue";
import { onLibrary, toast, useApp } from "./store";
import type { Track } from "./types";

interface Player {
  queue: Q.Queue;
  playing: boolean;
  /** Celle du fichier, plus sûre que celle annoncée par ses étiquettes. */
  duration: number;
  /** De 0 à 1, comme le curseur. */
  volume: number;
  muted: boolean;
}

export const usePlayer = create<Player>(() => ({ queue: Q.EMPTY, playing: false, duration: 0, volume: 0.8, muted: false }));
const { getState: get, setState: set } = usePlayer;

/** Le morceau en cours, même s'il vient de quitter la bibliothèque. */
let shown: Track | null = null;
export function currentOf(queue: Q.Queue, index: Index): Track | null {
  const id = queue.entries[queue.at]?.id;
  if (id === undefined) return null;
  const t = index.byId.get(id);
  if (t) shown = t;
  return t ?? (shown?.id === id ? shown : null);
}
export function useCurrent(): Track | null {
  const index = useApp((s) => s.index);
  return currentOf(usePlayer((s) => s.queue), index);
}
const now = () => currentOf(get().queue, useApp.getState().index);

/* ---------- Le son ---------- */

// Deux lecteurs : le suivant se prépare pendant que l'autre finit, et les albums s'enchaînent sans blanc.
const decks = [new Audio(), new Audio()];
const loaded: (number | null)[] = [null, null];
let active = 0;
/** Où reprendre, tant que rien n'est chargé (au lancement). */
let resumeAt = 0;
/** Secondes vraiment écoutées du morceau en cours. */
let heard = 0;
let counted = false;
let failures = 0;
/** Le suivant, s'il n'a pas pu se préparer : on réessaiera quand son tour viendra, pas quatre fois par seconde d'ici là. */
let absent: number | null = null;
const deck = () => decks[active];

export const position = () => (loaded[active] === null ? resumeAt : deck().currentTime);

function silence(i: number) {
  loaded[i] = null;
  decks[i].pause();
  decks[i].removeAttribute("src");
  decks[i].load();
}

function prepare(i: number, id: number) {
  loaded[i] = id;
  decks[i].preload = "auto";
  decks[i].src = soundUrl(id);
}

/** Joue le morceau en cours de la file. */
function start(at = 0) {
  const t = now();
  if (!t) return stop();
  const before = active;
  if (loaded[1 - active] === t.id && !at) {
    active = 1 - active;
    silence(before);
  } else prepare(active, t.id);
  heard = 0;
  counted = false;
  resumeAt = 0;
  absent = null;
  // Préparé d'avance, il a déjà dit sa vraie durée, quand personne n'écoutait.
  const real = deck().duration;
  set({ duration: Number.isFinite(real) ? real : t.duration });
  if (at) deck().currentTime = at;
  play();
  tell();
}

function play() {
  deck()
    .play()
    .catch((e: DOMException) => {
      // Changer de morceau interrompt le précédent : ce n'est pas une panne. Les vraies pannes passent par « error ».
      if (e.name === "NotAllowedError") set({ playing: false });
    });
}

function stop() {
  silence(0);
  silence(1);
  set({ playing: false });
  savePlace();
  tell();
}

/** Ce qui vient après. À la fin de la file, elle se remet au début et attend. */
function advance(auto: boolean) {
  const { queue } = get();
  const to = Q.next(queue, auto);
  if (to === null) {
    set({ queue: { ...queue, at: queue.entries.length ? 0 : -1 } });
    resumeAt = 0;
    stop();
    return;
  }
  set({ queue: { ...queue, at: to } });
  start();
}

async function failed() {
  const t = now();
  if (!t) return stop();
  const there = await call<boolean>("is_there", { id: t.id }).catch(() => false);
  if (now()?.id !== t.id) return;
  // Un morceau abîmé se saute. Trois de suite : c'est le disque, inutile de faire défiler toute la file.
  const enough = ++failures >= 3;
  const last = get().queue.at + 1 >= get().queue.entries.length;
  toast(enough ? "Trois morceaux de suite ne se lisent pas : la musique s’arrête. Le disque est-il branché ?" : there ? `« ${t.title} » ne peut pas être lu.` : `« ${t.title} » est introuvable. Le disque est-il branché ?`, { bad: true, about: "lecture" });
  if (enough || last || get().queue.repeat === "one") {
    failures = 0;
    resumeAt = 0;
    stop();
  } else advance(false);
}

for (const [i, a] of decks.entries()) {
  const mine = (f: () => void) => () => void (i === active && loaded[i] !== null && f());
  a.addEventListener("play", mine(() => {
    set({ playing: true });
    tell();
  }));
  a.addEventListener("pause", mine(() => {
    if (a.ended) return;
    set({ playing: false });
    savePlace();
    tell();
  }));
  a.addEventListener("loadedmetadata", mine(() => {
    if (Number.isFinite(a.duration)) set({ duration: a.duration });
    tell();
  }));
  a.addEventListener("seeked", mine(tell));
  a.addEventListener("ended", mine(() => {
    countPlay(true);
    if (get().queue.repeat === "one") {
      heard = 0;
      counted = false;
      a.currentTime = 0;
      play();
    } else advance(true);
  }));
  let last = 0;
  a.addEventListener("timeupdate", mine(() => {
    const step = a.currentTime - last;
    last = a.currentTime;
    if (step > 0 && step < 2) heard += step;
    if (heard > 1) failures = 0;
    countPlay(false);
    const { queue, duration } = get();
    const after = Q.next(queue, true);
    const id = after === null ? undefined : queue.entries[after]?.id;
    if (duration - a.currentTime < 20 && id !== undefined && id !== absent && after !== queue.at && loaded[1 - i] !== id) prepare(1 - i, id);
  }));
  a.addEventListener("error", () => {
    if (loaded[i] === null) return;
    if (i !== active) {
      absent = loaded[i];
      loaded[i] = null;
    } else if (a.paused) {
      // En pause, personne n'attend la suite : elle ne doit pas partir toute seule. Le même morceau reprendra d'ici, si le disque est revenu.
      resumeAt = a.currentTime;
      silence(i);
    } else void failed();
  });
}

/** Un morceau compte comme écouté à la moitié, ou après quatre minutes. */
function countPlay(ended: boolean) {
  const t = now();
  if (!t || counted || (!ended && heard < Math.min(240, (get().duration || Infinity) / 2)) || heard < 5) return;
  counted = true;
  write("count_play", { id: t.id }).catch(() => {});
}

/* ---------- Les boutons ---------- */

/** Joue une liste. `at` : le morceau choisi. Sans lui, le premier, ou un au hasard pendant le mélange. */
export function playList(ids: number[], source: Q.Source, at: number | null = null, shuffle?: boolean) {
  if (!ids.length) return;
  const { queue } = get();
  failures = 0;
  set({ queue: Q.fill(queue, ids, at, source, shuffle ?? !!queue.order) });
  start();
}

export function toggle() {
  const { queue, playing } = get();
  if (queue.at < 0) return;
  failures = 0;
  if (loaded[active] === null) start(resumeAt);
  else if (playing) deck().pause();
  else play();
}
export const pause = () => deck().pause();

export function next() {
  failures = 0;
  if (get().queue.at >= 0) advance(false);
}
/** Revient au début du morceau ; au tout début, passe au précédent. */
export function previous() {
  const { queue } = get();
  const to = Q.previous(queue);
  if (to === null) return;
  failures = 0;
  if (position() > 3 || (to === queue.at && loaded[active] !== null)) return seek(0);
  set({ queue: { ...queue, at: to } });
  start();
}
export function jump(key: number) {
  const { queue } = get();
  const at = queue.entries.findIndex((e) => e.key === key);
  if (at < 0) return;
  failures = 0;
  set({ queue: { ...queue, at } });
  start();
}

export function seek(seconds: number) {
  const to = Math.max(0, Math.min(seconds, Math.max(0, get().duration - 0.2)));
  if (loaded[active] === null) resumeAt = to;
  else deck().currentTime = to;
  savePlace();
}

export function setVolume(volume: number) {
  set({ volume: Math.max(0, Math.min(1, volume)), muted: false });
  applyVolume();
  savePlace();
}
export function toggleMute() {
  const { muted, volume } = get();
  // Un curseur à zéro est déjà muet : rendre le son veut dire le remonter.
  set(volume === 0 ? { volume: 0.5, muted: false } : { muted: !muted });
  applyVolume();
  savePlace();
}
function applyVolume() {
  const { volume, muted } = get();
  // L'oreille n'entend pas le volume tout droit : au carré, le milieu du curseur sonne comme la moitié.
  for (const d of decks) (d.volume = volume * volume), (d.muted = muted);
}

export const toggleShuffle = () => set(({ queue }) => ({ queue: Q.setShuffle(queue, !queue.order) }));
export const cycleRepeat = () => set(({ queue }) => ({ queue: { ...queue, repeat: queue.repeat === "off" ? "all" : queue.repeat === "all" ? "one" : "off" } }));

export function enqueue(ids: number[], where: "next" | "end") {
  set(({ queue }) => ({ queue: Q.insert(queue, ids, where) }));
  toast(where === "next" ? "À suivre juste après" : "Ajouté à la file d’attente");
}
export const removeFromQueue = (key: number) => set(({ queue }) => ({ queue: Q.remove(queue, key) }));
export const moveInQueue = (from: number, to: number) => set(({ queue }) => ({ queue: Q.move(queue, from, to) }));
/** Ne garde que le morceau en cours. */
export const clearQueue = () =>
  set(({ queue }) => {
    const e = queue.entries[queue.at];
    return { queue: { ...queue, entries: e ? [e] : [], at: e ? 0 : -1, order: queue.order && (e ? [e] : []) } };
  });

/* ---------- Touches du clavier et panneau de Windows ---------- */

// Sous Windows, la fenêtre s'en charge : le panneau porte ainsi le nom de Platine. Ailleurs, le navigateur suffit.
const native = isTauri && navigator.userAgent.includes("Windows");
const session = !native && "mediaSession" in navigator ? navigator.mediaSession : null;

let telling: ReturnType<typeof setTimeout> | undefined;
/** Dit au système ce qui joue. Plusieurs changements d'affilée n'en font qu'un. */
function tell() {
  telling ??= setTimeout(() => {
    telling = undefined;
    const t = now();
    const { playing, duration } = get();
    const time = { position: position(), duration };
    if (native) write("now_playing", { now: t && { title: t.title, artist: artistName(t.artist), album: t.album ?? "", picture: t.picture, playing, ...time } }).catch(() => {});
    else if (session) tellBrowser(session, t, playing, time);
  }, 50);
}

let told: number | null = null;
let art: string | null = null;
function tellBrowser(to: MediaSession, t: Track | null, playing: boolean, time: { position: number; duration: number }) {
  to.playbackState = playing ? "playing" : "paused";
  try {
    to.setPositionState({ duration: time.duration, position: Math.min(time.position, time.duration), playbackRate: 1 });
  } catch {
    /* durée encore inconnue */
  }
  if (told === (t?.id ?? null)) return;
  told = t?.id ?? null;
  const show = (artwork: MediaImage[]) => (to.metadata = t && new MediaMetadata({ title: t.title, artist: artistName(t.artist), album: t.album ?? "", artwork }));
  show([]);
  if (!t?.picture) return;
  // Le système ne sait pas ouvrir nos adresses : l'image lui est donnée toute prête.
  fetch(pictureUrl(t.picture))
    .then((r) => r.blob())
    .then((b) => {
      if (told !== t.id) return;
      // Le navigateur lit peut-être encore la précédente : elle s'en va un peu plus tard.
      const old = art;
      if (old) setTimeout(() => URL.revokeObjectURL(old), 10_000);
      show([{ src: (art = URL.createObjectURL(b)), sizes: "800x800", type: "image/jpeg" }]);
    })
    .catch(() => {});
}

/** Une touche de musique du clavier, un casque, ou le panneau de Windows. */
function obey(what: string, at?: number) {
  const { playing } = get();
  if (what === "play" && !playing) toggle();
  else if (what === "pause" && playing) pause();
  else if (what === "next") next();
  else if (what === "previous") previous();
  else if (what === "seek" && at !== undefined) seek(at);
}
function listenToKeys() {
  if (native) return void listen<{ what: string; at?: number }>("media", ({ payload: p }) => obey(p.what, p.at));
  const names: [MediaSessionAction, string][] = [["play", "play"], ["pause", "pause"], ["stop", "pause"], ["nexttrack", "next"], ["previoustrack", "previous"], ["seekto", "seek"]];
  for (const [action, what] of names) {
    try {
      session?.setActionHandler(action, (d) => obey(what, d.seekTime ?? undefined));
    } catch {
      /* touche inconnue de ce navigateur */
    }
  }
}

/* ---------- Se souvenir ---------- */

let queueTimer: ReturnType<typeof setTimeout> | undefined;
let placeTimer: ReturnType<typeof setTimeout> | undefined;
let restored = false;
function keepPlace() {
  clearTimeout(placeTimer);
  placeTimer = undefined;
  if (!restored) return;
  const { volume, muted } = get();
  write("set_note", { key: "place", value: { at: position(), volume, muted } }).catch(() => {});
}
/** Glisser le volume change tout soixante fois par seconde : seul le dernier mot est noté. */
const savePlace = () => void (placeTimer ??= setTimeout(keepPlace, 200));

export async function restore() {
  const [file, place] = await Promise.all([call<Partial<Q.Saved> | null>("get_note", { key: "queue" }), call<{ at?: number; volume?: number; muted?: boolean } | null>("get_note", { key: "place" })]);
  const { index } = useApp.getState();
  const queue = Q.restore(file, (id) => index.byId.has(id));
  const kept = queue.at >= 0 && queue.entries[queue.at].id === file?.ids?.[file.at ?? 0];
  resumeAt = kept && typeof place?.at === "number" ? place.at : 0;
  set({ queue, volume: typeof place?.volume === "number" ? place.volume : 0.8, muted: !!place?.muted, duration: currentOf(queue, index)?.duration ?? 0 });
  applyVolume();
  restored = true;

  usePlayer.subscribe((s, old) => {
    if (s.queue === old.queue) return;
    clearTimeout(queueTimer);
    queueTimer = setTimeout(() => write("set_note", { key: "queue", value: Q.save(get().queue) }).catch(() => {}), 400);
  });
  onLibrary((i) => set(({ queue }) => ({ queue: Q.keep(queue, (id) => i.byId.has(id)) })));
  setInterval(() => {
    if (!get().playing) return;
    savePlace();
    tell();
  }, 5000);
  document.addEventListener("visibilitychange", () => document.hidden && keepPlace());
  listenToKeys();
}

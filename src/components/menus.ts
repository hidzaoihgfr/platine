import { Disc3, FolderOpen, Heart, HeartOff, ListEnd, ListPlus, ListStart, Mic2, Pencil, Play, Plus, Shuffle, Trash2 } from "lucide-react";
import type { MouseEvent } from "react";
import { call, isTauri, message } from "../lib/ipc";
import { artistKey, performers, UNKNOWN } from "../lib/library";
import { enqueue, playList } from "../lib/player";
import type { Source } from "../lib/queue";
import { addToPlaylist, createPlaylist, deletePlaylist, go, openMenu, renamePlaylist, toast, toggleFavorite, useApp, type MenuItem } from "../lib/store";
import type { Playlist, Track } from "../lib/types";

/** D'où le menu est ouvert : inutile de proposer d'aller là où l'on est déjà. */
export interface Place {
  album?: string;
  artist?: string;
  playlist?: number;
  remove?: { label: string; run: () => void };
}

type At = MouseEvent | { x: number; y: number };
const spot = (e: At) => {
  if (!("currentTarget" in e)) return e;
  const r = e.currentTarget.getBoundingClientRect();
  return e.type === "click" ? { x: r.left, y: r.bottom + 6 } : { x: e.clientX, y: e.clientY };
};

export function newPlaylist(tracks: number[] = [], open = true) {
  useApp.setState({
    ask: {
      kind: "name",
      title: "Nouvelle playlist",
      value: "",
      confirm: "Créer",
      done: async (name) => {
        const id = await createPlaylist(name, tracks);
        if (open) go({ page: "playlist", id });
        else toast(`Ajouté à « ${name.trim()} »`);
      },
    },
  });
}

/** La deuxième page du menu : toutes les playlists. */
function choosePlaylist(at: { x: number; y: number }, tracks: number[]) {
  const { playlists } = useApp.getState();
  openMenu(at, [{ label: "Nouvelle playlist…", icon: Plus, run: () => newPlaylist(tracks, false) }, ...playlists.map((p, i) => ({ label: p.name, apart: i === 0, run: () => void addToPlaylist(p, tracks) }))], "Ajouter à une playlist");
}

const common = (at: { x: number; y: number }, ids: number[]): MenuItem[] => [
  { label: "Lire ensuite", icon: ListStart, run: () => enqueue(ids, "next") },
  { label: "Ajouter à la file d’attente", icon: ListEnd, run: () => enqueue(ids, "end") },
  { label: "Ajouter à une playlist…", icon: ListPlus, run: () => choosePlaylist(at, ids) },
];

export function trackMenu(e: MouseEvent, t: Track, place: Place = {}) {
  const at = spot(e);
  const { favorites, index } = useApp.getState();
  const favorite = favorites.has(t.id);
  const items: MenuItem[] = [...common(at, [t.id]), { label: favorite ? "Retirer des favoris" : "Ajouter aux favoris", icon: favorite ? HeartOff : Heart, run: () => void toggleFavorite(t.id) }];
  const far: MenuItem[] = [];
  if (t.albumKey && t.albumKey !== place.album) far.push({ label: "Aller à l’album", icon: Disc3, run: () => go({ page: "album", id: t.albumKey }) });
  for (const name of performers(t.artist)) {
    const key = artistKey(name);
    if (key !== place.artist && index.artistByKey.has(key)) far.push({ label: performers(t.artist).length > 1 ? `Aller à ${name}` : "Aller à l’artiste", icon: Mic2, run: () => go({ page: "artist", id: key }) });
  }
  if (isTauri) far.push({ label: "Montrer le fichier", icon: FolderOpen, run: () => void call("reveal", { id: t.id }).catch((x) => toast(message(x), { bad: true })) });
  if (far[0]) far[0].apart = true;
  items.push(...far);
  if (place.remove) items.push({ label: place.remove.label, icon: Trash2, apart: true, run: place.remove.run });
  openMenu(e, items, t.title);
}

/** Le menu d'un album, d'un artiste ou des favoris : les mêmes gestes, sur toute la liste. */
export function listMenu(e: MouseEvent, name: string, ids: number[], source: Source, more: MenuItem[] = []) {
  if (!ids.length && !more.length) return e.preventDefault();
  const play: MenuItem[] = [
    { label: "Lire", icon: Play, run: () => playList(ids, source, 0, false) },
    { label: "Lire au hasard", icon: Shuffle, run: () => playList(ids, source, null, true) },
  ];
  openMenu(e, ids.length ? [...play, ...common(spot(e), ids), ...more] : more, name || UNKNOWN);
}

export function playlistMenu(e: MouseEvent, p: Playlist) {
  listMenu(e, p.name, p.tracks, { kind: "playlist", id: p.id, name: p.name }, [
    { label: "Renommer…", icon: Pencil, apart: p.tracks.length > 0, run: () => renameDialog(p) },
    {
      label: "Supprimer…",
      icon: Trash2,
      danger: true,
      run: () => useApp.setState({ ask: { kind: "sure", title: `Supprimer « ${p.name} » ?`, text: "La playlist disparaît. Les morceaux, eux, restent dans ta bibliothèque.", confirm: "Supprimer", done: () => deletePlaylist(p.id) } }),
    },
  ]);
}

export const renameDialog = (p: Playlist) => useApp.setState({ ask: { kind: "name", title: "Renommer la playlist", value: p.name, confirm: "Renommer", done: (name) => renamePlaylist(p.id, name) } });

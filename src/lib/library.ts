import type { Track } from "./types";

export interface Album {
  key: string;
  title: string;
  /** Celui de l'album, ou « Artistes variés ». */
  artist: string;
  /** Vide pour un album d'artistes variés. */
  artistKey: string;
  year: number | null;
  picture: string | null;
  tracks: Track[];
  duration: number;
  added: number;
}

export interface Artist {
  key: string;
  name: string;
  picture: string | null;
  albums: Album[];
  tracks: Track[];
}

export interface Index {
  byId: Map<number, Track>;
  albums: Album[];
  albumByKey: Map<string, Album>;
  artists: Artist[];
  artistByKey: Map<string, Artist>;
  /** Ce que la recherche compare, par morceau. */
  words: Map<number, string>;
  duration: number;
}

export const UNKNOWN = "Artiste inconnu";
const VARIOUS = "Artistes variés";
const various = new Set(["various artists", "various", "va", "v.a.", "artistes varies", "artistes divers", "divers", "compilation", "compilations"]);

/** Sans majuscules ni accents : « Élan » et « elan » sont le même mot. */
export const plain = (s: string) =>
  s
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/[’`´]/g, "'")
    .replace(/œ/g, "oe")
    .replace(/æ/g, "ae");

const order = new Intl.Collator("fr", { numeric: true, sensitivity: "base", ignorePunctuation: true });
export const byName = (a: string, b: string) => order.compare(a, b);

/** « Un; Deux feat. Trois » : tous ceux qui jouent, le premier d'abord. */
export function performers(artist: string): string[] {
  return artist
    .split(/\s*;\s*|\s+\(?(?:feat|ft|featuring)\.?\s+/i)
    .map((a) => (a.includes("(") ? a : a.replace(/\)$/, "")).trim())
    .filter(Boolean);
}
/** Comme on l'écrit à l'écran. */
export const artistName = (artist: string) => artist.replace(/\s*;\s*/g, ", ") || UNKNOWN;
export const artistKey = (name: string) => plain(name) || "?";

const inAlbum = (a: Track, b: Track) => (a.disc ?? 1) - (b.disc ?? 1) || (a.track ?? 9999) - (b.track ?? 9999) || byName(a.title, b.title) || a.id - b.id;

export function build(tracks: Track[]): Index {
  const byId = new Map<number, Track>();
  const words = new Map<number, string>();
  const groups = new Map<string, Track[]>();
  let duration = 0;
  for (const t of tracks) {
    byId.set(t.id, t);
    words.set(t.id, plain(`${t.title} ${t.artist} ${t.album ?? ""} ${t.albumArtist ?? ""}`));
    duration += t.duration;
    if (!t.albumKey) continue;
    const g = groups.get(t.albumKey);
    if (g) g.push(t);
    else groups.set(t.albumKey, [t]);
  }

  const albums: Album[] = [];
  for (const [key, list] of groups) {
    list.sort(inAlbum);
    const leads = new Set(list.map((t) => artistKey(performers(t.artist)[0] ?? "")));
    const named = list.find((t) => t.albumArtist)?.albumArtist ?? null;
    const mixed = named ? various.has(plain(named)) : leads.size > 1;
    const artist = mixed ? VARIOUS : named ? artistName(named) : (performers(list[0].artist)[0] ?? UNKNOWN);
    albums.push({
      key,
      title: list[0].album ?? "",
      artist,
      artistKey: mixed ? "" : artistKey(performers(named ?? list[0].artist)[0] ?? ""),
      year: list.find((t) => t.year)?.year ?? null,
      picture: list.find((t) => t.picture)?.picture ?? null,
      tracks: list,
      duration: list.reduce((s, t) => s + t.duration, 0),
      added: Math.max(...list.map((t) => t.added)),
    });
  }

  // Un artiste a sa place dans la liste s'il mène un morceau ou un album ; un invité n'en a une que sur sa page.
  const artists = new Map<string, Artist>();
  const artist = (name: string) => {
    const key = artistKey(name);
    let a = artists.get(key);
    if (!a) artists.set(key, (a = { key, name: name || UNKNOWN, picture: null, albums: [], tracks: [] }));
    return a;
  };
  for (const a of albums) if (a.artistKey) artist(a.artist === UNKNOWN ? "" : (performers(a.tracks.find((t) => t.albumArtist)?.albumArtist ?? a.artist)[0] ?? "")).albums.push(a);
  const guests = new Map<string, Track[]>();
  for (const t of tracks) {
    const [lead = "", ...others] = performers(t.artist);
    artist(lead).tracks.push(t);
    for (const o of others) {
      const k = artistKey(o);
      guests.set(k, [...(guests.get(k) ?? []), t]);
    }
  }
  for (const [k, list] of guests) artists.get(k)?.tracks.push(...list);
  for (const a of artists.values()) {
    a.albums.sort((x, y) => (y.year ?? 0) - (x.year ?? 0) || byName(x.title, y.title));
    a.picture = a.albums.find((x) => x.picture)?.picture ?? a.tracks.find((t) => t.picture)?.picture ?? null;
  }

  return {
    byId,
    words,
    duration,
    albums,
    albumByKey: new Map(albums.map((a) => [a.key, a])),
    artists: [...artists.values()].filter((a) => a.tracks.length > 0 || a.albums.length > 0).sort((a, b) => Number(a.key === "?") - Number(b.key === "?") || byName(a.name, b.name)),
    artistByKey: artists,
  };
}

export type AlbumSort = "recent" | "title" | "artist" | "year";
export function sortAlbums(albums: Album[], how: AlbumSort): Album[] {
  const by: Record<AlbumSort, (a: Album, b: Album) => number> = {
    recent: (a, b) => b.added - a.added || byName(a.title, b.title),
    title: (a, b) => byName(a.title, b.title),
    artist: (a, b) => byName(a.artist, b.artist) || (a.year ?? 0) - (b.year ?? 0) || byName(a.title, b.title),
    year: (a, b) => (b.year ?? 0) - (a.year ?? 0) || byName(a.title, b.title),
  };
  return [...albums].sort(by[how]);
}

export type TrackSort = "recent" | "title" | "artist" | "plays";
export function sortTracks(tracks: Track[], how: TrackSort): Track[] {
  const by: Record<TrackSort, (a: Track, b: Track) => number> = {
    recent: (a, b) => b.added - a.added || inAlbum(a, b),
    title: (a, b) => byName(a.title, b.title) || a.id - b.id,
    artist: (a, b) => byName(a.artist, b.artist) || byName(a.album ?? "", b.album ?? "") || inAlbum(a, b),
    plays: (a, b) => b.plays - a.plays || (b.played ?? 0) - (a.played ?? 0) || byName(a.title, b.title),
  };
  return [...tracks].sort(by[how]);
}

/** Deux : commence par ce qui est tapé. Un : un de ses mots commence ainsi. Zéro : le contient. */
function rank(name: string, typed: string): number {
  const n = plain(name);
  return n.startsWith(typed) ? 2 : n.includes(" " + typed) ? 1 : 0;
}

/** Chaque mot tapé doit se trouver quelque part. Les noms qui commencent par la recherche passent devant. */
export function search(index: Index, query: string): { tracks: Track[]; albums: Album[]; artists: Artist[] } {
  const typed = plain(query).trim().replace(/\s+/g, " ");
  const parts = typed.split(" ").filter(Boolean);
  if (!parts.length) return { tracks: [], albums: [], artists: [] };
  const has = (text: string) => parts.every((p) => text.includes(p));
  const best = <T>(list: T[], name: (x: T) => string) =>
    list
      .map((x) => ({ x, r: rank(name(x), typed) }))
      .sort((a, b) => b.r - a.r || byName(name(a.x), name(b.x)))
      .map((e) => e.x);
  return {
    tracks: best(
      [...index.byId.values()].filter((t) => has(index.words.get(t.id)!)),
      (t) => t.title,
    ),
    albums: best(
      index.albums.filter((a) => has(plain(`${a.title} ${a.artist}`))),
      (a) => a.title,
    ),
    artists: best(
      index.artists.filter((a) => a.key !== "?" && has(a.key)),
      (a) => a.name,
    ),
  };
}

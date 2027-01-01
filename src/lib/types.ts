/** Ce que le cœur sait d'un morceau. */
export interface Track {
  id: number;
  title: string;
  /** Plusieurs artistes sont séparés par « ; ». Vide : inconnu. */
  artist: string;
  album: string | null;
  albumArtist: string | null;
  /** Les morceaux d'un même album ont la même clé. Vide : hors album. */
  albumKey: string;
  track: number | null;
  disc: number | null;
  year: number | null;
  /** En secondes. Zéro : inconnue tant que le morceau n'est pas lu. */
  duration: number;
  picture: string | null;
  added: number;
  favorite: number | null;
  plays: number;
  played: number | null;
}

export interface Folder {
  path: string;
  present: boolean;
  tracks: number;
}

export interface Playlist {
  id: number;
  name: string;
  created: number;
  tracks: number[];
}

/** Fichiers trouvés mais pas montrés. */
export interface Aside {
  unreadable: number;
  format: number;
  noise: number;
  cloud: number;
}

export interface Library {
  tracks: Track[];
  folders: Folder[];
  playlists: Playlist[];
  aside: Aside;
}

/** Les iPhone : qui a le droit d'écouter, et le code pour en ajouter un. */
export interface Phones {
  open: boolean;
  /** Faux si ce PC n'est sur aucun réseau. */
  online: boolean;
  now: number;
  invitation: { code: string; link: string; qr: { size: number; path: string } } | null;
  devices: { id: string; name: string; added: number; seen: number }[];
  /** Ceux-ci n'existent que sous Windows. */
  startup?: boolean;
  allowed?: boolean;
}

export interface ScanStatus {
  running: boolean;
  listing: boolean;
  done: number;
  total: number;
  changes: number;
  error: string | null;
}

export type Route =
  | { page: "library" | "favorites" | "playlists" | "settings" }
  | { page: "album" | "artist"; id: string }
  | { page: "playlist"; id: number };

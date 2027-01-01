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

/** La copie en ligne : où en est l'envoi. */
export interface Web {
  on: boolean;
  paused: boolean;
  sending: boolean;
  done: number;
  total: number;
  /** Ceux pour lesquels il n'y a plus de place. */
  left: number;
  bytes: number;
  limit: number;
  /** Le temps qui reste, quand on peut le deviner. */
  seconds: number | null;
  error: string | null;
  /** Vrai si la clé ne marche plus : il faut se relier. */
  refused: boolean;
  /** Pourquoi l'envoi patiente : un jeu, une connexion limitée. */
  wait: string | null;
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

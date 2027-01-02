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
  /** `app` : la version de Platine qu'il fait tourner. `old` : il en existe une plus récente. */
  devices: { id: string; name: string; added: number; seen: number; app: string | null; old: boolean }[];
  /** La dernière version de l'appli iPhone. */
  app: string | null;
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
  /** Ce qu'un autre Platine garde sur le même compte : un ancien PC, le plus souvent. */
  others: number;
  cleaning: boolean;
}

/** Un son qui arrive d'un lien. */
export interface Link {
  id: number;
  title: string | null;
  step: "waiting" | "tools" | "looking" | "coming" | "turning" | "done" | "failed";
  /** Où en est cette étape, de 0 à 1. */
  part: number;
  error: string | null;
  /** Le morceau, une fois dans la bibliothèque. */
  track: number | null;
  /** Vrai s'il y était déjà. */
  known: boolean;
  /** La liste dont il vient. */
  list: number | null;
  /** Vrai si son échec a arrêté aussi tous ceux qui attendaient. */
  halt: boolean;
}
export interface Links {
  jobs: Link[];
  /** Là où ils se rangent. Rien : il n'y a pas encore de dossier de musique. */
  folder: string | null;
  /** Vrai si les outils sont déjà sur ce PC. */
  tools: boolean;
}

/** Les nouvelles versions de Platine. */
export interface News {
  mine: string;
  /** Faux si la personne préfère s'en occuper elle-même. */
  auto: boolean;
  /** La suivante, s'il y en a une. */
  next: string | null;
  /** Ce qu'elle apporte ou, à jour, ce que celle-ci a apporté. */
  notes: string[] | null;
  /** Vrai quand elle est arrivée, et vérifiée. */
  ready: boolean;
  looking: boolean;
  at: number | null;
  error: string | null;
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

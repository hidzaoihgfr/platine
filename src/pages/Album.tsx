import { ArrowLeft, MoreHorizontal, Pause, Play, Shuffle } from "lucide-react";
import type { MouseEvent, ReactNode } from "react";
import { useFrom } from "../components/Cards";
import { Button, IconButton } from "../components/ui";
import { playList, toggle } from "../lib/player";
import type { Source } from "../lib/queue";
import { back, useApp } from "../lib/store";

/** Le bouton pour revenir, quand on est venu de quelque part. */
export function Back() {
  const from = useApp((s) => s.routes[s.routes.length - 2]);
  const index = useApp((s) => s.index);
  const playlists = useApp((s) => s.playlists);
  if (!from) return null;
  const name =
    from.page === "album" ? index.albumByKey.get(from.id)?.title
    : from.page === "artist" ? index.artistByKey.get(from.id)?.name
    : from.page === "playlist" ? playlists.find((p) => p.id === from.id)?.name
    : { library: "Bibliothèque", favorites: "Favoris", playlists: "Playlists", settings: "Réglages" }[from.page];
  return (
    <button type="button" className="back" onClick={back}>
      <ArrowLeft size={18} aria-hidden />
      <span>{name ?? "Retour"}</span>
    </button>
  );
}

/** Tout lire, mélanger, et le reste dans un menu. */
export function Actions({ ids, source, onMenu, children }: { ids: number[]; source: Source; onMenu?: (e: MouseEvent) => void; children?: ReactNode }) {
  const state = useFrom(source);
  return (
    <div className="row">
      <Button primary icon={state === "playing" ? Pause : Play} disabled={!ids.length} onClick={() => (state ? toggle() : playList(ids, source))}>
        {state === "playing" ? "Pause" : state === "paused" ? "Continuer" : "Tout lire"}
      </Button>
      <Button icon={Shuffle} disabled={!ids.length} onClick={() => playList(ids, source, null, true)}>
        Aléatoire
      </Button>
      {children}
      {onMenu && <IconButton icon={MoreHorizontal} label="Plus d’actions" aria-haspopup="menu" className="boxed" onClick={onMenu} />}
    </div>
  );
}

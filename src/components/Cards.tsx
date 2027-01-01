import { Pause, Play } from "lucide-react";
import { memo, type MouseEvent, type ReactNode } from "react";
import { count } from "../lib/format";
import type { Album, Artist } from "../lib/library";
import { playList, toggle, usePlayer } from "../lib/player";
import type { Source } from "../lib/queue";
import { go } from "../lib/store";
import { listMenu } from "./menus";
import { Cover } from "./ui";

export const albumSource = (a: Album): Source => ({ kind: "album", id: a.key, name: a.title });
export const artistSource = (a: Artist): Source => ({ kind: "artist", id: a.key, name: a.name });

/** Ce que fait la file en ce moment, si elle vient d'ici. */
export function useFrom(source: Source): "playing" | "paused" | null {
  const here = usePlayer((s) => s.queue.source?.kind === source.kind && s.queue.source.id === source.id && s.queue.at >= 0);
  const playing = usePlayer((s) => s.playing);
  return here ? (playing ? "playing" : "paused") : null;
}

export function Card({ title, sub, art, label, source, ids, onOpen, onMenu, round }: { title: string; sub: string; art: ReactNode; label: string; source: Source; ids: () => number[]; onOpen: () => void; onMenu?: (e: MouseEvent) => void; round?: boolean }) {
  const state = useFrom(source);
  return (
    <div className={`card ${round ? "round" : ""} ${state ? "current" : ""}`} onContextMenu={onMenu}>
      <button type="button" className="hit" aria-label={label} onClick={onOpen} />
      <span className="card-art">
        {art}
        <button type="button" className="playbtn" aria-label={state === "playing" ? "Pause" : `Lire ${title}`} onClick={() => (state ? toggle() : playList(ids(), source))}>
          {state === "playing" ? <Pause size={18} fill="currentColor" strokeWidth={1} /> : <Play size={18} fill="currentColor" strokeWidth={1} style={{ marginLeft: 2 }} />}
        </button>
      </span>
      <span className="names">
        <span className="title">{title}</span>
        <span className="by">{sub}</span>
      </span>
    </div>
  );
}

export const AlbumCard = memo(function AlbumCard({ album: a, sub }: { album: Album; sub?: string }) {
  const ids = () => a.tracks.map((t) => t.id);
  return <Card title={a.title} sub={sub ?? a.artist} art={<Cover picture={a.picture} />} label={`Album ${a.title}, ${a.artist}`} source={albumSource(a)} ids={ids} onOpen={() => go({ page: "album", id: a.key })} onMenu={(e) => listMenu(e, a.title, ids(), albumSource(a))} />;
});

export const ArtistCard = memo(function ArtistCard({ artist: a }: { artist: Artist }) {
  const ids = () => a.tracks.map((t) => t.id);
  return <Card round title={a.name} sub={count(a.tracks.length, "titre")} art={<Cover picture={a.picture} round />} label={`Artiste ${a.name}`} source={artistSource(a)} ids={ids} onOpen={() => go({ page: "artist", id: a.key })} onMenu={(e) => listMenu(e, a.name, ids(), artistSource(a))} />;
});

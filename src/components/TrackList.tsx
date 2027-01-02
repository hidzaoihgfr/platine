import { GripVertical, Heart, MoreHorizontal, Pause, Play, X } from "lucide-react";
import { memo, useLayoutEffect, useRef, useState } from "react";
import { length } from "../lib/format";
import { artistName } from "../lib/library";
import { toggle, usePlayer } from "../lib/player";
import { toggleFavorite, useApp } from "../lib/store";
import type { Track } from "../lib/types";
import { trackMenu, type Place } from "./menus";
import { Cover, IconButton } from "./ui";

export type Row = { key: number | string; track: Track; label?: number | null } | { key: string; heading: string };

interface Props {
  rows: Row[];
  /** `album` : numéros. `list` : pochettes et albums. `queue` : serré, pour la file. */
  look: "album" | "list" | "queue";
  name: string;
  /** La ligne qui est en train de jouer, quand la liste est celle de la file. */
  currentKey?: number | string | null;
  /** Joue la ligne choisie. */
  onPlay: (index: number) => void;
  onMove?: (from: number, to: number) => void;
  onRemove?: (index: number) => void;
  place?: Place;
  /** Montre l'artiste de chaque titre, même dans un album. */
  artists?: boolean;
}

const HEIGHT = { album: 54, list: 58, queue: 62 };
/** Lignes prêtes au-dessus et en dessous de ce qu'on voit. */
const AHEAD = 6;

/** Une liste de morceaux. Seules les lignes visibles existent : dix mille titres défilent comme dix. */
export function TrackList({ rows, look, name, currentKey, onPlay, onMove, onRemove, place, artists }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const h = HEIGHT[look];
  const [[from, to], setRange] = useState<[number, number]>([0, 24]);
  const [drag, setDrag] = useState<{ from: number; to: number; y: number } | null>(null);

  useLayoutEffect(() => {
    const list = box.current;
    // Cherchée dans la page elle-même : au moment où une page naît, React ne connaît pas encore la zone qui défile autour de la liste.
    const el = list?.closest<HTMLElement>(".scroll");
    if (!el || !list) return;
    const measure = () => {
      const top = list.getBoundingClientRect().top - el.getBoundingClientRect().top;
      const a = Math.min(rows.length, Math.max(0, Math.floor(-top / h) - AHEAD));
      const b = Math.max(a, Math.min(rows.length, Math.ceil((el.clientHeight - top) / h) + AHEAD));
      setRange((r) => (r[0] === a && r[1] === b ? r : [a, b]));
    };
    measure();
    el.addEventListener("scroll", measure, { passive: true });
    const sizes = new ResizeObserver(measure);
    sizes.observe(el);
    if (el.firstElementChild) sizes.observe(el.firstElementChild);
    return () => {
      el.removeEventListener("scroll", measure);
      sizes.disconnect();
    };
  }, [rows.length, h]);

  /** Attrape une ligne par sa poignée. La liste défile toute seule près des bords. */
  const grab = (e: React.PointerEvent, index: number) => {
    if (!onMove || e.button !== 0) return;
    e.preventDefault();
    const list = box.current!;
    const el = list.closest<HTMLElement>(".scroll")!;
    const handle = e.currentTarget as HTMLElement;
    handle.setPointerCapture(e.pointerId);
    const offset = e.clientY - list.getBoundingClientRect().top - index * h;
    let y = e.clientY;
    let now = { from: index, to: index, y: index * h };
    let raf = 0;
    const step = () => {
      const r = el.getBoundingClientRect();
      const pull = y < r.top + 50 ? y - r.top - 50 : y > r.bottom - 50 ? y - r.bottom + 50 : 0;
      if (pull) el.scrollTop += Math.max(-14, Math.min(14, pull / 3));
      const at = Math.max(0, Math.min((rows.length - 1) * h, y - list.getBoundingClientRect().top - offset));
      now = { from: index, to: Math.round(at / h), y: at };
      setDrag(now);
      raf = requestAnimationFrame(step);
    };
    const onPointerMove = (m: PointerEvent) => (y = m.clientY);
    const end = (drop: boolean) => () => {
      cancelAnimationFrame(raf);
      for (const [n, f] of events) handle.removeEventListener(n, f as EventListener);
      window.removeEventListener("keydown", onKey, true);
      setDrag(null);
      if (drop && now.to !== index) onMove(index, now.to);
    };
    const onKey = (k: KeyboardEvent) => {
      if (k.key !== "Escape") return;
      k.stopPropagation();
      end(false)();
    };
    const events: [string, unknown][] = [["pointermove", onPointerMove], ["pointerup", end(true)], ["pointercancel", end(false)]];
    for (const [n, f] of events) handle.addEventListener(n, f as EventListener);
    window.addEventListener("keydown", onKey, true);
    raf = requestAnimationFrame(step);
  };

  const shown: number[] = [];
  for (let i = from; i < to && i < rows.length; i++) shown.push(i);
  if (drag && !shown.includes(drag.from)) shown.push(drag.from);

  const top = (i: number) => {
    if (!drag) return i * h;
    if (i === drag.from) return drag.y;
    if (drag.from < i && i <= drag.to) return (i - 1) * h;
    if (drag.to <= i && i < drag.from) return (i + 1) * h;
    return i * h;
  };

  return (
    <div ref={box} className={`tracks look-${look} ${drag ? "dragging" : ""} ${onMove ? "sortable" : ""}`} role="list" aria-label={name} style={{ height: rows.length * h }}>
      {shown.map((i) => {
        const r = rows[i];
        const style = { transform: `translateY(${top(i)}px)`, height: h };
        if ("heading" in r)
          return (
            <div key={r.key} className="heading" style={style}>
              {r.heading}
            </div>
          );
        return (
          <div key={r.key} className={`slot ${drag?.from === i ? "held" : ""}`} role="listitem" aria-setsize={rows.length} aria-posinset={i + 1} style={style}>
            <TrackRow track={r.track} label={r.label} look={look} index={i} current={currentKey === undefined ? undefined : currentKey === r.key} onPlay={onPlay} onGrab={onMove && grab} onMove={onMove} last={rows.length - 1} onRemove={onRemove} place={place} artists={artists} />
          </div>
        );
      })}
    </div>
  );
}

interface RowProps extends Pick<Props, "look" | "onPlay" | "onMove" | "onRemove" | "place" | "artists"> {
  track: Track;
  label?: number | null;
  index: number;
  last: number;
  /** Dit d'avance, ou laissé à la ligne : c'est alors le morceau qui joue, d'où qu'il vienne. */
  current?: boolean;
  onGrab?: (e: React.PointerEvent, index: number) => void;
}

const TrackRow = memo(function TrackRow({ track: t, label, look, index, last, current, onPlay, onGrab, onMove, onRemove, place, artists }: RowProps) {
  const playingId = usePlayer((s) => s.queue.entries[s.queue.at]?.id);
  const mine = current ?? playingId === t.id;
  const playing = usePlayer((s) => s.playing) && mine;
  const favorite = useApp((s) => s.favorites.has(t.id));
  const artist = artistName(t.artist);
  const menu = (e: React.MouseEvent) => trackMenu(e, t, { ...place, remove: onRemove && { label: place?.playlist ? "Retirer de la playlist" : "Retirer de la file", run: () => onRemove(index) } });
  const act = () => (mine ? toggle() : onPlay(index));

  return (
    <div
      className={`track ${mine ? "current" : ""} ${playing ? "playing" : ""}`}
      onContextMenu={menu}
      onKeyDown={(e) => {
        // Alt et une flèche : déplacer sans la souris.
        if (!onMove || !e.altKey || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
        e.preventDefault();
        const to = index + (e.key === "ArrowUp" ? -1 : 1);
        if (to >= 0 && to <= last) onMove(index, to);
      }}
    >
      <button type="button" className="hit" aria-label={`${playing ? "Mettre en pause" : "Lire"} ${t.title}, ${artist}`} onClick={act} />
      {look === "album" ? (
        <span className="num" aria-hidden>
          <span className="n">{mine ? <Bars /> : (label ?? "–")}</span>
          {playing ? <Pause size={15} fill="currentColor" /> : <Play size={15} fill="currentColor" />}
        </span>
      ) : (
        <span className="art" aria-hidden>
          <Cover picture={t.picture} small />
          <span className="over">{mine ? <Bars /> : null}{playing ? <Pause size={17} fill="currentColor" /> : <Play size={17} fill="currentColor" />}</span>
        </span>
      )}
      <span className="names">
        <span className="title">{t.title}</span>
        {(look !== "album" || artists) && <span className="by">{artist}</span>}
      </span>
      {look === "list" && <span className="album">{t.album ?? ""}</span>}
      {look !== "queue" && <IconButton icon={Heart} size={17} label={favorite ? "Retirer des favoris" : "Ajouter aux favoris"} aria-pressed={favorite} filled={favorite} on={favorite} className="heart" tip="none" onClick={() => toggleFavorite(t.id)} />}
      <span className="time">{length(t.duration)}</span>
      {look === "queue" && onRemove ? <IconButton icon={X} size={16} label="Retirer de la file" tip="none" className="more" onClick={() => onRemove(index)} /> : <IconButton icon={MoreHorizontal} size={18} label={`Plus d’actions pour ${t.title}`} tip="none" aria-haspopup="menu" className="more" onClick={menu} />}
      {onGrab && (
        <span className="grip" onPointerDown={(e) => onGrab(e, index)} aria-hidden>
          <GripVertical size={16} />
        </span>
      )}
    </div>
  );
});

/** Trois barres qui dansent : ce morceau joue. */
function Bars() {
  return (
    <span className="bars">
      <i />
      <i />
      <i />
    </span>
  );
}

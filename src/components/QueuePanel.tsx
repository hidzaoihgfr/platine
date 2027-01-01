import { useMemo } from "react";
import { clearQueue, jump, moveInQueue, removeFromQueue, usePlayer } from "../lib/player";
import { useApp } from "../lib/store";
import { TrackList, type Row } from "./TrackList";
import { Scroll } from "./ui";

export function QueuePanel() {
  const queue = usePlayer((s) => s.queue);
  const byId = useApp((s) => s.index.byId);
  const first = queue.at + 1;
  const rows = useMemo(() => queue.entries.slice(first).flatMap((e): Row[] => (byId.has(e.id) ? [{ key: e.key, track: byId.get(e.id)! }] : [])), [queue.entries, first, byId]);
  return (
    <aside className="glass queue" aria-label="File d’attente">
      <div className="queue-head">
        <h2>À suivre</h2>
        {rows.length > 0 && (
          <button type="button" className="link" onClick={clearQueue}>
            Vider
          </button>
        )}
      </div>
      {queue.source && rows.length > 0 && <p className="faint from">Depuis {queue.source.name}</p>}
      <Scroll>
        {rows.length ? (
          <TrackList rows={rows} look="queue" name="À suivre" currentKey={null} onPlay={(i) => jump(rows[i].key as number)} onMove={(a, b) => moveInQueue(first + a, first + b)} onRemove={(i) => removeFromQueue(rows[i].key as number)} />
        ) : (
          <p className="faint empty">{queue.at < 0 ? "Rien pour l’instant." : queue.repeat === "off" ? "C’est le dernier morceau." : "La file recommencera du début."}</p>
        )}
      </Scroll>
    </aside>
  );
}

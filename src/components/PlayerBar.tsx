import { Heart, ListMusic, Pause, Play, Repeat, Repeat1, Shuffle, SkipBack, SkipForward, Volume1, Volume2, VolumeX } from "lucide-react";
import { useRef } from "react";
import { clock, length } from "../lib/format";
import { artistKey, artistName, performers } from "../lib/library";
import { cycleRepeat, next, position, previous, seek, setVolume, toggle, toggleMute, toggleShuffle, useCurrent, usePlayer } from "../lib/player";
import { go, toggleFavorite, useApp, useNarrow } from "../lib/store";
import { trackMenu } from "./menus";
import { SmoothSlider } from "./SmoothSlider";
import { Cover, Glow, IconButton } from "./ui";

const REPEAT = { off: "Répéter la file", all: "Répéter ce morceau", one: "Ne plus répéter" };

export function PlayerBar() {
  const t = useCurrent();
  const { playing, duration, volume, muted } = usePlayer();
  const shuffled = usePlayer((s) => !!s.queue.order);
  const repeat = usePlayer((s) => s.queue.repeat);
  const narrow = useNarrow();
  const queueOpen = useApp((s) => (narrow ? s.queueOver : s.queueOpen));
  const favorite = useApp((s) => !!t && s.favorites.has(t.id));
  const elapsed = useRef<HTMLSpanElement>(null);

  const silent = muted || volume === 0;
  const Speaker = silent ? VolumeX : volume < 0.5 ? Volume1 : Volume2;
  const lead = t && artistKey(performers(t.artist)[0] ?? "");

  return (
    <footer className="glass player" aria-label="Lecteur">
      <Glow picture={t?.picture ?? null} />
      <div className="now" onContextMenu={(e) => t && trackMenu(e, t)}>
        {t ? (
          <>
            <button type="button" className="plain" aria-label={t.album ? `Ouvrir l’album ${t.album}` : "Pochette"} disabled={!t.albumKey} onClick={() => go({ page: "album", id: t.albumKey })}>
              <Cover picture={t.picture} small />
            </button>
            <span className="names">
              <span className="title" title={t.title}>
                {t.title}
              </span>
              <button type="button" className="by link" onClick={() => go({ page: "artist", id: lead! })}>
                {artistName(t.artist)}
              </button>
            </span>
            <IconButton icon={Heart} label={favorite ? "Retirer des favoris" : "Ajouter aux favoris"} aria-pressed={favorite} filled={favorite} on={favorite} className="heart" onClick={() => toggleFavorite(t.id)} />
          </>
        ) : (
          <span className="faint">Choisis un morceau pour commencer</span>
        )}
      </div>

      <div className="controls">
        <div className="buttons">
          <IconButton icon={Shuffle} size={18} label={shuffled ? "Arrêter le mélange" : "Mélanger"} aria-pressed={shuffled} on={shuffled} onClick={toggleShuffle} />
          <IconButton icon={SkipBack} size={20} filled label="Précédent" disabled={!t} onClick={previous} />
          <button type="button" className="playbtn" aria-label={playing ? "Pause" : "Lire"} disabled={!t} onClick={toggle}>
            {playing ? <Pause size={21} fill="currentColor" strokeWidth={1} /> : <Play size={21} fill="currentColor" strokeWidth={1} style={{ marginLeft: 2 }} />}
          </button>
          <IconButton icon={SkipForward} size={20} filled label="Suivant" disabled={!t} onClick={next} />
          <IconButton icon={repeat === "one" ? Repeat1 : Repeat} size={18} label={REPEAT[repeat]} aria-pressed={repeat !== "off"} on={repeat !== "off"} onClick={cycleRepeat} />
        </div>
        <div className="progress">
          <span ref={elapsed} className="num">
            {t ? clock(position()) : "–:––"}
          </span>
          <SmoothSlider
            label="Position dans le morceau"
            min={0}
            max={duration || 1}
            step={0.1}
            keyStep={5}
            smoothing={0}
            read={position}
            live={playing}
            disabled={!t || !duration}
            say={(v) => `${clock(v)} sur ${clock(duration)}`}
            onFrame={(v) => {
              const text = t ? clock(v) : "–:––";
              if (elapsed.current && elapsed.current.textContent !== text) elapsed.current.textContent = text;
            }}
            onCommit={seek}
          />
          <span className="num">{t ? length(duration) : "–:––"}</span>
        </div>
      </div>

      <div className="side">
        <IconButton icon={Speaker} label={silent ? "Remettre le son" : "Couper le son"} onClick={toggleMute} />
        <div className="volume" onWheel={(e) => setVolume(volume - Math.sign(e.deltaY) * 0.05)}>
          <SmoothSlider label="Volume" min={0} max={100} step={1} keyStep={5} value={muted ? 0 : volume * 100} say={(v) => `${Math.round(v)} %`} onInput={(v) => setVolume(v / 100)} />
        </div>
        <IconButton icon={ListMusic} label={queueOpen ? "Cacher la file d’attente" : "Montrer la file d’attente"} aria-pressed={queueOpen} on={queueOpen} onClick={() => useApp.setState(narrow ? { queueOver: !queueOpen } : { queueOpen: !queueOpen })} />
      </div>
    </footer>
  );
}

import { getCurrentWindow } from "@tauri-apps/api/window";
import { motion } from "framer-motion";
import { Copy, Disc3, Heart, LibraryBig, ListMusic, Minus, Settings, Square, X, type LucideIcon } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { isTauri } from "../lib/ipc";
import { go, here, useApp } from "../lib/store";
import type { Route } from "../lib/types";
import { playlistMenu } from "./menus";
import { Mosaic } from "./ui";

/** La barre de titre, à la place de celle de Windows. */
export function TitleBar() {
  const [full, setFull] = useState(false);
  useEffect(() => {
    if (!isTauri) return;
    const w = getCurrentWindow();
    const look = () => void w.isMaximized().then(setFull).catch(() => {});
    look();
    const stop = w.onResized(look);
    return () => void stop.then((f) => f()).catch(() => {});
  }, []);
  return (
    <header className="titlebar" data-tauri-drag-region>
      <span className="brand">
        <Disc3 size={15} strokeWidth={2.2} aria-hidden />
        PLATINE
      </span>
      {isTauri && (
        <span className="winbtns">
          <button type="button" aria-label="Réduire" onClick={() => void getCurrentWindow().minimize()}>
            <Minus size={16} />
          </button>
          <button type="button" aria-label={full ? "Rétablir" : "Agrandir"} onClick={() => void getCurrentWindow().toggleMaximize()}>
            {full ? <Copy size={13} style={{ transform: "scaleX(-1)" }} /> : <Square size={13} />}
          </button>
          <button type="button" className="close" aria-label="Fermer" onClick={() => void getCurrentWindow().close()}>
            <X size={17} />
          </button>
        </span>
      )}
    </header>
  );
}

const PAGES: { to: Route; label: string; icon: LucideIcon }[] = [
  { to: { page: "library" }, label: "Bibliothèque", icon: LibraryBig },
  { to: { page: "favorites" }, label: "Favoris", icon: Heart },
  { to: { page: "playlists" }, label: "Playlists", icon: ListMusic },
];

const spring = { type: "spring", stiffness: 420, damping: 34 } as const;

/** `dot` : il y a quelque chose à voir là. */
function NavButton({ to, label, icon: Icon, dot }: (typeof PAGES)[number] & { dot?: boolean }) {
  const on = useApp((s) => s.routes[0].page === to.page);
  return (
    <button type="button" className={`nav-item ${on ? "active" : ""}`} aria-label={label} aria-current={on ? "page" : undefined} data-tip={label} data-side="right" onClick={() => go(to)}>
      {on && <motion.i className="nav-pill" layoutId="nav-pill" transition={spring} />}
      <Icon size={20} strokeWidth={1.8} aria-hidden />
      {dot && <i className="nav-dot" aria-hidden />}
    </button>
  );
}

export function Sidebar() {
  const ref = useRef<HTMLElement>(null);
  const playlists = useApp((s) => s.playlists);
  const byId = useApp((s) => s.index.byId);
  const route = useApp(here);
  const fresh = useApp((s) => !!s.news?.ready);
  // Le halo de Pulse : une lueur suit la souris dans la barre.
  const light = (e: React.MouseEvent) => {
    const r = ref.current!.getBoundingClientRect();
    ref.current!.style.setProperty("--mx", `${e.clientX - r.left}px`);
    ref.current!.style.setProperty("--my", `${e.clientY - r.top}px`);
  };
  return (
    <nav ref={ref} className="glass sidebar" aria-label="Menu" onMouseMove={light}>
      <i className="halo" aria-hidden />
      {PAGES.map((p) => (
        <NavButton key={p.to.page} {...p} />
      ))}
      {playlists.length > 0 && <hr />}
      <div className="pinned">
        {playlists.map((p) => (
          <button
            key={p.id}
            type="button"
            className={`nav-item ${route.page === "playlist" && route.id === p.id ? "active" : ""}`}
            aria-label={`Playlist ${p.name}`}
            title={p.name}
            onClick={() => go({ page: "playlist", id: p.id })}
            onContextMenu={(e) => playlistMenu(e, p)}
          >
            <Mosaic className="tiny" pictures={p.tracks.slice(0, 40).map((id) => byId.get(id)?.picture ?? null)} />
          </button>
        ))}
      </div>
      <NavButton to={{ page: "settings" }} label="Réglages" icon={Settings} dot={fresh} />
    </nav>
  );
}

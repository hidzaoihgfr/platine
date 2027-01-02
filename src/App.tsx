import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { AnimatePresence, motion } from "framer-motion";
import { FolderPlus } from "lucide-react";
import { Component, useEffect, useState, type ReactNode } from "react";
import { Floating } from "./components/Floating";
import { PlayerBar } from "./components/PlayerBar";
import { QueuePanel } from "./components/QueuePanel";
import { Sidebar, TitleBar } from "./components/Shell";
import { isTauri, message } from "./lib/ipc";
import { artistName } from "./lib/library";
import { askLink, followLinks, isLink } from "./lib/links";
import { followNews } from "./lib/news";
import { next, position, previous, restore, seek, setVolume, toggle, useCurrent, usePlayer } from "./lib/player";
import { addFolder, back, go, here, load, rescan, restoreHabits, routeKey, toast, useApp, useNarrow, visit, watch } from "./lib/store";
import { LibraryPage } from "./pages/Library";
import { AlbumPage, ArtistPage, FavoritesPage, PlaylistPage, PlaylistsPage } from "./pages/Lists";
import { SettingsPage } from "./pages/Settings";

function CurrentPage() {
  const r = useApp(here);
  switch (r.page) {
    case "album":
      return <AlbumPage id={r.id} />;
    case "artist":
      return <ArtistPage id={r.id} />;
    case "playlist":
      return <PlaylistPage id={r.id} />;
    case "favorites":
      return <FavoritesPage />;
    case "playlists":
      return <PlaylistsPage />;
    case "settings":
      return <SettingsPage />;
    default:
      return <LibraryPage />;
  }
}

/** Ouvre la bibliothèque, retrouve la file, puis cherche les nouveautés en silence. */
let opened = false;
async function open() {
  if (opened) return;
  opened = true;
  try {
    await Promise.all([load(), restoreHabits()]);
    await restore();
    watch();
    followNews().catch(() => {});
    void followLinks();
    if (useApp.getState().folders.length) await rescan();
  } catch (e) {
    useApp.setState({ ready: true });
    toast(message(e), { bad: true });
  }
}

/** Ce que le moteur d'affichage ferait de lui-même : recharger la page couperait la musique, et personne ne veut l'imprimer. */
const BROWSER = ["F3", "F5", "F7"];
const BROWSER_CTRL = ["g", "j", "p", "r", "s", "u"];

const does = (e: Event, f: () => void) => (e.preventDefault(), f());
const typing = (e: Event) => (e.target as HTMLElement).closest?.("input, textarea, [contenteditable]");

function useKeys() {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const { ask, menu } = useApp.getState();
      const ctrl = e.ctrlKey || e.metaKey;
      if (BROWSER.includes(e.key) || (ctrl && !e.altKey && BROWSER_CTRL.includes(e.key.toLowerCase()))) return e.preventDefault();
      if (e.defaultPrevented || ask || menu) return;
      const on = (f: () => void) => does(e, f);
      if (ctrl && !e.altKey && e.key.toLowerCase() === "f")
        return on(() => {
          if (here(useApp.getState()).page !== "library") go({ page: "library" });
          useApp.setState((s) => ({ searching: s.searching + 1 }));
        });
      if (e.altKey && e.key === "ArrowLeft") return on(back);
      if (e.key === "Escape") return useApp.setState({ queueOver: false });
      if (typing(e)) return;
      // Espace commande toujours la musique, même si le dernier bouton cliqué a encore la main.
      if (e.code === "Space" && !ctrl && !e.altKey) return on(() => !e.repeat && toggle());
      if (ctrl && e.key === "ArrowRight") return on(next);
      if (ctrl && e.key === "ArrowLeft") return on(previous);
      if (e.shiftKey && e.key === "ArrowRight") return on(() => seek(position() + 10));
      if (e.shiftKey && e.key === "ArrowLeft") return on(() => seek(position() - 10));
      if (ctrl && e.key === "ArrowUp") return on(() => setVolume(usePlayer.getState().volume + 0.05));
      if (ctrl && e.key === "ArrowDown") return on(() => setVolume(usePlayer.getState().volume - 0.05));
    };
    const noSpaceClick = (e: KeyboardEvent) => {
      const { ask, menu } = useApp.getState();
      if (e.code === "Space" && !typing(e) && !ask && !menu) e.preventDefault();
    };
    // Le bouton « précédent » de la souris.
    /** Un lien copié dans le navigateur, collé n'importe où dans Platine. */
    const onPaste = (e: ClipboardEvent) => {
      const text = e.clipboardData?.getData("text") ?? "";
      const { ask, folders } = useApp.getState();
      if (!typing(e) && !ask && folders.length && isLink(text)) does(e, () => void askLink(text.trim()));
    };
    const onMouse = (e: MouseEvent) => {
      if (e.button !== 3) return;
      e.preventDefault();
      const { ask, menu } = useApp.getState();
      if (!ask && !menu) back();
    };
    addEventListener("keydown", onKey);
    addEventListener("keyup", noSpaceClick, true);
    addEventListener("mouseup", onMouse);
    addEventListener("paste", onPaste);
    addEventListener("focus", visit);
    return () => {
      removeEventListener("keydown", onKey);
      removeEventListener("keyup", noSpaceClick, true);
      removeEventListener("mouseup", onMouse);
      removeEventListener("paste", onPaste);
      removeEventListener("focus", visit);
    };
  }, []);
}

/** Un dossier déposé sur la fenêtre rejoint la bibliothèque. */
function DropZone() {
  const [over, setOver] = useState(false);
  useEffect(() => {
    if (!isTauri) return;
    const stop = getCurrentWebview().onDragDropEvent(({ payload: p }) => {
      if (p.type === "enter") setOver(p.paths.length > 0);
      else if (p.type !== "over") setOver(false);
      if (p.type === "drop") void (async () => {
        for (const path of p.paths) if (await addFolder(path)) go({ page: "library" });
      })();
    });
    return () => void stop.then((f) => f()).catch(() => {});
  }, []);
  return (
    <AnimatePresence>
      {over && (
        <motion.div className="drop" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.15 }}>
          <div className="glass floating">
            <FolderPlus size={30} strokeWidth={1.5} aria-hidden />
            Dépose ton dossier de musique
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}

/** Le nom de la fenêtre suit la musique : on le lit dans la barre des tâches. */
function useTitle() {
  const t = useCurrent();
  const playing = usePlayer((s) => s.playing);
  const title = t && playing ? `${t.title} · ${artistName(t.artist)}` : "Platine";
  useEffect(() => {
    document.title = title;
    if (isTauri) void getCurrentWindow().setTitle(title).catch(() => {});
  }, [title]);
}

export default function App() {
  const key = useApp((s) => routeKey(here(s)));
  const narrow = useNarrow();
  const queueOpen = useApp((s) => (narrow ? s.queueOver : s.queueOpen));
  const ready = useApp((s) => s.ready);
  useKeys();
  useTitle();
  useEffect(() => void open(), []);
  useEffect(() => {
    // La fenêtre reste cachée jusqu'ici : pas d'éclair blanc au lancement.
    if (ready && isTauri) requestAnimationFrame(() => void getCurrentWindow().show().catch(() => {}));
  }, [ready]);
  return (
    <div className="app">
      <TitleBar />
      <div className={`body ${queueOpen && !narrow ? "with-queue" : ""}`}>
        <Sidebar />
        <motion.div key={key} className="main" initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.28, ease: [0.22, 1, 0.36, 1] }}>
          <CurrentPage />
        </motion.div>
        {queueOpen && <QueuePanel />}
      </div>
      <PlayerBar />
      <Floating />
      <DropZone />
    </div>
  );
}

/** Une panne de l'écran ne doit jamais laisser une fenêtre vide. */
export class Safe extends Component<{ children: ReactNode }, { error: string | null }> {
  state = { error: null as string | null };
  static getDerivedStateFromError(e: unknown) {
    return { error: message(e) };
  }
  render() {
    if (this.state.error === null) return this.props.children;
    return (
      <div className="app">
        <TitleBar />
        <div className="nothing">
          <h2>Platine a trébuché</h2>
          <p>{this.state.error}</p>
          <button type="button" className="btn primary" onClick={() => location.reload()}>
            Recommencer
          </button>
        </div>
      </div>
    );
  }
}

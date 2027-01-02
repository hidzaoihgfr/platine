import { ArrowDownUp, FolderPlus, Link2, Music, Pause, Play, Search, Shuffle, X } from "lucide-react";
import { useDeferredValue, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { AlbumCard, ArtistCard } from "../components/Cards";
import { LinkBar, LinkOffer } from "../components/LinkBar";
import { ScanBar } from "../components/ScanBar";
import { TrackList, type Row } from "../components/TrackList";
import { Button, Cover, Glow, Page } from "../components/ui";
import { count } from "../lib/format";
import { call, message } from "../lib/ipc";
import { artistName, search, sortAlbums, sortTracks, type AlbumSort, type TrackSort } from "../lib/library";
import { addLink, askLink, isLink, linkNotes } from "../lib/links";
import { playList, toggle, useCurrent, usePlayer } from "../lib/player";
import { addFolder, go, openMenu, pickFolder, toast, useApp, type Tab } from "../lib/store";
import type { Track } from "../lib/types";

const TABS: [Tab, string][] = [
  ["albums", "Albums"],
  ["artists", "Artistes"],
  ["tracks", "Titres"],
];
const ALBUM_SORTS: Record<AlbumSort, string> = { recent: "Ajout récent", title: "Nom", artist: "Artiste", year: "Année" };
const TRACK_SORTS: Record<TrackSort, string> = { recent: "Ajout récent", title: "Nom", artist: "Artiste", plays: "Plus écoutés" };

export const listRows = (tracks: Track[]): Row[] => tracks.map((t) => ({ key: t.id, track: t }));

/** Le dernier Ctrl + F déjà servi : revenir sur la page plus tard ne reprend pas le clavier. */
let answered = 0;

export function LibraryPage() {
  const { ready, index, folders, query, searching, tab, albumSort, trackSort, links } = useApp();
  const typed = useDeferredValue(query).trim();
  const field = useRef<HTMLInputElement>(null);
  useLayoutEffect(() => {
    if (searching === answered) return;
    answered = searching;
    field.current?.focus();
    field.current?.select();
  }, [searching]);

  if (!ready) return <Page>{null}</Page>;
  if (!folders.length) return <Welcome />;
  const real = tab === "albums" && !index.albums.length ? "tracks" : tab;
  const sorts = real === "albums" ? ALBUM_SORTS : TRACK_SORTS;
  const sort = real === "albums" ? albumSort : trackSort;
  const take = () =>
    void addLink(typed).then(
      () => useApp.setState({ query: "" }),
      (e) => toast(message(e), { bad: true }),
    );

  return (
    <Page>
      <div className="inner">
        <header className="page-head">
          <h1>Bibliothèque</h1>
          <Button icon={Link2} className="add" aria-label="Ajouter un lien" onClick={() => void askLink()}>
            <span>Ajouter un lien</span>
          </Button>
          <label className="glass search">
            <Search size={18} aria-hidden />
            <input ref={field} type="search" aria-label="Rechercher dans ma musique" placeholder="Titre, album ou artiste" value={query} onChange={(e) => useApp.setState({ query: e.target.value })} onKeyDown={(e) => e.key === "Escape" && (e.stopPropagation(), query ? useApp.setState({ query: "" }) : e.currentTarget.blur())} spellCheck={false} />
            {query && (
              <button type="button" className="plain" aria-label="Effacer la recherche" onClick={() => (useApp.setState({ query: "" }), field.current?.focus())}>
                <X size={16} />
              </button>
            )}
          </label>
        </header>
        <ScanBar />
        <LinkBar />
        {isLink(typed) ? (
          <LinkOffer add={take} notes={linkNotes(links)} />
        ) : typed ? (
          <Results query={typed} />
        ) : !index.byId.size ? (
          <NoMusic />
        ) : (
          <>
            <Hero />
            <div className="bar">
              <div className="seg" role="tablist" aria-label="Classement">
                {TABS.map(([id, label]) => (
                  <button key={id} type="button" role="tab" aria-selected={real === id} className={real === id ? "on" : ""} onClick={() => useApp.setState({ tab: id })}>
                    {label}
                  </button>
                ))}
              </div>
              <span className="faint count">{real === "albums" ? count(index.albums.length, "album") : real === "artists" ? count(index.artists.length, "artiste") : count(index.byId.size, "titre")}</span>
              {real !== "artists" && (
                <button
                  type="button"
                  className="btn sort"
                  aria-haspopup="menu"
                  onClick={(e) =>
                    openMenu(
                      e,
                      Object.entries(sorts).map(([k, label]) => ({ label, checked: k === sort, run: () => useApp.setState(real === "albums" ? { albumSort: k as AlbumSort } : { trackSort: k as TrackSort }) })),
                      "Trier par",
                    )
                  }
                >
                  <ArrowDownUp size={15} aria-hidden />
                  {(sorts as Record<string, string>)[sort]}
                </button>
              )}
            </div>
            {real === "albums" && <Albums />}
            {real === "artists" && (
              <div className="grid">
                {index.artists.map((a) => (
                  <ArtistCard key={a.key} artist={a} />
                ))}
              </div>
            )}
            {real === "tracks" && <Titles />}
          </>
        )}
      </div>
    </Page>
  );
}

function Albums() {
  const albums = useApp((s) => s.index.albums);
  const how = useApp((s) => s.albumSort);
  const sorted = useMemo(() => sortAlbums(albums, how), [albums, how]);
  return (
    <div className="grid">
      {sorted.map((a) => (
        <AlbumCard key={a.key} album={a} />
      ))}
    </div>
  );
}

function Titles() {
  const byId = useApp((s) => s.index.byId);
  const how = useApp((s) => s.trackSort);
  const tracks = useMemo(() => sortTracks([...byId.values()], how), [byId, how]);
  const rows = useMemo(() => listRows(tracks), [tracks]);
  const ids = tracks.map((t) => t.id);
  return (
    <section className="glass panel">
      <TrackList rows={rows} look="list" name="Tous les titres" onPlay={(i) => playList(ids, { kind: "library", name: "tous les titres" }, i)} />
    </section>
  );
}

/** La grande plaque du haut : la musique en cours, ou celle qu'on a laissée. */
function Hero() {
  const index = useApp((s) => s.index);
  const source = usePlayer((s) => s.queue.source);
  const playing = usePlayer((s) => s.playing);
  const t = useCurrent();
  const everything = () => playList([...index.byId.keys()], { kind: "library", name: "toute ta musique" }, null, true);

  if (!t) {
    const newest = index.albums.reduce<(typeof index.albums)[number] | null>((a, b) => (!a || b.added > a.added ? b : a), null);
    if (!newest)
      return (
        <section className="glass hero">
          <div className="hero-in">
            <div className="hero-text">
              <h2>Toute ta musique, ici</h2>
              <p>{count(index.byId.size, "titre")}</p>
              <div className="row">
                <Button primary icon={Play} onClick={everything}>
                  Lire au hasard
                </Button>
              </div>
            </div>
          </div>
        </section>
      );
    return (
      <section className="glass hero">
        <Glow picture={newest.picture} />
        <div className="hero-in">
          <Cover picture={newest.picture} />
          <div className="hero-text">
            <p>Dernier album ajouté</p>
            <h2>{newest.title}</h2>
            <p>
              {newest.artist} · {count(newest.tracks.length, "titre")}
            </p>
            <div className="row">
              <Button primary icon={Play} onClick={() => playList(newest.tracks.map((x) => x.id), { kind: "album", id: newest.key, name: newest.title }, 0)}>
                Écouter l’album
              </Button>
              <Button icon={Shuffle} onClick={everything}>
                Tout mélanger
              </Button>
            </div>
          </div>
        </div>
      </section>
    );
  }

  const album = source?.kind === "album" ? index.albumByKey.get(String(source.id)) : undefined;
  const open = album ? () => go({ page: "album", id: album.key }) : t.albumKey ? () => go({ page: "album", id: t.albumKey }) : undefined;
  return (
    <section className="glass hero">
      <Glow picture={t.picture} />
      <div className="hero-in">
        <button type="button" className="plain" disabled={!open} aria-label={`Ouvrir l’album ${t.album ?? ""}`} onClick={open}>
          <Cover picture={t.picture} />
        </button>
        <div className="hero-text">
          <p>{playing ? "En ce moment" : "Reprendre où tu t’es arrêté"}</p>
          <h2>{album ? album.title : t.title}</h2>
          <p>{album ? `${t.title} · ${artistName(t.artist)}` : `${artistName(t.artist)}${source ? ` · depuis ${source.name}` : ""}`}</p>
          <div className="row">
            <Button primary icon={playing ? Pause : Play} onClick={toggle}>
              {playing ? "Pause" : "Continuer"}
            </Button>
            <Button icon={Shuffle} onClick={everything}>
              Tout mélanger
            </Button>
          </div>
        </div>
      </div>
    </section>
  );
}

function Results({ query }: { query: string }) {
  const index = useApp((s) => s.index);
  const found = useMemo(() => search(index, query), [index, query]);
  const rows = useMemo(() => listRows(found.tracks), [found]);
  const [all, setAll] = useState(false);
  const albums = all ? found.albums : found.albums.slice(0, 10);
  if (!found.tracks.length && !found.albums.length && !found.artists.length)
    return (
      <div className="nothing">
        <Search size={34} strokeWidth={1.4} aria-hidden />
        <h2>Rien pour « {query} »</h2>
        <p>Essaie un autre mot, ou seulement le début.</p>
      </div>
    );
  return (
    <>
      {found.artists.length > 0 && (
        <section>
          <h2 className="section">Artistes</h2>
          <div className="grid small">
            {found.artists.slice(0, 8).map((a) => (
              <ArtistCard key={a.key} artist={a} />
            ))}
          </div>
        </section>
      )}
      {albums.length > 0 && (
        <section>
          <h2 className="section">
            Albums
            {found.albums.length > 10 && (
              <button type="button" className="link" onClick={() => setAll(!all)}>
                {all ? "En montrer moins" : `Voir les ${found.albums.length}`}
              </button>
            )}
          </h2>
          <div className="grid">
            {albums.map((a) => (
              <AlbumCard key={a.key} album={a} />
            ))}
          </div>
        </section>
      )}
      {rows.length > 0 && (
        <section>
          <h2 className="section">
            Titres <span className="faint count">{count(rows.length, "titre")}</span>
          </h2>
          <div className="glass panel">
            <TrackList rows={rows} look="list" name="Titres trouvés" onPlay={(i) => playList(found.tracks.map((t) => t.id), { kind: "search", name: `la recherche « ${query} »` }, i)} />
          </div>
        </section>
      )}
    </>
  );
}

/** Le tout premier lancement. */
function Welcome() {
  const [usual, setUsual] = useState<string | null>(null);
  useEffect(() => void call<string | null>("music_folder").then(setUsual).catch(() => {}), []);
  return (
    <Page>
      <div className="inner welcome">
        <div className="glass screen" aria-hidden>
          <span>
            {[14, 42, 26, 74, 50, 90, 38, 58, 18].map((h, i) => (
              <i key={i} style={{ height: h + "%" }} />
            ))}
          </span>
        </div>
        <h1>Où est ta musique ?</h1>
        <p className="muted">Choisis un dossier de ton PC, ou dépose-le ici. Platine lit tes fichiers sans jamais les modifier.</p>
        <div className="row">
          <Button primary icon={FolderPlus} onClick={() => void pickFolder()}>
            Choisir un dossier
          </Button>
          {usual && (
            <Button icon={Music} title={usual} onClick={() => void addFolder(usual)}>
              Utiliser mon dossier Musique
            </Button>
          )}
        </div>
      </div>
    </Page>
  );
}

function NoMusic() {
  const scan = useApp((s) => s.scan);
  if (scan?.running) return null;
  return (
    <div className="nothing">
      <Music size={34} strokeWidth={1.4} aria-hidden />
      <h2>Pas encore de musique ici</h2>
      <p>Aucun morceau dans les dossiers choisis. Ajoutes-en un autre, ou vérifie ceux que tu as.</p>
      <div className="row">
        <Button primary icon={FolderPlus} onClick={() => void pickFolder()}>
          Ajouter un dossier
        </Button>
        <Button onClick={() => go({ page: "settings" })}>Voir les dossiers</Button>
      </div>
    </div>
  );
}

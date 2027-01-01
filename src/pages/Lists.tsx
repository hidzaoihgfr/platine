import { Disc3, Heart, ListMusic, Pencil, Plus } from "lucide-react";
import { useMemo } from "react";
import { AlbumCard, albumSource, artistSource, Card } from "../components/Cards";
import { listMenu, newPlaylist, playlistMenu, renameDialog } from "../components/menus";
import { TrackList, type Row } from "../components/TrackList";
import { Button, Cover, Glow, IconButton, Mosaic, Page } from "../components/ui";
import { count, total } from "../lib/format";
import { playList } from "../lib/player";
import { moved, type Source } from "../lib/queue";
import { go, setPlaylist, toast, useApp } from "../lib/store";
import type { Playlist, Track } from "../lib/types";
import { Actions, Back } from "./Album";
import { listRows } from "./Library";

const ids = (tracks: Track[]) => tracks.map((t) => t.id);
const length = (tracks: Track[]) => tracks.reduce((s, t) => s + t.duration, 0);
const summary = (tracks: Track[]) => [count(tracks.length, "titre"), ...(length(tracks) ? [total(length(tracks))] : [])].join(" · ");

/** Une page qui n'existe plus : l'album a été retaggé, le disque débranché… */
function Gone({ what }: { what: string }) {
  return (
    <Page>
      <div className="inner">
        <Back />
        <div className="nothing">
          <Disc3 size={34} strokeWidth={1.4} aria-hidden />
          <h2>{what} n’est plus là</h2>
          <p>Ses morceaux ont changé, ou leur dossier n’est plus accessible.</p>
          <Button onClick={() => go({ page: "library" })}>Revenir à la bibliothèque</Button>
        </div>
      </div>
    </Page>
  );
}

export function AlbumPage({ id }: { id: string }) {
  const album = useApp((s) => s.index.albumByKey.get(id));
  const rows = useMemo(() => {
    if (!album) return [];
    const discs = new Set(album.tracks.map((t) => t.disc ?? 1));
    const out: Row[] = [];
    let disc = -1;
    for (const t of album.tracks) {
      if (discs.size > 1 && (t.disc ?? 1) !== disc) out.push({ key: "d" + (disc = t.disc ?? 1), heading: `Disque ${disc}` });
      out.push({ key: t.id, track: t, label: t.track });
    }
    return out;
  }, [album]);
  if (!album) return <Gone what="Cet album" />;
  const source = albumSource(album);
  const many = new Set(album.tracks.map((t) => t.artist)).size > 1;
  return (
    <Page>
      <div className="inner">
        <section className="glass hero big">
          <Glow picture={album.picture} />
          <Back />
          <div className="hero-in">
            <Cover picture={album.picture} />
            <div className="hero-text">
              <h1>{album.title}</h1>
              <p>
                {album.artistKey ? (
                  <button type="button" className="link strong" onClick={() => go({ page: "artist", id: album.artistKey })}>
                    {album.artist}
                  </button>
                ) : (
                  album.artist
                )}
                {album.year ? ` · ${album.year}` : ""} · {summary(album.tracks)}
              </p>
              <Actions ids={ids(album.tracks)} source={source} onMenu={(e) => listMenu(e, album.title, ids(album.tracks), source)} />
            </div>
          </div>
        </section>
        <section className="glass panel">
          <TrackList rows={rows} look="album" name={album.title} artists={many} place={{ album: id }} onPlay={(i) => playList(ids(album.tracks), source, album.tracks.findIndex((t) => t.id === rows[i].key))} />
        </section>
      </div>
    </Page>
  );
}

export function ArtistPage({ id }: { id: string }) {
  const artist = useApp((s) => s.index.artistByKey.get(id));
  const rows = useMemo(() => listRows(artist?.tracks ?? []), [artist]);
  if (!artist?.tracks.length) return <Gone what="Cet artiste" />;
  const source = artistSource(artist);
  return (
    <Page>
      <div className="inner">
        <section className="glass hero big">
          <Glow picture={artist.picture} />
          <Back />
          <div className="hero-in">
            <Cover picture={artist.picture} round />
            <div className="hero-text">
              <h1>{artist.name}</h1>
              <p>{[...(artist.albums.length ? [count(artist.albums.length, "album")] : []), summary(artist.tracks)].join(" · ")}</p>
              <Actions ids={ids(artist.tracks)} source={source} onMenu={(e) => listMenu(e, artist.name, ids(artist.tracks), source)} />
            </div>
          </div>
        </section>
        {artist.albums.length > 0 && (
          <section>
            <h2 className="section">Albums</h2>
            <div className="grid">
              {artist.albums.map((a) => (
                <AlbumCard key={a.key} album={a} sub={a.year ? String(a.year) : count(a.tracks.length, "titre")} />
              ))}
            </div>
          </section>
        )}
        <section>
          <h2 className="section">Titres</h2>
          <div className="glass panel">
            <TrackList rows={rows} look="list" name={`Titres de ${artist.name}`} place={{ artist: id }} onPlay={(i) => playList(ids(artist.tracks), source, i)} />
          </div>
        </section>
      </div>
    </Page>
  );
}

const FAVORITES: Source = { kind: "favorites", name: "tes favoris" };

export function FavoritesPage() {
  const favorites = useApp((s) => s.favorites);
  const byId = useApp((s) => s.index.byId);
  const tracks = useMemo(() => [...favorites].sort((a, b) => b[1] - a[1]).flatMap(([id]) => byId.get(id) ?? []), [favorites, byId]);
  const rows = useMemo(() => listRows(tracks), [tracks]);
  return (
    <Page>
      <div className="inner">
        <section className="glass hero big">
          <Glow picture={tracks[0]?.picture ?? null} />
          <div className="hero-in">
            <span className="cover emblem">
              <Heart strokeWidth={1.3} aria-hidden />
            </span>
            <div className="hero-text">
              <h1>Favoris</h1>
              <p>{tracks.length ? summary(tracks) : "Aucun titre pour l’instant"}</p>
              <Actions ids={ids(tracks)} source={FAVORITES} />
            </div>
          </div>
        </section>
        {rows.length ? (
          <section className="glass panel">
            <TrackList rows={rows} look="list" name="Favoris" onPlay={(i) => playList(ids(tracks), FAVORITES, i)} />
          </section>
        ) : (
          <div className="nothing">
            <p>Clique sur le cœur d’un morceau : il se range ici.</p>
          </div>
        )}
      </div>
    </Page>
  );
}

function usePlaylistTracks(p: Playlist | undefined): Track[] {
  const byId = useApp((s) => s.index.byId);
  return useMemo(() => p?.tracks.flatMap((id) => byId.get(id) ?? []) ?? [], [p, byId]);
}

const playlistSource = (p: Playlist): Source => ({ kind: "playlist", id: p.id, name: p.name });

function PlaylistCard({ playlist: p }: { playlist: Playlist }) {
  const tracks = usePlaylistTracks(p);
  return <Card title={p.name} sub={count(tracks.length, "titre")} art={<Mosaic pictures={tracks.map((t) => t.picture)} />} label={`Playlist ${p.name}`} source={playlistSource(p)} ids={() => ids(tracks)} onOpen={() => go({ page: "playlist", id: p.id })} onMenu={(e) => playlistMenu(e, p)} />;
}

export function PlaylistsPage() {
  const playlists = useApp((s) => s.playlists);
  return (
    <Page>
      <div className="inner">
        <header className="page-head">
          <h1>Playlists</h1>
          <Button icon={Plus} onClick={() => newPlaylist()}>
            Nouvelle playlist
          </Button>
        </header>
        {playlists.length ? (
          <div className="grid">
            {playlists.map((p) => (
              <PlaylistCard key={p.id} playlist={p} />
            ))}
          </div>
        ) : (
          <div className="nothing">
            <ListMusic size={34} strokeWidth={1.4} aria-hidden />
            <h2>Aucune playlist</h2>
            <p>Crée la première, puis ajoute des morceaux avec un clic droit.</p>
            <Button primary onClick={() => newPlaylist()}>
              Créer une playlist
            </Button>
          </div>
        )}
      </div>
    </Page>
  );
}

export function PlaylistPage({ id }: { id: number }) {
  const p = useApp((s) => s.playlists.find((x) => x.id === id));
  const tracks = usePlaylistTracks(p);
  // Le même morceau peut y être plusieurs fois : sa place le distingue des autres.
  const rows = useMemo(() => {
    const times = new Map<number, number>();
    return tracks.map((t): Row => {
      const n = (times.get(t.id) ?? 0) + 1;
      times.set(t.id, n);
      return { key: `${t.id}/${n}`, track: t };
    });
  }, [tracks]);
  if (!p) return <Gone what="Cette playlist" />;
  const list = ids(tracks);
  const remove = (i: number) => {
    const before = p.tracks;
    void setPlaylist(id, list.filter((_, k) => k !== i));
    toast(`Retiré de « ${p.name} »`, { action: { label: "Annuler", run: () => void setPlaylist(id, before) } });
  };
  return (
    <Page>
      <div className="inner">
        <section className="glass hero big">
          <Glow picture={tracks.find((t) => t.picture)?.picture ?? null} />
          <Back />
          <div className="hero-in">
            <Mosaic pictures={tracks.map((t) => t.picture)} />
            <div className="hero-text">
              <h1>{p.name}</h1>
              <p>{tracks.length ? summary(tracks) : "Aucun titre pour l’instant"}</p>
              <Actions ids={list} source={playlistSource(p)} onMenu={(e) => playlistMenu(e, p)}>
                <IconButton icon={Pencil} size={17} label="Renommer" className="boxed" onClick={() => renameDialog(p)} />
              </Actions>
            </div>
          </div>
        </section>
        {rows.length ? (
          <section className="glass panel">
            <TrackList rows={rows} look="list" name={p.name} place={{ playlist: id }} onPlay={(i) => playList(list, playlistSource(p), i)} onMove={(a, b) => void setPlaylist(id, moved(list, a, b))} onRemove={remove} />
          </section>
        ) : (
          <div className="nothing">
            <p>Clic droit sur un morceau ou un album, puis « Ajouter à une playlist ».</p>
            <Button onClick={() => go({ page: "library" })}>Chercher des morceaux</Button>
          </div>
        )}
      </div>
    </Page>
  );
}

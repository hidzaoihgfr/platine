import { Folder, FolderPlus, FolderX, RefreshCw } from "lucide-react";
import { NewsBox } from "../components/NewsBox";
import { DevicesBox, PhoneBox, usePhones } from "../components/PhoneBox";
import { ScanBar } from "../components/ScanBar";
import { Button, Page } from "../components/ui";
import { useWeb, WebBox } from "../components/WebBox";
import { count, total } from "../lib/format";
import { message } from "../lib/ipc";
import { pickFolder, removeFolder, rescan, toast, useApp } from "../lib/store";
import type { Folder as FolderType } from "../lib/types";

const KEYS: [string, string][] = [
  ["Espace", "Lire ou mettre en pause"],
  ["Ctrl →", "Morceau suivant"],
  ["Ctrl ←", "Morceau précédent"],
  ["Maj → ou ←", "Avancer ou reculer de 10 secondes"],
  ["Ctrl ↑ ou ↓", "Monter ou baisser le son"],
  ["Ctrl F", "Chercher"],
  ["Alt ←", "Page d’avant"],
  ["Alt ↑ ou ↓", "Déplacer un morceau dans une liste"],
];

const forget = (f: FolderType) =>
  useApp.setState({
    ask: { kind: "sure", title: "Retirer ce dossier ?", text: `${f.path} quitte ta bibliothèque. Tes fichiers restent sur le disque, et favoris et playlists reviendront si tu le remets.`, confirm: "Retirer", done: () => removeFolder(f.path) },
  });

export function SettingsPage() {
  const { folders, aside, index, scan } = useApp();
  const { phones, act } = usePhones();
  const { web, look } = useWeb();
  const left = [
    aside.format > 0 && `${count(aside.format, "fichier")} dans un format que Platine ne sait pas lire (WMA, AIFF, Apple Lossless…)`,
    aside.unreadable > 0 && `${count(aside.unreadable, "fichier abîmé", "fichiers abîmés")} ou vide${aside.unreadable > 1 ? "s" : ""}`,
    aside.noise > 0 && `${count(aside.noise, "son très court", "sons très courts")}, sans titre ni artiste`,
    aside.cloud > 0 && `${count(aside.cloud, "fichier")} encore dans OneDrive, pas sur ce PC`,
  ].filter(Boolean);
  return (
    <Page>
      <div className="inner">
        <header className="page-head">
          <h1>Réglages</h1>
        </header>
        <ScanBar />
        {phones && folders.length > 0 && <PhoneBox phones={phones} act={act} />}
        {web && folders.length > 0 && <WebBox web={web} look={look} />}
        <div className="columns">
          <section className="glass box">
            <h2>Dossiers de musique</h2>
            <p className="muted">{index.byId.size ? `${count(index.byId.size, "titre")}, ${count(index.albums.length, "album")}, ${total(index.duration)} de musique.` : "Aucun morceau pour l’instant."}</p>
            <ul className="folders">
              {folders.map((f) => (
                <li key={f.path}>
                  <span className="tile">{f.present ? <Folder size={19} aria-hidden /> : <FolderX size={19} aria-hidden />}</span>
                  <span className="names">
                    <span className="title" title={f.path}>
                      {f.path}
                    </span>
                    <span className={f.present ? "by" : "by warn"}>{f.present ? count(f.tracks, "titre") : "Introuvable : le disque est-il branché ?"}</span>
                  </span>
                  <button type="button" className="link" aria-label={`Retirer ${f.path}`} onClick={() => forget(f)}>
                    Retirer
                  </button>
                </li>
              ))}
            </ul>
            <div className="row">
              <Button icon={FolderPlus} onClick={() => void pickFolder()}>
                Ajouter un dossier
              </Button>
              {folders.length > 0 && (
                <Button icon={RefreshCw} disabled={scan?.running} onClick={() => void rescan().then(() => toast("Ta bibliothèque est à jour")).catch((e) => toast(message(e), { bad: true }))}>
                  Actualiser
                </Button>
              )}
            </div>
            {left.length > 0 && (
              <>
                <h3>Laissés de côté</h3>
                <ul className="left">
                  {left.map((l) => (
                    <li key={String(l)}>{l}</li>
                  ))}
                </ul>
              </>
            )}
            <p className="faint">Tes fichiers sont seulement lus, jamais modifiés.</p>
          </section>
          {phones && phones.devices.length > 0 && <DevicesBox phones={phones} act={act} />}
          <NewsBox />
          <section className="glass box">
            <h2>Au clavier</h2>
            <dl className="keys">
              {KEYS.map(([k, what]) => (
                <div key={k}>
                  <dt>{k}</dt>
                  <dd>{what}</dd>
                </div>
              ))}
            </dl>
            <p className="faint">Les touches de musique du clavier marchent aussi.</p>
          </section>
        </div>
      </div>
    </Page>
  );
}

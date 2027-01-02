import { Globe, Pause, Play } from "lucide-react";
import { useCallback, useEffect, useState, type FormEvent } from "react";
import { count, total, weight } from "../lib/format";
import { call, message } from "../lib/ipc";
import { toast, useApp } from "../lib/store";
import type { Web } from "../lib/types";
import { Button } from "./ui";

/** Où en est la copie en ligne, redemandé tant que la page est ouverte. */
export function useWeb() {
  const [web, setWeb] = useState<Web | null>(null);
  const look = useCallback(() => call<Web>("web").then(setWeb, () => {}), []);
  useEffect(() => {
    void look();
    const timer = setInterval(() => document.hidden || void look(), 1000);
    return () => clearInterval(timer);
  }, [look]);
  return { web, look };
}

/** La musique hors de chez soi : une copie dans un espace privé, que l'iPhone lit quand le PC n'est pas là. */
export function WebBox({ web, look }: { web: Web; look: () => Promise<void> }) {
  const [linking, setLinking] = useState(false);
  const stop = () =>
    useApp.setState({
      ask: {
        kind: "sure",
        title: "Effacer ta musique du web ?",
        text: "Loin du PC, ton iPhone n’aura plus que ce qu’il a téléchargé. Tes fichiers restent sur ce PC.",
        confirm: "Effacer",
        done: async () => {
          try {
            const erased = await call<boolean>("web_forget");
            toast(erased ? "Ta musique s’efface du web" : "Platine n’a plus accès à Backblaze : efface la copie depuis leur site", { bad: !erased });
          } catch (e) {
            toast(message(e), { bad: true });
          }
          await look();
        },
      },
    });
  return (
    <section className="glass box phone" aria-label="Écouter hors de chez toi">
      <span className="tile big">
        <Globe size={38} strokeWidth={1.4} aria-hidden />
      </span>
      <div className="about">
        <h2>Écouter hors de chez toi</h2>
        {linking ? (
          <Steps
            done={async () => {
              setLinking(false);
              await look();
            }}
          />
        ) : web.on ? (
          <Online web={web} look={look} stop={stop} again={() => setLinking(true)} />
        ) : (
          <>
            <p className="muted">Platine garde une copie de ta musique dans un espace privé, sur internet. Ton iPhone l’écoute alors partout, même PC éteint.</p>
            <p className="faint">Gratuit jusqu’à 10 Go, soit environ 1 500 titres en MP3, et sans carte bancaire.</p>
            <div className="row">
              <Button primary icon={Globe} onClick={() => setLinking(true)}>
                Commencer
              </Button>
            </div>
          </>
        )}
      </div>
    </section>
  );
}

/** La copie d'un ancien PC prend la place de celle-ci : la personne seule sait si elle sert encore. */
function Others({ web, look }: { web: Web; look: () => Promise<void> }) {
  const clean = () =>
    useApp.setState({
      ask: {
        kind: "sure",
        title: "Effacer la copie de l’ancien PC ?",
        text: "Si un autre PC se sert encore de ce compte, son iPhone n’aura plus sa musique hors de chez lui. La copie de ce PC-ci ne bouge pas.",
        confirm: "Effacer",
        done: async () => {
          await call("web_clean");
          await look();
        },
      },
    });
  return (
    <div className="warn-box">
      <p>Un autre Platine garde {weight(web.others)} sur ce compte. Si c’est un ancien PC, efface sa copie : celle-ci aura toute la place.</p>
      <Button disabled={web.cleaning} onClick={clean}>
        {web.cleaning ? "Elle s’efface…" : "Effacer l’ancienne copie"}
      </Button>
    </div>
  );
}

function Online({ web, look, stop, again }: { web: Web; look: () => Promise<void>; stop: () => void; again: () => void }) {
  const whole = web.done === web.total;
  const where = `${count(web.done, "titre")} sur ${web.total.toLocaleString("fr-FR")}`;
  const pause = () => void call("web_pause", { on: !web.paused }).catch((e) => toast(message(e), { bad: true })).then(look);
  return (
    <>
      {web.error ? (
        <div className="warn-box" role="alert">
          <p>{web.error}</p>
          {web.refused && <Button onClick={again}>Relier à nouveau</Button>}
        </div>
      ) : (
        <p className="muted" role="status">
          {web.paused
            ? `En pause, ${where} en ligne.`
            : web.wait
              ? web.wait
              : web.sending
                ? `Envoi de ta musique : ${where}${web.seconds ? `, encore ${total(web.seconds)}` : ""}.`
                : web.total
                  ? `${count(web.done, "titre")} en ligne. Ouvre Platine une fois sur ton iPhone, chez toi : il les trouvera ensuite partout.`
                  : "Rien à envoyer pour l’instant."}
        </p>
      )}
      {!whole && (
        <span className="track-line" role="progressbar" aria-label="Envoi" aria-valuemin={0} aria-valuemax={web.total} aria-valuenow={web.done}>
          <i style={{ transform: `scaleX(${web.done / web.total})` }} />
        </span>
      )}
      <p className="faint">
        {weight(web.bytes)} sur les {weight(web.limit)} gratuits.
        {web.left > 0 && ` La place est pleine : ${count(web.left, "titre reste", "titres restent")} seulement sur ce PC. Tes favoris et tes playlists passent d’abord.`}
      </p>
      {web.others > 0 && <Others web={web} look={look} />}
      <div className="row">
        <Button icon={web.paused ? Play : Pause} onClick={pause}>
          {web.paused ? "Reprendre" : "Mettre en pause"}
        </Button>
        <button type="button" className="link" onClick={stop}>
          Effacer du web
        </button>
      </div>
    </>
  );
}

/** Ce qu'il faut faire une fois, chez l'hébergeur. */
function Steps({ done }: { done: () => Promise<void> }) {
  const [id, setId] = useState("");
  const [secret, setSecret] = useState("");
  const [busy, setBusy] = useState(false);
  const [bad, setBad] = useState("");
  const page = (what: string) => () => void call("web_open", { what }).catch((e) => setBad(message(e)));
  const link = async (e: FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setBad("");
    try {
      await call("web_link", { id, secret });
      await done();
    } catch (e) {
      setBad(message(e));
      setBusy(false);
    }
  };
  return (
    <form className="steps" onSubmit={(e) => void link(e)}>
      <ol>
        <li>
          Crée un{" "}
          <button type="button" className="link" onClick={page("signup")}>
            compte gratuit chez Backblaze
          </button>
          , l’hébergeur. Comme région, choisis « EU Central ».
        </li>
        <li>
          Sur sa page{" "}
          <button type="button" className="link" onClick={page("keys")}>
            Application Keys
          </button>
          , clique sur « Add a New Application Key ». Donne-lui le nom « platine », ne change rien d’autre, et valide.
        </li>
        <li>Copie ici les deux lignes qui s’affichent. La deuxième ne se montre qu’une fois.</li>
      </ol>
      <label>
        <span>keyID</span>
        <input value={id} onChange={(e) => setId(e.target.value)} spellCheck={false} autoComplete="off" autoCapitalize="off" />
      </label>
      <label>
        <span>applicationKey</span>
        <input value={secret} onChange={(e) => setSecret(e.target.value)} spellCheck={false} autoComplete="off" autoCapitalize="off" />
      </label>
      {bad && (
        <p className="warn" role="alert">
          {bad}
        </p>
      )}
      <div className="row">
        <Button primary type="submit" disabled={busy || !id.trim() || !secret.trim()}>
          {busy ? "Un instant…" : "Relier"}
        </Button>
        <Button disabled={busy} onClick={() => void done()}>
          Annuler
        </Button>
      </div>
      <p className="faint">Cette clé reste sur ce PC, protégée par Windows. Personne d’autre que toi n’a accès à l’espace.</p>
    </form>
  );
}

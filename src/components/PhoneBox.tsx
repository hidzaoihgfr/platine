import { QrCode, Smartphone } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { ago } from "../lib/format";
import { call, message } from "../lib/ipc";
import { toast, useApp } from "../lib/store";
import type { Phones } from "../lib/types";
import { Button, Switch } from "./ui";

/** Ce que le PC sait des iPhone, redemandé tant que la page est ouverte : un appareil se relie sans qu'on touche au PC. */
export function usePhones() {
  const [phones, setPhones] = useState<Phones | null>(null);
  const known = useRef<Set<string> | null>(null);
  const look = useRef(async () => {
    const p = await call<Phones>("phone");
    for (const d of p.devices) if (known.current && !known.current.has(d.id)) toast(`${d.name} est relié à ce PC`);
    known.current = new Set(p.devices.map((d) => d.id));
    setPhones(p);
  }).current;
  useEffect(() => {
    const again = () => void look().catch(() => {});
    again();
    const timer = setInterval(() => document.hidden || again(), 1500);
    return () => clearInterval(timer);
  }, [look]);
  /** Fait une demande, puis montre ce qu'elle a changé. */
  const act = async (name: string, args: Record<string, unknown> = {}) => {
    try {
      await call(name, args);
    } catch (e) {
      toast(message(e), { bad: true, about: "iphone" });
    }
    await look().catch(() => {});
  };
  return { phones, act };
}
type Act = ReturnType<typeof usePhones>["act"];

/** En haut des réglages : le QR code qui relie un iPhone. */
export function PhoneBox({ phones, act }: { phones: Phones; act: Act }) {
  const [busy, setBusy] = useState(false);
  const wait = async (job: Promise<void>) => {
    setBusy(true);
    await job;
    setBusy(false);
  };
  const i = phones.invitation;
  // Un iPhone connecté à l'instant prouve que Windows laisse entrer, quoi qu'en disent ses règles.
  const shut = phones.allowed === false && !phones.devices.some((d) => phones.now - d.seen < 90_000);
  return (
    <section className="glass box phone" aria-label="Connecter un iPhone">
      {i ? (
        <svg className="qr" viewBox={`-4 -4 ${i.qr.size + 8} ${i.qr.size + 8}`} role="img" aria-label="QR code" shapeRendering="crispEdges">
          <path d={i.qr.path} fill="#05060a" />
        </svg>
      ) : (
        <span className="tile big">
          <Smartphone size={38} strokeWidth={1.4} aria-hidden />
        </span>
      )}
      <div className="about">
        <h2>Connecter mon iPhone</h2>
        {i ? (
          <>
            <ol>
              <li>Mets l’iPhone sur le même Wi-Fi que ce PC.</li>
              <li>
                Ouvre Platine sur l’iPhone.{" "}
                <button type="button" className="link" onClick={() => void act("phone_help")}>
                  Pas encore installé ?
                </button>
              </li>
              <li>Scanne ce code avec l’appli.</li>
            </ol>
            <p className="faint">Le code sert une seule fois. Seuls tes appareils ont accès à ta musique.</p>
            <p className="faint">
              Sans appareil photo, tape <b className="code">{i.code}</b>
            </p>
          </>
        ) : (
          <p className="muted">Écoute ta musique sur ton iPhone : chez toi, ou téléchargée pour l’emporter.</p>
        )}
        {i && !phones.online && <p className="warn">Ce PC n’est relié à aucun réseau.</p>}
        {shut && (
          <div className="warn-box" role="alert">
            <p>Windows n’a pas encore autorisé Platine à parler à ton iPhone. Accepte dans sa fenêtre, ou ici.</p>
            <Button disabled={busy} onClick={() => void wait(act("phone_allow"))}>
              Autoriser
            </Button>
          </div>
        )}
        <div className="row">
          {i ? (
            <Button onClick={() => void act("phone_cancel")}>Annuler</Button>
          ) : (
            <Button primary icon={QrCode} disabled={busy} onClick={() => void wait(act("phone_invite"))}>
              Afficher le QR code
            </Button>
          )}
        </div>
      </div>
    </section>
  );
}

/** Les appareils déjà reliés, un par un. */
export function DevicesBox({ phones, act }: { phones: Phones; act: Act }) {
  const [file, setFile] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  /** Apple ne laisse pas une appli comme celle-ci se remplacer toute seule : le PC prépare le fichier, et dit quoi en faire. */
  const fetchApp = async () => {
    setBusy(true);
    try {
      setFile(await call<string>("phone_app"));
    } catch (e) {
      toast(message(e), { bad: true, about: "iphone" });
    }
    setBusy(false);
  };
  const forget = (d: Phones["devices"][number]) =>
    useApp.setState({
      ask: { kind: "sure", title: `Retirer ${d.name} ?`, text: "Il n’aura plus accès à ta musique. Pour le remettre, il faudra scanner un nouveau code.", confirm: "Retirer", done: () => act("phone_forget", { id: d.id }) },
    });
  return (
    <section className="glass box" aria-label="Appareils autorisés">
      <h2>Appareils autorisés</h2>
      <ul className="folders">
        {phones.devices.map((d) => (
          <li key={d.id}>
            <span className="tile">
              <Smartphone size={19} aria-hidden />
            </span>
            <span className="names">
              <span className="title">{d.name}</span>
              <span className="by">
                {phones.now - d.seen < 90_000 ? "Connecté maintenant" : `Vu ${ago(d.seen, phones.now)}`}
                {d.old ? `, Platine ${phones.app} l’attend` : d.app ? `, Platine ${d.app}` : ""}
              </span>
            </span>
            {d.old && (
              <button type="button" className="link strong" aria-label={`Mettre à jour ${d.name}`} disabled={busy} onClick={() => void fetchApp()}>
                {busy ? "Un instant…" : "Mettre à jour"}
              </button>
            )}
            <button type="button" className="link" aria-label={`Retirer ${d.name}`} onClick={() => forget(d)}>
              Retirer
            </button>
          </li>
        ))}
      </ul>
      {file && phones.devices.some((d) => d.old) && (
        <div className="steps" role="status">
          <ol>
            <li>
              « {file.split(/[\\/]/).pop()} » est dans tes téléchargements.{" "}
              <button type="button" className="link" onClick={() => void fetchApp()}>
                Le montrer
              </button>
            </li>
            <li>Ouvre Sideloadly et branche l’iPhone, comme la première fois. Glisse ce fichier dans sa fenêtre.</li>
            <li>Garde le même identifiant Apple, puis clique sur « Start ». N’efface pas l’appli : ta musique téléchargée reste.</li>
          </ol>
        </div>
      )}
      <Switch on={phones.open} label="Laisser mes appareils écouter" hint="Platine reste alors près de l’heure quand tu fermes sa fenêtre." change={(on) => void act(on ? "phone_open" : "phone_close")} />
      {phones.startup !== undefined && <Switch on={phones.startup} label="Démarrer Platine avec Windows" hint="Sans ouvrir sa fenêtre : ton iPhone peut écouter dès que le PC est allumé." change={(on) => void act("set_startup", { on })} />}
    </section>
  );
}

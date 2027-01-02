import { Link2, X } from "lucide-react";
import { count } from "../lib/format";
import { isActive, stopLink } from "../lib/links";
import { openMenu, useApp } from "../lib/store";
import type { Link } from "../lib/types";
import { IconButton } from "./ui";

const STEP: Record<Link["step"], string> = { waiting: "en attente", tools: "préparation des outils", looking: "recherche", coming: "téléchargement", turning: "conversion en MP3", done: "", failed: "" };

/** Les sons qui arrivent d'un lien : celui en cours, et combien attendent derrière. */
export function LinkBar() {
  const links = useApp((s) => s.links);
  const all = links?.jobs.filter(isActive) ?? [];
  const now = all.find((l) => l.step !== "waiting") ?? all[0];
  if (!now) return null;
  const percent = Math.floor(now.part * 100);
  const known = now.step === "tools" || now.step === "coming" || now.step === "turning";
  return (
    <div className="glass scanbar link" role="status" aria-label="Sons ajoutés">
      <Link2 size={17} aria-hidden />
      <span className="names">
        <span className="title">{now.title ?? "Un son de YouTube"}</span>
        <span className="by">
          {STEP[now.step]}
          {known ? ` ${percent} %` : "…"}
          {all.length > 1 && `, puis ${count(all.length - 1, "autre")}`}
        </span>
      </span>
      <span className="track-line" aria-hidden>
        <i style={{ transform: `scaleX(${known ? now.part : 0})` }} />
      </span>
      <IconButton
        icon={X}
        size={17}
        label="Arrêter"
        onClick={(e) =>
          all.length < 2
            ? stopLink(now.id)
            : openMenu(e, [
                { label: "Arrêter ce son", run: () => stopLink(now.id) },
                { label: "Tout arrêter", run: () => stopLink() },
              ])
        }
      />
    </div>
  );
}

/** Un lien collé dans la recherche : ce n'est pas un titre à trouver, mais un son à ajouter. */
export function LinkOffer({ add, notes }: { add: () => void; notes: string[] }) {
  return (
    <div className="nothing">
      <Link2 size={34} strokeWidth={1.4} aria-hidden />
      <h2>Ajouter ce son à ta bibliothèque ?</h2>
      {notes.map((n) => (
        <p key={n}>{n}</p>
      ))}
      <button type="button" className="btn primary" onClick={add}>
        Ajouter
      </button>
    </div>
  );
}

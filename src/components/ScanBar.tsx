import { RefreshCw } from "lucide-react";
import { useApp } from "../lib/store";

/** Le travail en cours, quand il y en a assez pour qu'on se demande ce qui se passe. */
export function ScanBar() {
  const scan = useApp((s) => s.scan);
  const empty = useApp((s) => s.index.byId.size === 0);
  if (!scan?.running || (!empty && scan.total < 20)) return null;
  const known = !scan.listing && scan.total > 0;
  const n = (x: number) => x.toLocaleString("fr-FR");
  return (
    <div className="glass scanbar" role="status">
      <RefreshCw size={16} className="spin" aria-hidden />
      <span>{known ? `Lecture de ta musique : ${n(scan.done)} sur ${n(scan.total)}` : scan.done ? `Recherche de ta musique : ${n(scan.done)} morceaux trouvés` : "Recherche de ta musique…"}</span>
      <span className="track-line" aria-hidden>
        <i style={{ transform: `scaleX(${known ? scan.done / scan.total : 0})` }} />
      </span>
    </div>
  );
}

import { Download, RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import { call, message } from "../lib/ipc";
import { installNews, lookNews } from "../lib/news";
import { toast, useApp } from "../lib/store";
import type { News } from "../lib/types";
import { Button, Switch } from "./ui";

/** Une ligne de nouveauté, sans ce qui n'a de sens que sur la page du projet. */
const bare = (l: string) => l.replace(/\[([^\]]+)\]\([^)]*\)/g, "$1").replace(/`/g, "");

/** Platine se met à jour tout seul. Ici, on voit où il en est, et on peut ne pas attendre. */
export function NewsBox() {
  const news = useApp((s) => s.news);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    void (async () => {
      await lookNews();
      // Juste après une mise à jour, on vient lire ce qui a changé : inutile de faire attendre le prochain regard.
      const now = useApp.getState().news;
      if (now?.auto && !now.notes) useApp.setState({ news: await call<News>("update_look") });
    })().catch(() => {});
  }, []);
  if (!news) return null;
  const look = async () => {
    setBusy(true);
    try {
      useApp.setState({ news: await call<News>("update_look") });
    } catch (e) {
      toast(message(e), { bad: true, about: "version" });
    }
    setBusy(false);
  };
  const auto = (on: boolean) => void call("update_auto", { on }).catch((e) => toast(message(e), { bad: true })).then(lookNews);
  return (
    <section className="glass box" aria-label="Mises à jour">
      <h2>Mises à jour</h2>
      <p className="muted" role="status">
        {news.ready ? `Platine ${news.next} est prêt. Il s’installe en quelques secondes, et revient.` : news.next ? `Platine ${news.next} arrive…` : news.at ? `Platine ${news.mine} est à jour.` : `Tu as Platine ${news.mine}.`}
      </p>
      <div className="row">
        {news.ready ? (
          <Button primary icon={Download} onClick={installNews}>
            Installer maintenant
          </Button>
        ) : (
          <Button icon={RefreshCw} disabled={busy || news.looking} onClick={() => void look()}>
            {busy || news.looking ? "Un instant…" : "Vérifier"}
          </Button>
        )}
      </div>
      <Switch on={news.auto} label="Mettre à jour Platine tout seul" hint="Quand tu n’écoutes rien. Ta bibliothèque et tes réglages restent." change={auto} />
      {!!news.notes?.length && (
        <>
          <h3>{news.next ? `Dans la ${news.next}` : `Ce que la ${news.mine} a apporté`}</h3>
          <ul className="left">
            {news.notes.map((l) => (
              <li key={l}>{bare(l)}</li>
            ))}
          </ul>
        </>
      )}
    </section>
  );
}

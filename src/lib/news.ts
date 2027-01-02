import { version } from "../../package.json";
import { call, message, write } from "./ipc";
import { go, toast, useApp } from "./store";
import type { News } from "./types";

/** La version déjà annoncée : une fois par lancement suffit. */
let told: string | null = null;

/** Où en sont les nouvelles versions. Celle qui est prête s'annonce, sans rien interrompre. */
export async function lookNews() {
  const news = await call<News>("update");
  useApp.setState({ news });
  if (!news.ready || told === news.next) return;
  told = news.next;
  toast(`Platine ${news.next} est prêt`, { about: "version", action: { label: "Installer", run: installNews } });
}

/** Platine se ferme, et revient neuf quelques secondes plus tard. */
export const installNews = () => void call("update_install").catch((e) => toast(message(e), { bad: true, about: "version" }));

/** Au premier lancement d'une nouvelle version, le dire. */
async function greet() {
  const before = await call<string | null>("get_note", { key: "version" });
  if (before === version) return;
  await write("set_note", { key: "version", value: version });
  // Sans note, c'est une toute première fois, ou une version d'avant cette note : elle avait alors déjà des dossiers.
  if (before || useApp.getState().folders.length) toast(`Platine ${version} est installé`, { about: "version", action: { label: "Quoi de neuf ?", run: () => go({ page: "settings" }) } });
}

export async function followNews() {
  await greet();
  await lookNews();
  setInterval(() => document.hidden || lookNews().catch(() => {}), 30_000);
}

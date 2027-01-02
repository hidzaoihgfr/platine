import { count } from "./format";
import { call, message } from "./ipc";
import { playList } from "./player";
import { load, toast, useApp } from "./store";
import type { Link, Links } from "./types";

/** Le lien d'une vidéo ou d'une liste YouTube, et rien d'autre autour. */
export const isLink = (text: string) => /^\s*(https?:\/\/)?((www|m|music)\.)?(youtube\.com\/(watch\?|playlist\?|shorts\/|live\/)|youtu\.be\/)\S+\s*$/i.test(text);

export const isActive = (l: Link) => l.step !== "done" && l.step !== "failed";

const told = new Set<number>();
/** Les listes en route : un seul mot à la fin, plutôt qu'un par son. */
const lists = new Map<number, { come: number[]; known: number; missed: number }>();
let following = false;
/** Suit les sons qui arrivent, jusqu'au dernier. */
export async function followLinks() {
  if (following) return;
  following = true;
  try {
    for (;;) {
      const links = await call<Links>("links");
      useApp.setState({ links });
      for (const l of links.jobs.filter((l) => !isActive(l) && !told.has(l.id))) {
        told.add(l.id);
        await tell(l);
      }
      for (const id of [...lists.keys()].filter((id) => !links.jobs.some((l) => l.list === id && isActive(l)))) tellList(id);
      if (!links.jobs.some(isActive)) break;
      await new Promise((r) => setTimeout(r, 300));
    }
  } catch (e) {
    toast(message(e), { bad: true });
  } finally {
    following = false;
  }
}

async function tell(l: Link) {
  const list = l.list === null ? null : (lists.get(l.list) ?? { come: [], known: 0, missed: 0 });
  if (list) lists.set(l.list!, list);
  if (l.step === "failed") {
    // Arrêté par la personne : elle le sait déjà.
    if (!l.error) return;
    if (l.halt) toast(l.error, { bad: true });
    else if (list) list.missed++;
    else toast(l.title ? `« ${l.title} » : ${l.error}` : l.error, { bad: true });
    return;
  }
  if (list && l.known) return void list.known++;
  await load();
  if (list) return void (l.track !== null && list.come.push(l.track));
  const track = l.track;
  const title = (track !== null && useApp.getState().index.byId.get(track)?.title) || l.title || "Ce son";
  toast(`« ${title} » est ${l.known ? "déjà " : ""}dans ta bibliothèque`, track === null ? {} : { action: { label: "Écouter", run: () => playList([track], { kind: "library", name: "tes sons ajoutés" }, 0) } });
}

/** Ce qu'une liste entière a donné. */
function tellList(id: number) {
  const { come, known, missed } = lists.get(id)!;
  lists.delete(id);
  const failed = missed ? `${count(missed, "son n’a", "sons n’ont")} pas pu venir` : "";
  if (come.length) toast(`${count(come.length, "son ajouté", "sons ajoutés")} à ta bibliothèque${failed && `, ${failed}`}`, { action: { label: "Écouter", run: () => playList(come, { kind: "library", name: "tes sons ajoutés" }, 0) } });
  else if (failed) toast(failed, { bad: true });
  else if (known) toast("Cette liste est déjà dans ta bibliothèque");
}

/** Une erreur ici se montre là où le lien a été écrit. */
export async function addLink(url: string) {
  await call("link_add", { url });
  void followLinks();
}
/** Sans numéro, tous s'arrêtent. */
export const stopLink = (id?: number) => void call("link_stop", { id }).catch((e) => toast(message(e), { bad: true }));

/** Ce qu'il faut savoir avant d'ajouter un son. */
export function linkNotes(links: Links | null): string[] {
  return [
    `Platine récupère le son, le convertit en MP3${links?.folder ? ` et le range dans «\u00a0${links.folder}\u00a0»` : ""}.`,
    ...(links?.tools ? [] : ["La première fois, il prend d’abord deux outils libres, yt-dlp et Deno, sur leur page officielle : environ 65\u00a0Mo."]),
    "YouTube et les artistes n’autorisent pas toujours la copie : n’ajoute que ce que tu as le droit de garder.",
  ];
}

/** Demande un lien. `url` : celui qui vient d'être collé. */
export async function askLink(url = "") {
  const links = await call<Links>("links").catch(() => null);
  useApp.setState({ links, ask: { kind: "name", title: "Ajouter un son depuis YouTube", value: url, confirm: "Ajouter", label: "Lien", placeholder: "https://www.youtube.com/watch?v=…", long: 2000, notes: linkNotes(links), done: addLink } });
}

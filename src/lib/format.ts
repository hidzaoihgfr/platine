/** « 3:58 », « 1:02:07 ». */
export function clock(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) return "–:––";
  const s = Math.floor(seconds);
  const two = (n: number) => String(n).padStart(2, "0");
  return s < 3600 ? `${Math.floor(s / 60)}:${two(s % 60)}` : `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}`;
}

/** La durée d'un morceau, ou un tiret tant qu'on ne la connaît pas. */
export const length = (seconds: number) => (seconds > 0 ? clock(seconds) : "–:––");

/** « 31 min », « 2 h 05 ». */
export function total(seconds: number): string {
  const min = Math.round(seconds / 60);
  if (min < 1) return "moins d’une minute";
  return min < 60 ? `${min} min` : `${Math.floor(min / 60).toLocaleString("fr-FR")} h ${String(min % 60).padStart(2, "0")}`;
}

/** « à l’instant », « il y a 12 min », « hier », « le 3 janvier ». */
export function ago(then: number, now: number): string {
  const min = Math.floor((now - then) / 60_000);
  if (min < 2) return "à l’instant";
  if (min < 60) return `il y a ${min} min`;
  const days = Math.round((new Date(now).setHours(0, 0, 0, 0) - new Date(then).setHours(0, 0, 0, 0)) / 86_400_000);
  if (days < 1) return `il y a ${Math.floor(min / 60)} h`;
  return days === 1 ? "hier" : `le ${new Date(then).toLocaleDateString("fr-FR", { day: "numeric", month: "long" })}`;
}

/** « 620 Mo », « 6,3 Go ». */
export const weight = (bytes: number) => (bytes < 1e9 ? `${Math.ceil(bytes / 1e6).toLocaleString("fr-FR")} Mo` : `${(bytes / 1e9).toLocaleString("fr-FR", { maximumFractionDigits: 1 })} Go`);

/** « 1 titre », « 1 204 titres ». */
export function count(n: number, one: string, many = one + "s"): string {
  return `${n.toLocaleString("fr-FR")} ${n < 2 ? one : many}`;
}

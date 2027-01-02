import { Music2, Pause, Play, type LucideIcon } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, type ButtonHTMLAttributes, type ReactNode, type RefObject } from "react";
import { pictureUrl } from "../lib/ipc";
import { here, routeKey, scrolls, useApp } from "../lib/store";

/** Une pochette, ou une plaque de verre quand il n'y en a pas. */
export function Cover({ picture, small, round, className = "" }: { picture: string | null; small?: boolean; round?: boolean; className?: string }) {
  return (
    <span className={`cover ${small ? "small" : ""} ${round ? "round" : ""} ${className}`}>
      {picture ? <img src={pictureUrl(picture, small)} alt="" loading="lazy" decoding="async" draggable={false} /> : <Music2 strokeWidth={1.5} aria-hidden />}
    </span>
  );
}

/** Quatre pochettes en une, pour une playlist. */
export function Mosaic({ pictures, className = "" }: { pictures: (string | null)[]; className?: string }) {
  const some = [...new Set(pictures.filter((p): p is string => !!p))].slice(0, 4);
  if (some.length < 4) return <Cover picture={some[0] ?? null} small={className.includes("tiny")} className={className} />;
  return (
    <span className={`cover mosaic ${className}`}>
      {some.map((p) => (
        <img key={p} src={pictureUrl(p, className.includes("tiny"))} alt="" loading="lazy" decoding="async" draggable={false} />
      ))}
    </span>
  );
}

/** La pochette, floue et très agrandie, éclaire la plaque : l'ambiance suit la musique. */
export function Glow({ picture }: { picture: string | null }) {
  if (!picture) return null;
  return (
    <span className="glow" aria-hidden>
      <img src={pictureUrl(picture, true)} alt="" key={picture} />
    </span>
  );
}

export function Button({ icon: Icon, children, primary, className = "", ...rest }: { icon?: LucideIcon; primary?: boolean } & ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button type="button" className={`btn ${primary ? "primary" : ""} ${className}`} {...rest}>
      {Icon && <Icon size={17} {...(Icon === Play || Icon === Pause ? { fill: "currentColor" } : {})} aria-hidden />}
      {children}
    </button>
  );
}

/** Un bouton fait d'une seule icône : son nom s'affiche au survol. */
export function IconButton({ icon: Icon, label, size = 19, on, filled, tip = "top", className = "", ...rest }: { icon: LucideIcon; label: string; size?: number; on?: boolean; filled?: boolean; tip?: "top" | "right" | "bottom" | "left" | "none" } & ButtonHTMLAttributes<HTMLButtonElement>) {
  return (
    <button type="button" className={`icon-btn ${on ? "on" : ""} ${className}`} aria-label={label} data-tip={tip === "none" ? undefined : label} data-side={tip} {...rest}>
      <Icon size={size} {...(filled ? { fill: "currentColor" } : {})} aria-hidden />
    </button>
  );
}

/** Un oui ou un non, avec ce qu'il change. */
export function Switch({ on, label, hint, change }: { on: boolean; label: string; hint: string; change: (on: boolean) => void }) {
  return (
    <label className="switch">
      <input type="checkbox" role="switch" checked={on} onChange={(e) => change(e.target.checked)} />
      <i aria-hidden />
      <span className="names">
        <span className="title">{label}</span>
        <span className="by">{hint}</span>
      </span>
    </label>
  );
}

/** Une zone qui défile. Avec `memory`, elle se retrouve au même endroit quand on y revient. */
export function Scroll({ children, className = "", memory, ...rest }: { children: ReactNode; className?: string; memory?: string } & React.HTMLAttributes<HTMLDivElement>) {
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el || memory === undefined) return;
    el.scrollTop = scrolls.get(memory) ?? 0;
    const keep = () => scrolls.set(memory, el.scrollTop);
    el.addEventListener("scroll", keep, { passive: true });
    return () => el.removeEventListener("scroll", keep);
  }, [memory]);
  return (
    <div ref={ref} className={`scroll ${className}`} {...rest}>
      {children}
    </div>
  );
}

/** Une page entière. Ouverte à neuf, elle commence en haut ; en revenant, elle se retrouve où on l'avait laissée. */
export function Page({ children }: { children: ReactNode }) {
  const route = useApp(here);
  const key = useRef(routeKey(route)).current;
  return (
    <Scroll className="page" memory={key} role="main">
      {children}
    </Scroll>
  );
}

/** Garde la touche Tab dans une petite fenêtre, et rend la main où elle était en la fermant. */
export function useFocusInside(ref: RefObject<HTMLElement | null>) {
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    const all = () => [...(ref.current?.querySelectorAll<HTMLElement>("button, input") ?? [])].filter((e) => !(e as HTMLButtonElement).disabled);
    if (!ref.current?.contains(document.activeElement)) all()[0]?.focus({ preventScroll: true });
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Tab") return;
      const list = all();
      const i = list.indexOf(document.activeElement as HTMLElement);
      const to = e.shiftKey ? (i <= 0 ? list.length - 1 : i - 1) : i === list.length - 1 ? 0 : i + 1;
      e.preventDefault();
      list[to]?.focus();
    };
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("keydown", onKey);
      if (before?.isConnected) before.focus({ preventScroll: true });
    };
  }, [ref]);
}

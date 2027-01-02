import { AnimatePresence, motion } from "framer-motion";
import { Check, CircleAlert, X } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { message } from "../lib/ipc";
import { closeToast, useApp, type Ask, type MenuState } from "../lib/store";
import { Button, useFocusInside } from "./ui";

const closeMenu = () => useApp.setState({ menu: null });
const closeAsk = () => useApp.setState({ ask: null });

/** Chaque question a sa fenêtre : la même, reposée pendant que l'autre se referme, ne doit pas en reprendre le texte. */
const asked = new WeakMap<Ask, number>();
let last = 0;
const keyOf = (a: Ask) => asked.get(a) ?? (asked.set(a, ++last), last);

export function Floating() {
  const menu = useApp((s) => s.menu);
  const ask = useApp((s) => s.ask);
  const toasts = useApp((s) => s.toasts);
  return (
    <>
      {menu && <Menu key={menu.items.map((i) => i.label).join()} {...menu} />}
      <AnimatePresence>{ask && <Dialog key={keyOf(ask)} {...ask} />}</AnimatePresence>
      <div className="toasts" role="status">
        <AnimatePresence>
          {toasts.map((t) => (
            <motion.div key={t.about ?? t.id} layout className={`glass floating toast ${t.bad ? "bad" : ""}`} initial={{ opacity: 0, y: 14, scale: 0.97 }} animate={{ opacity: 1, y: 0, scale: 1 }} exit={{ opacity: 0, scale: 0.97 }} transition={{ duration: 0.25, ease: [0.22, 1, 0.36, 1] }}>
              {t.bad ? <CircleAlert size={17} aria-hidden /> : <Check size={17} aria-hidden />}
              <span>{t.text}</span>
              {t.action && (
                <button
                  type="button"
                  className="link strong"
                  onClick={() => {
                    t.action!.run();
                    closeToast(t.id);
                  }}
                >
                  {t.action.label}
                </button>
              )}
              <button type="button" className="plain" aria-label="Fermer le message" onClick={() => closeToast(t.id)}>
                <X size={15} />
              </button>
            </motion.div>
          ))}
        </AnimatePresence>
      </div>
    </>
  );
}

function Menu({ x, y, title, items }: MenuState) {
  const ref = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState<{ left: number; top: number } | null>(null);
  useFocusInside(ref);
  useLayoutEffect(() => {
    // Toujours entier à l'écran : vers le haut ou la gauche s'il manque de place.
    const { offsetWidth: w, offsetHeight: h } = ref.current!;
    setAt({ left: Math.max(8, Math.min(x, innerWidth - w - 8)), top: Math.max(8, y + h > innerHeight - 8 ? Math.min(y - h, innerHeight - h - 8) : y) });
  }, [x, y]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        closeMenu();
      }
      if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
      e.preventDefault();
      const all = [...ref.current!.querySelectorAll("button")];
      const i = all.indexOf(document.activeElement as HTMLButtonElement);
      all[(i + (e.key === "ArrowDown" ? 1 : -1) + all.length) % all.length]?.focus();
    };
    const onScroll = (e: Event) => !ref.current?.contains(e.target as Node) && closeMenu();
    addEventListener("keydown", onKey, true);
    addEventListener("resize", closeMenu);
    addEventListener("blur", closeMenu);
    addEventListener("wheel", onScroll, { passive: true });
    return () => {
      removeEventListener("keydown", onKey, true);
      removeEventListener("resize", closeMenu);
      removeEventListener("blur", closeMenu);
      removeEventListener("wheel", onScroll);
    };
  }, []);
  return (
    <>
      <div
        className="veil"
        onPointerDown={closeMenu}
        onContextMenu={(e) => {
          e.preventDefault();
          closeMenu();
        }}
      />
      <div ref={ref} className="glass floating menu" role="menu" aria-label={title} style={at ?? { left: 0, top: 0, visibility: "hidden" }}>
        {title && <div className="menu-title">{title}</div>}
        {items.map(({ label, icon: Icon, checked, danger, apart, run }, i) => (
          <button
            key={i}
            type="button"
            role={checked === undefined ? "menuitem" : "menuitemradio"}
            aria-checked={checked}
            className={`${danger ? "danger" : ""} ${apart ? "apart" : ""}`}
            onClick={() => {
              closeMenu();
              run();
            }}
          >
            {Icon ? <Icon size={16} aria-hidden /> : checked === undefined ? null : <Check size={16} style={{ opacity: checked ? 1 : 0 }} aria-hidden />}
            <span>{label}</span>
          </button>
        ))}
      </div>
    </>
  );
}

function Dialog(ask: Ask) {
  const ref = useRef<HTMLFormElement>(null);
  const [name, setName] = useState(ask.kind === "name" ? ask.value : "");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  useFocusInside(ref);
  const submit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (busy) return;
    setBusy(true);
    try {
      await (ask.kind === "name" ? ask.done(name) : ask.done());
      closeAsk();
    } catch (x) {
      setError(message(x));
      setBusy(false);
    }
  };
  return (
    <motion.div className="modal-veil" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.18 }} onPointerDown={(e) => e.target === e.currentTarget && closeAsk()} onKeyDown={(e) => e.key === "Escape" && (e.stopPropagation(), closeAsk())}>
      <motion.form ref={ref} className="glass floating modal" role="dialog" aria-modal aria-label={ask.title} onSubmit={submit} initial={{ scale: 0.96, y: 8 }} animate={{ scale: 1, y: 0 }} exit={{ scale: 0.97 }} transition={{ type: "spring", stiffness: 420, damping: 32 }}>
        <h2>{ask.title}</h2>
        {ask.kind === "sure" ? (
          <p className="muted">{ask.text}</p>
        ) : (
          <input autoFocus aria-label={ask.label ?? "Nom"} maxLength={ask.long ?? 100} placeholder={ask.placeholder ?? "Nom de la playlist"} spellCheck={false} value={name} onChange={(e) => (setName(e.target.value), setError(""))} onFocus={(e) => e.target.select()} />
        )}
        {ask.kind === "name" &&
          ask.notes?.map((n) => (
            <p key={n} className="faint">
              {n}
            </p>
          ))}
        {error && (
          <p className="bad" role="alert">
            {error}
          </p>
        )}
        <div className="row end">
          <Button onClick={closeAsk}>Annuler</Button>
          <Button type="submit" primary disabled={busy}>
            {ask.confirm}
          </Button>
        </div>
      </motion.form>
    </motion.div>
  );
}

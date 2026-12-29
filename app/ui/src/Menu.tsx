/** The menu of the right button. Every place gives its own entries; without entries nothing opens. */
import { type MouseEvent, useEffect, useLayoutEffect, useRef, useState } from "react";
import { commands } from "./commands";
import { t } from "./i18n";
import { Icon } from "./parts";
import { s, select, set, useStore } from "./store";

/** `null` is a line between two groups */
export type Entry = { name: string; icon?: string; key?: string; run: () => void; off?: boolean; danger?: boolean; on?: boolean } | null;
export type OpenMenu = { x: number; y: number; title?: string; entries: Entry[] };

export function openMenu(e: Pick<MouseEvent, "clientX" | "clientY"> & { preventDefault?: () => void; stopPropagation?: () => void }, entries: Entry[], title?: string) {
  e.preventDefault?.();
  e.stopPropagation?.();
  set({ menu: entries.length ? { x: e.clientX, y: e.clientY, entries, title } : null });
}

/** Entries for commands of the list, with their keys. `-` is a line. */
export function entriesOf(ids: [id: string, icon: string, name?: string][]): Entry[] {
  const all = commands();
  return ids.flatMap(([id, icon, name]) => {
    if (id === "-") return [null];
    const c = all.find((x) => x.id === id);
    return c ? [{ name: name ?? c.name, icon, key: c.key, off: c.off, run: c.run, danger: id === "delete" }] : [];
  });
}

/** For the selected items */
export const itemEntries = () => entriesOf([
  ["move", "move"], ["rotate", "rotate"], ["mate", "mate", t("Join to another part")], ["-", ""], ["copy", "copy", t("Copy")], ["duplicate", "plus"], ["lighten", "lighten"], ["fits", "bulb"], ["-", ""],
  ["fit", "fit", t("Go to it")], ["hide", "off", t("Hide")], ["isolate", "eye", t("Show only this")], ["-", ""], ["delete", "trash"],
]);

/** Where nothing is */
export const placeEntries = () => entriesOf([
  ["paste", "copy"], ["from_library", "bolt", t("Add a part")], ["-", ""], ["fit_all", "fit"], ["show", "eye"], ["-", ""], ["view3", "cube"], ["view0", "right"], ["view2", "down"], ["flat", "flat"], ["section", "cut"],
]);

/** Opens the menu of an item, which is selected first unless it belongs to the selection */
export function itemMenu(e: Parameters<typeof openMenu>[0], path: string[]) {
  const key = path.join();
  if (![s.selected, ...s.also].some((p) => p?.join() === key)) select(path);
  openMenu(e, itemEntries());
}

export function ContextMenu() {
  const menu = useStore((x) => x.menu);
  const box = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState<[number, number]>([0, 0]);
  useEffect(() => {
    // The page has no menu of the browser. Text fields keep the one of the system for copy and paste.
    const none = (e: Event) => (e.target as HTMLElement).closest?.("input, textarea") || e.preventDefault();
    addEventListener("contextmenu", none);
    return () => removeEventListener("contextmenu", none);
  }, []);
  useLayoutEffect(() => {
    if (!menu) return;
    const { offsetWidth: w, offsetHeight: h } = box.current!;
    setAt([Math.max(6, Math.min(menu.x, innerWidth - w - 6)), Math.max(6, menu.y + h > innerHeight - 6 ? Math.min(menu.y - h, innerHeight - h - 6) : menu.y)]);
    const close = (e: Event) => box.current?.contains(e.target as Node) || set({ menu: null });
    const key = (e: KeyboardEvent) => {
      const all = [...box.current!.querySelectorAll<HTMLButtonElement>("button:not(:disabled)")];
      const now = all.indexOf(document.activeElement as HTMLButtonElement);
      if (e.key === "ArrowDown") all[(now + 1) % all.length]?.focus();
      else if (e.key === "ArrowUp") all[(now - 1 + all.length) % all.length]?.focus();
      else if (e.key === "Escape") set({ menu: null });
      else return;
      e.preventDefault();
      e.stopImmediatePropagation();
    };
    const gone = () => set({ menu: null });
    addEventListener("pointerdown", close, true);
    addEventListener("wheel", close, { capture: true, passive: true });
    addEventListener("keydown", key, true);
    addEventListener("blur", gone);
    addEventListener("resize", gone);
    return () => {
      removeEventListener("pointerdown", close, true);
      removeEventListener("wheel", close, true);
      removeEventListener("keydown", key, true);
      removeEventListener("blur", gone);
      removeEventListener("resize", gone);
    };
  }, [menu]);
  if (!menu) return null;
  return (
    <div ref={box} className="context" role="menu" style={{ left: at[0], top: at[1] }}>
      {menu.title && <h4 className="cut">{menu.title}</h4>}
      {menu.entries.map((e, i) => e === null ? <hr key={i} /> : (
        <button key={i} role="menuitem" aria-label={e.name} className={e.danger ? "danger" : ""} aria-checked={e.on} disabled={e.off} onClick={() => (set({ menu: null }), e.run())}>
          {e.icon !== undefined && <Icon name={e.on ? "check" : e.icon} />}<span className="grow">{e.name}</span>{e.key && <kbd>{e.key}</kbd>}
        </button>
      ))}
    </div>
  );
}

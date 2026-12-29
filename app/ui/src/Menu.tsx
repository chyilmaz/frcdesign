/** The menu of the right button, in the view and in the tree */
import { useEffect, useLayoutEffect, useRef } from "react";
import { commands } from "./commands";
import { set, useStore } from "./store";

const ITEM = [
  ["fit", "linked", "isolate", "hide"], ["duplicate", "copy", "replace", "arrange", "mirror"], ["group", "ungroup", "lock", "unlock"], ["turn", "tilt", "straighten", "screws", "detach"], ["delete"],
];
const EMPTY = [["paste", "all", "show"], ["fit_all", "explode", "steps", "balance"], ["box", "part", "make"]];

export function ContextMenu() {
  const menu = useStore((x) => x.menu);
  const has = useStore((x) => !!x.selected);
  const ref = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!menu || !el) return;
    // All of it stays in the window
    el.style.left = `${Math.max(4, Math.min(menu[0], innerWidth - el.offsetWidth - 4))}px`;
    el.style.top = `${Math.max(4, Math.min(menu[1], innerHeight - el.offsetHeight - 4))}px`;
    el.querySelector<HTMLElement>("button")?.focus();
  }, [menu]);
  useEffect(() => {
    if (!menu) return;
    const close = (e: Event) => {
      if (e instanceof KeyboardEvent) {
        if (e.key === "Escape") (e.preventDefault(), e.stopImmediatePropagation());
        else {
          const by = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
          const all = [...(ref.current?.querySelectorAll<HTMLElement>("button") ?? [])];
          if (by) (e.preventDefault(), all[(all.indexOf(document.activeElement as HTMLElement) + by + all.length) % all.length]?.focus());
          return;
        }
      } else if (ref.current?.contains(e.target as Node)) return;
      set({ menu: null });
    };
    for (const name of ["pointerdown", "wheel", "keydown", "blur", "resize"]) addEventListener(name, close, true);
    return () => ["pointerdown", "wheel", "keydown", "blur", "resize"].forEach((name) => removeEventListener(name, close, true));
  }, [menu]);
  if (!menu) return null;
  const all = commands();
  const groups = (has ? ITEM : EMPTY).map((ids) => ids.flatMap((id) => all.find((c) => c.id === id && !c.off) ?? [])).filter((g) => g.length);
  return (
    <div ref={ref} className="popup context" role="menu" onContextMenu={(e) => e.preventDefault()}>
      {groups.map((g, i) => <div key={i} role="group">{g.map((c) => <button key={c.id} role="menuitem" aria-label={c.name} onClick={() => (set({ menu: null }), c.run())}><span className="grow">{c.name}</span><kbd>{c.key}</kbd></button>)}</div>)}
    </div>
  );
}

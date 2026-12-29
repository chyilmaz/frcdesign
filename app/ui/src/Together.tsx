/** Items in the same place: problems first, then what a simple shape does not show, then what is meant so */
import { useState } from "react";
import { number, t } from "./i18n";
import { leavesUnder, overlaps, select, useStore, viewport } from "./store";
import type { Overlaps } from "./types";

type Group = Overlaps["groups"][number];
const TEXTS: Record<string, string> = {
  same_place: "Two solid items share this space", hole_small: "The hole is too small for this screw", simple_shape: "A bought part has a simple shape here; look at it", no_screw_holes: "The simple shape of a bought part has no screw holes",
  thread: "Screw in its thread", nut: "Nut on its screw", teeth: "Teeth that mesh", pressed: "Pressed or splined together",
};
const KINDS = [["problem", "Problems"], ["unsure", "Not sure"], ["intended", "Meant so"]] as const;

export function Overlapping() {
  const found = useStore((x) => x.overlaps);
  const [open, setOpen] = useState<Record<string, boolean>>({ problem: true });
  const [row, setRow] = useState<Group | null>(null);
  const done = found !== null && found !== "busy";
  const problems = done ? found.groups.filter((g) => g.class === "problem").reduce((n, g) => n + g.pairs.length, 0) : 0;
  const show = (g: Group) => {
    setRow(row === g ? null : g);
    select(g.pairs[0]![0]);
    viewport.view?.select(g.pairs.flat().flatMap(leavesUnder));
  };
  return (
    <div className="together">
      <div className="actions">
        <button className="soft" disabled={found === "busy"} onClick={() => void overlaps()}>{t(found === "busy" ? "Calculating…" : "Find items in the same place")}</button>
        {done && <span className={problems ? "warn" : "ok"}>{problems ? t("{0} pairs with a problem", problems) : t("No items are in the same place.")}</span>}
        {done && found.undecided > 0 && <span className="muted">{t("{0} pairs without a result", found.undecided)}</span>}
        {done && found.no_shape > 0 && <span className="muted">{t("{0} items without a shape", found.no_shape)}</span>}
      </div>
      {done && KINDS.map(([kind, name]) => {
        const groups = found.groups.filter((g) => g.class === kind);
        if (!groups.length) return null;
        return (
          <section key={kind}>
            <button className="fold-title" aria-expanded={!!open[kind]} onClick={() => setOpen({ ...open, [kind]: !open[kind] })}>{t(name)} <span className="muted">{groups.reduce((n, g) => n + g.pairs.length, 0)}</span></button>
            {open[kind] && (
              <table>
                <tbody>
                  {groups.map((g) => (
                    <tr key={g.reason + g.names.join()} className="link" aria-current={row === g || undefined} onClick={() => show(g)}>
                      <td className="num">{g.pairs.length > 1 && `${g.pairs.length} ×`}</td>
                      <td>{g.names[0]} <span className="muted">+</span> {g.names[1]}
                        {row === g && g.pairs.length > 1 && <span className="each">{g.pairs.slice(0, 60).map((p, i) => <button key={i} className="link" onClick={(e) => (e.stopPropagation(), select(p[0]), viewport.view?.select(p.flatMap(leavesUnder)))}>{i + 1}</button>)}</span>}
                      </td>
                      <td className="muted">{t(TEXTS[g.reason] ?? g.reason)}</td>
                      <td className="num">{number(g.volume_mm3 / 1000, 2)} cm³</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </section>
        );
      })}
    </div>
  );
}

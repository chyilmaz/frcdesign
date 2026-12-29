/** Belts, chains and ropes that the joints need: length, tension of the fit and alignment */
import type { Drive } from "./belts";
import { number, t } from "./i18n";
import { leavesUnder, select, useStore, viewport } from "./store";

const KIND = { belt: "Belt", chain: "Chain", rope: "Rope" };

function fit(d: Drive) {
  if (d.loose === null) return "";
  if (Math.abs(d.loose) < 0.05) return <span className="ok">{t("Fits exactly")}</span>;
  if (d.loose > 0) return <span className={d.loose > 1 ? "warn" : "ok"}>{t("Loose: move the shafts {0} mm apart", number(d.loose, 2))}</span>;
  return <span className="warn">{t("Too tight: move the shafts {0} mm together", number(-d.loose, 2))}</span>;
}

export function Drives() {
  const drives = useStore((x) => x.drives);
  if (!drives || (!drives.all.length && !drives.missing.length)) return null;
  const mark = (d: Drive) => (select(d.paths[0]!), viewport.view?.select(d.paths.flatMap(leavesUnder)));
  return (
    <details className="drives" open>
      <summary>{t("Belts, chains and ropes: {0}", drives.all.length)}</summary>
      {!!drives.missing.length && <p className="small warn">{t("No fitting pulleys, sprockets or spools found for: {0}", drives.missing.join(", "))}</p>}
      <table>
        <tbody>
          {drives.all.map((d, i) => (
            <tr key={i} className="link" onClick={() => mark(d)}>
              <td><b>{d.name}</b><p className="small muted">{d.names.join(" · ")}</p></td>
              <td>{t(KIND[d.kind])} {d.kind === "rope" ? `Ø ${number(d.width, 1)} mm` : `${d.profile}${d.teeth.length ? `, ${d.teeth.join(" : ")}` : ""}`}{d.kind === "belt" && `, ${number(d.width, 1)} mm`}</td>
              <td>{d.count !== null && (d.kind === "belt" ? t("{0} teeth", d.count) : t("{0} links", d.count))}<p className="small muted">{number(d.length, 0)} mm{d.mass_kg !== null && ` · ${number(d.mass_kg * 1000, 0)} g`}</p></td>
              <td>{fit(d)}{d.stock && d.stock.count !== d.count && d.distance !== null && <p className="small muted">{t("{0} has {1} teeth: shafts {2} mm apart, now {3} mm", d.stock.name, d.stock.count, number(d.stock.distance, 1), number(d.distance, 1))}</p>}</td>
              <td>
                {d.offset !== null && d.kind !== "rope" && (d.straight ? <span className="ok">{t("In line")}</span> : <span className="warn">{t("{0} mm out of line", number(Math.abs(d.offset), 1))}</span>)}
                {d.crowded && <p className="small warn">{t("Not enough room on a wheel for all belts")}</p>}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </details>
  );
}

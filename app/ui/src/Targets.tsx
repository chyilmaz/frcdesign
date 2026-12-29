/** Places of the field and own places, and the positions of the joints that reach them */
import { useEffect, useState } from "react";
import { call } from "./api";
import { number, t } from "./i18n";
import { point, pose, stop } from "./moves";
import { Icon, Num, Pick, Text } from "./parts";
import { attempt, instanceAt, leavesUnder, run, s, useStore, viewport } from "./store";

type Kind = "reach" | "over" | "under";
type Own = { id: string; name: string; kind: Kind; low?: number | null; high?: number | null; out: number };
type Target = Own & {
  section?: string; note?: string; source?: string; reached: boolean; miss: number | null; values: Record<string, number>; path: string[] | null; item: string | null; point: [number, number, number] | null;
};
const KINDS: [Kind, string][] = [["reach", "between two heights"], ["over", "above a height"], ["under", "robot below a height"]];

export function Targets() {
  const revision = useStore((x) => x.state?.revision);
  const selected = useStore((x) => x.selected);
  const project = useStore((x) => x.state?.document);
  const [found, setFound] = useState<Target[] | null>(null);
  const [tool, setTool] = useState<string[] | null>(null);
  const [open, setOpen] = useState("");
  const own = (project?.extra.targets ?? []) as Own[];
  const look = async (path: string[] | null) => {
    setTool(path);
    setOpen("");
    setFound((await attempt(() => call<{ targets: Target[] }>("targets", { path })))?.targets ?? null);
  };
  useEffect(() => { if (found) void look(tool && instanceAt(tool) ? tool : null); }, [revision]);
  const save = (list: Own[]) => run({ do: "set_data", key: "targets", value: list.length ? list : null });
  const change = (id: string, by: Partial<Own>) => save(own.map((o) => (o.id === id ? { ...o, ...by } : o)));
  const add = async () => {
    await save([...own, { id: crypto.randomUUID(), name: t("Own target"), kind: "reach", low: 1000, high: 1050, out: 0 }]);
    if (!found) await look(null);
  };
  const show = async (x: Target) => {
    setOpen(x.id);
    stop();
    await pose(x.values);
    if (x.path) viewport.view?.select(leavesUnder(x.path));
    if (x.point) point(x.point, x.reached ? x.name : t("{0} mm missing", number(x.miss ?? 0, 0)), x.reached ? "#30a46c" : "#dc2626");
  };
  const name = (id: string) => project?.assemblies.flatMap((a) => a.joints).find((j) => j.id === id);
  const where = (x: Target) => Object.entries(x.values).map(([id, v]) => { const j = name(id); return `${j?.name ?? "?"} ${number(v, 1)} ${j?.kind === "slider" ? "mm" : "°"}`; }).join(", ");
  const height = (x: Own) => [x.low, x.high].filter((v) => v !== null && v !== undefined).map((v) => number(v!, 0)).join(" – ");
  return (
    <div className="targets">
      <div className="actions">
        <button className="main" onClick={() => void look(null)}>{t("Which places can it reach?")}</button>
        <button className="soft" disabled={!selected} title={selected ? "" : t("Select a part first")} onClick={() => void look(s.selected)}>{t("Only with the selected part")}</button>
        <button className="soft" onClick={() => void add()}><Icon name="plus" />{t("Own target")}</button>
        {found && <span className="muted">{tool ? t("with {0}", instanceAt(tool)?.instance.name ?? "") : t("with every part that moves")}</span>}
      </div>
      {found && !found.length && <p className="hint">{t("Nobody read the field of this season yet. Add an own target.")}</p>}
      {!!found?.length && (
        <table>
          <tbody>
            {found.map((x) => {
              const mine = own.find((o) => o.id === x.id);
              return (
                <tr key={x.id} className="link" aria-current={open === x.id || undefined} onClick={() => void show(x)}>
                  <td className={x.reached ? "ok" : "warn"}>{t(x.reached ? "Reached" : "Not reached")}</td>
                  <td onClick={(e) => mine && e.stopPropagation()}>{mine ? <Text value={mine.name} label={t("Name")} onChange={(v) => change(x.id, { name: v })} /> : t(x.name)}{x.note && <p className="small muted">{t(x.note)}</p>}</td>
                  <td onClick={(e) => mine && e.stopPropagation()}>
                    {mine ? (
                      <span className="own">
                        <Pick value={mine.kind} onChange={(kind) => change(x.id, { kind: kind as Kind, low: kind === "under" ? null : (mine.low ?? 500), high: kind === "over" ? null : (mine.high ?? (mine.low ?? 500) + 50) })} options={KINDS.map(([k, n]) => [k, t(n)] as const)} />
                        {mine.kind !== "under" && <Num value={mine.low} unit="mm" label={t("Lowest height")} onChange={(v) => change(x.id, { low: v })} />}
                        {mine.kind !== "over" && <Num value={mine.high} unit="mm" label={t("Greatest height")} onChange={(v) => change(x.id, { high: v })} />}
                        {mine.kind !== "under" && <Num value={mine.out} unit="mm" min={0} label={t("Outside the frame")} onChange={(v) => change(x.id, { out: v ?? 0 })} />}
                      </span>
                    ) : `${height(x)} mm`}
                  </td>
                  <td>{x.reached ? where(x) || t("in the drawn position") : x.miss === null ? "" : t("{0} mm missing", number(x.miss, 0))}{x.item && <span className="muted"> · {x.item}</span>}</td>
                  <td onClick={(e) => e.stopPropagation()}>
                    {x.source && <a href={x.source} target="_blank" rel="noreferrer">{t("Manual")} {x.section}</a>}
                    {mine && <button className="icon" title={t("Delete")} aria-label={t("Delete")} onClick={() => void save(own.filter((o) => o.id !== x.id))}><Icon name="trash" /></button>}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
    </div>
  );
}

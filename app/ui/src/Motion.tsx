/** Motion of the joints: what hits what, what holds a part, and joints for shafts in bearings */
import { useEffect, useState } from "react";
import { call, raw } from "./api";
import { number, t } from "./i18n";
import { clear, label } from "./snapping";
import { Targets } from "./Targets";
import { attempt, leavesUnder, redraw, run, s, select, set, useStore, viewport } from "./store";

type Free = { id: string; name: string; kind: "revolute" | "slider"; range: [number, number]; value: number };
type Hit = { values: Record<string, number>; ranges: [number, number][]; share: number; point: [number, number, number]; now: boolean; way: number; names: [string, string]; paths: [string[], string[]] };
type Found = { hits: Hit[]; count: number; joints: Free[]; unlimited: string[]; pairs: number; known: number; positions: number; ms: number };
type Fix = { label: string; command: object };
type Reason = { code: string; items: string[][]; args: (string | number | null)[]; joint: string | null; fix: Fix | null };
type Suggestion = { items: string[][]; args: [string, number, number]; fix: Fix };

const TEXTS: Record<string, string> = {
  no_joint: "{0} is not joined to anything, so no joint moves it.", only_fixed: "Only fixed joints hold it: {0}. Nothing in this chain can move.", carried: "It is part of a chain: {0}. The joint {1} moves all of it.",
  follows: "{0} moves only with {1}, with the ratio {2}.", no_range: "{0} has the same lower and upper limit ({1}).", at_end: "{0} is at the end of its range: {1}, from {2} to {3}.",
  pin: "{0} goes through {1} and {2}, so they cannot move against each other.", stops_up: "{0} hits {1} when {2} goes up.", stops_down: "{0} hits {1} when {2} goes down.",
  can_move: "{0} can move from {1} to {2}.", can_move_freely: "{0} can move and has no limits.",
};

const unit = (f: Free) => (f.kind === "slider" ? "mm" : "°");
const at = (f: Free, v: number) => `${number(v, 1)} ${unit(f)}`;

/** Shows positions of joints without a change of the project, fast enough for a slider */
export async function pose(values: Record<string, number>) {
  set({ values: { ...s.values, ...values } });
  viewport.view?.place(new Float32Array(await raw("poses", { values: s.values })));
}

/** A label at a point of the robot */
export function point(p: [number, number, number] | null, text = "", color = "#dc2626") {
  const view = viewport.view!;
  clear(view.extra);
  if (p) view.extra.add(label(text, p, color));
  view.invalidate();
}

/** The range of a joint with the bad parts in red, and a slider in it */
function Range({ joint, bad }: { joint: Free; bad: [number, number][] }) {
  const value = useStore((x) => x.values[joint.id] ?? joint.value);
  const [low, high] = joint.range;
  const part = (v: number) => `${((v - low) / (high - low)) * 100}%`;
  return (
    <span className="range" onClick={(e) => e.stopPropagation()}>
      <span className="track">{bad.map(([a, b]) => <i key={a} style={{ left: part(a), right: `calc(100% - ${part(b)})` }} />)}</span>
      <input type="range" aria-label={joint.name} min={low} max={high} step={(high - low) / 400} value={value} onChange={(e) => (point(null), void pose({ [joint.id]: +e.target.value }))} />
    </span>
  );
}

let last: Found | null = null;

export function Motion() {
  const revision = useStore((x) => x.state?.revision);
  const selected = useStore((x) => x.selected);
  const moved = useStore((x) => Object.keys(x.values).length > 0);
  const [found, setFound] = useState(last);
  const [open, setOpen] = useState<Hit | null>(null);
  const [reasons, setReasons] = useState<Reason[] | null>(null);
  const [joints, setJoints] = useState<Suggestion[] | null>(null);
  const [busy, setBusy] = useState(false);
  const look = async () => {
    setBusy(true);
    // Always from the positions of the project, so a second run knows most answers
    const r = await attempt(() => call<Found>("collisions"));
    setBusy(false);
    setFound((last = r ?? null));
    setOpen(null);
  };
  useEffect(() => {
    if (last) void look();
    if (joints) void suggest();
  }, [revision]);
  useEffect(() => setReasons(null), [selected?.join(), revision]);
  useEffect(() => () => point(null), []);
  const why = async () => setReasons((await attempt(() => call<{ reasons: Reason[] }>("why", { path: s.selected, values: s.values })))?.reasons ?? null);
  const suggest = async () => setJoints((await attempt(() => call<{ joints: Suggestion[] }>("suggest_joints")))?.joints ?? null);
  const mark = (items: string[][]) => items[0] && (select(items[0]), viewport.view?.select(items.flatMap(leavesUnder)));
  const show = async (h: Hit) => {
    setOpen(h);
    await pose(h.values);
    mark(h.paths);
    point(h.point, t("They meet here"));
  };
  const back = () => (setOpen(null), point(null), set({ values: {} }), void redraw());
  const joint = (id: string) => found?.joints.find((j) => j.id === id);
  return (
    <div className="motion">
      <div className="actions">
        <button className="main" disabled={busy} onClick={() => void look()}>{t(busy ? "Calculating…" : "Find collisions in motion")}</button>
        <button className="soft" disabled={!selected} title={selected ? "" : t("Select a part first")} onClick={() => void why()}>{t("Why does it not move?")}</button>
        <button className="soft" onClick={() => void suggest()}>{t("Suggest joints")}</button>
        {moved && <button className="link" onClick={back}>{t("Back to the drawn position")}</button>}
        {found && <span className={found.count ? "warn" : "ok"}>{found.count ? t("Collisions: {0}", found.count) : t("Nothing hits in {0} positions.", number(found.positions, 0))}</span>}
        {found && !found.joints.length && <span className="muted">{t("No joint can move. Add a joint first.")}</span>}
      </div>
      {!!found?.unlimited.length && <p className="small warn">{t("Not tried, because there are no limits: {0}", found.unlimited.join(", "))}</p>}
      {reasons && (
        <ul className="reasons">
          {reasons.map((r, i) => (
            <li key={i}>
              <button className="link" disabled={!r.items.length} onClick={() => mark(r.items)}>{t(TEXTS[r.code] ?? r.code, ...r.args.map((a) => (typeof a === "number" ? number(a, 2) : (a ?? "?"))))}</button>
              {r.fix && <button className="soft" onClick={() => void run(r.fix!.command)}>{t(r.fix.label)}</button>}
            </li>
          ))}
        </ul>
      )}
      {joints && (
        <ul className="reasons">
          {!joints.length && <li className="muted">{t("Every shaft in two bearings has its joint.")}</li>}
          {joints.map((j, i) => (
            <li key={i}>
              <button className="link" onClick={() => mark(j.items)}>{t("{0} is in {1} bearings, and {2} items sit on it", ...j.args)}</button>
              <button className="soft" onClick={() => void run(j.fix.command)}>{t(j.fix.label)}</button>
            </li>
          ))}
          {joints.length > 1 && <li><button className="soft" onClick={() => void run({ do: "batch", label: t("Let the shafts turn"), commands: joints.map((j) => j.fix.command) })}>{t("Let all {0} turn", joints.length)}</button></li>}
        </ul>
      )}
      {!!found?.hits.length && (
        <table className="hits">
          <tbody>
            {found.hits.map((h, i) => {
              const ids = Object.keys(h.values);
              const only = ids.length === 1 ? joint(ids[0]!) : undefined;
              return (
                <tr key={i} className="link" aria-current={open === h || undefined} onClick={() => void show(h)}>
                  <td><b>{h.names[0]}</b> · <b>{h.names[1]}</b></td>
                  <td>{ids.map((id) => { const j = joint(id); return j ? `${j.name} ${at(j, h.values[id]!)}` : ""; }).join(", ")}{h.now && <span className="warn"> {t("in the drawn position")}</span>}</td>
                  <td>{only ? <Range joint={only} bad={h.ranges} /> : <span className="muted">{t("{0} % of the positions", number(h.share * 100, 0))}</span>}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
      {found && found.count > found.hits.length && <p className="small muted">{t("Only the first {0} are shown.", found.hits.length)}</p>}
      <Targets />
    </div>
  );
}

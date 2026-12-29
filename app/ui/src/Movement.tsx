/** The joints with their sliders, the poses of the robot and the driving directions of a swerve chassis */
import { useEffect, useRef, useState } from "react";
import { call } from "./api";
import { number, t } from "./i18n";
import { freeJoints, go, move, nowOf, play, point, rangeOf, stop, unitOf } from "./moves";
import { Check, Icon, Num, Text } from "./parts";
import { attempt, run, s, set, useStore, viewport } from "./store";
import { Swerve } from "./Swerve";
import type { Joint, Pose, V3 } from "./types";

type Near = { mm: number; names: [string, string]; points: [V3, V3] };
type Checked = Record<string, { hits: { names: [string, string]; point: V3 }[]; field: Near | null }>;

const save = (poses: Pose[]) => run({ do: "set_data", key: "poses", value: poses.length ? poses : null });
const here = (): Record<string, number> => Object.fromEntries(freeJoints().map((j) => [j.id, nowOf(j)]));

export function Movement() {
  const project = useStore((x) => x.state!.document);
  useStore((x) => x.values);
  const revision = useStore((x) => x.state!.revision);
  const [pull, stops, playing] = [useStore((x) => x.pull), useStore((x) => x.stops), useStore((x) => x.playing)];
  const speeds = useRef<Record<string, number>>({});
  const [, again] = useState(0);
  const [checked, setChecked] = useState<Checked | null>(null);
  const [near, setNear] = useState<Near | null | undefined>();
  const poses = (project.extra.poses ?? []) as Pose[];
  const joints = freeJoints();
  const look = async () => {
    const r = await attempt(() => call<{ poses: ({ id: string } & Checked[string])[] }>("check_poses"));
    setChecked(r ? Object.fromEntries(r.poses.map((p) => [p.id, p])) : null);
  };
  useEffect(() => {
    setNear(undefined);
    if (checked && poses.length) void look();
    else setChecked(null);
  }, [revision]);
  if (!joints.length) return <Swerve />;
  const change = (id: string, by: Partial<Pose>) => save(poses.map((p) => (p.id === id ? { ...p, ...by } : p)));
  const start = (id: string, on: boolean) => save(poses.map(({ start: _, ...p }) => (on && p.id === id ? { ...p, start: true } : p)));
  const add = () => {
    const usual = [t("Start position"), t("Collect"), t("Score")].find((n) => !poses.some((p) => p.name === n));
    void save([...poses, { id: crypto.randomUUID(), name: usual ?? t("Pose {0}", poses.length + 1), values: here(), ...(!poses.length && { start: true }) }]);
  };
  const same = (p: Pose) => joints.every((j) => Math.abs((p.values[j.id] ?? j.value) - nowOf(j)) < 0.01);
  const visit = async (p: Pose) => {
    // A joint that came after the pose goes to its drawn position
    await attempt(() => go({ ...Object.fromEntries(joints.map((j) => [j.id, j.value])), ...p.values }));
    const bad = checked?.[p.id]?.hits[0];
    if (bad) point(bad.point, bad.names.join(" · "));
  };
  const speed = (j: Joint) => speeds.current[j.id] ?? Math.max(1, Math.round((rangeOf(j)[1] - rangeOf(j)[0]) / 3));
  const measure = async () => {
    const r = await attempt(() => call<Near | null>("field_distance", { values: s.values }));
    setNear(r);
    if (r) viewport.view?.mark({ line: r.points, label: `${number(r.mm, 0)} mm` });
  };
  const result = (p: Pose) => {
    const c = checked?.[p.id];
    if (!c) return null;
    return (
      <>
        <span className={c.hits.length ? "warn" : "ok"} title={c.hits.map((h) => h.names.join(" · ")).join("\n")}>{c.hits.length ? t("Collisions: {0}", c.hits.length) : t("Nothing hits")}</span>
        {c.field && <span className="muted" title={c.field.names.join(" · ")}> · {t("{0} mm to the field", number(c.field.mm, 0))}</span>}
      </>
    );
  };
  return (
    <div className="movement">
      <div className="actions">
        <Check value={pull} onChange={(v) => set({ pull: v })}>{t("Pull parts with the mouse")}</Check>
        <Check value={stops} onChange={(v) => set({ stops: v })}>{t("Stop at a collision")}</Check>
        <button className="soft" onClick={() => void measure()}>{t("Distance to the field")}</button>
        {near !== undefined && <span className="muted">{near ? `${number(near.mm, 0)} mm: ${near.names.join(" · ")}` : t("No field element stands in the project.")}</span>}
        <Swerve />
      </div>
      <table className="joints">
        <tbody>
          {joints.map((j) => {
            const [low, high] = rangeOf(j);
            const unit = j.kind === "slider" ? "mm" : "deg";
            return (
              <tr key={j.id}>
                <td><button className="link" onClick={() => set({ joint: j.id, selected: null, also: [], feature: null })}>{j.name}</button></td>
                <td><span className="range"><span className="track" /><input type="range" aria-label={j.name} min={low} max={high} step={(high - low) / 400} value={nowOf(j)} onChange={(e) => (stop(), void move({ [j.id]: +e.target.value }))} /></span></td>
                <td><Num label={t("Position of {0}", j.name)} value={Math.round(nowOf(j) * 100) / 100} unit={unit} min={low} max={high} onChange={(v) => (stop(), void move({ [j.id]: v ?? 0 }))} /></td>
                <td className="line">
                  <button className="icon" aria-pressed={playing === j.id} title={t(playing === j.id ? "Stop" : "Back and forth")} aria-label={`${t(playing === j.id ? "Stop" : "Back and forth")}: ${j.name}`}
                    onClick={() => (playing === j.id ? stop() : void attempt(() => play(j, () => speed(j))))}><Icon name={playing === j.id ? "stop" : "play"} /></button>
                  {playing === j.id && <><Num label={t("Speed")} value={speed(j)} min={0.1} max={10000} onChange={(v) => ((speeds.current[j.id] = v ?? 1), again((n) => n + 1))} /><span className="muted">{unitOf(j)}/s</span></>}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
      <div className="actions">
        <b>{t("Poses")}</b>
        <button className="soft" onClick={add}><Icon name="plus" />{t("Save as a pose")}</button>
        {!!poses.length && <button className="soft" onClick={() => void look()}>{t("Check all poses")}</button>}
      </div>
      {!!poses.length && (
        <table className="poses">
          <tbody>
            {poses.map((p) => (
              <tr key={p.id} aria-current={same(p) || undefined}>
                <td><button className="soft" aria-label={`${t("Go there")}: ${p.name}`} onClick={() => void visit(p)}><Icon name="play" size={13} />{t("Go there")}</button></td>
                <td><Text label={t("Name")} value={p.name} onChange={(name) => name.trim() && void change(p.id, { name: name.trim() })} /></td>
                <td><Check value={!!p.start} onChange={(on) => void start(p.id, on)}>{t("Start of the match")}</Check></td>
                <td>{result(p)}</td>
                <td className="line">
                  <button className="link" disabled={same(p)} title={t("The pose takes the positions that you see")} onClick={() => void change(p.id, { values: here() })}>{t("Take these positions")}</button>
                  <button className="icon" title={t("Delete")} aria-label={`${t("Delete")}: ${p.name}`} onClick={() => void save(poses.filter((x) => x.id !== p.id))}><Icon name="trash" /></button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}

/** The button beside the view; only for a robot with joints */
export function PullSwitch() {
  const on = useStore((x) => x.pull);
  const any = useStore((x) => !!x.state?.document.assemblies.some((a) => a.joints.some((j) => j.kind !== "fixed")));
  if (!any) return null;
  const name = t("Pull parts with the mouse; their joints move");
  return <button title={name} aria-label={name} aria-pressed={on} onClick={() => set({ pull: !on })}><Icon name="hand" size={18} /></button>;
}

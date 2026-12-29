/** The robot in pieces, the steps of the assembly in 3D, and the marks of the centre of mass */
import { useEffect, useState } from "react";
import { Vector3 } from "three";
import { call } from "./api";
import { centres } from "./ghosts";
import { number, t } from "./i18n";
import { Icon } from "./parts";
import { attempt, bodyOf, mark, s, selection, set, useStore, viewport } from "./store";
import type { V3 } from "./types";

type Step = { assembly: string | null; times: number; name: string; count: number; on: string | null; kind: string | null; leaves: number[]; first: boolean };

/** Moves each leaf away from the middle; nothing goes under the floor of the robot */
function apart(amount: number, only: Set<number> | null) {
  const view = viewport.view!;
  if (!amount) return view.apart(null, only);
  view.apart((m) => {
    const centers: (Vector3 | null)[] = [];
    const [low, high, p] = [new Vector3(Infinity, Infinity, Infinity), new Vector3(-Infinity, -Infinity, -Infinity), new Vector3()];
    for (let i = 0; i < m.length / 16; i++) {
      const solid = s.scene.leaves[i]?.hidden || (only && !only.has(i)) ? undefined : bodyOf(i)?.solid;
      if (!solid) {
        centers.push(null);
        continue;
      }
      const half = solid.high.map((v, k) => (v - solid.low[k]!) / 2) as V3;
      const mid = solid.low.map((v, k) => v + half[k]!) as V3;
      const c = new Vector3(...[0, 1, 2].map((k) => m[i * 16 + k]! * mid[0] + m[i * 16 + 4 + k]! * mid[1] + m[i * 16 + 8 + k]! * mid[2] + m[i * 16 + 12 + k]!) as V3);
      const size = new Vector3(...[0, 1, 2].map((k) => Math.abs(m[i * 16 + k]!) * half[0] + Math.abs(m[i * 16 + 4 + k]!) * half[1] + Math.abs(m[i * 16 + 8 + k]!) * half[2]) as V3);
      low.min(p.copy(c).sub(size));
      high.max(p.copy(c).add(size));
      centers.push(c);
    }
    // The lowest part stays on the floor, and all others go up from it
    const middle = low.clone().add(high).multiplyScalar(0.5).setZ(centers.reduce((z, c) => Math.min(z, c?.z ?? z), Infinity));
    centers.forEach((c, i) => c && [c.x - middle.x, c.y - middle.y, c.z - middle.z].forEach((v, k) => (m[i * 16 + 12 + k]! += v * amount)));
    return m;
  }, only);
}

export function ExplodeBar() {
  const mode = useStore((x) => x.explode);
  return mode ? <Bar key={mode} steps={mode === "steps"} /> : null;
}

function Bar({ steps: guide }: { steps: boolean }) {
  const scene = useStore((x) => x.scene);
  const [amount, setAmount] = useState(guide ? 0 : 0.6);
  const [steps, setSteps] = useState<Step[]>([]);
  const [now, setNow] = useState(0);
  useEffect(() => {
    if (guide) void attempt(async () => {
      const r = await call<{ steps: Step[] }>("build_steps");
      setSteps(r.steps);
      setNow((n) => Math.min(n, Math.max(0, r.steps.length - 1)));
    });
  }, [scene]);
  const step = steps[now];
  // The steps of one assembly are shown alone, as in the printed guide
  const begin = steps.reduce((at, x, i) => (x.first && i <= now ? i : at), 0);
  const all = guide && step ? new Set(steps.slice(begin, now + 1).flatMap((x) => x.leaves)) : null;
  useEffect(() => {
    apart(amount, all);
    const view = viewport.view!;
    view.select(guide ? (step?.leaves ?? []) : selection().flatMap((p) => s.scene.leaves.flatMap((l, i) => (p.every((id, k) => l.path[k] === id) ? [i] : []))));
  }, [amount, now, steps, scene]);
  useEffect(() => {
    // All of this assembly, so the picture stays while it grows
    const end = steps.findIndex((x, i) => i > begin && x.first);
    viewport.view!.fit(undefined, all ? steps.slice(begin, end < 0 ? undefined : end).flatMap((x) => x.leaves) : undefined);
  }, [begin, steps.length]);
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (!guide || s.dialog || (e.target as HTMLElement).closest?.("input, textarea, select")) return;
      const by = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
      if (by) (e.preventDefault(), setNow((n) => Math.max(0, Math.min(steps.length - 1, n + by))));
    };
    addEventListener("keydown", key, true);
    return () => removeEventListener("keydown", key, true);
  }, [steps.length]);
  useEffect(() => () => (viewport.view?.apart(null), mark()), []);
  return (
    <div className="float section explode">
      {guide ? <>
        <button className="icon" title={t("Previous step")} aria-label={t("Previous step")} disabled={!now} onClick={() => setNow(now - 1)}><Icon name="left" /></button>
        <span className="num" aria-live="polite">{steps.length ? now + 1 : 0} / {steps.length}</span>
        <button className="icon" title={t("Next step")} aria-label={t("Next step")} disabled={now + 1 >= steps.length} onClick={() => setNow(now + 1)}><Icon name="right" /></button>
        {step ? <span className="cut what"><b>{step.count > 1 ? `${step.count} × ` : ""}{step.name}</b>{step.on && <span className="muted"> · {t(step.kind === "fixed" || !step.kind ? "goes on {0}" : "moves on {0}", step.on)}</span>}
          {step.assembly && <span className="muted"> · {step.assembly}{step.times > 1 ? ` (${step.times} ×)` : ""}</span>}</span> : <span className="muted">{t("The robot is empty.")}</span>}
      </> : <b>{t("Pieces apart")}</b>}
      <input type="range" aria-label={t("Pieces apart")} title={t("Pieces apart")} min={0} max={1.5} step={0.01} value={amount} onChange={(e) => setAmount(+e.target.value)} />
      <button className="icon" title={t("Close")} aria-label={t("Close the pieces")} onClick={() => set({ explode: null })}><Icon name="x" /></button>
    </div>
  );
}

type Balance = { robot: { kg: number; center: V3; unknown: number }; chosen: { kg: number; center: V3 | null; unknown: number } };

/** Shows the marks while they are on */
export function Balance() {
  const on = useStore((x) => x.balance && !x.explode && !x.driving && !x.preview);
  const key = useStore((x) => (x.balance ? JSON.stringify([x.selected, x.also, x.state?.revision, x.values]) : ""));
  const theme = useStore((x) => `${x.settings?.theme}${x.settings?.look.flat}${x.settings?.language}`);
  const [text, setText] = useState<string | null>(null);
  useEffect(() => {
    if (!on) return;
    let live = true;
    void attempt(async () => {
      const r = await call<Balance>("balance", { paths: selection(), values: s.values });
      if (!live) return;
      const css = getComputedStyle(document.documentElement);
      const show = (name: string, kg: number) => `${name} ${number(kg, 2)} kg`;
      centres(viewport.view!, [
        ...(r.robot.kg > 0 ? [{ at: r.robot.center, text: show(t("Robot"), r.robot.kg), color: css.getPropertyValue("--info").trim() }] : []),
        ...(r.chosen.center ? [{ at: r.chosen.center, text: show(t("Selection"), r.chosen.kg), color: css.getPropertyValue("--select").trim() }] : []),
      ]);
      const c = r.chosen.center ?? (r.robot.kg > 0 ? r.robot.center : null);
      const unknown = r.chosen.center ? r.chosen.unknown : r.robot.unknown;
      setText(c && `${t("Centre of mass")}: ${c.map((v) => number(v, 1)).join(", ")} mm${unknown ? ` · ${t("{0} without a mass", unknown)}` : ""}`);
    });
    return () => void (live = false);
  }, [on, key, theme]);
  useEffect(() => {
    if (on) return () => void (viewport.view && centres(viewport.view, []));
  }, [on]);
  return on && text ? <p className="float low">{text}</p> : null;
}

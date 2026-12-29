/** Stress in a plate with its holes: a click on a hole holds it or puts the force there */
import { useEffect, useMemo, useRef, useState } from "react";
import { call } from "./api";
import { error, number, t } from "./i18n";
import { Dialog, Num } from "./parts";
import type { Part } from "./types";

type P = [number, number];
type Side = {
  loops: P[][]; holes: { at: P; diameter: number }[]; thickness: number; ms: number;
  result?: { stress_mpa: number; at: P; safety: number; deflection_mm: number; bearing_mpa: number; yield_mpa: number; nodes: P[]; triangles: [number, number, number][]; stress: number[] };
};
type Choice = { held: number[]; loaded: number[]; force: P | [number, number, number] };

/** From calm to the largest stress */
const COLOURS = ["#2b6cb0", "#2c9fb3", "#4cb86a", "#d9cc3c", "#ee8f2e", "#d92b2b"];
export const heat = (k: number) => {
  const at = Math.min(Math.max(k, 0), 1) * (COLOURS.length - 1);
  const [a, b] = [COLOURS[Math.floor(at)]!, COLOURS[Math.ceil(at)]!];
  const part = (c: string, i: number) => parseInt(c.slice(i, i + 2), 16);
  return `rgb(${[1, 3, 5].map((i) => Math.round(part(a, i) + (at % 1) * (part(b, i) - part(a, i)))).join(" ")})`;
};
export const grade = (safety: number) => (safety < 1 ? "err" : safety < 2 ? "warn" : "ok");

/** Choices stay for this run of the application */
const kept = new Map<string, Choice>();

export function PlateStrength({ part }: { part: Part }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button className="soft" onClick={() => setOpen(true)}>{t("Strength with the holes…")}</button>
      {open && <Plate part={part} onClose={() => setOpen(false)} />}
    </>
  );
}

function Plate({ part, onClose }: { part: Part; onClose: () => void }) {
  const [side, setSide] = useState<Side | null>(null);
  const [fault, setFault] = useState("");
  const [choice, setChoice] = useState<Choice>(kept.get(part.id) ?? { held: [], loaded: [], force: [0, -100, 0] });
  const canvas = useRef<HTMLCanvasElement>(null);
  const ready = choice.held.length > 0 && choice.loaded.length > 0 && choice.force.some((f) => f !== 0);
  useEffect(() => {
    let live = true;
    kept.set(part.id, choice);
    call<Side>("plate_strength", { part: part.id, ...(ready ? choice : {}) }).then((r) => live && (setSide(r), setFault("")), (e) => {
      if (!live) return;
      setFault(error(String(e.message ?? e)));
      setSide((old) => old && { ...old, result: undefined });
    });
    return () => void (live = false);
  }, [part, choice]);
  const box = useMemo(() => {
    const all = side?.loops[0] ?? [[0, 0], [1, 1]];
    const [x, y] = [all.map((p) => p[0]!), all.map((p) => p[1]!)];
    const edge = Math.max(...side?.holes.map((h) => h.diameter) ?? [], 8);
    return [Math.min(...x) - edge, Math.min(...y) - edge, Math.max(...x) + edge, Math.max(...y) + edge] as const;
  }, [side?.loops]);
  const [wide, high] = [box[2] - box[0], box[3] - box[1]];
  const scale = Math.min(620 / wide, 340 / high);
  const r = ready ? side?.result : undefined;
  useEffect(() => {
    const [c, sharp] = [canvas.current, devicePixelRatio || 1];
    if (!c) return;
    [c.width, c.height] = [wide * scale * sharp, high * scale * sharp];
    const g = c.getContext("2d")!;
    g.setTransform(scale * sharp, 0, 0, -scale * sharp, -box[0] * scale * sharp, box[3] * scale * sharp);
    // Each triangle in four, so the colours change softly
    const paint = (p: P[], v: number[], deep: number) => {
      if (deep) {
        const m = (i: number, j: number): P => [(p[i]![0] + p[j]![0]) / 2, (p[i]![1] + p[j]![1]) / 2];
        const [q, w] = [[m(0, 1), m(1, 2), m(2, 0)], [(v[0]! + v[1]!) / 2, (v[1]! + v[2]!) / 2, (v[2]! + v[0]!) / 2]];
        for (const [a, b, c] of [[0, 3, 5], [3, 1, 4], [5, 4, 2], [3, 4, 5]]) paint([a, b, c].map((i) => [...p, ...q][i!]!), [a, b, c].map((i) => [...v, ...w][i!]!), deep - 1);
        return;
      }
      g.fillStyle = g.strokeStyle = heat((v[0]! + v[1]! + v[2]!) / 3 / r!.stress_mpa);
      g.beginPath();
      p.forEach((q) => g.lineTo(...q));
      g.closePath();
      g.fill();
      g.stroke();
    };
    g.lineWidth = 0.6 / scale;
    for (const k of r?.triangles ?? []) paint(k.map((i) => r!.nodes[i]!), k.map((i) => r!.stress[i]!), 1);
  }, [r, scale]);
  const turn = (n: number) => setChoice((c) => {
    const [held, loaded] = [c.held.includes(n), c.loaded.includes(n)];
    const without = (l: number[]) => l.filter((i) => i !== n);
    return { ...c, held: held || loaded ? without(c.held) : [...c.held, n], loaded: held ? [...c.loaded, n] : without(c.loaded) };
  });
  const push = (axis: number, v: number | null) => setChoice((c) => ({ ...c, force: c.force.map((f, i) => (i === axis ? (v ?? 0) : f)) as Choice["force"] }));
  const flat = Math.hypot(choice.force[0]!, choice.force[1]!);
  const long = 60 / scale;
  return (
    <Dialog title={t("Strength of {0}", part.name)} onClose={onClose} big>
      <div className="plate">
        <p className="small muted">{t("Click a hole to hold it, and again to put the force there.")}</p>
        {side && (
          <div className="sheet" style={{ width: wide * scale, height: high * scale }}>
            <canvas ref={canvas} />
            <svg viewBox={`${box[0]} ${-box[3]} ${wide} ${high}`}>
              <path className={r ? "line" : "line plain"} fillRule="evenodd" strokeWidth={1.2 / scale} d={side.loops.map((l) => `M${l.map(([x, y]) => `${x} ${-y}`).join("L")}Z`).join("")} />
              {side.holes.map((h, n) => {
                const what = choice.held.includes(n) ? "held" : choice.loaded.includes(n) ? "loaded" : "";
                const name = `${t("Hole {0}", n + 1)}: ${what === "held" ? t("held") : what ? t("with force") : t("free")}`;
                return (
                  <g key={n}>
                    <circle className={`hole ${what}`} role="button" tabIndex={0} aria-label={name} cx={h.at[0]} cy={-h.at[1]} r={Math.max(h.diameter / 2, 5 / scale)} strokeWidth={2.5 / scale} onClick={() => turn(n)} onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && (e.preventDefault(), turn(n))}><title>{name}</title></circle>
                    {what === "loaded" && flat > 0 && (
                      <path className="arrow" strokeWidth={2.5 / scale} transform={`translate(${h.at[0]} ${-h.at[1]}) rotate(${(Math.atan2(-choice.force[1]!, choice.force[0]!) * 180) / Math.PI})`} d={`M0 0H${long}M${long * 0.8} ${-long * 0.14}L${long} 0L${long * 0.8} ${long * 0.14}`} />
                    )}
                  </g>
                );
              })}
              {r && <circle className="worst" cx={r.at[0]} cy={-r.at[1]} r={7 / scale} strokeWidth={1.8 / scale} />}
            </svg>
          </div>
        )}
        {side && !side.holes.length && <p className="warn small">{t("The plate has no round hole.")}</p>}
        <div className="line">
          <span>{t("Force on all loaded holes")}</span>
          <label>→ <Num value={choice.force[0]} unit="N" label={t("Force to the right")} onChange={(v) => push(0, v)} /></label>
          <label>↑ <Num value={choice.force[1]} unit="N" label={t("Force up")} onChange={(v) => push(1, v)} /></label>
          <label>⊙ <Num value={choice.force[2]} unit="N" label={t("Force out of the plate")} onChange={(v) => push(2, v)} /></label>
        </div>
        {fault && <p className="warn">{fault}</p>}
        {r && (
          <>
            <div className="scale small"><span>0</span><i style={{ background: `linear-gradient(to right, ${COLOURS.join(",")})` }} /><span>{number(r.stress_mpa)} MPa</span></div>
            <p className="result"><b className={grade(r.safety)}>{t("Lowest safety {0}×", number(r.safety))}</b> · {t("largest stress {0} MPa of {1} MPa", number(r.stress_mpa), number(r.yield_mpa, 0))} · {t("moves {0} mm", number(r.deflection_mm, 2))} · {t("screws press with {0} MPa on the holes", number(r.bearing_mpa))}</p>
          </>
        )}
        <p className="note small">{t("This is an estimate. The force is steady and the held holes are stiff. Impacts, fatigue, buckling, bends and the heads of the screws are not in it. Keep a safety of 2 or more, and test the part.")}</p>
      </div>
    </Dialog>
  );
}

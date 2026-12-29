/** Editor for the sketch of a step. Every change goes to the solver of the core, so the drawing always agrees with it. */
import { useEffect, useRef, useState } from "react";
import { call } from "./api";
import { error, number, t } from "./i18n";
import { Num } from "./parts";
import { run, s, say, set, type SketchEdit, useStore } from "./store";
import type { V2 } from "./types";

type Point = { id: number; x: number; y: number };
type Curve = { id: number; type: "line" | "arc" | "circle"; a?: number; b?: number; center?: number; radius?: number; construction?: boolean };
type Constraint = { id: number; type: string; [k: string]: any };
export type SketchData = { points: Point[]; curves: Curve[]; constraints: Constraint[] };
type Solved = { sketch: SketchData; free: number[]; regions: number | null; open: string | null };
type Tool = "select" | "line" | "rectangle" | "circle" | "arc";

const SIGNS: Record<string, string> = {
  horizontal: "H", vertical: "V", parallel: "∥", perpendicular: "⊥", equal_length: "=", equal_radius: "=", fixed: "⚓", coincident: "●", midpoint: "M",
  point_on_line: "∈", symmetric: "⇄",
};

export function SketchEditor({ edit }: { edit: SketchEdit }) {
  const feature = useStore((x) => x.state!.document.parts.find((p) => p.id === edit.part)?.features.find((f) => f.id === edit.feature));
  const [data, setData] = useState<SketchData>(() => structuredClone(feature!.sketch));
  const [solved, setSolved] = useState<Solved | null>(null);
  const [past, setPast] = useState<SketchData[]>([]);
  const [tool, setTool] = useState<Tool>("select");
  const [chosen, setChosen] = useState<number[]>([]);
  const [draft, setDraft] = useState<V2[]>([]);
  const [mouse, setMouse] = useState<V2>([0, 0]);
  const [view, setView] = useState({ x: 0, y: 0, scale: 4 });
  const [size, setSize] = useState({ w: 800, h: 600 });
  const box = useRef<SVGSVGElement>(null);
  const drag = useRef<{ kind: "point" | "pan"; id: number; x: number; y: number; before: SketchData; moved: boolean } | null>(null);
  const frame = useRef<HTMLDivElement>(null);
  const busy = useRef(false);
  const skip = useRef(false);

  const point = (id?: number) => data.points.find((p) => p.id === id)!;
  const X = (x: number) => size.w / 2 + (x - view.x) * view.scale;
  const Y = (y: number) => size.h / 2 - (y - view.y) * view.scale;
  const real = (e: { clientX: number; clientY: number }): V2 => {
    const r = box.current!.getBoundingClientRect();
    return [view.x + (e.clientX - r.left - size.w / 2) / view.scale, view.y - (e.clientY - r.top - size.h / 2) / view.scale];
  };

  useEffect(() => {
    const watch = new ResizeObserver(([e]) => setSize({ w: e!.contentRect.width, h: e!.contentRect.height }));
    watch.observe(box.current!);
    frame.current!.focus();
    solve(data);
    const [xs, ys] = [data.points.map((p) => p.x), data.points.map((p) => p.y)];
    const radius = Math.max(0, ...data.curves.map((c) => c.radius ?? 0));
    if (xs.length) {
      const [w, h] = [Math.max(...xs) - Math.min(...xs) + 2 * radius, Math.max(...ys) - Math.min(...ys) + 2 * radius];
      setView({ x: (Math.max(...xs) + Math.min(...xs)) / 2, y: (Math.max(...ys) + Math.min(...ys)) / 2, scale: Math.min(600 / (w || 100), 360 / (h || 100)) });
    }
    return () => watch.disconnect();
  }, []);

  /** Solves and takes the result; a sketch that cannot be solved is not taken */
  const solve = async (next: SketchData, before?: SketchData) => {
    try {
      const r = await call<Solved>("sketch_solve", { sketch: next });
      setData(r.sketch);
      setSolved(r);
      if (before) setPast((p) => [...p.slice(-60), before]);
      return true;
    } catch (e) {
      say(error(String(e)), "error");
      return false;
    }
  };
  const next = (d: SketchData) => Math.max(0, ...[...d.points, ...d.curves, ...d.constraints].map((x) => x.id)) + 1;
  const constrain = (...list: Omit<Constraint, "id">[]) => {
    const d = structuredClone(data);
    for (const c of list) d.constraints.push({ id: next(d), ...c } as Constraint);
    return solve(d, data).then((ok) => ok && setChosen([]));
  };

  // A new end near a point uses that point
  const near = (at: V2) => data.points.find((p) => Math.hypot(p.x - at[0], p.y - at[1]) * view.scale < 9);
  const snap = (at: V2): V2 => {
    const p = near(at);
    if (p) return [p.x, p.y];
    const step = view.scale > 20 ? 0.5 : view.scale > 5 ? 1 : 5;
    return [Math.round(at[0] / step) * step, Math.round(at[1] / step) * step];
  };

  const add = (points: V2[]) => {
    const d = structuredClone(data);
    const put = (at: V2) => {
      const old = near(at);
      if (old) return old.id;
      const id = next(d);
      d.points.push({ id, x: at[0], y: at[1] });
      return id;
    };
    const line = (a: number, b: number) => {
      const id = next(d);
      d.curves.push({ id, type: "line", a, b });
      return id;
    };
    const also = (c: object) => d.constraints.push({ id: next(d), ...c } as Constraint);
    const [p, q, r] = points as [V2, V2, V2];
    if (tool === "line") {
      const id = line(put(p), put(q));
      if (Math.abs(p[1] - q[1]) < 1e-9) also({ type: "horizontal", line: id });
      else if (Math.abs(p[0] - q[0]) < 1e-9) also({ type: "vertical", line: id });
    } else if (tool === "rectangle") {
      const ids = [p, [q[0], p[1]] as V2, q, [p[0], q[1]] as V2].map(put);
      ids.forEach((a, i) => also({ type: i % 2 ? "vertical" : "horizontal", line: line(a, ids[(i + 1) % 4]!) }));
    } else if (tool === "circle") {
      const center = put(p);
      d.curves.push({ id: next(d), type: "circle", center, radius: Math.hypot(q[0] - p[0], q[1] - p[1]) });
    } else {
      // The end of the arc lies on the circle of the start
      const [R, angle] = [Math.hypot(q[0] - p[0], q[1] - p[1]), Math.atan2(r[1] - p[1], r[0] - p[0])];
      const [center, a] = [put(p), put(q)];
      const b = put([p[0] + R * Math.cos(angle), p[1] + R * Math.sin(angle)]);
      d.curves.push({ id: next(d), type: "arc", center, a, b });
    }
    return solve(d, data);
  };

  const click = async (e: React.MouseEvent) => {
    // The end of a drag or the choice of a point is also a click
    if (skip.current) return void (skip.current = false);
    if (tool === "select") return void (e.target === box.current && setChosen([]));
    const at = snap(real(e));
    const last = draft.at(-1);
    if (last && last[0] === at[0] && last[1] === at[1]) return;
    const points = [...draft, at];
    if (points.length < (tool === "arc" ? 3 : 2)) return setDraft(points);
    const ends = tool === "line" && !near(at) ? [at] : [];
    setDraft([]);
    if (await add(points)) setDraft(ends);
  };

  const choose = (id: number) => (e: React.MouseEvent) => {
    if (tool !== "select") return;
    e.stopPropagation();
    setChosen((c) => (c.includes(id) ? c.filter((x) => x !== id) : [...c, id]));
  };

  const move = (e: React.PointerEvent) => {
    const at = real(e);
    setMouse(tool === "select" ? at : snap(at));
    const d = drag.current;
    if (!d) return;
    if (d.kind === "pan") return setView((v) => ({ ...v, x: v.x - e.movementX / v.scale, y: v.y + e.movementY / v.scale }));
    if (Math.hypot(e.clientX - d.x, e.clientY - d.y) > 3) d.moved = true;
    if (!d.moved || busy.current) return;
    busy.current = true;
    // The solver starts from the place of the mouse and moves the others as little as it can
    const wanted = structuredClone(data);
    Object.assign(wanted.points.find((p) => p.id === d.id)!, { x: at[0], y: at[1] });
    call<Solved>("sketch_solve", { sketch: wanted }).then((r) => (setData(r.sketch), setSolved(r)), () => {}).finally(() => (busy.current = false));
  };
  const up = () => {
    const d = drag.current;
    if (d?.kind === "point" && d.moved) setPast((p) => [...p.slice(-60), d.before]);
    else if (d?.kind === "point") setChosen((c) => (c.includes(d.id) ? c.filter((x) => x !== d.id) : [...c, d.id]));
    skip.current = !!d;
    drag.current = null;
  };

  const remove = () => {
    const d = structuredClone(data);
    const dead = new Set(chosen);
    // Without its points a curve is gone, and without its curve a constraint
    d.curves = d.curves.filter((c) => !dead.has(c.id) && ![c.a, c.b, c.center].some((p) => p !== undefined && dead.has(p)));
    const curves = new Set(d.curves.map((c) => c.id));
    const used = new Set(d.curves.flatMap((c) => [c.a, c.b, c.center]));
    d.points = d.points.filter((p) => !dead.has(p.id) && used.has(p.id));
    const points = new Set(d.points.map((p) => p.id));
    d.constraints = d.constraints.filter((c) => {
      const isPoint = (k: string) => k === "a" || (k === "b");
      return !dead.has(c.id) && ["a", "b", "line", "other", "curve"].every((k) => c[k] === undefined || (isPoint(k) ? points : curves).has(c[k]));
    });
    solve(d, data);
    setChosen([]);
  };
  const back = () => {
    const last = past.at(-1);
    if (!last) return;
    setPast(past.slice(0, -1));
    setChosen([]);
    solve(last);
  };
  const finish = async (keep: boolean) => {
    if (keep) {
      if (solved?.open) return say(error(solved.open), "error");
      const f = s.state!.document.parts.find((p) => p.id === edit.part)?.features.find((x) => x.id === edit.feature);
      if (!f) return say(t("The part of this sketch does not exist any more."), "error");
      if (!(await run({ do: "put_feature", part: edit.part, feature: { ...f, sketch: data } }))) return;
    }
    set({ sketch: null });
  };

  const points = chosen.filter((id) => data.points.some((p) => p.id === id));
  const curves = chosen.map((id) => data.curves.find((c) => c.id === id)).filter((c): c is Curve => !!c);
  const lines = curves.filter((c) => c.type === "line");
  const rounds = curves.filter((c) => c.type !== "line");
  const length = (c: Curve) => Math.hypot(point(c.b).x - point(c.a).x, point(c.b).y - point(c.a).y);
  const radius = (c: Curve) => c.radius ?? Math.hypot(point(c.a).x - point(c.center).x, point(c.a).y - point(c.center).y);
  const [l, m] = lines as [Curve, Curve];
  const only = (p: number, n: number, r: number) => points.length === p && lines.length === n && rounds.length === r;
  // Everything that fits what is chosen
  const offers: [string, () => void][] = [];
  if (lines.length && !points.length && !rounds.length) {
    offers.push([t("Horizontal"), () => constrain(...lines.map((c) => ({ type: "horizontal", line: c.id })))]);
    offers.push([t("Vertical"), () => constrain(...lines.map((c) => ({ type: "vertical", line: c.id })))]);
  }
  if (only(0, 1, 0)) offers.push([t("Length"), () => constrain({ type: "length", line: l.id, value: round(length(l)) })]);
  if (only(0, 2, 0)) {
    offers.push([t("Parallel"), () => constrain({ type: "parallel", line: l.id, other: m.id })], [t("Perpendicular"), () => constrain({ type: "perpendicular", line: l.id, other: m.id })]);
    offers.push([t("Equal"), () => constrain({ type: "equal_length", line: l.id, other: m.id })]);
    const way = (c: Curve) => Math.atan2(point(c.b).y - point(c.a).y, point(c.b).x - point(c.a).x);
    offers.push([t("Angle"), () => constrain({ type: "angle", line: l.id, other: m.id, degrees: round(((way(m) - way(l)) * 180) / Math.PI) })]);
  }
  if (only(0, 0, 1)) offers.push([t("Radius"), () => constrain({ type: "radius", curve: rounds[0]!.id, value: round(radius(rounds[0]!)) })]);
  if (only(0, 0, 2)) offers.push([t("Equal"), () => constrain({ type: "equal_radius", curve: rounds[0]!.id, other: rounds[1]!.id })]);
  if (only(1, 0, 0)) offers.push([t("Fix"), () => constrain({ type: "fixed", a: points[0], x: point(points[0]).x, y: point(points[0]).y })]);
  if (only(2, 0, 0)) {
    const [a, b] = [point(points[0]), point(points[1])];
    const pair = { a: a.id, b: b.id };
    offers.push([t("Distance"), () => constrain({ type: "distance", ...pair, value: round(Math.hypot(b.x - a.x, b.y - a.y)) })]);
    offers.push([t("Distance {0}", "X"), () => constrain({ type: "distance_x", ...pair, value: round(b.x - a.x) })], [t("Distance {0}", "Y"), () => constrain({ type: "distance_y", ...pair, value: round(b.y - a.y) })]);
    offers.push([t("Meet"), () => constrain({ type: "coincident", ...pair })]);
  }
  if (only(1, 1, 0)) offers.push([t("On the line"), () => constrain({ type: "point_on_line", a: points[0], line: l.id })], [t("In the middle"), () => constrain({ type: "midpoint", a: points[0], line: l.id })]);
  if (only(2, 1, 0)) offers.push([t("Symmetric"), () => constrain({ type: "symmetric", a: points[0], b: points[1], line: l.id })]);

  const curvePath = (c: Curve) => {
    if (c.type === "line") return `M${X(point(c.a).x)} ${Y(point(c.a).y)}L${X(point(c.b).x)} ${Y(point(c.b).y)}`;
    const [o, r] = [point(c.center), radius(c) * view.scale];
    if (c.type === "circle") return `M${X(o.x) - r} ${Y(o.y)}a${r} ${r} 0 1 0 ${2 * r} 0a${r} ${r} 0 1 0 ${-2 * r} 0`;
    // Counter-clockwise from a to b
    const angle = (p: Point) => Math.atan2(p.y - o.y, p.x - o.x);
    const sweep = (angle(point(c.b)) - angle(point(c.a)) + 4 * Math.PI) % (2 * Math.PI);
    return `M${X(point(c.a).x)} ${Y(point(c.a).y)}A${r} ${r} 0 ${sweep > Math.PI ? 1 : 0} 0 ${X(point(c.b).x)} ${Y(point(c.b).y)}`;
  };
  const middle = (c?: Curve): V2 => {
    if (!c) return [0, 0];
    if (c.type === "line") return [(point(c.a).x + point(c.b).x) / 2, (point(c.a).y + point(c.b).y) / 2];
    return [point(c.center).x + radius(c) * 0.71, point(c.center).y + radius(c) * 0.71];
  };
  const free = new Set(solved?.free);
  const count = new Map<string, number>();
  const signs = data.constraints.map((c) => {
    const curve = data.curves.find((x) => x.id === (c.line ?? c.curve));
    const at: V2 = curve ? middle(curve) : c.b !== undefined ? [(point(c.a).x + point(c.b).x) / 2, (point(c.a).y + point(c.b).y) / 2] : [point(c.a).x, point(c.a).y];
    const place = at.map((v) => v.toFixed(3)).join();
    const n = count.get(place) ?? 0;
    count.set(place, n + 1);
    const amount = c.value ?? c.degrees;
    return { c, x: X(at[0]) + 10, y: Y(at[1]) - 8 - n * 15, text: amount === undefined ? SIGNS[c.type]! : c.type === "radius" ? `R ${number(amount, 3)}` : `${number(amount, 3)}${c.type === "angle" ? "°" : ""}` };
  });
  const picked = chosen.length === 1 ? data.constraints.find((c) => c.id === chosen[0]) : undefined;
  const amount = picked && (picked.value !== undefined ? "value" : picked.degrees !== undefined ? "degrees" : null);
  const last = draft.at(-1);
  const tools = [["select", t("Select")], ["line", t("Line")], ["rectangle", t("Rectangle")], ["circle", t("Circle")], ["arc", t("Arc")]] as const;
  return (
    <div className="sketch" tabIndex={0} ref={frame} onKeyDown={(e) => {
      e.stopPropagation();
      if (e.key === "Escape") (setDraft([]), setTool("select"));
      if (e.key === "Backspace" || e.key === "Delete") remove();
      if (e.key === "z" && (e.metaKey || e.ctrlKey)) (e.preventDefault(), back());
    }}>
      <div className="bar">
        {tools.map(([k, n]) => <button key={k} className="soft" aria-pressed={tool === k} onClick={() => (setTool(k), setDraft([]), setChosen([]))}>{n}</button>)}
        <span className="grow" />
        <button className="soft" disabled={!past.length} onClick={back}>{t("Undo")}</button>
        <button className="soft" onClick={() => finish(false)}>{t("Cancel")}</button>
        <button className="main" onClick={() => finish(true)}>{t("Finish sketch")}</button>
      </div>
      <div className="bar">
        {offers.map(([n, f]) => <button key={n} className="soft" onClick={f}>{n}</button>)}
        {picked && amount && <Num label={t("Value")} value={picked[amount]} unit={amount === "degrees" ? "deg" : "mm"} onChange={(v) => {
          const d = structuredClone(data);
          d.constraints.find((c) => c.id === picked.id)![amount] = v;
          solve(d, data);
        }} />}
        {curves.length > 0 && <button className="soft" onClick={() => {
          const d = structuredClone(data);
          for (const c of d.curves) if (chosen.includes(c.id)) c.construction = !c.construction;
          solve(d, data);
        }}>{t("Help line")}</button>}
        {chosen.length > 0 && <button className="soft danger" onClick={remove}>{t("Delete")}</button>}
        {!chosen.length && <span className="muted small">{tool === "select" ? t("Click lines and points to give them a size or a rule. Drag a point to move it.") : tool === "arc" ? t("Click the centre, the start and the end.") : t("Click the start and the end. Esc stops.")}</span>}
      </div>
      <svg
        ref={box} onClick={click} onPointerMove={move} onPointerUp={up}
        onPointerDown={(e) => {
          if (e.button === 1 || e.button === 2 || e.shiftKey) drag.current = { kind: "pan", id: 0, x: e.clientX, y: e.clientY, before: data, moved: false };
        }}
        onContextMenu={(e) => e.preventDefault()}
        onWheel={(e) => {
          const [x, y] = real(e);
          const k = Math.exp(-e.deltaY / 400);
          setView((v) => ({ scale: Math.min(400, Math.max(0.2, v.scale * k)), x: x - (x - v.x) / k, y: y - (y - v.y) / k }));
        }}
      >
        <line className="axis" x1={0} x2={size.w} y1={Y(0)} y2={Y(0)} /><line className="axis" y1={0} y2={size.h} x1={X(0)} x2={X(0)} />
        {data.curves.map((c) => (
          <g key={c.id} onClick={choose(c.id)}>
            <path className="hit" d={curvePath(c)} />
            <path className={`curve${c.construction ? " help" : ""}${chosen.includes(c.id) ? " chosen" : ""}`} d={curvePath(c)} />
          </g>
        ))}
        {data.points.map((p) => (
          <circle key={p.id} className={`${free.has(p.id) ? "free" : "held"}${chosen.includes(p.id) ? " chosen" : ""}`} cx={X(p.x)} cy={Y(p.y)} r={5}
            onPointerDown={(e) => {
              if (tool !== "select" || e.button) return;
              e.stopPropagation();
              box.current!.setPointerCapture(e.pointerId);
              drag.current = { kind: "point", id: p.id, x: e.clientX, y: e.clientY, before: data, moved: false };
            }} />
        ))}
        {signs.map(({ c, x, y, text }) => <text key={c.id} x={x} y={y} className={chosen.includes(c.id) ? "chosen" : ""} onClick={(e) => tool === "select" && (e.stopPropagation(), setChosen([c.id]))}>{text}</text>)}
        {last && tool === "line" && <line className="draft" x1={X(last[0])} y1={Y(last[1])} x2={X(mouse[0])} y2={Y(mouse[1])} />}
        {last && tool === "arc" && <line className="draft" x1={X(last[0])} y1={Y(last[1])} x2={X(mouse[0])} y2={Y(mouse[1])} />}
        {last && tool === "rectangle" && <rect className="draft" x={Math.min(X(last[0]), X(mouse[0]))} y={Math.min(Y(last[1]), Y(mouse[1]))} width={Math.abs(mouse[0] - last[0]) * view.scale} height={Math.abs(mouse[1] - last[1]) * view.scale} />}
        {last && tool === "circle" && <circle className="draft" cx={X(last[0])} cy={Y(last[1])} r={Math.hypot(mouse[0] - last[0], mouse[1] - last[1]) * view.scale} />}
      </svg>
      <p className="bar small">
        <span className="num">{number(mouse[0], 2)}, {number(mouse[1], 2)} mm</span><span className="grow" />
        {solved?.open ? <span className="warn">{error(solved.open)}</span> : solved && <span className="ok">{t("Closed areas: {0}", solved.regions ?? 0)}</span>}
        {solved && <span className={solved.free.length ? "info" : "ok"}>{solved.free.length ? t("{0} points can still move", solved.free.length) : t("Fully defined")}</span>}
      </p>
    </div>
  );
}

const round = (v: number) => Math.round(v * 1000) / 1000;

import { useState } from "react";
import { number } from "./i18n";

type P = [number, number];
const [W, H, L, B] = [260, 130, 38, 18];

/** Round steps for an axis */
function ticks(low: number, high: number, count: number) {
  const rough = (high - low) / count || 1;
  const power = 10 ** Math.floor(Math.log10(rough));
  const step = [1, 2, 5, 10].map((k) => k * power).find((v) => v >= rough)!;
  const out = [];
  for (let v = Math.ceil(low / step) * step; v <= high + step * 1e-6; v += step) out.push(Math.abs(v) < step * 1e-6 ? 0 : v);
  return out;
}

export function Chart({ title, x, lines, names, log, at, onPick }: {
  title: string; x: string; lines: P[][]; names?: string[]; log?: boolean; at?: number; onPick?: (x: number) => void;
}) {
  const [hover, setHover] = useState<number | null>(null);
  const all = lines.flat();
  if (!all.length) return <figure className="chart"><figcaption>{title}</figcaption></figure>;
  const f = (v: number) => (log ? Math.log(v) : v);
  const back = (v: number) => (log ? Math.exp(v) : v);
  const xs = all.map((p) => f(p[0]));
  const ys = all.map((p) => p[1]);
  const [x0, x1, y0, y1] = [Math.min(...xs), Math.max(...xs), Math.min(0, ...ys), Math.max(...ys) * 1.05 || 1];
  const X = (v: number) => L + ((f(v) - x0) / (x1 - x0 || 1)) * (W - L - 6);
  const Y = (v: number) => H - B - ((v - y0) / (y1 - y0 || 1)) * (H - B - 6);
  const move = (e: React.MouseEvent<SVGSVGElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    const k = (((e.clientX - r.left) / r.width) * W - L) / (W - L - 6);
    return k < 0 || k > 1 ? null : back(x0 + k * (x1 - x0));
  };
  const near = (line: P[]) => line.reduce((a, b) => (Math.abs(f(b[0]) - f(hover!)) < Math.abs(f(a[0]) - f(hover!)) ? b : a), line[0]!);
  const marks = log ? [0, 0.25, 0.5, 0.75, 1].map((k) => back(x0 + k * (x1 - x0))) : ticks(x0, x1, 4);
  return (
    <figure className="chart">
      <figcaption>
        {title}
        {names && <span>{names.map((n, i) => <i key={n} className={`l${i}`}>{n}</i>)}</span>}
        {hover !== null && <b>{number(near(lines[0]!)[0], 2)}{x && ` ${x}`}: {lines.filter((l) => l.length).map((l) => number(near(l)[1], 2)).join(" / ")}</b>}
      </figcaption>
      <svg viewBox={`0 0 ${W} ${H}`} onMouseMove={(e) => setHover(move(e))} onMouseLeave={() => setHover(null)} onClick={(e) => {
        const v = move(e);
        if (v !== null) onPick?.(v);
      }} style={onPick && { cursor: "pointer" }}>
        {ticks(y0, y1, 3).map((v) => <g key={v}><line x1={L} x2={W - 6} y1={Y(v)} y2={Y(v)} /><text x={L - 4} y={Y(v) + 3} textAnchor="end">{number(v, 2)}</text></g>)}
        {marks.map((v) => <text key={v} x={X(v)} y={H - 5} textAnchor="middle">{number(v, log ? 1 : 2)}</text>)}
        {at !== undefined && <line className="at" x1={X(at)} x2={X(at)} y1={6} y2={H - B} />}
        {lines.map((l, i) => <polyline key={i} className={`l${i}`} points={l.map((p) => `${X(p[0]).toFixed(1)},${Y(p[1]).toFixed(1)}`).join(" ")} />)}
        {hover !== null && <line className="at" x1={X(hover)} x2={X(hover)} y1={6} y2={H - B} />}
      </svg>
    </figure>
  );
}

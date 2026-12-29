/** Measures between faces, holes and edges, from the exact surfaces and curves */
import { number, t } from "./i18n";
import type { Body, Edge, Face, Pick, V3 } from "./types";

/** What a pick is in the coordinates of the robot */
type Thing =
  | { is: "plane"; p: V3; n: V3; area: number }
  /** Hole, shaft or round edge */
  | { is: "axis"; p: V3; n: V3; at: V3; r: number; hole: boolean }
  | { is: "line"; p: V3; n: V3; a: V3; b: V3 }
  | { is: "point"; p: V3 };
export type Measure = { text: string; more?: string; line?: [V3, V3] };

const PARALLEL = 1 - 1e-7;
const add = (a: V3, b: V3, k = 1): V3 => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k];
const sub = (a: V3, b: V3) => add(a, b, -1);
const dot = (a: V3, b: V3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a: V3, b: V3): V3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const unit = (a: V3): V3 => a.map((v) => v / (Math.hypot(...a) || 1)) as V3;

export const mm = (v: number) => `${number(v, 3)} mm (${number(v / 25.4, 4)} in)`;
const degrees = (cos: number) => (Math.acos(Math.min(1, Math.abs(cos))) * 180) / Math.PI;

/** Centre and axis of a round edge */
function round(body: Body, n: number): { at: V3; n: V3 } {
  const { start, middle, end, points } = body.solid!.edges[n]!;
  const from = body.solid!.edges.slice(0, n).reduce((k, e) => k + e.points, 0) + Math.floor(points / 4);
  const quarter = [...body.edges.subarray(from * 3, from * 3 + 3)] as V3;
  const b = sub(middle, start);
  // A full circle has its start and its middle on opposite sides
  if (Math.hypot(...sub(end, start)) < 1e-6) return { at: add(start, b, 0.5), n: unit(cross(sub(quarter, start), b)) };
  const d = sub(end, start);
  const up = cross(b, d);
  const to = add(cross(up, b).map((v) => v * dot(d, d)) as V3, cross(d, up).map((v) => v * dot(b, b)) as V3);
  return { at: add(start, to, 1 / (2 * dot(up, up))), n: unit(up) };
}

/** `m` has the columns of the matrix of the leaf */
export function thing(pick: Pick, body: Body | undefined, m: ArrayLike<number>): Thing {
  const place = (q: V3, w: 0 | 1) => [0, 1, 2].map((i) => m[i]! * q[0] + m[i + 4]! * q[1] + m[i + 8]! * q[2] + w * m[i + 12]!) as V3;
  const edge: Edge | undefined = pick.edge === undefined ? undefined : body?.solid?.edges[pick.edge];
  if (edge?.curve === "circle") {
    const { at, n } = round(body!, pick.edge!);
    return { is: "axis", p: pick.point, n: place(n, 0), at: place(at, 1), r: edge.radius ?? 0, hole: true };
  }
  if (edge?.curve === "line") {
    const [a, b] = [place(edge.start, 1), place(edge.end, 1)];
    return { is: "line", p: pick.point, n: unit(sub(b, a)), a, b };
  }
  const face: Face | undefined = edge ? undefined : body?.solid?.faces[pick.face];
  if (face?.surface === "plane") return { is: "plane", p: pick.point, n: place(face.normal, 0), area: face.area };
  if (face?.surface === "cylinder") return { is: "axis", p: pick.point, n: place(face.axis, 0), at: place(face.center, 1), r: face.radius, hole: face.hole };
  return { is: "point", p: pick.point };
}

/** Size of one thing */
export function one(x: Thing): Measure | null {
  if (x.is === "axis") return { text: `Ø ${mm(x.r * 2)}`, more: t("Radius {0} mm", number(x.r, 3)) };
  if (x.is === "line") return { text: mm(Math.hypot(...sub(x.b, x.a))), line: [x.a, x.b], more: ways(x.a, x.b) };
  if (x.is === "plane") return { text: t("Flat face, {0} mm²", number(x.area, 1)) };
  return null;
}

const ways = (a: V3, b: V3) => sub(b, a).map((v, i) => `${"XYZ"[i]} ${number(Math.abs(v), 3)}`).join("  ");
const between = (a: V3, b: V3, more?: string): Measure => ({ text: mm(Math.hypot(...sub(b, a))), more: [ways(a, b), more].filter(Boolean).join("  ·  "), line: [a, b] });

/** The nearest points of two lines */
function nearest(a: V3, n: V3, b: V3, m: V3): [V3, V3] {
  const c = dot(n, m);
  const d = sub(b, a);
  const s = (dot(d, n) - c * dot(d, m)) / (1 - c * c);
  const p = add(a, n, s);
  return [p, add(b, m, dot(sub(p, b), m))];
}

export function two(a: Thing, b: Thing): Measure {
  const at = (x: Thing) => (x.is === "axis" ? x.at : x.p);
  if (a.is === "point" && b.is === "point") return between(a.p, b.p);
  if (b.is === "plane" && a.is !== "plane") {
    const m = two(b, a);
    return m.line ? { ...m, line: [m.line[1], m.line[0]] } : m;
  }
  if (a.is === "point") return two(b, a);
  // From here `a` has a direction
  if (a.is === "plane") {
    const reach = (p: V3): V3 => add(p, a.n, dot(sub(a.p, p), a.n));
    if (b.is === "point") return between(reach(b.p), b.p);
    const angle = b.is === "plane" ? degrees(dot(a.n, b.n)) : 90 - degrees(dot(a.n, b.n));
    // A plane beside a plane, or an axis along it
    if (Math.abs(angle) < 0.005) return between(b.is === "plane" ? a.p : reach(at(b)), b.is === "plane" ? add(a.p, a.n, dot(sub(b.p, a.p), a.n)) : at(b));
    return { text: `${number(angle, 3)}°`, more: `${t("Other angle")} ${number(180 - angle, 3)}°`, line: [a.p, b.p] };
  }
  const [p, n] = [at(a), a.n];
  if (b.is === "point") return between(add(p, n, dot(sub(b.p, p), n)), b.p);
  if (b.is === "plane") return two(b, a); // was changed above
  if (Math.abs(dot(n, b.n)) > PARALLEL) {
    const along = dot(sub(at(b), p), n);
    const end = add(at(b), n, -along);
    const rounds = a.is === "axis" && b.is === "axis" ? t("between the edges {0} mm", number(Math.max(0, Math.hypot(...sub(end, p)) - a.r - b.r), 3)) : undefined;
    return between(p, end, rounds);
  }
  const [q, r] = nearest(p, n, at(b), b.n);
  const angle = `${number(degrees(dot(n, b.n)), 3)}°`;
  if (Math.hypot(...cross(n, b.n)) > 1e-7 && Math.hypot(...sub(q, r)) > 1e-4) return { ...between(q, r, angle) };
  return { text: angle, more: `${t("Other angle")} ${number(180 - degrees(dot(n, b.n)), 3)}°`, line: [p, at(b)] };
}

/** A rectangle with Shift: from left to right it takes what is completely inside, from right to left also what it touches */
import { Matrix4, Vector3 } from "three";
import { bodyOf, instanceAt, mark, s, set } from "./store";
import type { View } from "./view";

type Rect = [number, number, number, number];
type P = [number, number];
/** Triangles of one item that are compared; an item with more counts as touched when its box is */
const MOST = 60000;

/** True if two convex shapes have a common point: no line between them */
function meet(a: P[], b: P[]): boolean {
  for (const [p, q] of [[a, b], [b, a]] as const) {
    for (let i = 0; i < p.length; i++) {
      const [u, w] = [p[i]!, p[(i + 1) % p.length]!];
      const n: P = [w[1] - u[1], u[0] - w[0]];
      if (!n[0] && !n[1]) continue;
      let [low, high, far, near] = [Infinity, -Infinity, Infinity, -Infinity];
      for (const x of p) (low = Math.min(low, n[0] * x[0] + n[1] * x[1]), high = Math.max(high, n[0] * x[0] + n[1] * x[1]));
      for (const x of q) (far = Math.min(far, n[0] * x[0] + n[1] * x[1]), near = Math.max(near, n[0] * x[0] + n[1] * x[1]));
      if (high < far || near < low) return false;
    }
  }
  return true;
}

/** Leaves in the rectangle, in pixels of the window */
export function leavesIn(view: View, [x0, y0, x1, y1]: Rect, touch: boolean): Set<number> {
  const r = view.renderer.domElement.getBoundingClientRect();
  view.camera.updateMatrixWorld();
  const all = new Matrix4().multiplyMatrices(view.camera.projectionMatrix, view.camera.matrixWorldInverse);
  const corners: P[] = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
  const inside = (p: P) => p[0] >= x0 && p[0] <= x1 && p[1] >= y0 && p[1] <= y1;
  const [out, m, v] = [new Set<number>(), new Matrix4(), new Vector3()];
  view.data.leaves.forEach((l, leaf) => {
    const body = bodyOf(leaf);
    if (l.hidden || !body?.solid || (view.shown && !view.shown.has(leaf))) return;
    m.multiplyMatrices(all, view.matrix(leaf));
    const screen = (x: number, y: number, z: number): P => (v.set(x, y, z).applyMatrix4(m), [r.x + ((v.x + 1) / 2) * r.width, r.y + ((1 - v.y) / 2) * r.height]);
    const { low, high } = body.solid;
    const box = Array.from({ length: 8 }, (_, i) => screen(i & 1 ? high[0] : low[0], i & 2 ? high[1] : low[1], i & 4 ? high[2] : low[2]));
    if (box.every(inside)) return void out.add(leaf);
    const [xs, ys] = [box.map((p) => p[0]), box.map((p) => p[1])];
    if (Math.min(...xs) > x1 || Math.max(...xs) < x0 || Math.min(...ys) > y1 || Math.max(...ys) < y0) return;
    const points: P[] = [];
    const p = body.positions;
    for (let i = 0; i < p.length; i += 3) points.push(screen(p[i]!, p[i + 1]!, p[i + 2]!));
    if (!touch) {
      if (points.every(inside)) out.add(leaf);
      return;
    }
    if (points.some(inside) || body.indices.length > MOST * 3) return void out.add(leaf);
    for (let i = 0; i < body.indices.length; i += 3) {
      const [a, b, c] = [points[body.indices[i]!]!, points[body.indices[i + 1]!]!, points[body.indices[i + 2]!]!];
      // Most triangles are on one side of the rectangle
      if ((a[0] < x0 && b[0] < x0 && c[0] < x0) || (a[0] > x1 && b[0] > x1 && c[0] > x1) || (a[1] < y0 && b[1] < y0 && c[1] < y0) || (a[1] > y1 && b[1] > y1 && c[1] > y1)) continue;
      if (meet([a, b, c], corners)) return void out.add(leaf);
    }
  });
  return out;
}

/** Selects items of the assembly that is open now: the one of the present selection, else the robot */
export function selectLeaves(leaves: Set<number>, touch: boolean) {
  const open = s.selected && instanceAt(s.selected) ? s.selected.slice(0, -1) : [];
  const items = new Map<string, { path: string[]; all: number; in: number }>();
  s.scene.leaves.forEach((l, i) => {
    if (l.hidden || l.path.length <= open.length || !open.every((id, k) => l.path[k] === id)) return;
    const path = l.path.slice(0, open.length + 1);
    const item = items.get(path.join()) ?? { path, all: 0, in: 0 };
    items.set(path.join(), item);
    item.all++;
    item.in += +leaves.has(i);
  });
  const found = [...items.values()].filter((x) => (touch ? x.in > 0 : x.in === x.all)).map((x) => x.path);
  set({ selected: found[0] ?? null, also: found.slice(1), wire: null, feature: null, joint: null, picks: [], edges: [] });
  mark();
}

/** Joins the rectangle with the view. `on` tells if the present tool can select. */
export function boxSelect(view: View, on: () => boolean) {
  const canvas = view.renderer.domElement;
  canvas.addEventListener("pointerdown", (e) => {
    if (!e.shiftKey || e.button !== 0 || view.gizmo.axis || !on()) return;
    // The camera must not move
    view.controls.enabled = false;
    const box = Object.assign(document.createElement("div"), { className: "box" });
    let drawing = false;
    const place = (m: PointerEvent): Rect => [Math.min(e.clientX, m.clientX), Math.min(e.clientY, m.clientY), Math.max(e.clientX, m.clientX), Math.max(e.clientY, m.clientY)];
    const move = (m: PointerEvent) => {
      const [x0, y0, x1, y1] = place(m);
      if (!drawing && Math.hypot(x1 - x0, y1 - y0) < 5) return;
      if (!drawing) document.body.append(box);
      drawing = true;
      box.classList.toggle("touch", m.clientX < e.clientX);
      Object.assign(box.style, { left: `${x0}px`, top: `${y0}px`, width: `${x1 - x0}px`, height: `${y1 - y0}px` });
    };
    const end = (m: PointerEvent | KeyboardEvent) => {
      if (m instanceof KeyboardEvent && m.key !== "Escape") return;
      removeEventListener("pointermove", move);
      removeEventListener("pointerup", end);
      removeEventListener("keydown", end, true);
      box.remove();
      view.controls.enabled = true;
      if (!drawing) return;
      if (m instanceof KeyboardEvent) return m.stopImmediatePropagation();
      const touch = m.clientX < e.clientX;
      selectLeaves(leavesIn(view, place(m), touch), touch);
    };
    addEventListener("pointermove", move);
    addEventListener("pointerup", end);
    addEventListener("keydown", end, true);
  }, { capture: true });
}

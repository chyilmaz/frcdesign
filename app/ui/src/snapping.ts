/** A dragged part snaps to holes, shafts and faces near it. The candidates are read once at the start of the drag. */
import {
  BufferAttribute, BufferGeometry, CanvasTexture, DoubleSide, type Group, Line, LineBasicMaterial, type Matrix4, Mesh, MeshBasicMaterial, Sprite, SpriteMaterial, Vector3,
} from "three";
import { raw } from "./api";
import { number } from "./i18n";
import type { Body, V3 } from "./types";
import type { View } from "./view";

const MOUNT = 13;
const FACE = 5;
/** Ends of holes that are nearer than this along the axis are candidates, in mm */
const CELL = 40;
/** Mounts of a large group that are compared */
const MOST = 400;
const PARALLEL = 0.9999;

export type Hint = { axis?: [V3, V3]; label?: string; face?: V3[] };
type Found = { by: V3; hints: Hint[] };
type Mount = { kind: number; size: number; at: V3; z: V3; depth: number; leaf: number };

const dot = (a: V3, b: V3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const plus = (a: V3, b: V3, k = 1): V3 => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k];
const size = (a: V3) => Math.hypot(...a);

/** A shaft that goes in a hole, or two holes for the same screw */
function together(a: Mount, b: Mount): boolean {
  const [sa, sb] = [a.kind > 1, b.kind > 1];
  if (!sa && !sb) return a.kind === 0 && b.kind === 0 && a.size > 2.4 && a.size <= 12 && b.size > 2.4 && b.size <= 12 && Math.abs(a.size - b.size) <= 1.3;
  if (sa === sb || a.kind % 2 !== b.kind % 2) return false;
  const room = sa ? b.size - a.size : a.size - b.size;
  return room >= -0.06 && room <= 0.35;
}

export class Snapper {
  private readonly boxes: Float32Array;
  private readonly moving: Mount[];
  private readonly cells = new Map<number, Mount[]>();
  private readonly faces: { n: V3; far: number; leaf: number }[] = [];
  /** Faces that rest, by direction and in the order of their distance */
  private readonly planes: { n: V3; list: { far: number; leaf: number }[] }[] = [];

  constructor(data: ArrayBuffer) {
    const length = new DataView(data).getUint32(0, true);
    const head = JSON.parse(new TextDecoder().decode(new Uint8Array(data, 4, length)));
    const all = new Float32Array(data, 4 + length);
    let at = head.leaves * 6;
    this.boxes = all.subarray(0, at);
    const mounts = (count: number) => Array.from({ length: count }, (): Mount => {
      const m = all.subarray(at, (at += MOUNT));
      return { kind: m[0]!, size: m[1]!, at: [m[2]!, m[3]!, m[4]!], z: [m[5]!, m[6]!, m[7]!], depth: m[11]!, leaf: m[12]! };
    });
    this.moving = mounts(head.mounts[0]).slice(0, MOST);
    for (const m of mounts(head.mounts[1])) for (const p of this.along(m)) {
      const key = this.key(p.map((v) => Math.floor(v / CELL)) as V3);
      const list = this.cells.get(key);
      if (!list) this.cells.set(key, [m]);
      else if (list.at(-1) !== m) list.push(m);
    }
    const face = () => {
      const f = all.subarray(at, (at += FACE));
      return { n: [f[0]!, f[1]!, f[2]!] as V3, far: f[3]!, leaf: f[4]! };
    };
    for (let i = 0; i < head.faces[0]; i++) this.faces.push(face());
    for (let i = 0; i < head.faces[1]; i++) {
      const f = face();
      let side = this.planes.find((p) => dot(p.n, f.n) > PARALLEL);
      if (!side) this.planes.push((side = { n: f.n, list: [] }));
      side.list.push(f);
    }
    for (const p of this.planes) p.list.sort((a, b) => a.far - b.far);
  }

  private key = (c: V3) => (c[0] + 512) * 1048576 + (c[1] + 512) * 1024 + c[2] + 512;

  /** Points on the axis, one for each cell of a long shaft */
  private along(m: Mount): V3[] {
    const n = Math.max(1, Math.ceil(m.depth / CELL));
    return Array.from({ length: Math.min(n, 60) + 1 }, (_, i) => plus(m.at, m.z, (-m.depth * i) / n));
  }

  /** `by` is the way of the drag, `free` has 1 for each direction that the handle moves in, `near` is the distance to snap */
  find(by: V3, free: V3, near: number): Found | null {
    let axis: { from: V3; to: Mount; m: Mount; way: V3; score: number } | null = null;
    const votes = new Map<string, number>();
    const seen: { m: Mount; to: Mount; way: V3; from: V3 }[] = [];
    for (const m of this.moving) for (const start of this.along(m)) {
      const p = plus(start, by);
      const c = p.map((v) => Math.floor(v / CELL));
      for (let x = -1; x <= 1; x++) for (let y = -1; y <= 1; y++) for (let z = -1; z <= 1; z++)
        for (const to of this.cells.get(this.key([c[0]! + x, c[1]! + y, c[2]! + z])) ?? []) {
          if (!together(m, to) || Math.abs(dot(m.z, to.z)) < PARALLEL) continue;
          const d = plus(to.at, p, -1);
          const way = plus(d, to.z, -dot(d, to.z));
          if (size(way) > near) continue;
          // Only a way that the handle has
          const own = way.map((v, i) => v * free[i]!) as V3;
          if (size(plus(way, own, -1)) > 0.02) continue;
          const name = own.map((v) => v.toFixed(1)).join();
          votes.set(name, (votes.get(name) ?? 0) + 1);
          seen.push({ m, to, way: own, from: p });
        }
    }
    for (const x of seen) {
      // Two positions with nearly the same distance: more holes win
      const score = size(x.way) - 0.15 * near * Math.min(votes.get(x.way.map((v) => v.toFixed(1)).join())!, 8);
      if (!axis || score < axis.score) axis = { ...x, score };
    }
    const hints: Hint[] = [];
    let way: V3 = [0, 0, 0];
    if (axis) {
      way = axis.way;
      const { to, from } = axis;
      const ends = [dot(plus(from, to.at, -1), to.z), 0, -to.depth];
      hints.push({ axis: [plus(to.at, to.z, Math.max(...ends) + 25), plus(to.at, to.z, Math.min(...ends) - 25)], label: `${to.kind % 2 ? "⬡" : "Ø"} ${number(to.size, 2)}` });
    }
    // Then faces: with an axis only along it, else in up to three directions
    const done: V3[] = [];
    for (let turn = 0; turn < (axis ? 1 : 3); turn++) {
      let best: { n: V3; gap: number; far: number; score: number; a: number; b: number } | null = null;
      const now = plus(by, way);
      for (const f of this.faces) {
        if (axis && Math.abs(dot(f.n, axis.to.z)) < PARALLEL) continue;
        if (done.some((d) => Math.abs(dot(d, f.n)) > 0.01) || size(f.n.map((v, i) => v * free[i]!) as V3) < PARALLEL) continue;
        for (const side of this.planes) {
          const same = dot(side.n, f.n);
          if (Math.abs(same) < PARALLEL) continue;
          // Distance of the moving face along the normal of the resting ones
          const here = (f.far + dot(f.n, now)) * Math.sign(same);
          let [low, high] = [0, side.list.length];
          while (low < high) {
            const mid = (low + high) >> 1;
            if (side.list[mid]!.far < here - near) low = mid + 1;
            else high = mid;
          }
          for (; low < side.list.length && side.list[low]!.far <= here + near; low++) {
            const r = side.list[low]!;
            const gap = r.far - here;
            // Faces that touch are better than faces in one plane
            const score = Math.abs(gap) * (same < 0 ? 1 : 1.5) + (same < 0 ? 0 : 0.05 * near);
            if ((!best || score < best.score) && this.beside(f.leaf, r.leaf, now, near + 1)) best = { n: side.n, gap, far: r.far, score, a: f.leaf, b: r.leaf };
          }
        }
      }
      if (!best) break;
      way = plus(way, best.n, best.gap);
      done.push(best.n);
      hints.push({ face: this.patch(best.a, best.b, best.n, best.far, plus(by, way)) });
    }
    return hints.length ? { by: way.map((v) => Math.round(v * 1e4) / 1e4) as V3, hints } : null;
  }

  private beside(a: number, b: number, by: V3, near: number) {
    for (let i = 0; i < 3; i++) {
      if (this.boxes[a * 6 + i]! + by[i]! > this.boxes[b * 6 + 3 + i]! + near || this.boxes[b * 6 + i]! > this.boxes[a * 6 + 3 + i]! + by[i]! + near) return false;
    }
    return true;
  }

  /** The part of the plane that both boxes have, for the picture */
  private patch(a: number, b: number, n: V3, far: number, by: V3): V3[] {
    const x = new Vector3(...(Math.abs(n[2]) < 0.9 ? [0, 0, 1] : [1, 0, 0])).cross(new Vector3(...n)).normalize();
    const y = new Vector3(...n).cross(x);
    const [low, high] = [[-Infinity, -Infinity], [Infinity, Infinity]] as [number[], number[]];
    for (const [leaf, shift] of [[a, by], [b, [0, 0, 0]]] as [number, V3][]) {
      const own = [[Infinity, Infinity], [-Infinity, -Infinity]] as [number[], number[]];
      for (let c = 0; c < 8; c++) {
        const p = [0, 1, 2].map((i) => this.boxes[leaf * 6 + (c >> i & 1) * 3 + i]! + shift[i]!) as V3;
        [x, y].forEach((d, k) => {
          const v = dot(p, d.toArray() as V3);
          own[0][k] = Math.min(own[0][k]!, v);
          own[1][k] = Math.max(own[1][k]!, v);
        });
      }
      for (const k of [0, 1]) [low[k], high[k]] = [Math.max(low[k]!, own[0][k]!), Math.min(high[k]!, own[1][k]!)];
    }
    for (const k of [0, 1]) if (high[k]! - low[k]! < 6) [low[k], high[k]] = [(low[k]! + high[k]!) / 2 - 3, (low[k]! + high[k]!) / 2 + 3];
    const at = (u: number, w: number) => new Vector3(...n).multiplyScalar(far).addScaledVector(x, u).addScaledVector(y, w).toArray() as V3;
    return [at(low[0]!, low[1]!), at(high[0]!, low[1]!), at(high[0]!, high[1]!), at(low[0]!, high[1]!)];
  }
}

// ---- pictures over the model -----------------------------------------------------------------------------------------

export function clear(group: Group) {
  for (const o of [...group.children]) {
    group.remove(o);
    const { geometry, material } = o as Mesh<BufferGeometry, MeshBasicMaterial>;
    if (!(o as Sprite).isSprite) geometry?.dispose();
    material?.map?.dispose();
    material?.dispose();
  }
}

const COLOR = 0x1f8fff;
export const GREEN = 0x30a46c;

export function label(text: string, at: V3, color = "#1f8fff") {
  const canvas = document.createElement("canvas");
  [canvas.width, canvas.height] = [512, 96];
  const c = canvas.getContext("2d")!;
  c.font = "600 50px system-ui";
  while (text.length > 4 && c.measureText(text).width > 460) text = `${text.slice(0, -2).trimEnd()}…`;
  const w = c.measureText(text).width + 44;
  c.fillStyle = color;
  c.beginPath();
  c.roundRect((512 - w) / 2, 6, w, 84, 24);
  c.fill();
  c.fillStyle = "#fff";
  c.textAlign = "center";
  c.fillText(text, 256, 65);
  const s = new Sprite(new SpriteMaterial({ map: new CanvasTexture(canvas), depthTest: false, sizeAttenuation: false }));
  s.scale.set(0.16, 0.03, 1);
  s.center.set(0.5, -0.8); // above the place
  s.position.set(...at);
  s.renderOrder = 6;
  return s;
}

function surface(points: Float32Array, index: Uint32Array | number[], color: number, opacity: number, depth: boolean) {
  const g = new BufferGeometry();
  g.setAttribute("position", new BufferAttribute(points, 3));
  g.setIndex(index instanceof Uint32Array ? new BufferAttribute(index, 1) : index);
  const m = new Mesh(g, new MeshBasicMaterial({ color, transparent: true, opacity, side: DoubleSide, depthTest: depth, depthWrite: false }));
  m.renderOrder = 4;
  return m;
}

function show(group: Group, hints: Hint[]) {
  clear(group);
  for (const h of hints) {
    if (h.face) group.add(surface(new Float32Array(h.face.flat()), [0, 1, 2, 0, 2, 3], COLOR, 0.35, false));
    if (h.axis) {
      const g = new BufferGeometry();
      g.setAttribute("position", new BufferAttribute(new Float32Array(h.axis.flat()), 3));
      const line = new Line(g, new LineBasicMaterial({ color: COLOR, depthTest: false }));
      line.renderOrder = 5;
      group.add(line);
      if (h.label) group.add(label(h.label, h.axis[0]));
    }
  }
}

/** Shows a body that is not in the project; null removes it */
export function ghost(view: View, body: Body | null, matrix?: Matrix4, text?: string, bad = false) {
  clear(view.extra);
  if (body && matrix) {
    const color = bad ? 0xd97706 : GREEN;
    const mesh = surface(body.positions, body.indices, color, 0.6, true);
    const seen = surface(body.positions, body.indices, color, 0.18, false);
    for (const m of [mesh, seen]) (m.applyMatrix4(matrix), view.extra.add(m));
    if (body.solid && text) {
      const c = new Vector3(...body.solid.center).applyMatrix4(matrix);
      view.extra.add(label(text, c.toArray() as V3, bad ? "#b45309" : "#30a46c"));
    }
  }
  view.invalidate();
}

// ---- the drag --------------------------------------------------------------------------------------------------------

/** Times of the last drag in ms, for the tests */
export const timing = { ready: 0, longest: 0, moves: 0, snapped: 0, near: 0 };
Object.assign(window, { snapping: timing });

/** Joins the search with the handle of the view. `on` tells if the person wants it now. */
export function follow(view: View, on: () => boolean, values: () => Record<string, number>, points = () => 12) {
  let [now, alt, turn] = [null as Snapper | null, false, 0];
  const key = (e: KeyboardEvent) => e.key === "Alt" && (alt = e.type === "keydown");
  addEventListener("keydown", key);
  addEventListener("keyup", key);
  addEventListener("blur", () => (alt = false));
  view.onGrab = (moving) => {
    now = null;
    const mine = ++turn;
    if (!moving) return clear(view.extra), view.invalidate();
    if (view.gizmo.mode !== "translate") return;
    Object.assign(timing, { ready: 0, longest: 0, moves: 0, snapped: 0 });
    const started = performance.now();
    // Without an answer the part moves without snapping
    raw("snap_points", { moving, values: values() }).then((data) => {
      if (mine !== turn) return;
      now = new Snapper(data);
      timing.ready = performance.now() - started;
    }, () => {});
  };
  view.adjust = (by) => {
    if (!now || alt || !on()) return clear(view.extra), null;
    const started = performance.now();
    const names = view.gizmo.axis ?? "XYZ";
    const free = ["X", "Y", "Z"].map((n) => +names.includes(n)) as V3;
    // The settings have the points of the screen
    const near = Math.max(1.5, Math.min(points(), (points() * view.camera.position.distanceTo(view.controls.target) * 2 * Math.tan((view.camera.fov * Math.PI) / 360)) / view.renderer.domElement.clientHeight));
    timing.near = near;
    const found = now.find(by, free, near);
    show(view.extra, found?.hints ?? []);
    timing.moves++;
    timing.snapped = found ? found.hints.length : 0;
    timing.longest = Math.max(timing.longest, performance.now() - started);
    return found?.by ?? null;
  };
}


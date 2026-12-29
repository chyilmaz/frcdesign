/** A dragged part snaps to holes, shafts and faces near it. The candidates are read once at the start of the drag. */
import {
  BufferAttribute, BufferGeometry, CanvasTexture, DoubleSide, type Group, Line, LineBasicMaterial, Matrix4, Mesh, MeshBasicMaterial, Quaternion, Sprite, SpriteMaterial, Vector3,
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
/** Mounts that are compared for a snap that also turns the item */
const TURNED = 60;
/** Places that Tab goes through */
const CHOICES = 12;

export type Hint = { axis?: [V3, V3]; label?: string; face?: V3[] };
/** `turn` is about `pivot`, which is a point after the drag; then the item moves by `by` */
type Found = { key: string; by: V3; turn?: Quaternion; pivot?: V3; hints: Hint[]; score: number; leaf?: number; screw?: boolean };
type Mount = { n: number; kind: number; size: number; at: V3; z: V3; depth: number; leaf: number };
type Flat = { n: V3; far: number; leaf: number };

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
  private boxes: Float32Array;
  private moving: Mount[];
  private readonly first: { boxes: Float32Array; moving: Mount[]; faces: Flat[] };
  /** The place that the person chose with Tab */
  private wanted: string | null = null;
  private list: Found[] = [];
  private readonly cells = new Map<number, Mount[]>();
  private faces: Flat[] = [];
  /** Faces that rest, by direction and in the order of their distance */
  private readonly planes: { n: V3; list: { far: number; leaf: number }[] }[] = [];

  constructor(data: ArrayBuffer) {
    const length = new DataView(data).getUint32(0, true);
    const head = JSON.parse(new TextDecoder().decode(new Uint8Array(data, 4, length)));
    const all = new Float32Array(data, 4 + length);
    let at = head.leaves * 6;
    this.boxes = all.subarray(0, at);
    const mounts = (count: number) => Array.from({ length: count }, (_, n): Mount => {
      const m = all.subarray(at, (at += MOUNT));
      return { n, kind: m[0]!, size: m[1]!, at: [m[2]!, m[3]!, m[4]!], z: [m[5]!, m[6]!, m[7]!], depth: m[11]!, leaf: m[12]! };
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
    this.first = { boxes: this.boxes, moving: this.moving, faces: this.faces };
  }

  /** The person turned the moving item about a point */
  spin(turn: Quaternion, center: Vector3) {
    const { boxes, moving, faces } = this.first;
    const of = (p: V3) => new Vector3(...p).sub(center).applyQuaternion(turn).add(center).toArray() as V3;
    const way = (p: V3) => new Vector3(...p).applyQuaternion(turn).toArray() as V3;
    this.moving = moving.map((m) => ({ ...m, at: of(m.at), z: way(m.z) }));
    this.faces = faces.map((f) => {
      const n = way(f.n);
      return { ...f, n, far: dot(n, of(f.n.map((v) => v * f.far) as V3)) };
    });
    this.boxes = boxes.slice();
    for (const leaf of new Set([...moving, ...faces].map((x) => x.leaf))) {
      const own = boxes.subarray(leaf * 6, leaf * 6 + 6);
      const corners = Array.from({ length: 8 }, (_, c) => of([own[c & 1 ? 3 : 0]!, own[c & 2 ? 4 : 1]!, own[c & 4 ? 5 : 2]!]));
      for (let i = 0; i < 3; i++) (this.boxes[leaf * 6 + i] = Math.min(...corners.map((p) => p[i]!)), this.boxes[leaf * 6 + 3 + i] = Math.max(...corners.map((p) => p[i]!)));
    }
  }

  /** The next possible place, for Tab */
  next(back = false) {
    if (this.list.length < 2) return;
    const now = Math.max(0, this.list.findIndex((x) => x.key === this.wanted));
    this.wanted = this.list[(now + (back ? this.list.length - 1 : 1)) % this.list.length]!.key;
  }

  private key = (c: V3) => (c[0] + 512) * 1048576 + (c[1] + 512) * 1024 + c[2] + 512;

  /** Points on the axis, one for each cell of a long shaft */
  private along(m: Mount): V3[] {
    const n = Math.max(1, Math.ceil(m.depth / CELL));
    return Array.from({ length: Math.min(n, 60) + 1 }, (_, i) => plus(m.at, m.z, (-m.depth * i) / n));
  }

  /** `by` is the way of the drag, `free` has 1 for each direction that the handle moves in, `near` is the distance to snap */
  find(by: V3, free: V3, near: number): (Found & { of: number; at: number }) | null {
    const votes = new Map<string, number>();
    const seen: { m: Mount; to: Mount; way: V3; from: V3; name: string }[] = [];
    const turned: Found[] = [];
    this.moving.forEach((m, index) => {
      this.along(m).forEach((start, end) => {
        const p = plus(start, by);
        const c = p.map((v) => Math.floor(v / CELL));
        for (let x = -1; x <= 1; x++) for (let y = -1; y <= 1; y++) for (let z = -1; z <= 1; z++)
          for (const to of this.cells.get(this.key([c[0]! + x, c[1]! + y, c[2]! + z])) ?? []) {
            if (!together(m, to)) continue;
            const same = dot(m.z, to.z);
            const d = plus(to.at, p, -1);
            if (Math.abs(same) < PARALLEL) {
              // A tilted item turns so that both ends meet. The first end of each mount is enough.
              if (end || index >= TURNED || size(d) > 1.5 * near) continue;
              const on = (way: V3) => size(way.map((v, i) => v * (1 - free[i]!)) as V3) < 0.02;
              const own = on(d) ? d : plus(d, to.z, -dot(d, to.z));
              if (!on(own)) continue;
              const turn = new Quaternion().setFromUnitVectors(new Vector3(...m.z), new Vector3(...to.z).negate());
              const angle = 2 * Math.acos(Math.min(1, Math.abs(turn.w)));
              turned.push({ key: `t${m.n} ${to.n}`, by: own, turn, pivot: p, hints: [], score: size(d) + near * (0.8 + angle), leaf: to.leaf, screw: m.kind + to.kind === 0 });
              continue;
            }
            const way = plus(d, to.z, -dot(d, to.z));
            if (size(way) > near) continue;
            // Only a way that the handle has
            const own = way.map((v, i) => v * free[i]!) as V3;
            if (size(plus(way, own, -1)) > 0.02) continue;
            // The same place for all holes of a pattern, wherever the pointer is
            const goal = plus(by, own);
            const name = plus(goal, to.z, -dot(goal, to.z)).map((v) => Math.round(v * 5) / 5 + 0).join();
            votes.set(name, (votes.get(name) ?? 0) + 1);
            seen.push({ m, to, way: own, from: p, name });
          }
      });
    });
    const best = new Map<string, (typeof seen)[number] & { score: number }>();
    for (const x of seen) {
      // Two positions with nearly the same distance: more holes win
      const score = size(x.way) - 0.15 * near * Math.min(votes.get(x.name)!, 8);
      const old = best.get(x.name);
      if (!old || score < old.score) best.set(x.name, { ...x, score });
    }
    const line = (to: Mount, from: V3): Hint => {
      const ends = [dot(plus(from, to.at, -1), to.z), 0, -to.depth];
      return { axis: [plus(to.at, to.z, Math.max(...ends) + 25), plus(to.at, to.z, Math.min(...ends) - 25)], label: `${to.kind % 2 ? "⬡" : "Ø"} ${number(to.size, 2)}` };
    };
    const list = [...best.entries()].sort((a, b) => a[1].score - b[1].score);
    turned.sort((a, b) => a.score - b.score);
    this.list = [...list.map(([key, x]) => ({ key, by: x.way, hints: [], score: x.score, leaf: x.to.leaf, screw: x.m.kind + x.to.kind === 0 })), ...turned].sort((a, b) => a.score - b.score).slice(0, CHOICES);
    if (this.list.length) this.list.push({ key: "faces", by: [0, 0, 0], hints: [], score: Infinity });
    const at = Math.max(0, this.list.findIndex((x) => x.key === this.wanted));
    const chosen = this.list[at];
    const count = { of: this.list.length, at };
    if (chosen?.turn) {
      const to = this.cellsOf(chosen.key);
      this.straighten(chosen);
      return { ...chosen, hints: to ? [line(to, to.at)] : [], ...count };
    }
    const axis = chosen && best.get(chosen.key);
    const hints: Hint[] = axis ? [line(axis.to, axis.from)] : [];
    const way = this.flats(by, axis?.way ?? [0, 0, 0], free, near, axis?.to.z, hints);
    return hints.length ? { key: "faces", score: 0, ...chosen, by: way.map((v) => Math.round(v * 1e4) / 1e4) as V3, hints, ...count } : null;
  }

  private cellsOf(key: string): Mount | undefined {
    const n = Number(key.split(" ")[1]);
    for (const list of this.cells.values()) for (const m of list) if (m.n === n) return m;
    return undefined;
  }

  /** Turns a tilted item about the joined axis too, so that its other holes meet as well or it is square to its neighbour */
  private straighten(x: Found) {
    const to = this.cellsOf(x.key)!;
    const z = new Vector3(...to.z);
    const u = new Vector3(...(Math.abs(to.z[2]) < 0.9 ? [0, 0, 1] : [1, 0, 0])).cross(z).normalize();
    const w = new Vector3().crossVectors(z, u);
    const flat = (at: Vector3): [number, number] | null => {
      const d = at.sub(new Vector3(...to.at));
      return Math.abs(d.dot(z)) < 0.2 && d.length() < 250 && d.length() > 1 ? [d.length(), Math.atan2(d.dot(w), d.dot(u))] : null;
    };
    const own = Number(x.key.slice(1).split(" ")[0]);
    const pivot = this.moving.find((m) => m.n === own)!;
    const mine = this.moving.filter((m) => m !== pivot).flatMap((m) => {
      const turned = new Vector3(...m.z).applyQuaternion(x.turn!);
      const p = flat(new Vector3(...m.at).sub(new Vector3(...pivot.at)).applyQuaternion(x.turn!).add(new Vector3(...to.at)));
      return p && Math.abs(turned.dot(z)) > PARALLEL ? [{ p, m }] : [];
    }).slice(0, 60);
    const others = new Set<Mount>();
    for (const list of this.cells.values()) for (const m of list) if (m !== to && Math.abs(dot(m.z, to.z)) > PARALLEL && size(plus(m.at, to.at, -1)) < 250) others.add(m);
    const rest = [...others].flatMap((m) => {
      const p = flat(new Vector3(...m.at));
      return p ? [{ p, m }] : [];
    }).slice(0, 200);
    const tries = new Map<number, number>();
    for (const a of mine) for (const b of rest) {
      if (Math.abs(a.p[0] - b.p[0]) > 0.4 || !together(a.m, b.m)) continue;
      const turn = Math.round((((b.p[1] - a.p[1]) * 180) / Math.PI + 540) % 360 * 5) / 5 - 180;
      tries.set(turn, (tries.get(turn) ?? 0) + 1);
    }
    let [angle, votes] = [0, 0];
    for (const [a, n] of tries) if (n > votes || (n === votes && Math.abs(a) < Math.abs(angle))) [angle, votes] = [a, n];
    if (votes) x.turn = new Quaternion().setFromAxisAngle(z, (angle * Math.PI) / 180).multiply(x.turn!);
  }

  /** Faces near the item: with an axis only along it, else in up to three directions */
  private flats(by: V3, way: V3, free: V3, near: number, axis: V3 | undefined, hints: Hint[]): V3 {
    const done: V3[] = [];
    for (let turn = 0; turn < (axis ? 1 : 3); turn++) {
      let best: { n: V3; gap: number; far: number; score: number; a: number; b: number } | null = null;
      const now = plus(by, way);
      for (const f of this.faces) {
        if (axis && Math.abs(dot(f.n, axis)) < PARALLEL) continue;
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
    return way;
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

/** Times of the last drag in ms and what it found, for the tests */
export const timing = { ready: 0, longest: 0, moves: 0, snapped: 0, choices: 0 };
Object.assign(window, { snapping: timing });

/** The leaf whose hole has a hole of the dragged item on it now, for screws */
export let landed: number | null = null;

/** Joins the search with the handle of the view. `on` tells if the person wants it now. */
export function follow(view: View, on: () => boolean, values: () => Record<string, number>) {
  let [now, alt, turn] = [null as Snapper | null, false, 0];
  const key = (e: KeyboardEvent) => {
    if (e.key === "Alt") alt = e.type === "keydown";
    if (e.type === "keyup" || !view.gizmo.dragging) return;
    const quarter = e.key.toLowerCase() === "r" && !e.metaKey && !e.ctrlKey;
    if (e.key !== "Tab" && !quarter) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    if (quarter) {
      view.quarter(e.shiftKey ? [1, 0, 0] : [0, 0, 1]);
    } else {
      now?.next(e.shiftKey);
      view.follow();
    }
  };
  addEventListener("keydown", key, true);
  addEventListener("keyup", key, true);
  addEventListener("blur", () => (alt = false));
  let spun = "";
  view.onGrab = (moving) => {
    now = null;
    landed = null;
    spun = "";
    const mine = ++turn;
    if (!moving) return clear(view.extra), view.invalidate();
    if (view.gizmo.mode !== "translate") return;
    Object.assign(timing, { ready: 0, longest: 0, moves: 0, snapped: 0, choices: 0 });
    const started = performance.now();
    // Without an answer the part moves without snapping
    raw("snap_points", { moving, values: values() }).then((data) => {
      if (mine !== turn) return;
      now = new Snapper(data);
      timing.ready = performance.now() - started;
    }, () => {});
  };
  view.adjust = (by) => {
    landed = null;
    if (!now || alt || !on()) return clear(view.extra), null;
    const started = performance.now();
    const { turn: way, center } = view.spin!;
    // The keys can turn the item during the drag
    if (way.toArray().join() !== spun && (spun || way.w < 1)) now.spin(way, center);
    spun = way.toArray().join();
    const names = view.gizmo.axis ?? "XYZ";
    const free = ["X", "Y", "Z"].map((n) => +names.includes(n)) as V3;
    // About 12 points of the screen
    const near = Math.max(1.5, Math.min(12, (12 * view.camera.position.distanceTo(view.controls.target) * 2 * Math.tan((view.camera.fov * Math.PI) / 360)) / view.renderer.domElement.clientHeight));
    const found = now.find(by, free, near);
    if (found && found.of > 2 && found.hints[0]?.label) found.hints[0].label += `  ${found.at + 1}/${found.of} Tab`;
    show(view.extra, found?.hints ?? []);
    timing.moves++;
    timing.snapped = found ? found.hints.length : 0;
    timing.choices = found?.of ?? 0;
    timing.longest = Math.max(timing.longest, performance.now() - started);
    if (!found) return null;
    if (found.screw && found.leaf !== undefined) landed = found.leaf;
    const move = new Matrix4().makeTranslation(...found.by);
    if (!found.turn) return move;
    const [there, back] = [new Matrix4().makeTranslation(...found.pivot!), new Matrix4().makeTranslation(...(found.pivot!.map((x) => -x) as V3))];
    return move.multiply(there).multiply(new Matrix4().makeRotationFromQuaternion(found.turn)).multiply(back);
  };
}

/** A mesh with fewer triangles for the field, where the robot is some metres away. All corners in one small cube become one. */
import type { Body } from "./types";

export type Coarse = Pick<Body, "positions" | "normals" | "indices">;

/** Smaller meshes stay as they are */
const FEW = 3000;
const known = new WeakMap<Body, Coarse>();

/** Numbers for keys of two parts, with open addressing */
class Numbers {
  private readonly slots: Int32Array;
  private readonly a: Int32Array;
  private readonly b: Int32Array;
  count = 0;
  constructor(most: number) {
    this.slots = new Int32Array(2 ** Math.ceil(Math.log2(most * 2)));
    this.a = new Int32Array(most);
    this.b = new Int32Array(most);
  }
  /** The number of the key; a new key gets the next number */
  of(a: number, b: number) {
    const last = this.slots.length - 1;
    let at = (Math.imul(a, 0x9e3779b1) ^ Math.imul(b, 0x85ebca6b)) & last;
    for (; this.slots[at]; at = (at + 1) & last) {
      const n = this.slots[at]! - 1;
      if (this.a[n] === a && this.b[n] === b) return n;
    }
    [this.a[this.count], this.b[this.count]] = [a, b];
    this.slots[at] = ++this.count;
    return this.count - 1;
  }
}

export function coarse(body: Body, radius: number): Coarse {
  if (body.indices.length / 3 < FEW) return body;
  const old = known.get(body);
  if (old) return old;
  // The geometry process made better meshes than the cubes can; the one that nobody can tell from the fine one
  const ready = body.coarse.filter((c) => c.error <= 0.8).at(-1);
  const { positions: p, normals: n } = body;
  const indices = ready?.indices ?? body.indices;
  const corners = p.length / 3;
  // A point of the picture is about 2 mm at the usual distance; the small parts keep their form
  const size = Math.min(1.6, Math.max(0.6, radius / 45));
  const [cells, places] = [new Numbers(corners), new Numbers(corners)];
  const [cell, place] = [new Int32Array(corners), new Int32Array(corners)];
  const [first, points, normals] = [new Int32Array(corners), new Float32Array(p.length), new Float32Array(p.length)];
  const third = (v: number) => (v > 0.38 ? 2 : v < -0.38 ? 0 : 1);
  for (let i = 0, k = 0; i < corners; i++, k += 3) {
    const [x, y, z] = [Math.round(p[k]! / size), Math.round(p[k + 1]! / size), Math.round(p[k + 2]! / size)];
    const before = cells.count;
    const c = (cell[i] = cells.of((x << 16) ^ (y & 0xffff), z));
    if (cells.count > before) first[c] = k;
    const fresh = places.count;
    // Corners of an edge keep their own normals, so the edge stays sharp
    const v = (place[i] = places.of(c, third(n[k]!) * 9 + third(n[k + 1]!) * 3 + third(n[k + 2]!)));
    if (places.count > fresh) for (let j = 0; j < 3; j++) (points[v * 3 + j] = p[first[c]! + j]!), (normals[v * 3 + j] = n[k + j]!);
  }
  const left = new Uint32Array(indices.length);
  let count = 0;
  for (let i = 0; i < indices.length; i += 3) {
    const [a, b, c] = [indices[i]!, indices[i + 1]!, indices[i + 2]!];
    if (cell[a] === cell[b] || cell[b] === cell[c] || cell[a] === cell[c]) continue;
    left[count] = place[a]!;
    left[count + 1] = place[b]!;
    left[count + 2] = place[c]!;
    count += 3;
  }
  const made = { positions: points.slice(0, places.count * 3), normals: normals.slice(0, places.count * 3), indices: left.slice(0, count) };
  known.set(body, made);
  return made;
}

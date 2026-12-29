/** Belts, chains and ropes in the 3D picture. The core finds them from the joints, and they move with the wheels. */
import { BufferAttribute, BufferGeometry, Group, Mesh, MeshStandardMaterial, Vector3 } from "three";
import { call } from "./api";
import { s, set, viewport } from "./store";
import type { V3 } from "./types";

type Kind = "belt" | "chain" | "rope";
type Line = { points: number[]; axis: V3; closed: boolean; kind: Kind; width: number };
export type Drive = {
  kind: Kind; joint: string; name: string; profile: string; paths: string[][]; names: string[]; teeth: number[]; width: number; distance: number | null; count: number | null;
  loose: number | null; length: number; offset: number | null; straight: boolean; stock: { name: string; count: number; distance: number } | null; mass_kg: number | null; drawn: boolean; crowded: boolean;
};
export type Drives = { all: Drive[]; missing: string[] };

/** Only for the picture: half of the height of the band in mm */
const HIGH = { belt: 1.2, chain: 2.6 };
const PAINT = {
  belt: new MeshStandardMaterial({ color: 0x26282c, roughness: 0.85 }), chain: new MeshStandardMaterial({ color: 0x8d929b, roughness: 0.4, metalness: 0.6 }),
  rope: new MeshStandardMaterial({ color: 0xe8c547, roughness: 0.8 }),
};

/** A band with four sides along the line */
function band({ points, axis, closed, kind, width }: Line): BufferGeometry {
  const n = points.length / 3;
  const at = (i: number) => new Vector3().fromArray(points, i * 3);
  const [wide, high] = [width / 2, kind === "rope" ? width / 2 : HIGH[kind]];
  const position = new Float32Array(n * 24);
  const normal = new Float32Array(n * 24);
  const index: number[] = [];
  const side = new Vector3(...axis);
  const [p, out] = [new Vector3(), new Vector3()];
  for (let i = 0; i < n; i++) {
    const [a, b] = closed ? [at((i + n - 1) % n), at((i + 1) % n)] : [at(Math.max(0, i - 1)), at(Math.min(n - 1, i + 1))];
    out.crossVectors(b.sub(a), side).normalize();
    // Two corners for each of the four sides, so the edges stay sharp
    for (let k = 0; k < 4; k++) {
      const flat = k % 2 === 0 ? out : side;
      const across = k % 2 === 0 ? side : out;
      const [far, half] = k % 2 === 0 ? [high, wide] : [wide, high];
      for (let c = 0; c < 2; c++) {
        const v = (i * 8 + k * 2 + c) * 3;
        p.copy(at(i)).addScaledVector(flat, k < 2 ? far : -far).addScaledVector(across, c ? half : -half).toArray(position, v);
        p.copy(flat).multiplyScalar(k < 2 ? 1 : -1).toArray(normal, v);
      }
    }
    if (i === n - 1 && !closed) break;
    const next = ((i + 1) % n) * 8;
    for (let k = 0; k < 4; k++) {
      const [q, r] = [i * 8 + k * 2, next + k * 2];
      if (k === 0 || k === 3) index.push(q, r, q + 1, q + 1, r, r + 1);
      else index.push(q, q + 1, r, q + 1, r + 1, r);
    }
  }
  const g = new BufferGeometry();
  g.setAttribute("position", new BufferAttribute(position, 3));
  g.setAttribute("normal", new BufferAttribute(normal, 3));
  g.setIndex(index);
  return g;
}

let group: Group | null = null;
function draw(lines: Line[]) {
  const view = viewport.view!;
  if (!group) view.over.add((group = new Group()));
  for (const m of [...group.children] as Mesh[]) (group.remove(m), m.geometry.dispose());
  for (const l of lines) {
    const m = new Mesh(band(l), PAINT[l.kind]);
    m.castShadow = true;
    group.add(m);
  }
  view.invalidate();
}

let [busy, again, full] = [false, false, false];
/** Draws them for the joints as they are now. `all` also reads the list again, after a change of the project. */
export async function showDrives(all = false) {
  if (!viewport.view || (!all && !s.drives?.all.length)) return;
  full ||= all;
  if (busy) return void (again = true);
  busy = true;
  const whole = full;
  full = false;
  try {
    const moving = s.state?.document.assemblies.some((a) => a.joints.some((j) => j.follows));
    const found = moving && !s.preview ? await call<{ lines: Line[] } & Drives>("drives", { values: s.values, lines: !whole }).catch(() => null) : null;
    draw(found?.lines ?? []);
    if (whole) set({ drives: found && { all: found.all, missing: found.missing } });
  } finally {
    busy = false;
    if (again) ((again = false), void showDrives());
  }
}

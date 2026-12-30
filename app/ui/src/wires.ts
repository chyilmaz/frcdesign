/** The wires in the 3D picture: one mesh for all of them, with the clips and the rings in holes as copies of one shape */
import { BoxGeometry, BufferAttribute, BufferGeometry, Color, Group, InstancedMesh, Matrix4, Mesh, MeshStandardMaterial, Ray, TorusGeometry, Vector3 } from "three";
import type { V3, Wire, WirePlaces, WireKind } from "./types";

/** Conductors with the colours that the rules and the CAN bus use */
export const COLORS: Record<WireKind, number[]> = {
  power: [0xd0202a, 0x1c1c1f], positive: [0xd0202a], negative: [0x1c1c1f], phase: [0xd0202a, 0x1c1c1f, 0xe9e9e6], can: [0xf0c419, 0x2f9e44], signal: [0x8b8f98], network: [0x2b6cd4],
};
const SIDES = 7;

/** Outside in mm: copper with 7 strands and the insulation of UL style 1015 (30, 45 or 60 mil). A finished cable has no fixed size, so this is only for the picture. */
export function thickness(w: { kind?: WireKind; awg?: number }): number {
  if (w.kind === "network" || w.kind === "signal") return w.kind === "network" ? 5.5 : 4;
  const awg = w.awg ?? 18;
  return 0.127 * 92 ** ((36 - awg) / 39) * 1.155 + 2 * 0.0254 * (awg >= 9 ? 30 : awg >= 7 ? 45 : 60);
}

/** Places of the conductors around the middle of the wire, in radii: beside each other, or two with a third one above */
const PLACES: Record<number, [number, number][]> = { 1: [[0, 0]], 2: [[-1, 0], [1, 0]], 3: [[-1, -0.58], [0, 1.15], [1, -0.58]] };
/** One turn of the CAN pair, and the distance of its rings, in mm */
const [TURN, STEP] = [26, 3.5];

/** More points on the long pieces, so a pair can turn */
function finer(points: Vector3[]): Vector3[] {
  return points.flatMap((p, i) => {
    const next = points[i + 1];
    if (!next) return [p];
    const n = Math.max(1, Math.ceil(p.distanceTo(next) / STEP));
    return Array.from({ length: n }, (_, k) => p.clone().lerp(next, k / n));
  });
}

export class WireLayer {
  readonly group = new Group();
  private readonly paint = new MeshStandardMaterial({ vertexColors: true, roughness: 0.55, metalness: 0 });
  private readonly dark = new MeshStandardMaterial({ color: 0x2a2c30, roughness: 0.7 });
  private mesh: Mesh<BufferGeometry, MeshStandardMaterial> | null = null;
  private lines: { wire: string; points: Vector3[]; radius: number; from: number; to: number }[] = [];
  private chosen: string | null = null;
  private accent = new Color(0xe4003a);
  /** For the tests */
  about = { wires: 0, triangles: 0, clips: 0, rings: 0, ms: 0 };

  show(on: boolean) {
    this.group.visible = on;
  }

  /** Null removes everything */
  load(data: WirePlaces | null, wires: Wire[]) {
    const start = performance.now();
    for (const o of [...this.group.children] as Mesh[]) (this.group.remove(o), o.geometry.dispose(), (o as InstancedMesh).isInstancedMesh && (o as InstancedMesh).dispose());
    [this.mesh, this.lines, this.about] = [null, [], { wires: 0, triangles: 0, clips: 0, rings: 0, ms: 0 }];
    if (!data?.wires.length) return;
    const known = new Map(wires.map((w) => [w.id, w]));
    const list = data.wires.flatMap((d) => (known.has(d.wire) && d.points.length > 1 ? [{ ...d, w: known.get(d.wire)!, line: d.points.map((q) => new Vector3(...q)) }] : []));
    for (const d of list) if (d.w.kind === "can") d.line = finer(d.line);
    const rings = list.reduce((n, d) => n + d.line.length * COLORS[d.w.kind ?? "power"].length, 0);
    const [position, normal, color] = [new Float32Array(rings * SIDES * 3), new Float32Array(rings * SIDES * 3), new Uint8Array(rings * SIDES * 3)];
    const index: number[] = [];
    let ring = 0;
    const [way, side, up, was, p, n] = [new Vector3(), new Vector3(), new Vector3(), new Vector3(), new Vector3(), new Vector3()];
    const paint = new Color();
    for (const d of list) {
      const colors = COLORS[d.w.kind ?? "power"];
      const r = thickness(d.w) / 2;
      const points = d.line;
      let gone = 0;
      const from = ring * SIDES;
      const first = ring;
      up.set(...d.out);
      points.forEach((at, i) => {
        const [a, b] = [points[Math.max(0, i - 1)]!, points[Math.min(points.length - 1, i + 1)]!];
        way.subVectors(b, a).normalize();
        // The frame of the last ring, turned as little as possible
        up.addScaledVector(way, -up.dot(way));
        if (up.lengthSq() < 1e-4) up.crossVectors(way, Math.abs(way.x) < 0.8 ? was.set(1, 0, 0) : was.set(0, 1, 0));
        up.normalize();
        side.crossVectors(up, way);
        if (i) gone += at.distanceTo(points[i - 1]!);
        const twist = d.w.kind === "can" ? (gone / TURN) * 2 * Math.PI : 0;
        colors.forEach((_, c) => {
          const [u, v] = PLACES[colors.length]![c]!;
          const [across, above] = [(u * Math.cos(twist) - v * Math.sin(twist)) * r, (u * Math.sin(twist) + v * Math.cos(twist)) * r];
          for (let k = 0; k < SIDES; k++) {
            const turn = (k / SIDES) * 2 * Math.PI;
            n.copy(side).multiplyScalar(Math.cos(turn)).addScaledVector(up, Math.sin(turn));
            p.copy(at).addScaledVector(side, across).addScaledVector(up, above).addScaledVector(n, r);
            const w = ((first + c * points.length + i) * SIDES + k) * 3;
            p.toArray(position, w);
            n.toArray(normal, w);
          }
        });
      });
      colors.forEach((hex, c) => {
        paint.set(hex);
        const base = (first + c * points.length) * SIDES;
        for (let v = base; v < base + points.length * SIDES; v++) color.set([paint.r * 255, paint.g * 255, paint.b * 255], v * 3);
        for (let i = 0; i < points.length - 1; i++) {
          for (let k = 0; k < SIDES; k++) {
            const [a, b] = [base + i * SIDES + k, base + i * SIDES + ((k + 1) % SIDES)];
            index.push(a, b, a + SIDES, b, b + SIDES, a + SIDES);
          }
        }
      });
      ring += points.length * colors.length;
      this.lines.push({ wire: d.wire, points, radius: r * colors.length, from, to: ring * SIDES });
    }
    const g = new BufferGeometry();
    g.setAttribute("position", new BufferAttribute(position, 3));
    g.setAttribute("normal", new BufferAttribute(normal, 3));
    g.setAttribute("color", new BufferAttribute(color, 3, true));
    g.setIndex(index);
    this.mesh = new Mesh(g, this.paint);
    this.mesh.castShadow = this.mesh.receiveShadow = true;
    this.colors = color.slice();
    this.group.add(this.mesh);

    const [x, y, z, m] = [new Vector3(), new Vector3(), new Vector3(), new Matrix4()];
    const copies = (g: BufferGeometry, marks: WirePlaces["clips"], size: (s: [number, number]) => V3) => {
      if (!marks.length) return g.dispose();
      const all = new InstancedMesh(g, this.dark, marks.length);
      marks.forEach((c, i) => {
        m.makeBasis(x.set(...c.along), y.crossVectors(z.set(...c.out), x), z).scale(new Vector3(...size(c.size))).setPosition(...c.at);
        all.setMatrixAt(i, m);
      });
      all.castShadow = true;
      this.group.add(all);
    };
    copies(new BoxGeometry(1, 1, 1), data.clips, ([wide, high]) => [6, wide + 3, high + 1]);
    copies(new TorusGeometry(1, 0.16, 8, 20), data.grommets, ([d]) => [d / 2, d / 2, 12]);
    this.about = { wires: list.length, triangles: index.length / 3, clips: data.clips.length, rings: data.grommets.length, ms: performance.now() - start };
    this.select(this.chosen);
  }
  private colors = new Uint8Array();

  theme(accent: Color) {
    this.accent = accent;
    this.select(this.chosen);
  }

  /** The chosen wire gets the colour of the selection, the other ones stay as they are */
  select(wire: string | null) {
    this.chosen = wire;
    const all = this.mesh?.geometry.getAttribute("color") as BufferAttribute | undefined;
    if (!all) return;
    (all.array as Uint8Array).set(this.colors);
    for (const l of this.lines.filter((l) => l.wire === wire)) {
      for (let v = l.from; v < l.to; v++) for (const [i, c] of [this.accent.r, this.accent.g, this.accent.b].entries()) all.array[v * 3 + i] = 0.8 * c * 255 + 0.2 * all.array[v * 3 + i]!;
    }
    all.needsUpdate = true;
  }

  /** The nearest wire that the ray meets before `best` */
  hit(ray: Ray, best: number): { wire: string; distance: number } | null {
    if (!this.group.visible) return null;
    let found = null;
    const [on, near] = [new Vector3(), new Vector3()];
    for (const l of this.lines) {
      for (let i = 1; i < l.points.length; i++) {
        const far = Math.sqrt(ray.distanceSqToSegment(l.points[i - 1]!, l.points[i]!, on, near));
        const d = on.distanceTo(ray.origin) - l.radius;
        if (far < l.radius + 1 && d < best) found = { wire: l.wire, distance: (best = d) };
      }
    }
    return found;
  }

  /** Middle of a wire, for the camera and the tests */
  middle(wire: string): V3 | null {
    const l = this.lines.find((l) => l.wire === wire);
    return l ? (l.points[Math.floor(l.points.length / 2)]!.toArray() as V3) : null;
  }
}

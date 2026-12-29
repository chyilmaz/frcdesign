/**
 * The elements of REBUILT (2026) as own shapes, from the numbers of the game manual (TU22) and of the field drawings (GE-26000 to
 * GE-26600). Inches; the blue half, X from the blue wall, Y from the scoring table side. "Read" means measured in the drawing and
 * not dimensioned there. Nothing here is from the CAD model, the pictures or the logos of FIRST.
 */
import { Group, Matrix4, Mesh, Shape, ShapeGeometry, Vector2 } from "three";
import type { Alliance } from "../types";
import { dressed, INCH, Kit, type Materials, type P2, type P3, picture, surface } from "./kit";

const WIDE = 317.69;
const HUB = [182.11, WIDE / 2] as const;
const TOWER = 147.47;
const OUTPOST = 26.22;

const hex = (flats: number): P2[] => [0, 1, 2, 3, 4, 5].map((i) => [(flats / Math.sqrt(3)) * Math.cos((i * Math.PI) / 3), (flats / Math.sqrt(3)) * Math.sin((i * Math.PI) / 3)]);

/** Own design in place of the printed panels of an event: a piece in a hexagon. `cut` is the height of the notch below. */
function banner(w: number, h: number, cut: number) {
  const outline: P2[] = [[-w / 2, 0], ...(cut ? [[0, cut] as P2] : []), [w / 2, 0], [w / 2, h], [-w / 2, h]];
  const k = 512 / w;
  const map = picture(512, Math.round(h * k), (c) => {
    c.fillStyle = "#2f6475";
    c.fillRect(0, 0, 512, h * k);
    c.beginPath();
    for (const [x, y] of outline) c.lineTo(256 + x * k * 0.94, h * k * 0.5 - (y - h / 2) * k * 0.92);
    c.closePath();
    Object.assign(c, { strokeStyle: "#8cc3d2", lineWidth: 5 });
    c.stroke();
    const [y, r] = [h * k * (cut ? 0.42 : 0.5), Math.min(512, h * k) * 0.2];
    c.beginPath();
    for (const [a, b] of hex(3)) c.lineTo(256 + a * r, y + b * r);
    c.closePath();
    Object.assign(c, { strokeStyle: "#dfeef2", lineWidth: r * 0.2, fillStyle: "#f2c81c" });
    c.stroke();
    c.beginPath();
    c.arc(256, y, r * 0.85, 0, 7);
    c.fill();
  });
  const g = new ShapeGeometry(new Shape(outline.map(([a, b]) => new Vector2(a, b))));
  const [p, uv] = [g.getAttribute("position"), g.getAttribute("uv")];
  for (let i = 0; i < p.count; i++) uv.setXY(i, p.getX(i) / w + 0.5, p.getY(i) / h);
  return new Mesh(g, surface(0xffffff, 0.4, 0, { map }));
}

export type Moving = { door: Group; open: number };

/** Adds the half of an alliance. `half` goes from metres of the blue half to metres of the field. */
export function rebuilt(kit: Kit, m: Materials, a: Alliance, half: Matrix4, group: Group): Moving {
  const here = (x: number, y: number) => (kit.base = half.clone().multiply(new Matrix4().makeScale(INCH, INCH, INCH)).multiply(new Matrix4().makeTranslation(x, y, 0)));
  const hang = (mesh: Mesh, turn: Matrix4) => {
    mesh.geometry.applyMatrix4(turn).applyMatrix4(kit.base);
    group.add(dressed(mesh));
  };
  const facing = (u: P3, at: P3) => {
    const n: P3 = [u[1], -u[0], 0];
    return new Matrix4().set(u[0], 0, n[0], at[0], u[1], 0, n[1], at[1], 0, 1, 0, at[2], 0, 0, 0, 1);
  };
  const paint = m.paint[a];

  // ---- hub: GE-26300 ----
  here(...HUB);
  kit.box(m.grey, -23.2, 23.2, -23.2, 23.2, 0.2, 1.2);
  for (const s of [-1, 1]) {
    kit.box(m.alu, s * 23.2, s * 23.05, -23.2, 23.2, 0.2, 5);
    // Dark sides with a notch for the bump
    kit.prism(m.black, "xz", [[-23.5, 0.2], [-22.6, 0.6], [0, 6.7], [22.6, 0.6], [23.5, 0.2], [23.5, 49.75], [-23.5, 49.75]], s * 23.25, s * 23.5);
    kit.prism(m.alu, "xz", [[-22.6, 0.2], [0, 6.7], [22.6, 0.2]], s * 23.1, s * 23.2);
    hang(banner(39.5, 25, 5.5), facing([-s, 0, 0], [0, s * 23.52, 11.3]));
    // The band of the tags is 10.95 high (read)
    kit.box(m.black, s * 23.25, s * 23.5, -23.25, 23.25, 38.8, 49.75);
    for (const t of [-1, 1]) kit.box(m.alu, s * 21.2, s * 23.2, t * 21.2, t * 23.2, 0.2, 49.7);
    for (const z of [12, 25]) kit.box(m.steel, -21.2, 21.2, s * 21.4, s * 22.6, z, z + 1.5);
    for (const [y, z] of [[20.5, 28], [20.5, 10]] as const) for (const t of [-1, 1]) kit.box(m.rubber, s * 23.5, s * 23.9, t * y, t * (y + 2.2), z, z + 3);
  }
  // Clear front to the own side, and the door below the exits
  kit.box(m.clear, -23.45, -23.3, -21.2, 21.2, 5, 38.8);
  for (const z of [12, 25]) kit.box(m.alu, -22.8, -21.4, -21.2, 21.2, z, z + 1.5);
  kit.box(m.clear, 23.3, 23.45, -23.2, 23.2, 0.4, 30.13);
  // Ramp, rollers and four ways out (read)
  kit.prism(m.grey, "xz", [[-21, 46], [21, 31], [21, 30.6], [-21, 45.6]], -21, 21);
  kit.box(m.white, 20.5, 25.2, -21.2, 21.2, 29.9, 30.4);
  kit.bar(m.steel, [15, -21, 38], [15, 21, 38], 2);
  for (const y of [-21, -10.5, 0, 10.5, 21]) kit.box(m.alu, 13, 22.6, y - 0.1, y + 0.1, 30.4, 38.8);
  for (const s of [-1, 1]) kit.beam(m.alu, [23.4, s * 14.6, 34.4], [27.2, s * 11.8, 34.4], 0.2, 6.6);
  // Cover that shines: the upper edges are read. Lower corners at the box, upper ones around the plate of the funnel.
  const low: P3[] = [[-23.5, -23.5, 49.75], [23.5, -23.5, 49.75], [23.5, 23.5, 49.75], [-23.5, 23.5, 49.75]];
  const high: P3[] = [[-18.1, -18.2, 59.3], [20, -20, 56], [20, 20, 56], [-18.1, 18.2, 59.3]];
  for (let i = 0; i < 4; i++) kit.face(m.cover[a], [low[i]!, low[(i + 1) % 4]!, high[(i + 1) % 4]!, high[i]!]);
  const plane = (x: number) => 59.3 - ((x + 18.1) * 3.3) / 38.1;
  kit.face(paint, high, [hex(24).map(([x, y]) => [x, y, plane(x)] as P3)]);
  kit.face(m.rubber, hex(24).map(([x, y]) => [x, y, 47.5] as P3));
  // Funnel: 41.73 between the sides at 72.0, 23.5 below (read)
  const [rim, neck] = [hex(41.73), hex(23.5)];
  for (let i = 0; i < 6; i++) {
    const j = (i + 1) % 6;
    kit.face(m.funnel, [[...neck[i]!, 57.6], [...neck[j]!, 57.6], [...rim[j]!, 72], [...rim[i]!, 72]]);
    kit.beam(m.alu, [...neck[i]!, 57.6], [...rim[i]!, 72], 0.7, 0.15);
    kit.beam(m.white, [...rim[i]!, 72], [...rim[j]!, 72], 0.25, 0.3);
  }
  // Net: 58.41 wide, up to 120.36, 10.26 behind the hub; the lower ring and the braces are read
  for (const s of [-1, 1]) {
    kit.bar(m.alu, [0, s * 28.4, 50], [33, s * 28.4, 119.5], 1.66);
    kit.bar(m.alu, [19.6, s * 27.6, 50], [26, s * 28, 101], 1.5);
    kit.box(m.steel, 24.2, 28.2, s * 27, s * 29.1, 99, 103.5);
    kit.prism(m.alu, "xz", [[-0.6, 49.4], [4.6, 49.4], [4.6, 57], [2.6, 58], [-0.6, 52]], s * 28.9, s * 29.2);
    kit.prism(m.alu, "xz", [[17.9, 49.4], [20.8, 49.4], [21, 56], [18.6, 56]], s * 28.4, s * 28.6);
    for (const [x, y] of [[-0.6, 4.6], [17.9, 20.8]] as const) kit.box(m.alu, x, y, s * 23.5, s * 29.2, 49.3, 49.7);
    kit.face(m.net, [[33.2, s * 27.8, 119], [6.9, s * 27.4, 64.8], [26.5, s * 27.4, 64.8]]);
    kit.face(m.net, [[33.2, s * 27.8, 119], [26.5, s * 27.4, 64.8], [33.3, s * 21, 64.8]]);
    kit.box(m.steel, 31.6, 34, s * 25.8, s * 29.2, 118.2, 120.36);
  }
  kit.bar(m.alu, [33, -28.4, 119.5], [33, 28.4, 119.5], 1.66);
  kit.pipe(m.alu, [[5.6, -27.4, 64.7], [33.3, -27.4, 64.7], [33.3, 27.4, 64.7], [5.6, 27.4, 64.7]], 1.3, 7);
  kit.face(m.net, [[33.3, -21, 64.8], [33.3, 21, 64.8], [33.2, 27.8, 119.4], [33.2, -27.8, 119.4]]);

  for (const far of [false, true]) {
    const y = (v: number) => (far ? WIDE - v : v);
    // ---- bump: GE-26100, plates of 0.5 at 15 degrees with their screws ----
    here(HUB[0], y(98.845));
    for (const s of [-1, 1]) kit.prism(m.plastic[a], "xz", [[0, 6.51], [s * 22.2, 0.61], [s * 22.07, 0.03], [0, 5.92]], -36.5, 36.5);
    kit.box(m.rubber, -13.5, 13.5, -36.2, 36.2, 0.1, 2.6);
    const tilt = Math.tan(Math.PI / 12);
    for (const s of [-1, 1]) for (const x of [5.8, 11.8, 17.4]) for (const v of [7, 15, 27.5, 35.4]) for (const t of [-1, 1]) {
      const z = 6.53 - x * tilt;
      kit.bar(m.steel, [s * x, t * v, z - 0.1], [s * (x + 0.02), t * v, z + 0.06], v === 7 || v > 35 ? 0.9 : 0.4, 8);
    }

    // ---- trench: GE-26200. Free width 50.34, free height 22.25; the slopes and the sections are read ----
    here(HUB[0], 0);
    kit.prism(m.plastic[a], "xz", [[-23.5, 0.1], [-23.5, 8.3], [-4, 19.1], [4, 19.1], [23.5, 8.3], [23.5, 0.1]], y(50.34), y(62.34));
    kit.box(m.black, -4, 4, y(51), y(61.7), 19.1, far ? 29.9 : 26.3);
    kit.box(paint, -2, 2, y(far ? -3.3 : -8.8), y(56), 22.25, 26.25);
    if (!far) kit.box(paint, -3, 3, y(-8.8), y(-2.2), 0.2, 22.25);
    kit.box(m.alu, -1.2, 1.2, y(19.9), y(30.9), 26.25, 40.25);
    for (const t of [-1, 1]) kit.prism(m.alu, "yz", [[y(18.6), 26.25], [y(32.1), 26.25], [y(30.9), 30], [y(19.9), 30]], t * 1.2, t * 1.5);
  }

  // ---- tower: GE-26500 ----
  here(0, TOWER);
  kit.box(m.steel, 0, 45.18, -19.5, 19.5, 0, 0.25);
  kit.box(m.black, -0.4, 0, -24.62, 24.62, 0.3, 36);
  hang(banner(49.25, 42.2, 0), facing([0, 1, 0], [0.02, 0, 36]));
  kit.box(m.black, -0.4, 0, -24.62, 24.62, 36, 78.25);
  kit.box(m.alu, -2.4, 0.2, -24.62, 24.62, 76.3, 78.4);
  for (const s of [-1, 1]) {
    kit.box(m.alu, -2.4, -0.4, s * 22.6, s * 24.6, 0, 76.3);
    kit.box(paint, 40, 43.51, s * 16.125, s * 17.625, 0.25, 72.125);
    kit.box(m.steel, 38.4, 45.1, s * 14.6, s * 19.1, 0.25, 0.7);
    kit.prism(m.steel, "xz", [[38.6, 0.6], [44.9, 0.6], [43.6, 2.6], [39.9, 2.6]], s * 17.7, s * 17.95);
    kit.box(m.alu, 0, 40, s * 16.125, s * 17.625, 35.125, 36.875);
    kit.prism(m.alu, "xz", [[0, 28.6], [8, 34.8], [8, 36.9], [0, 36.9]], s * 17.65, s * 17.85);
    kit.prism(m.alu, "xz", [[33.6, 36.9], [40, 36.9], [40, 43.375]], s * 16.75, s * 16.95);
    kit.beam(m.alu, [38, s * 15.6, 36], [0.5, s * 1.6, 36], 1.5, 1.75);
    for (const z of [20, 33, 52, 70]) kit.bar(m.steel, [40, s * 16.875, z], [43.6, s * 16.875, z], 0.6, 8);
  }
  for (const z of [27, 45, 63]) kit.bar(paint, [41.755, -23.5, z], [41.755, 23.5, z], 1.66, 20);

  // ---- depot: GE-26600 ----
  here(0, 234.775);
  const step: P2[] = [[24, 0], [24.3, 1.125], [26.7, 1.125], [27, 0]];
  kit.prism(paint, "xz", step, -21, 21);
  for (const s of [-1, 1]) kit.prism(paint, "yz", [[s * 18, 0], [s * 18.3, 1.125], [s * 20.7, 1.125], [s * 21, 0]], 0, 24);

  // ---- outpost: GE-26000 ----
  here(0, OUTPOST);
  const [near, end] = [-OUTPOST, 49.84 - OUTPOST];
  kit.prism(m.clear, "yz", [[near + 1.6, 0.2], [end, 0.2], [end, 35.1], [16, 35.1], [16, 28.13], [-16, 28.13], [-16, 35.1], [near + 1.6, 35.1]], -0.25, 0, [[[-16, 1.88], [16, 1.88], [16, 8.88], [-16, 8.88]]]);
  kit.box(m.clear, -0.25, 0, near + 1.6, end, 35.2, 76.3);
  for (const [z, h] of [[0, 1.75], [8.95, 1.9], [35.15, 1.8], [76.3, 2.1]] as const) kit.box(m.alu, -2.3, z > 70 ? 0.2 : -0.35, near + 0.4, end, z, z + h);
  for (const y of [near + 0.4, end - 2]) kit.box(m.alu, -2.35, -0.35, y, y + 2, 0, 78.4);
  for (const s of [-1, 1]) kit.box(m.alu, -2.2, -0.4, s * 16.2, s * 17.9, 0, 35.2);
  kit.bar(m.alu, [-1.2, 0, 1.8], [-1.2, 0, 9], 1.66);
  // Chute of 15 degrees and the box that takes pieces back; the length of the chute is read
  kit.prism(m.white, "xz", [[-0.4, 28.13], [-30.8, 36.4], [-30.8, 36.1], [-0.4, 27.85]], -15.9, 15.9);
  kit.prism(m.clear, "xz", [[-0.4, 34.6], [-29.2, 42.4], [-29.2, 42.2], [-0.4, 34.4]], -15.9, 15.9);
  for (const s of [-1, 1]) {
    kit.prism(m.clear, "xz", [[-0.4, 28.13], [-30.8, 36.4], [-29.2, 42.4], [-0.4, 34.6]], s * 15.7, s * 15.9);
    kit.beam(m.alu, [-29.5, s * 16.4, 0], [-29.5, s * 16.4, 37], 1);
    kit.box(m.grey, -37.6, -2.4, s * 17.7, s * 17.9, 0, 8.13);
  }
  kit.beam(m.alu, [-29.5, -16.4, 35.2], [-29.5, 16.4, 35.2], 1);
  kit.prism(m.tape[a], "xz", [[-12.4, 31.5], [-14.4, 32.04], [-14.4, 31.9], [-12.4, 31.36]], -15.8, 15.8);
  kit.box(m.grey, -37.6, -37.4, -17.9, 17.9, 0, 8.13);
  kit.box(m.rubber, -37.4, -2.4, -17.7, 17.7, 0.1, 0.4);
  kit.box(m.tape[a], -13.7, -11.7, -17.7, 17.7, 0.4, 0.45);

  // The door turns about a point at its left end; the person pulls the arm down
  const door = new Group();
  const own = new Kit();
  own.prism(m.black, "yz", [[-1.2, -5.9], [30.8, -5.9], [30.8, 0.8], [30.2, 1.9], [27.4, -0.9], [4.8, -0.9], [-14.4, 20.7], [-15.6, 21.2], [-16.9, 20.6], [-17, 16.8], [-1.2, -0.6]], 0.15, 0.65);
  own.finish(door);
  door.position.set(0, (OUTPOST - 14.8) * INCH, 36 * INCH);
  const holder = new Group();
  holder.applyMatrix4(half);
  holder.add(door);
  group.add(holder);
  return { door, open: 0 };
}

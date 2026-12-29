/**
 * The field and the hall as a picture. The sizes of the guardrails, the walls and the lines are from the drawings FE-2026-01 to -05
 * and from section 5 of the game manual; signs, clocks and lamps have no published size, so their size is chosen.
 */
import { BufferGeometry, CylinderGeometry, Float32BufferAttribute, Group, type Material, Matrix4, Mesh, MeshBasicMaterial, type MeshStandardMaterial, PlaneGeometry, Vector3 } from "three";
import { ConvexGeometry } from "three/addons/geometries/ConvexGeometry.js";
import { tag } from "../tags";
import type { Alliance, SimField, SimSolid, SimState } from "../types";
import { dice, dressed, INCH, Kit, type Materials, materials, noise, picture, surface, tile } from "./kit";
import { type Moving, rebuilt } from "./rebuilt";

/** Bumpers, paint and lamps of the alliances */
export const TEAM: Record<Alliance, number> = { blue: 0x1c5bd8, red: 0xd81f2a };
const SIDES: Alliance[] = ["blue", "red"];

// ---- pictures ---------------------------------------------------------------------------------------------------------------

/** Grey carpet with a seam, darker and lighter places and marks of wheels; 888 x 360 in */
const carpet = () =>
  picture(2048, 832, (c) => {
    const next = dice(11);
    c.fillStyle = "#6b6d70";
    c.fillRect(0, 0, 2048, 832);
    for (let i = 0; i < 1500; i++) {
      c.fillStyle = next() < 0.5 ? "rgb(40 42 46 / 0.045)" : "rgb(205 205 205 / 0.04)";
      c.beginPath();
      c.ellipse(next() * 2048, next() * 832, 14 + next() * 90, 4 + next() * 22, next() * 0.5 - 0.25, 0, 7);
      c.fill();
    }
    for (let i = 0; i < 170; i++) {
      c.strokeStyle = `rgb(25 26 29 / ${0.05 + next() * 0.12})`;
      c.lineWidth = 1.5 + next() * 4;
      const a = next() * 6.3;
      c.beginPath();
      c.arc(180 + next() * 1690, 60 + next() * 710, 12 + next() * 130, a, a + 0.25 + next() * 0.9);
      c.stroke();
    }
    // Two strips of 180 in, joined in the middle
    c.fillStyle = "rgb(30 31 34 / 0.75)";
    c.fillRect(0, 415, 2048, 2);
    c.fillStyle = "rgb(160 162 166 / 0.10)";
    c.fillRect(0, 411, 2048, 10);
  });

/** Digits of seven lamps, as on the clocks and signs at a field */
export function digits(c: CanvasRenderingContext2D, text: string, color: string, w: number, h: number) {
  c.fillStyle = "#08090b";
  c.fillRect(0, 0, w, h);
  const LIT: Record<string, string> = { "0": "abcdef", "1": "bc", "2": "abged", "3": "abgcd", "4": "fgbc", "5": "afgcd", "6": "afgedc", "7": "abc", "8": "abcdefg", "9": "abcdfg", B: "fgcde", R: "eg", "-": "g" };
  const [high, wide, thick] = [h * 0.66, h * 0.36, h * 0.09];
  const step = (ch: string) => (ch === ":" ? wide * 0.6 : wide * 1.4);
  let x = (w - [...text].reduce((sum, ch) => sum + step(ch), 0) + wide * 0.4) / 2;
  const top = (h - high) / 2;
  for (const ch of text) {
    const bar = (on: boolean, bx: number, by: number, bw: number, bh: number) => ((c.fillStyle = on ? color : "#15171a"), c.fillRect(x + bx, top + by, bw, bh));
    if (ch === ":") for (const y of [0.3, 0.62]) bar(true, wide * 0.05, high * y, thick, thick);
    else {
      const on = (k: string) => LIT[ch]?.includes(k) ?? false;
      const [m, half] = [thick * 0.7, high / 2];
      bar(on("a"), m, 0, wide - 2 * m, thick);
      bar(on("g"), m, half - thick / 2, wide - 2 * m, thick);
      bar(on("d"), m, high - thick, wide - 2 * m, thick);
      bar(on("f"), 0, m, thick, half - m * 1.4);
      bar(on("b"), wide - thick, m, thick, half - m * 1.4);
      bar(on("e"), 0, half + m * 0.5, thick, half - m * 1.4);
      bar(on("c"), wide - thick, half + m * 0.5, thick, half - m * 1.4);
    }
    x += step(ch);
  }
}

// ---- parts of every field -------------------------------------------------------------------------------------------------------

/** Long side of the blue half, 20.0 high: clear sheets, tubes, posts, supports with weights, and a gate. `y` is the inner face, `o` the way out. */
function guardrail(kit: Kit, m: Materials, y: number, o: 1 | -1, long: number, high: number, gate: readonly [number, number] | null) {
  const at = (v: number) => y + o * v;
  const [from, to] = gate ?? [long, long];
  for (const [a, b] of [[0, from], [to, long]] as const) {
    if (b - a < 1) continue;
    kit.box(m.clear, a, b, at(0), at(0.12), 0.6, high - 1.6);
    kit.box(m.alu, a, b, at(0.2), at(2), 0, 1.9);
  }
  kit.box(m.alu, 0, long, at(-0.1), at(2.3), high - 2, high);
  kit.box(m.rubber, 0, long, at(0.35), at(1.85), high, high + 0.04);
  // Supports each 72.3 in (read), and a post between two of them
  for (let x = 0.5, i = 0; x < long; x += 36.15, i++) if (x < from - 1 || x > to + 1) {
    kit.box(m.alu, x, x + 1.6, at(0.2), at(1.9), 1.9, high - 2);
    if (i % 2 || i === 0) continue;
    kit.beam(m.alu, [x + 0.8, at(2.4), high - 3], [x + 0.8, at(15), 1.2], 1.4);
    kit.box(m.alu, x, x + 1.6, at(2), at(17), 0.1, 1.3);
    for (const s of [-1, 1]) kit.prism(m.yellow, "xz", [[x + 0.8, 3.6], [x + 0.8 + s * 12, 0.7], [x + 0.8 + s * 12, 0.3], [x + 0.8, 3.1]], at(5), at(14.4));
  }
  if (!gate) return;
  kit.box(m.plate, from + 0.3, to - 0.3, at(0), at(0.2), 0.4, high - 2);
  for (const x of [from, to - 1.6]) kit.box(m.alu, x, x + 1.6, at(0.3), at(2.2), 0, high - 2);
  kit.prism(m.plate, "yz", [[at(2.4), 1.7], [at(20), 0.2], [at(20), 0], [at(2.4), 1.5]], from, to);
}

/** A driver station from `y0` to `y1`: plate of 36.8, sponsor panel, clear sheet to the top, shelf, buttons, clock, lamps and sign */
function station(kit: Kit, m: Materials, a: Alliance, y0: number, y1: number, end: number, solid: number) {
  const mid = (y0 + y1) / 2;
  kit.box(m.plate, -0.3, 0, y0 + 0.2, y1 - 0.2, 0.3, solid);
  kit.box(m.white, -0.1, 0.1, y0 + 0.6, y1 - 0.6, solid + 0.2, solid + 6.1);
  kit.box(m.tape[a], 0.1, 0.14, y0 + 0.6, y1 - 0.6, solid + 0.3, solid + 1.1);
  kit.box(m.clear, -0.25, 0, y0 + 0.2, y1 - 0.2, solid, end - 1.6);
  kit.box(m.alu, -2.4, 0.2, y0, y1, end - 2, end);
  kit.box(m.alu, -2.3, -0.3, y0, y1, solid - 1.9, solid);
  kit.box(m.alu, -2.3, -0.3, y0, y1, 0, 1.9);
  for (const y of [y0, y1 - 2]) {
    kit.box(m.alu, -2.35, 0.1, y, y + 2, 0, end - 2);
    // Round frames that carry the shelf (read)
    kit.pipe(m.alu, [[-1.4, y + 1, 1], [-16.5, y + 1, 1], [-16.5, y + 1, 41.5], [-1.4, y + 1, 41.5]], 1.3, 4);
  }
  // Shelf of 69 x 12.25 with a strip of hook and loop
  kit.box(m.grey, -14.6, -2.35, mid - 34.5, mid + 34.5, solid - 0.8, solid);
  kit.box(m.rubber, -9.5, -7.5, mid - 27, mid + 27, solid, solid + 0.1);
  kit.box(m.grey, -13, -2.35, mid - 30, mid + 30, 17, 17.6);
  for (const [y, color] of [[mid - 31, m.lamp.red], [mid + 31, m.yellow]] as const) {
    kit.box(m.yellow, -9, -5, y - 2, y + 2, solid, solid + 2.4);
    kit.bar(color, [-7, y, solid + 2.4], [-7, y, solid + 3.4], 2.2);
  }
  // Two lamps of the alliance above an amber one
  kit.box(m.black, -3.6, -1.6, mid - 1.1, mid + 1.1, end - 10.6, end - 2);
  for (const z of [end - 4.4, end - 6.8]) kit.box(m.lamp[a], -1.6, -0.5, mid - 0.95, mid + 0.95, z, z + 2);
  kit.box(m.yellow, -1.6, -0.5, mid - 0.95, mid + 0.95, end - 9.2, end - 7.2);
}

/** A field element without an own picture */
function plain(kit: Kit, m: Materials, s: SimSolid, colored: (color: string) => Material) {
  const paint = s.color ? colored(s.color) : s.look === "metal" ? m.steel : s.look === "clear" ? m.clear : s.look === "net" ? m.net : s.alliance ? m.plastic[s.alliance] : m.grey;
  const k = 1 / INCH;
  kit.base = new Matrix4().makeRotationZ(s.yaw).setPosition(...s.at).multiply(new Matrix4().makeScale(INCH, INCH, INCH));
  if ("box" in s.shape) {
    const [x, y, z] = s.shape.box.map((v) => v * k) as [number, number, number];
    kit.box(paint, -x / 2, x / 2, -y / 2, y / 2, 0, z);
  } else if ("profile" in s.shape) kit.prism(paint, "xz", s.shape.profile[0].map(([x, z]) => [x * k, z * k] as const), (-s.shape.profile[1] * k) / 2, (s.shape.profile[1] * k) / 2);
  else if ("rung" in s.shape) kit.bar(paint, [0, (-s.shape.rung[1] * k) / 2, 0], [0, (s.shape.rung[1] * k) / 2, 0], s.shape.rung[0] * k);
  else if ("bar" in s.shape) kit.bar(paint, s.shape.bar[0][0].map((v) => v * k) as never, s.shape.bar[0][1].map((v) => v * k) as never, s.shape.bar[1] * k);
  else if ("hull" in s.shape) kit.put(paint, new ConvexGeometry(s.shape.hull.map(([x, y, z]) => new Vector3(x * k, y * k, z * k))));
  else if ("funnel" in s.shape) {
    const [r, q] = [s.shape.funnel[0] * k / Math.sqrt(3), s.shape.funnel[1] * k / Math.sqrt(3)];
    const z = (s.shape.funnel[2] - s.at[2]) * k;
    kit.put(paint, new CylinderGeometry(r, q, z, 6, 1, true).rotateY(Math.PI / 2).rotateX(Math.PI / 2).translate(0, 0, z / 2));
  } else {
    const [r, z] = [(s.shape.hex[0] * k) / Math.sqrt(3), (s.shape.hex[1] - s.at[2]) * k];
    kit.put(paint, new CylinderGeometry(r, r, z, 6, 1, true).rotateY(Math.PI / 2).rotateX(Math.PI / 2).translate(0, 0, z / 2));
  }
}

/** All tags as one mesh: white panels of 10.5 in with the pattern and the number. The size of a tag, 8.125, is with its white border. */
function tags(f: SimField, kit: Kit, m: Materials) {
  const [cell, wide] = [168, 6];
  const map = picture(cell * wide, cell * Math.ceil(f.tags.length / wide), (c) => {
    f.tags.forEach((t, i) => {
      const [x0, y0] = [(i % wide) * cell, Math.floor(i / wide) * cell];
      c.fillStyle = "#f7f8f8";
      c.fillRect(x0, y0, cell, cell);
      c.fillStyle = "#0a0a0b";
      // 1.188 in from the edge of the panel to the border; 13 pixels for a cell of 0.8125 in
      tag(t.id).forEach((row, y) => row.forEach((white, x) => white || c.fillRect(x0 + 19 + x * 13, y0 + 19 + y * 13, 13, 13)));
      for (const [x, y] of [[3, 3], [151, 3], [3, 151], [151, 151]] as const) c.fillRect(x0 + x, y0 + y, 14, 14);
      c.font = "600 14px system-ui";
      c.textAlign = "center";
      c.fillText(`ID ${t.id}`, x0 + cell / 2, y0 + 157);
    });
  });
  const [position, normal, uv, index] = [[] as number[], [] as number[], [] as number[], [] as number[]];
  const r = 5.25 * INCH;
  f.tags.forEach((t, i) => {
    const [nx, ny] = [Math.cos(t.yaw), Math.sin(t.yaw)];
    const [u, v] = [(i % wide) / wide, 1 - (Math.floor(i / wide) + 1) / Math.ceil(f.tags.length / wide)];
    for (const [a, b] of [[-1, -1], [1, -1], [1, 1], [-1, 1]] as const) {
      position.push(t.at[0] + nx * 0.0008 - ny * a * r, t.at[1] + ny * 0.0008 + nx * a * r, t.at[2] + b * r);
      normal.push(nx, ny, 0);
      uv.push(u + (a > 0 ? 1 / wide : 0), v + (b > 0 ? 1 / Math.ceil(f.tags.length / wide) : 0));
    }
    index.push(...[0, 1, 2, 0, 2, 3].map((k) => i * 4 + k));
    kit.base = new Matrix4().makeRotationZ(t.yaw).setPosition(...t.at).multiply(new Matrix4().makeScale(INCH, INCH, INCH));
    kit.box(m.white, -0.3, 0, -5.25, 5.25, -5.25, 5.25);
  });
  const g = new BufferGeometry();
  g.setAttribute("position", new Float32BufferAttribute(position, 3));
  g.setAttribute("normal", new Float32BufferAttribute(normal, 3));
  g.setAttribute("uv", new Float32BufferAttribute(uv, 2));
  g.setIndex(index);
  return dressed(new Mesh(g, surface(0xffffff, 0.45, 0, { map })));
}

// ---- the whole picture ----------------------------------------------------------------------------------------------------------------

type Light = { power: number; color: number };

export class Arena {
  readonly group = new Group();
  readonly name: string;
  private readonly kinds = materials(TEAM);
  private readonly clock = picture(256, 96, (c) => digits(c, "0:00", "#f4f6f8", 256, 96));
  private written = "0:00";
  private doors: Moving[] = [];
  private chutes: number[] = [];
  private since = 0;

  constructor(private readonly field: SimField, dark: boolean) {
    this.name = `${field.id} ${dark}`;
    const [m, kit] = [this.kinds, new Kit()];
    const [l, w] = field.size;
    const [L, W, side, end, solid] = [l, w, ...field.rails].map((v) => v / INCH) as [number, number, number, number, number];
    this.hall(l, w, dark);

    const own = field.id === "rebuilt-2026";
    const teams = field.goals.length > 0 && end > side;
    const inches = new Matrix4().makeScale(INCH, INCH, INCH);
    for (const a of SIDES) {
      const half = a === "blue" ? new Matrix4() : new Matrix4().makeRotationZ(Math.PI).setPosition(l, w, 0);
      kit.base = half.clone().multiply(inches);
      // The gates are read: 26.94 before the starting line, 42 wide
      const gate = teams ? ([88.6, 128.8] as const) : null;
      guardrail(kit, m, 0, -1, L / 2, side, gate);
      guardrail(kit, m, W, 1, L / 2, side, gate);
      if (!teams) {
        kit.box(m.clear, -0.12, 0, 0, W, 0.6, end - 1.6);
        kit.box(m.alu, -2.3, 0.1, -2.3, W + 2.3, end - 2, end);
        for (let y = 0; y < W; y += W / 6) kit.box(m.alu, -2, -0.2, y, y + 1.6, 0, end - 2);
        continue;
      }
      // Seen from the station the numbers go from the right to the left (1 is far from the scoring table for blue)
      const places = [[3, 49.84, 122.85], [2, 172.1, 244.9], [1, 244.9, W]] as const;
      for (const [n, y0, y1] of places) {
        station(kit, m, a, y0, y1, end, solid);
        const mid = (y0 + y1) / 2;
        this.sign(kit.base, [-1.5, mid + 19, end - 6], 24, 7.5, picture(256, 80, (c) => digits(c, `${a === "blue" ? "B" : "R"}${n}`, a === "blue" ? "#4b8dff" : "#ff3b34", 256, 80)));
        kit.box(m.black, -3.6, -1.6, mid + 7, mid + 31, end - 9.8, end - 2.2);
        if (n !== 2) continue;
        this.sign(kit.base, [-1.5, mid - 19, end - 6], 21, 7.5, this.clock);
        kit.box(m.black, -3.6, -1.6, mid - 29.6, mid - 8.4, end - 9.8, end - 2.2);
      }
      if (own) this.doors.push(rebuilt(kit, m, a, half, this.group));
    }
    if (teams) this.table(kit, m, L);
    const paints = new Map<string, Material>();
    const colored = (color: string) => paints.get(color) ?? (paints.set(color, surface(color, 0.6)), paints.get(color)!);
    if (!own) for (const s of field.solids) plain(kit, m, s, colored);

    kit.base = inches;
    const white = surface(0xe9eaea, 0.7);
    for (const t of field.tapes) {
      const [x, y, dx, dy] = [t.at[0], t.at[1], t.size[0] / 2, t.size[1] / 2].map((v) => v / INCH) as [number, number, number, number];
      kit.box(t.alliance && t.name.includes("starting line") && !t.name.includes("Human") ? m.tape[t.alliance] : white, x - dx, x + dx, y - dy, y + dy, 0, 0.06);
    }
    if (field.tags.length) this.group.add(tags(field, kit, m));
    kit.finish(this.group);
    this.lights({ blue: { power: 1, color: TEAM.blue }, red: { power: 1, color: TEAM.red } });
  }

  private sign(base: Matrix4, at: readonly [number, number, number], wide: number, high: number, map: ReturnType<typeof picture>) {
    const g = new PlaneGeometry(wide, high).applyMatrix4(new Matrix4().makeBasis(new Vector3(0, 1, 0), new Vector3(0, 0, 1), new Vector3(1, 0, 0)).setPosition(...at)).applyMatrix4(base);
    this.group.add(new Mesh(g, new MeshBasicMaterial({ map })));
  }

  /** The table of the scorers: 240 x 30, 57 from the guardrail (read) */
  private table(kit: Kit, m: Materials, L: number) {
    kit.base = new Matrix4().makeScale(INCH, INCH, INCH);
    kit.box(m.rubber, L / 2 - 120, L / 2 + 120, -87, -57, 0, 29.6);
    kit.box(m.black, L / 2 - 121, L / 2 + 121, -88, -56, 29.6, 30.4);
    for (const x of [-84, -34, 22, 80]) {
      kit.box(m.black, L / 2 + x - 11, L / 2 + x + 11, -72, -71, 34, 47);
      kit.box(m.steel, L / 2 + x - 4, L / 2 + x + 4, -74, -68, 30.4, 31);
      kit.box(m.steel, L / 2 + x - 1, L / 2 + x + 1, -72.8, -72, 31, 40);
    }
  }

  /** Floor, carpet, dark curtains around, and a ceiling with lamps that is clear from above */
  private hall(l: number, w: number, dark: boolean) {
    const add = (g: BufferGeometry, m: Material) => (this.group.add(dressed(new Mesh(g, m))), m);
    const ground = noise(0.9, 128, 226, 5);
    add(new PlaneGeometry(70, 50).translate(l / 2, w / 2, -0.012), surface(dark ? 0x25282d : 0x8d949d, 0.55, 0, { map: ground, envMapIntensity: 0.5 }));
    const fibre = noise(0.42, 256, 60);
    const wool = surface(0xffffff, 0.98, 0, { map: carpet(), bumpMap: fibre, bumpScale: 1.6, envMapIntensity: 0.6 });
    // The fibres also have small differences of the colour
    wool.onBeforeCompile = (s) => (s.fragmentShader = s.fragmentShader.replace("#include <map_fragment>", "#include <map_fragment>\n diffuseColor.rgb *= 0.66 + 0.56 * texture2D(bumpMap, vBumpMapUv).g;"));
    const g = new PlaneGeometry(888 * INCH, 360 * INCH);
    fibre.repeat.set((888 * INCH) / 0.42, (360 * INCH) / 0.42);
    add(g.translate(l / 2, w / 2, 0), wool);
    const folds = tile(1.6, 256, (c) => {
      const g = c.createLinearGradient(0, 0, 256, 0);
      for (let i = 0; i <= 32; i++) {
        const v = Math.round(190 + 42 * Math.sin((i / 32) * 6.2832 * 3 + Math.sin((i / 32) * 6.2832) * 1.4));
        g.addColorStop(i / 32, `rgb(${v} ${v} ${v})`);
      }
      c.fillStyle = g;
      c.fillRect(0, 0, 256, 256);
    });
    const cloth = surface(dark ? 0x1b1d21 : 0x545b65, 1, 0, { map: folds, envMapIntensity: 0.5 });
    const [x, y, h] = [l / 2 + 7, w / 2 + 6.5, 8];
    for (const [wide, dx, dy, turn] of [[2 * x, 0, y, Math.PI], [2 * x, 0, -y, 0], [2 * y, x, 0, Math.PI / 2], [2 * y, -x, 0, -Math.PI / 2]] as const) {
      const p = new PlaneGeometry(wide, h);
      const uv = p.getAttribute("uv");
      for (let i = 0; i < uv.count; i++) uv.setXY(i, uv.getX(i) * wide, uv.getY(i) * h);
      add(p.rotateX(Math.PI / 2).rotateZ(turn + Math.PI).translate(l / 2 + dx, w / 2 + dy, h / 2), cloth);
    }
    const roof = new MeshBasicMaterial({ color: dark ? 0x121417 : 0x3c424a });
    this.group.add(new Mesh(new PlaneGeometry(2 * x, 2 * y).rotateX(Math.PI).translate(l / 2, w / 2, h), roof));
    const lamp = new MeshBasicMaterial();
    lamp.color.setScalar(9);
    for (const i of [-6, -2, 2, 6]) for (const k of [-3.6, 0, 3.6]) this.group.add(new Mesh(new PlaneGeometry(1.7, 0.5).rotateX(Math.PI).translate(l / 2 + i, w / 2 + k, h - 0.05), lamp));
  }

  // ---- what changes in a match --------------------------------------------------------------------------------------------------------

  /** Lights of the hubs, table 5-3 of the manual, the clock and the doors of the outposts */
  update(s: SimState, now: number) {
    const f = this.field;
    if (!s.over) this.since = now;
    const at = f.phases.findIndex((p) => p.name === s.phase?.name);
    const of = (a: Alliance): Light => {
      const color = TEAM[a];
      if (!f.phases.length || (!s.phase && !s.over)) return { power: 1, color };
      // After the match white while the last pieces count, then green: people may go on the field. Before the match also green.
      if (s.over) return now - this.since < 3000 ? { power: 1, color: 0xffffff } : { power: 0.9, color: 0x35e07a };
      if (s.t === 0) return { power: 0.9, color: 0x35e07a };
      const off = (i: number) => (f.phases[i]?.off === "first" ? s.first === a : f.phases[i]?.off === "second" ? s.first !== null && s.first !== a : false);
      if (off(at)) return { power: 0, color };
      const left = s.phase!.left;
      // It pulses for the last 3 s before it goes off
      if (left <= 3 && (at === f.phases.length - 1 || off(at + 1))) return { power: 0.35 + 0.65 * Math.abs(Math.cos(left * Math.PI * 1.5)), color };
      if (f.phases[at]?.name === "Transition" && off(at + 1)) return { power: 0.65 + 0.35 * Math.sin(left * 9), color };
      return { power: 1, color };
    };
    this.lights({ blue: of("blue"), red: of("red") });

    const seconds = Math.max(0, Math.ceil(s.clock < 0 ? s.t : s.clock));
    const text = `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
    if (text !== this.written) {
      this.written = text;
      digits((this.clock.image as HTMLCanvasElement).getContext("2d")!, text, "#f4f6f8", 256, 96);
      this.clock.needsUpdate = true;
    }
    f.feeders.forEach((g, i) => {
      const d = this.doors[SIDES.indexOf(g.alliance)];
      if (d && s.chute[i]! < (this.chutes[i] ?? 0)) d.open = now + 450;
    });
    this.chutes = s.chute;
  }

  private shine: Record<Alliance, Light> | null = null;
  private lights(now: Record<Alliance, Light>) {
    this.shine = now;
    for (const a of SIDES) {
      const m: MeshStandardMaterial = this.kinds.cover[a];
      m.emissive.set(now[a].color);
      m.emissiveIntensity = now[a].power * 1.15;
    }
  }

  /** Brightness of the hub of an alliance from 0 to 1, for the tests */
  light = (a: Alliance) => this.shine![a];

  tick(seconds: number, now: number) {
    for (const d of this.doors) d.door.rotation.x += ((d.open > now ? 1.35 : 0) - d.door.rotation.x) * (1 - Math.exp(-seconds * 12));
  }
}

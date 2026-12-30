/**
 * The field of the simulation as a picture. The places and sizes come from the core; the details (frames, plates, bolts, nets)
 * are own shapes after the public drawings and are not the CAD of FIRST. They are only looks: the robot meets the shapes of the core.
 *
 * Inside of this file the unit is one inch. Everything with one material becomes one mesh, so the details cost few draw calls.
 */
import {
  BoxGeometry, BufferAttribute, BufferGeometry, CanvasTexture, CatmullRomCurve3, CircleGeometry, CylinderGeometry, DoubleSide, ExtrudeGeometry, Group, type Material,
  Matrix4, Mesh, MeshBasicMaterial, MeshStandardMaterial, PlaneGeometry, Quaternion, RepeatWrapping, Shape, SRGBColorSpace, TubeGeometry, Vector2, Vector3,
} from "three";
import { mergeGeometries } from "three/addons/utils/BufferGeometryUtils.js";
import { tag } from "./tags";
import type { Alliance, SimField, SimSolid } from "./types";

export const IN = 0.0254;
export const TEAM: Record<Alliance, number> = { blue: 0x1c63d5, red: 0xd9262f };
/** Large parts of the field are darker than the bumpers, so the robots stand out */
const PAINT: Record<Alliance, number> = { blue: 0x1b4fae, red: 0xb3232b };
type P = readonly [number, number, number];

export const surface = (color: number | string, roughness = 0.75, metalness = 0, more: object = {}) => new MeshStandardMaterial({ color, roughness, metalness, ...more });
export const glass = (color: number, opacity: number) => surface(color, 0.12, 0, { transparent: true, opacity, side: DoubleSide, depthWrite: false });

export function picture(w: number, h: number, draw: (c: CanvasRenderingContext2D) => void) {
  const canvas = document.createElement("canvas");
  [canvas.width, canvas.height] = [w, h];
  draw(canvas.getContext("2d")!);
  const map = new CanvasTexture(canvas);
  map.colorSpace = SRGBColorSpace;
  map.anisotropy = 8;
  return map;
}

const repeated = (map: CanvasTexture, x = 1, y = x) => {
  map.wrapS = map.wrapT = RepeatWrapping;
  map.repeat.set(x, y);
  return map;
};

/** A little uneven, like carpet; the same picture every time */
function carpet() {
  return picture(256, 256, (c) => {
    const data = c.createImageData(256, 256);
    let n = 7;
    for (let i = 0; i < data.data.length; i += 4) {
      n = (n * 1103515245 + 12345) & 0x7fffffff;
      const v = 206 + ((n >> 16) % 50);
      data.data.set([v, v, v, 255], i);
    }
    c.putImageData(data, 0, 0);
  });
}

/** Raised marks of a tread plate, 4 by 4 inches */
function tread() {
  return picture(256, 256, (c) => {
    c.fillStyle = "#5a5a5a";
    c.fillRect(0, 0, 256, 256);
    c.fillStyle = "#fff";
    for (let y = 0; y < 4; y++) for (let x = 0; x < 4; x++) {
      c.save();
      c.translate(x * 64 + 32, y * 64 + 32);
      c.rotate(((x + y) % 2 ? 1 : -1) * Math.PI * 0.25);
      c.beginPath();
      c.ellipse(0, 0, 25, 6, 0, 0, 7);
      c.fill();
      c.restore();
    }
  });
}

/** All materials of one field */
function materials() {
  const bump = repeated(tread(), 0.25);
  bump.colorSpace = "";
  const net = repeated(picture(64, 64, (c) => {
    c.strokeStyle = "#0c0d0f";
    c.lineWidth = 8;
    c.strokeRect(0, 0, 64, 64);
  }), 0.5);
  const sided = <T,>(make: (a: Alliance) => T) => ({ blue: make("blue"), red: make("red") });
  return {
    alloy: surface(0xc3c8cf, 0.34, 0.75, { envMapIntensity: 2.4 }),
    plate: surface(0xc9cdd3, 0.36, 0.72, { envMapIntensity: 2.4, bumpMap: bump, bumpScale: 0.7 }),
    steel: surface(0x747a82, 0.42, 0.7, { envMapIntensity: 2 }),
    pole: surface(0x3c4046, 0.5, 0.4),
    black: surface(0x1d1f23, 0.62),
    floor: surface(0x24272b, 0.55, 0.3, { bumpMap: bump, bumpScale: 1.2 }),
    white: surface(0xe9ebee, 0.6),
    grey: surface(0x8b9199, 0.7),
    bolt: surface(0xd6dadf, 0.3, 0.8, { envMapIntensity: 2.4 }),
    clear: glass(0xe6eef6, 0.24),
    funnel: glass(0xdfe9f4, 0.3),
    net: new MeshBasicMaterial({ map: net, transparent: true, depthWrite: false, side: DoubleSide }),
    paint: sided((a) => surface(PAINT[a], 0.5, 0.05)),
    light: sided((a) => new MeshStandardMaterial({ color: 0x15171a, emissive: TEAM[a], emissiveIntensity: 2.5 })),
  };
}
type Materials = ReturnType<typeof materials>;

/** Collects shapes and makes one mesh for each material */
class Kit {
  private readonly parts = new Map<Material, BufferGeometry[]>();
  constructor(readonly m: Materials) {}

  put(material: Material, g: BufferGeometry, at?: Matrix4) {
    const own = g.index ? g.toNonIndexed() : g;
    if (at) own.applyMatrix4(at);
    this.parts.get(material)?.push(own) ?? this.parts.set(material, [own]);
  }
  /** From the lowest to the highest corner */
  box(material: Material, low: P, high: P, turn = 0) {
    const size = [0, 1, 2].map((i) => high[i]! - low[i]!) as [number, number, number];
    const g = new BoxGeometry(...size);
    // The pictures of the plates have the size of the plate
    const [uv, normal, at] = [g.getAttribute("uv") as BufferAttribute, g.getAttribute("normal"), g.getAttribute("position")];
    for (let i = 0; i < uv.count; i++) {
      const [x, y, z] = [at.getX(i), at.getY(i), at.getZ(i)];
      if (Math.abs(normal.getX(i)) > 0.5) uv.setXY(i, y, z);
      else if (Math.abs(normal.getY(i)) > 0.5) uv.setXY(i, x, z);
      else uv.setXY(i, x, y);
    }
    const m = new Matrix4().makeRotationZ(turn).setPosition(...([0, 1, 2].map((i) => (low[i]! + high[i]!) / 2) as [number, number, number]));
    this.put(material, g, m);
  }
  /** Round bar between two points */
  bar(material: Material, from: P, to: P, radius: number, sides = 10) {
    const [a, b] = [new Vector3(...from), new Vector3(...to)];
    const way = b.clone().sub(a);
    const m = new Matrix4().compose(a.add(b).multiplyScalar(0.5), new Quaternion().setFromUnitVectors(new Vector3(0, 1, 0), way.clone().normalize()), new Vector3(1, 1, 1));
    this.put(material, new CylinderGeometry(radius, radius, way.length(), sides), m);
  }
  /** Square bar between two points; its faces stay upright */
  beam(material: Material, from: P, to: P, wide: number, high = wide) {
    const [a, b] = [new Vector3(...from), new Vector3(...to)];
    const x = b.clone().sub(a);
    const long = x.length();
    x.normalize();
    const y = new Vector3(0, 0, 1).cross(x);
    if (y.lengthSq() < 1e-6) y.set(0, 1, 0);
    y.normalize();
    this.put(material, new BoxGeometry(long, wide, high), new Matrix4().makeBasis(x, y, x.clone().cross(y)).setPosition(a.add(b).multiplyScalar(0.5)));
  }
  tube(material: Material, points: P[], radius: number) {
    this.put(material, new TubeGeometry(new CatmullRomCurve3(points.map((p) => new Vector3(...p)), false, "catmullrom", 0.1), points.length * 6, radius, 8));
  }
  /** Flat sheet with corners in order. One unit of its picture is one inch. */
  sheet(material: Material, corners: P[]) {
    const p = corners.map((c) => new Vector3(...c));
    const x = p[1]!.clone().sub(p[0]!).normalize();
    const n = x.clone().cross(p[2]!.clone().sub(p[0]!)).normalize();
    const y = n.clone().cross(x);
    const [at, normal, uv]: number[][] = [[], [], []];
    for (let i = 1; i < p.length - 1; i++) for (const q of [p[0]!, p[i]!, p[i + 1]!]) {
      const d = q.clone().sub(p[0]!);
      at!.push(...q.toArray());
      normal!.push(...n.toArray());
      uv!.push(d.dot(x), d.dot(y));
    }
    const g = new BufferGeometry();
    for (const [name, list, size] of [["position", at!, 3], ["normal", normal!, 3], ["uv", uv!, 2]] as const) g.setAttribute(name, new BufferAttribute(new Float32Array(list), size));
    this.put(material, g);
  }
  /** Section in X and Z, extruded along Y about its middle */
  section(material: Material, points: (readonly [number, number])[], wide: number, y = 0, round = 0) {
    const g = new ExtrudeGeometry(new Shape(points.map(([x, z]) => new Vector2(x, z))), { depth: wide - 2 * round, bevelEnabled: round > 0, bevelSize: round, bevelThickness: round, bevelOffset: -round, bevelSegments: 1 });
    this.put(material, g, new Matrix4().makeRotationX(Math.PI / 2).setPosition(0, y + wide / 2 - round, 0));
  }
  bolt(at: P, out: P, radius = 0.4) {
    this.bar(this.m.bolt, at, [at[0] + out[0] * 0.22, at[1] + out[1] * 0.22, at[2] + out[2] * 0.22], radius, 6);
  }
  /** Picture that stands and looks to `out` */
  sign(map: CanvasTexture, at: P, wide: number, high: number, out: P, material: Material = new MeshBasicMaterial({ map, transparent: true })) {
    const n = new Vector3(...out);
    const up = new Vector3(0, 0, 1);
    this.put(material, new PlaneGeometry(wide, high), new Matrix4().makeBasis(up.clone().cross(n), up, n).setPosition(...at));
  }

  build(): Group {
    const all = new Group();
    for (const [material, list] of this.parts) {
      const mesh = new Mesh(mergeGeometries(list), material);
      list.forEach((g) => g.dispose());
      const clear = (material as MeshStandardMaterial).transparent;
      mesh.castShadow = !clear;
      mesh.receiveShadow = !clear;
      all.add(mesh);
    }
    return all;
  }
}

/** A printed panel: own lettering in the colour of the alliance */
const banner = (title: string, line: string, a: Alliance) =>
  picture(1024, 576, (c) => {
    const [dark, mid] = a === "blue" ? ["#0f2f6b", "#1c4fa3"] : ["#6d1218", "#a8242c"];
    const g = c.createLinearGradient(0, 0, 1024, 576);
    g.addColorStop(0, mid!);
    g.addColorStop(1, dark!);
    c.fillStyle = g;
    c.fillRect(0, 0, 1024, 576);
    c.globalAlpha = 0.1;
    c.fillStyle = "#fff";
    for (let i = -6; i < 12; i++) (c.beginPath(), c.moveTo(i * 120, 576), c.lineTo(i * 120 + 50, 576), c.lineTo(i * 120 + 380, 0), c.lineTo(i * 120 + 330, 0), c.fill());
    c.globalAlpha = 1;
    c.strokeStyle = "#ffffffb0";
    c.lineWidth = 6;
    c.setLineDash([26, 14]);
    c.strokeRect(22, 22, 980, 532);
    c.fillStyle = "#fff";
    c.textAlign = "center";
    c.textBaseline = "middle";
    c.font = "800 168px system-ui";
    c.fillText(title, 512, 262, 900);
    c.font = "600 58px system-ui";
    c.globalAlpha = 0.85;
    c.fillText(line, 512, 408, 900);
  });

/** Letters of a lamp matrix on black */
const lamps = (text: string, color: string) =>
  picture(512, 128, (c) => {
    c.fillStyle = "#08090b";
    c.fillRect(0, 0, 512, 128);
    c.fillStyle = color;
    c.textAlign = "center";
    c.textBaseline = "middle";
    c.font = "800 92px system-ui";
    c.fillText(text, 256, 68, 480);
    c.fillStyle = "#08090b80";
    for (let i = 0; i < 512; i += 6) c.fillRect(i, 0, 1.6, 128);
    for (let i = 0; i < 128; i += 6) c.fillRect(0, i, 512, 1.6);
  });

const SIGNS = [-1, 1] as const;

type Parts = { hub?: SimSolid; funnel?: SimSolid; net?: SimSolid };

/** The hub about its middle on the floor; the exits and the net are at +X */
function hub(k: Kit, a: Alliance, { hub: base, funnel, net }: Parts, title: string) {
  const { m } = k;
  const [w, , top] = (base!.shape as { box: number[] }).box.map((v) => v / IN) as [number, number, number];
  const h = w / 2;
  // Frame
  k.box(m.black, [-h, -h, 0], [h, h, 3.5]);
  for (const x of SIGNS) for (const y of SIGNS) k.box(m.steel, [x * (h - 1) - 1, y * (h - 1) - 1, 3.5], [x * (h - 1) + 1, y * (h - 1) + 1, 37]);
  for (const x of SIGNS) for (const z of [13, 25, 36]) k.box(m.steel, [x * (h - 1) - 0.9, -h + 2, z - 0.75], [x * (h - 1) + 0.9, h - 2, z + 0.75]);
  // Slope inside, on which the pieces go to the exits
  k.sheet(m.white, [[-h + 2, -h + 2, 34], [h - 1, -h + 2, 27], [h - 1, h - 2, 27], [-h + 2, h - 2, 34]]);
  k.sheet(m.black, [[-h + 2, -h + 2, 33.8], [-h + 2, h - 2, 33.8], [h - 1, h - 2, 26.8], [h - 1, -h + 2, 26.8]]);
  k.box(m.black, [-h + 2, -h + 2, 38], [h - 3, h - 2, 48]);
  // Printed sides
  const print = new MeshStandardMaterial({ map: banner(title, "HUB", a), roughness: 0.6 });
  for (const y of SIGNS) {
    k.box(m.black, [-h, y * (h - 0.25) - 0.25, 3.5], [h, y * (h - 0.25) + 0.25, top]);
    k.sign(print.map as CanvasTexture, [0, y * (h + 0.06), 20], 40, 22.5, [0, y, 0], print);
    for (const x of [-22.3, -11, 0, 11, 22.3]) for (const z of [5, 35.5]) k.bolt([x, y * h, z], [0, y, 0]);
  }
  // Clear sides with a black band above
  for (const x of SIGNS) {
    k.sheet(m.clear, [[x * h, -h + 1, 3.5], [x * h, h - 1, 3.5], [x * h, h - 1, x > 0 ? 28 : 37], [x * h, -h + 1, x > 0 ? 28 : 37]]);
    k.box(m.black, [x * (h - 0.25) - 0.25, -h, 37], [x * (h - 0.25) + 0.25, h, top]);
    for (const y of [-22.3, -12, 0, 12, 22.3]) k.bolt([x * h, y, 48.6], [x, 0, 0]);
  }
  // Four exits with walls between them
  for (let i = 0; i <= 4; i++) k.box(m.black, [h - 6, -20 + i * 10 - 0.25, 28], [h + 3.4, -20 + i * 10 + 0.25, 37]);
  k.box(m.black, [h - 1, -20.2, 36.6], [h + 3.4, 20.2, 37]);
  k.sheet(m.white, [[h - 1, -20, 27.6], [h + 3.4, -20, 26.4], [h + 3.4, 20, 26.4], [h - 1, 20, 27.6]]);
  // Roof
  const [r, z] = [17, 57];
  const corner = (x: number, y: number, up: boolean): P => (up ? [x * r, y * r, z] : [x * h, y * h, top]);
  for (const [p, q] of [[[-1, -1], [1, -1]], [[1, -1], [1, 1]], [[1, 1], [-1, 1]], [[-1, 1], [-1, -1]]] as const) {
    k.sheet(m.white, [corner(p[0], p[1], false), corner(q[0], q[1], false), corner(q[0], q[1], true), corner(p[0], p[1], true)]);
  }
  const hole = 11.4;
  const inner = Array.from({ length: 6 }, (_, i) => [Math.cos((i * Math.PI) / 3) * hole, Math.sin((i * Math.PI) / 3) * hole] as const);
  const lid = new Shape([[-1, -1], [1, -1], [1, 1], [-1, 1]].map(([x, y]) => new Vector2(x! * (r + 0.3), y! * (r + 0.3))));
  lid.holes.push(new Shape(inner.map(([x, y]) => new Vector2(x, y))));
  k.put(m.paint[a], new ExtrudeGeometry(lid, { depth: 0.5, bevelEnabled: false }), new Matrix4().setPosition(0, 0, z - 0.2));
  for (const x of SIGNS) for (const y of [-14, -5, 5, 14]) (k.bolt([x * 15.8, y, z + 0.3], [0, 0, 1]), k.bolt([y, x * 15.8, z + 0.3], [0, 0, 1]));
  if (funnel && "hex" in funnel.shape) {
    const [across, rim] = funnel.shape.hex.map((v) => v / IN) as [number, number];
    const wide = across / Math.sqrt(3);
    const at = (i: number, up: boolean): P => {
      const [s, t] = [up ? wide : hole, (i * Math.PI) / 3];
      return [Math.cos(t) * s, Math.sin(t) * s, up ? rim : z];
    };
    for (let i = 0; i < 6; i++) {
      k.sheet(m.funnel, [at(i, false), at(i + 1, false), at(i + 1, true), at(i, true)]);
      k.bar(m.alloy, at(i, false), at(i, true), 0.28, 6);
      k.bar(m.alloy, at(i, true), at(i + 1, true), 0.3, 6);
    }
  }
  if (net && "box" in net.shape) {
    const [, wide, high] = net.shape.box.map((v) => v / IN) as [number, number, number];
    const [x, y, low, up] = [Math.abs(net.at[0] - base!.at[0]) / IN, wide / 2, net.at[2] / IN, net.at[2] / IN + high];
    const foot = top;
    // Point of the long pole at a height
    const on = (z: number) => 3 + ((x - 3) * (z - foot)) / (up - foot);
    for (const s of SIGNS) {
      k.bar(m.pole, [3, s * (h + 1.6), foot], [x, s * y, up], 0.85, 12);
      k.bar(m.pole, [17, s * (h + 1.6), foot], [on(100), s * (y - 0.6), 100], 0.7, 10);
      k.box(m.steel, [on(100) - 1.6, s * (y - 0.6) - 1.2, 97.5], [on(100) + 1.6, s * (y - 0.6) + 1.2, 102.5]);
      for (const px of [3, 17]) k.box(m.steel, [px - 2, s * (h + 1) - 1.6, foot - 1.5], [px + 2, s * (h + 1) + 1.6, foot + 3]);
      k.sheet(m.net, [[on(low), s * y, low], [x, s * y, low], [x, s * y, up]]);
      k.bar(m.pole, [x, s * y, low + 3], [x, s * y, up], 0.22, 6);
    }
    k.bar(m.pole, [x, -y - 0.6, up], [x, y + 0.6, up], 0.85, 12);
    k.tube(m.pole, [[on(low), -y, low], [x - 9, -y, low], [x - 2, -y + 2, low], [x, -y + 9, low], [x, 0, low], [x, y - 9, low], [x - 2, y - 2, low], [x - 9, y, low], [on(low), y, low]], 0.75);
    k.sheet(m.net, [[x, -y, low], [x, y, low], [x, y, up], [x, -y, up]]);
  }
  // Light bars on the shoulder
  for (const s of SIGNS) (k.box(m.light[a], [-h + 1.5, s * (h - 0.9) - 0.5, top], [h - 1.5, s * (h - 0.9) + 0.5, top + 0.9]), k.box(m.light[a], [s * (h - 0.9) - 0.5, -h + 1.5, top], [s * (h - 0.9) + 0.5, h - 1.5, top + 0.9]));
}

/** What the other elements get in addition to their simple shape */
function element(k: Kit, s: SimSolid) {
  const { m } = k;
  const paint = s.color ? surface(s.color) : s.alliance ? m.paint[s.alliance] : m.grey;
  if ("box" in s.shape) {
    const [x, y, z] = s.shape.box.map((v) => v / IN) as [number, number, number];
    const [low, high]: [P, P] = [[-x / 2, -y / 2, 0], [x / 2, y / 2, z]];
    if (s.look === "tube") {
      // Square tube across a passage: end plates and the hinge at the side that stands on the block
      k.box(paint, low, high);
      for (const e of SIGNS) (k.box(m.black, [-x / 2 - 0.3, (e * y) / 2 - 0.15, -0.2], [x / 2 + 0.3, (e * y) / 2 + 0.15, z + 0.2]), k.box(m.steel, [e * (x / 2 + 0.2) - 0.2, -y / 2 + 1, 0.4], [e * (x / 2 + 0.2) + 0.2, -y / 2 + 6, z - 0.4]));
      for (const e of SIGNS) for (const j of [-0.4, -0.15, 0.1, 0.35]) k.bolt([(e * x) / 2, j * y, z / 2], [e, 0, 0]);
      return;
    }
    if (s.look === "floor") {
      k.box(m.floor, low, high);
      for (const i of SIGNS) for (const j of SIGNS) k.bolt([i * (x / 2 - 2), j * (y / 2 - 2), z], [0, 0, 1], 0.5);
      return;
    }
    if (s.look === "post") {
      k.box(paint, low, high);
      k.box(m.steel, [-x / 2 - 1.6, -y / 2 - 1.2, 0], [x / 2 + 1.6, y / 2 + 1.2, 0.5]);
      for (const i of SIGNS) for (const j of SIGNS) k.bolt([i * (x / 2 + 0.9), j * (y / 2 + 0.7), 0.5], [0, 0, 1]);
      k.box(m.black, [-x / 2 - 0.05, -y / 2 - 0.05, z - 1], [x / 2 + 0.05, y / 2 + 0.05, z + 0.1]);
      for (let v = 6; v < z - 4; v += 9) for (const j of SIGNS) k.bolt([0, (j * y) / 2, v], [0, j, 0], 0.28);
      return;
    }
    if (s.look === "metal") {
      k.box(m.alloy, low, high);
      // The brace to the wall
      if (x > 20) k.beam(m.alloy, [-x / 2, 0, 18], [x / 2 - 8, 0, z], 1, 1.4);
      return;
    }
    k.box(paint, low, high);
    // A bar on the floor has bolts
    if (z < 3 && Math.max(x, y) > 10) for (let v = -0.42; v < 0.5; v += 0.21) k.bolt([x > y ? v * x : 0, x > y ? 0 : v * y, z], [0, 0, 1], 0.3);
    else if (z > 10) for (const i of SIGNS) for (const j of SIGNS) k.box(m.black, [i * (x / 2 - 0.4) - 0.5, j * (y / 2 - 0.4) - 0.5, 0], [i * (x / 2 - 0.4) + 0.5, j * (y / 2 - 0.4) + 0.5, z + 0.1]);
  } else if ("profile" in s.shape) {
    const [points, wide] = [s.shape.profile[0].map(([x, z]) => [x / IN, z / IN] as const), s.shape.profile[1] / IN];
    k.section(paint, points, wide, 0, 0.12);
    // Bolts along the edges of each slope that a person sees
    for (let i = 1; i < points.length; i++) {
      const [[x0, z0], [x1, z1]] = [points[i - 1]!, points[i]!];
      const [dx, dz] = [x1 - x0, z1 - z0];
      const long = Math.hypot(dx, dz);
      if (long < 7 || Math.abs(dx) < 0.1) continue;
      const out: P = [-dz / long, 0, dx / long];
      const up = out[2] < 0 ? -1 : 1;
      const rows = wide > 40 ? [-0.46, -0.3, -0.1, 0.1, 0.3, 0.46] : [-0.36, 0.36];
      for (const t of [2 / long, 0.5, 1 - 2 / long]) for (const y of rows) k.bolt([x0 + dx * t, y * wide, z0 + dz * t], [out[0] * up, 0, out[2] * up]);
    }
    if (wide > 40) {
      // The steel frame of the bump at both ends, and the seam on its ridge
      const top = Math.max(...points.map((p) => p[1]));
      for (const e of SIGNS) k.box(m.black, [-13, (e * wide) / 2 - 0.05, 0.4], [13, (e * wide) / 2 + 0.05, top * 0.42]);
      k.bar(m.black, [0, -wide / 2, top - 0.12], [0, wide / 2, top - 0.12], 0.22, 6);
    } else {
      for (const e of SIGNS) (k.box(m.black, [-4.5, (e * wide) / 2 - 0.1, 12], [4.5, (e * wide) / 2 + 0.12, 21]), [-3.2, 3.2].forEach((x) => [13.5, 19.5].forEach((z) => k.bolt([x, e * (wide / 2 + 0.1), z], [0, e, 0]))));
    }
  } else if ("rung" in s.shape) {
    const [d, l] = s.shape.rung.map((v) => v / IN) as [number, number];
    k.bar(paint, [0, -l / 2, 0], [0, l / 2, 0], d / 2, 24);
    for (const e of SIGNS) (k.bar(m.black, [0, e * (l / 2 - 0.4), 0], [0, e * (l / 2 + 0.05), 0], d / 2 + 0.08, 24), k.box(m.steel, [-1.9, e * (l / 2 - 6.6) - 1, -1.5], [1.9, e * (l / 2 - 6.6) + 1, 1.5]));
  }
}

/** The wall of one alliance as the blue one: the field is at +X. `upper` hides while the camera is behind it. */
function wall(k: Kit, upper: Kit, a: Alliance, f: SimField) {
  const { m } = k;
  const [wide, end] = [f.size[1] / IN, f.rails[1] / IN];
  const SOLID = 36.8;
  const feeder = f.feeders.find((g) => g.alliance === a);
  const climb = f.climbs.find((c) => c.alliance === a);
  // Along the wall as the blue alliance sees it
  const along = (y: number) => (a === "blue" ? y / IN : wide - y / IN);
  const start = feeder ? along(feeder.at[1]) + 23.62 : 0;
  // The panel of the tower stands between two driver stations, so the free places of the wall have the same width
  const tower = climb ? [along(climb.at[1]) - 24.5, along(climb.at[1]) + 24.5] : [wide, wide];
  const free: [number, number][] = [[start, tower[0]!], [tower[1]!, wide]];
  const stations = free.flatMap(([from, to]) => {
    const n = Math.max(to - from > 40 ? 1 : 0, Math.round((to - from) / 73));
    return Array.from({ length: n }, (_, i) => [from + ((to - from) * i) / n, from + ((to - from) * (i + 1)) / n] as const);
  });
  const post = (y: number) => (k.box(m.alloy, [-2.6, y - 1, 0], [-0.3, y + 1, SOLID]), upper.box(m.alloy, [-2.6, y - 1, SOLID], [-0.3, y + 1, end]));
  stations.forEach(([from, to], i) => {
    const middle = (from + to) / 2;
    k.box(m.plate, [-0.9, from + 0.6, 1], [-0.05, to - 0.6, SOLID - 1]);
    for (const z of [0, SOLID - 1.6]) k.box(m.alloy, [-1.2, from, z], [0, to, z + 1.6]);
    k.box(m.paint[a], [-0.1, from + 1, 27.5], [0.12, to - 1, 33.5]);
    for (let y = from + 3; y < to - 2; y += (to - from - 6) / 5) for (const z of [3, 25.5]) k.bolt([-0.05, y, z], [1, 0, 0]);
    // Shelf for the driver station computers, with a lamp sign above the glass
    k.box(m.black, [-15, from + 2, SOLID - 0.8], [-1, to - 2, SOLID]);
    for (const y of [from + 6, to - 6]) k.beam(m.alloy, [-14, y, SOLID - 1], [-1.5, y, SOLID - 12], 1);
    upper.sheet(m.clear, [[-0.6, from + 1, SOLID], [-0.6, to - 1, SOLID], [-0.6, to - 1, end - 1.5], [-0.6, from + 1, end - 1.5]]);
    upper.box(m.alloy, [-1.4, from, SOLID], [-0.2, to, SOLID + 1]);
    upper.box(m.black, [-3, middle - 14, end - 8.5], [-0.9, middle + 14, end - 1]);
    upper.sign(lamps(`${a.toUpperCase()} ${i + 1}`, a === "blue" ? "#6fa8ff" : "#ff7a72"), [-0.85, middle, end - 4.75], 27, 6.75, [1, 0, 0]);
    post(from);
    post(to);
  });
  upper.box(m.alloy, [-2.8, start, end - 1.6], [-0.1, wide, end]);
  if (climb) {
    const middle = (tower[0]! + tower[1]!) / 2;
    k.box(m.black, [-0.9, tower[0]! + 1, 0], [-0.05, tower[1]! - 1, SOLID]);
    upper.box(m.black, [-0.9, tower[0]! + 1, SOLID], [-0.05, tower[1]! - 1, end]);
    const print = new MeshStandardMaterial({ map: banner(f.name, "TOWER", a), roughness: 0.6 });
    upper.sign(print.map as CanvasTexture, [0.05, middle, 58], 44, 24.75, [1, 0, 0], print);
    for (const y of [-22.5, -8, 8, 22.5]) for (const z of [2.5, 34]) k.bolt([0, middle + y, z], [1, 0, 0]);
  }
  if (feeder) outpost(k, upper, a, along(feeder.at[1]), feeder.at[2] / IN - 3.5, feeder.width / IN, feeder.slope, end, start);
}

/** The place where a person gives pieces to the robots */
function outpost(k: Kit, upper: Kit, a: Alliance, y: number, sill: number, wide: number, slope: number, end: number, to: number) {
  const { m } = k;
  const [l, r, high] = [y - wide / 2, y + wide / 2, sill + 7];
  for (const v of [1, l - 1.2, r + 1.2, to - 1]) (k.box(m.alloy, [-1.7, v - 0.75, 0], [0, v + 0.75, high + 1.6]), v === 1 || v === to - 1 ? upper.box(m.alloy, [-1.7, v - 0.75, high + 1.6], [0, v + 0.75, end]) : 0);
  for (const z of [0, 9, sill - 1.6]) k.box(m.alloy, [-1.6, 0.4, z], [-0.05, to - 0.4, z + 1.5]);
  k.box(m.alloy, [-1.6, 0.4, high], [-0.05, to - 0.4, high + 1.5]);
  upper.box(m.alloy, [-1.8, 0.4, end - 1.6], [0, to, end]);
  const pane = (kit: Kit, y0: number, y1: number, z0: number, z1: number) => kit.sheet(m.clear, [[-0.4, y0, z0], [-0.4, y1, z0], [-0.4, y1, z1], [-0.4, y0, z1]]);
  pane(k, 1.5, to - 1.5, 10.5, sill - 1.6);
  pane(k, 1.5, l - 1.5, sill, high);
  pane(k, r + 1.5, to - 1.5, sill, high);
  pane(upper, 1.5, to - 1.5, high + 1.5, end - 1.6);
  // The door over the opening with its lever, and the bow that guides it
  upper.box(m.black, [0.05, l - 1.5, high - 0.4], [0.45, r + 1.5, high + 6.5]);
  upper.beam(m.black, [0.25, l, high + 5], [0.25, l - 5.5 + 1, high + 26], 0.45, 3.4);
  const bow = Array.from({ length: 9 }, (_, i) => (i / 8) * (Math.PI / 2));
  upper.tube(m.pole, bow.map((t) => [0.2, r - 30 + 30 * Math.cos(t), high + 6 + 27 * Math.sin(t)] as const), 0.35);
  // Chute behind the wall, higher at its far end
  const [far, rise] = [42, 42 * Math.tan(slope)];
  k.sheet(m.alloy, [[0, l, sill], [-far, l, sill + rise], [-far, r, sill + rise], [0, r, sill]]);
  k.sheet(m.steel, [[0, l, sill - 0.2], [0, r, sill - 0.2], [-far, r, sill + rise - 0.2], [-far, l, sill + rise - 0.2]]);
  for (const v of [l, r]) (k.sheet(m.clear, [[-1.7, v, sill], [-far, v, sill + rise], [-far, v, sill + rise + 8], [-1.7, v, sill + 8]]), k.beam(m.paint[a], [-1.7, v, sill + 8], [-far, v, sill + rise + 8], 0.8), k.beam(m.alloy, [-far + 2, v, 0], [-far + 2, v, sill + rise], 1.4));
  // Tray for the pieces that robots push out
  k.box(m.white, [-26, l, 0.6], [0, r, 1.4]);
  for (const v of [l - 0.3, r + 0.3]) k.box(m.clear, [-26, v - 0.15, 0], [-1.7, v + 0.15, 9]);
  k.box(m.clear, [-26.2, l, 0], [-25.8, r, 9]);
}

/** The guardrail of one long side at Y = 0; the field is at +Y */
function rail(k: Kit, long: number, high: number, y: number, out: -1 | 1) {
  const { m } = k;
  k.bar(m.alloy, [0, y + out * 0.9, high - 0.85], [long, y + out * 0.9, high - 0.85], 0.85, 14);
  k.box(m.alloy, [0, Math.min(y, y + out * 1.5), 0], [long, Math.max(y, y + out * 1.5), 1.6]);
  k.sheet(m.clear, [[0, y + out * 0.15, 1.4], [long, y + out * 0.15, 1.4], [long, y + out * 0.15, high - 1.5], [0, y + out * 0.15, high - 1.5]]);
  const n = Math.round(long / 54);
  for (let i = 0; i <= n; i++) {
    const x = Math.min(long - 1, Math.max(1, (long * i) / n));
    k.box(m.alloy, [x - 1, Math.min(y + out * 0.3, y + out * 1.7), 0], [x + 1, Math.max(y + out * 0.3, y + out * 1.7), high - 0.9]);
    // The outside stands on a foot
    k.beam(m.steel, [x, y + out * 1.6, high - 5], [x, y + out * 13, 0.8], 1);
    k.beam(m.steel, [x, y + out * 1.6, 0.7], [x, y + out * 14, 0.7], 1.6, 0.9);
    for (const z of [3.5, high - 4]) for (const d of [-0.6, 0.6]) k.bolt([x + d, y - out * 0.02, z], [0, -out, 0], 0.25);
  }
}

export type Built = {
  group: Group;
  /** They shine while the pieces of their alliance count */
  lights: Record<Alliance, MeshStandardMaterial>;
  /** Everything that is over the solid part of an alliance wall, for a camera behind it */
  walls: { x: number; upper: Group }[];
};

const LOOKS_OF_HUB = ["hub", "funnel", "net"];

/** Everything that stands still. The unit of the group is one metre. */
export function build(f: SimField, dark: boolean): Built {
  const m = materials();
  const group = new Group();
  const add = (k: Kit, at: P = [0, 0, 0], turn = 0) => {
    const g = k.build();
    g.scale.setScalar(IN);
    g.position.set(at[0], at[1], at[2]);
    g.rotation.z = turn;
    group.add(g);
    return g;
  };
  const [long, wide] = [f.size[0] / IN, f.size[1] / IN];

  // Hall and carpet; the carpet goes on under the walls
  const ground = new Mesh(new CircleGeometry(60, 48), surface(dark ? 0x1f2226 : 0x8f97a2, 1, 0, { envMapIntensity: 0 }));
  ground.position.set(f.size[0] / 2, f.size[1] / 2, -0.012);
  ground.receiveShadow = true;
  group.add(ground);
  const floor = new Mesh(new PlaneGeometry(f.size[0] + 1.9, f.size[1] + 1.1), surface(0x6b6f76, 1, 0, { map: repeated(carpet(), 26, 13), envMapIntensity: 0.4 }));
  floor.position.set(f.size[0] / 2, f.size[1] / 2, 0);
  floor.receiveShadow = true;
  group.add(floor);
  const strip = (x: number, y: number, w: number, h: number, color: number, z = 0.002) => {
    const t = new Mesh(new PlaneGeometry(w, h), surface(color, 0.8, 0, { polygonOffset: true, polygonOffsetFactor: -1, polygonOffsetUnits: -4 }));
    t.position.set(x, y, z);
    t.receiveShadow = true;
    group.add(t);
  };
  // Seam between the two rolls
  strip(f.size[0] / 2, f.size[1] / 2, f.size[0], 0.008, 0x54585e, 0.001);
  for (const s of f.tapes) strip(s.at[0], s.at[1], s.size[0], s.size[1], s.alliance ? TEAM[s.alliance] : 0xf2f2f2);

  const rails = new Kit(m);
  const high = f.rails[0] / IN;
  rail(rails, long, high, 0, -1);
  rail(rails, long, high, wide, 1);
  const walls: Built["walls"] = [];
  if (f.goals.length) {
    for (const a of ["blue", "red"] as const) {
      const [k, upper] = [new Kit(m), new Kit(m)];
      wall(k, upper, a, f);
      const [at, turn]: [P, number] = a === "blue" ? [[0, 0, 0], 0] : [[f.size[0], f.size[1], 0], Math.PI];
      add(k, at, turn);
      walls.push({ x: a === "blue" ? 0 : f.size[0], upper: add(upper, at, turn) });
    }
    // Scoring table outside of the field, with a cloth to the floor
    rails.box(m.black, [long / 2 - 130, -92, 0], [long / 2 + 130, -62, 29]);
    rails.box(m.black, [long / 2 - 131, -93, 29], [long / 2 + 131, -61, 29.6]);
    // Screens and keyboards of the volunteers, who look at the field
    for (const v of [-105, -63, -21, 21, 63, 105]) {
      rails.box(m.black, [long / 2 + v - 10, -73, 34], [long / 2 + v + 10, -72, 46]);
      rails.box(m.steel, [long / 2 + v - 1, -73.4, 29.6], [long / 2 + v + 1, -72.6, 36]);
      rails.box(m.steel, [long / 2 + v - 4, -75.5, 29.6], [long / 2 + v + 4, -70, 30]);
      rails.box(m.black, [long / 2 + v - 8, -86, 29.6], [long / 2 + v + 8, -80, 30.4]);
    }
    for (const [a, s] of [["blue", -1], ["red", 1]] as const) rails.box(m.paint[a], [long / 2 + s * 100 - 30, -61.95, 3], [long / 2 + s * 100 + 30, -61.8, 26]);
  } else {
    const ends = new Kit(m);
    rail(ends, wide, f.rails[1] / IN, 0, 1);
    add(ends, [0, 0, 0], Math.PI / 2);
    const other = new Kit(m);
    rail(other, wide, f.rails[1] / IN, 0, -1);
    add(other, [f.size[0], 0, 0], Math.PI / 2);
  }
  add(rails);

  for (const s of f.solids) {
    if (LOOKS_OF_HUB.includes(s.look ?? "")) continue;
    const k = new Kit(m);
    element(k, s);
    add(k, s.at, s.yaw).userData.name = s.name;
  }
  for (const a of ["blue", "red"] as const) {
    const parts = Object.fromEntries(LOOKS_OF_HUB.map((l) => [l, f.solids.find((s) => s.look === l && s.alliance === a)])) as Parts;
    if (!parts.hub) continue;
    const k = new Kit(m);
    hub(k, a, parts, f.name);
    add(k, parts.hub.at, parts.hub.yaw);
  }

  const signs = new Kit(m);
  for (const t of f.tags) {
    const cells = tag(t.id);
    // A white plate with the pattern and its number; the size of the tag is the one of the black square
    const [size, plate] = [f.tag_size / IN, 10.5];
    const cell = (512 * size) / plate / 8;
    const map = picture(512, 512, (c) => {
      c.fillStyle = "#fff";
      c.fillRect(0, 0, 512, 512);
      const from = 256 - cell * (cells.length / 2);
      cells.forEach((row, y) => row.forEach((white, x) => ((c.fillStyle = white ? "#fff" : "#000"), c.fillRect(from + x * cell, from + y * cell, cell + 0.5, cell + 0.5))));
      c.fillStyle = "#222";
      c.font = "600 26px system-ui";
      c.textAlign = "center";
      c.fillText(`ID ${t.id}`, 256, 500);
      for (const x of [26, 486]) for (const y of [26, 486]) (c.beginPath(), c.arc(x, y, 8, 0, 7), (c.fillStyle = "#9aa0a8"), c.fill());
    });
    const [x, y, z] = t.at.map((v) => v / IN) as [number, number, number];
    const out: P = [Math.cos(t.yaw), Math.sin(t.yaw), 0];
    signs.sign(map, [x + out[0] * 0.15, y + out[1] * 0.15, z], plate, plate, out, new MeshStandardMaterial({ map, roughness: 0.7 }));
    signs.put(m.steel, new BoxGeometry(1.4, plate + 0.5, plate + 0.5), new Matrix4().makeRotationZ(t.yaw).setPosition(x - out[0] * 0.6, y - out[1] * 0.6, z));
  }
  add(signs);
  return { group, lights: m.light, walls };
}

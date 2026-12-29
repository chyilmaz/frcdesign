/** Builds shapes from numbers in inches and joins all shapes of one material, so that a whole field is a few drawings */
import {
  BoxGeometry, BufferAttribute, BufferGeometry, CanvasTexture, CurvePath, CylinderGeometry, DoubleSide, ExtrudeGeometry, Group, LineCurve3, type Material, Matrix4, Mesh, MeshStandardMaterial,
  type Object3D, Path, QuadraticBezierCurve3, RepeatWrapping, Shape, ShapeGeometry, SRGBColorSpace, TubeGeometry, Vector2, Vector3,
} from "three";
import { mergeGeometries } from "three/addons/utils/BufferGeometryUtils.js";
import type { Alliance } from "../types";

export const INCH = 0.0254;
/** Clear things are on this layer; the picture of the depth leaves them out */
export const CLEAR = 1;
export type P2 = readonly [number, number];
export type P3 = readonly [number, number, number];

export function picture(w: number, h: number, draw: (c: CanvasRenderingContext2D) => void, color = true) {
  const canvas = document.createElement("canvas");
  [canvas.width, canvas.height] = [w, h];
  draw(canvas.getContext("2d")!);
  const map = new CanvasTexture(canvas);
  if (color) map.colorSpace = SRGBColorSpace;
  map.anisotropy = 8;
  return map;
}

/** The same numbers every time, from 0 to 1 */
export function dice(seed: number) {
  let n = seed;
  return () => ((n = (Math.imul(n, 1103515245) + 12345) & 0x7fffffff) >> 8) / 0x7fffff;
}

/** A picture that repeats each `size` metres */
export function tile(size: number, pixels: number, draw: (c: CanvasRenderingContext2D) => void, color = true) {
  const map = picture(pixels, pixels, draw, color);
  map.wrapS = map.wrapT = RepeatWrapping;
  map.repeat.setScalar(1 / size);
  return map;
}

export const noise = (size: number, pixels: number, low: number, seed = 7) =>
  tile(size, pixels, (c) => {
    const data = c.createImageData(pixels, pixels);
    const next = dice(seed);
    for (let i = 0; i < data.data.length; i += 4) {
      const v = low + (255 - low) * next();
      data.data.set([v, v, v, 255], i);
    }
    c.putImageData(data, 0, 0);
  }, false);

export const surface = (color: number | string, roughness = 0.75, metalness = 0, more: object = {}) => new MeshStandardMaterial({ color, roughness, metalness, ...more });

/** A clear sheet: almost nothing from the front, bright from the side */
export function sheet(color: number, opacity: number, edge = 0.5) {
  const m = surface(color, 0.08, 0, { transparent: true, opacity, side: DoubleSide, depthWrite: false });
  m.onBeforeCompile = (s) => {
    s.fragmentShader = s.fragmentShader.replace("#include <normal_fragment_maps>", `#include <normal_fragment_maps>
      diffuseColor.a = mix(diffuseColor.a, ${edge.toFixed(2)}, pow(1.0 - abs(dot(normal, normalize(vViewPosition))), 3.0));`);
  };
  m.customProgramCacheKey = () => `sheet${edge}`;
  return m;
}

/** Materials of an arena. `colors` are paint, plastic and light of an alliance. */
export function materials(colors: Record<Alliance, number>) {
  const diamonds = tile(0.05, 128, (c) => {
    c.fillStyle = "#303030";
    c.fillRect(0, 0, 128, 128);
    c.lineCap = "round";
    for (const [x, y, s] of [[32, 32, 1], [96, 32, -1], [32, 96, -1], [96, 96, 1]] as const) for (const [w, tone] of [[17, "#808080"], [11, "#d0d0d0"], [5, "#fff"]] as const) {
      [c.strokeStyle, c.lineWidth] = [tone, w];
      c.beginPath();
      c.moveTo(x - 15, y - 15 * s);
      c.lineTo(x + 15, y + 15 * s);
      c.stroke();
    }
  }, false);
  const net = tile(0.045, 64, (c) => {
    c.strokeStyle = "#0c0d0f";
    c.lineWidth = 5;
    c.strokeRect(0, 0, 64, 64);
  });
  const peel = noise(0.35, 128, 110, 3);
  const pair = <T>(make: (a: Alliance) => T): Record<Alliance, T> => ({ blue: make("blue"), red: make("red") });
  return {
    alu: surface(0xd2d5d9, 0.4, 0.6),
    steel: surface(0x4a4e54, 0.45, 0.7),
    plate: surface(0xaeb3b9, 0.36, 0.75, { bumpMap: diamonds, bumpScale: 1.6 }),
    black: surface(0x15171a, 0.42, 0, { envMapIntensity: 0.55 }),
    rubber: surface(0x1d1f22, 0.85),
    white: surface(0xf1f3f5, 0.5),
    grey: surface(0x8d949c, 0.6),
    yellow: surface(0xf0c30c, 0.6),
    banner: surface(0x2f6475, 0.55),
    clear: sheet(0xe8f1f8, 0.1),
    funnel: sheet(0xeef5fb, 0.2, 0.7),
    net: surface(0xffffff, 1, 0, { map: net, transparent: true, side: DoubleSide, depthWrite: false }),
    paint: pair((a) => surface(colors[a], 0.42)),
    plastic: pair((a) => surface(colors[a], 0.5, 0, { bumpMap: peel, bumpScale: 0.6 })),
    tape: pair((a) => surface(colors[a], 0.7)),
    /** Covers of the goals and lamps, which shine */
    cover: pair((a) => surface(0xc9cdd2, 0.45, 0, { emissive: colors[a], emissiveIntensity: 1, side: DoubleSide })),
    lamp: pair((a) => surface(0x222222, 0.4, 0, { emissive: colors[a], emissiveIntensity: 2.2 })),
  };
}
export type Materials = ReturnType<typeof materials>;

/** Coordinates of a picture in metres, from the side that a triangle looks at */
function lay(g: BufferGeometry) {
  const [p, n] = [g.getAttribute("position"), g.getAttribute("normal")];
  const uv = new Float32Array(p.count * 2);
  for (let i = 0; i < p.count; i++) {
    const [x, y, z] = [Math.abs(n.getX(i)), Math.abs(n.getY(i)), Math.abs(n.getZ(i))];
    const [u, v] = z >= x && z >= y ? [p.getX(i), p.getY(i)] : x >= y ? [p.getY(i), p.getZ(i)] : [p.getX(i), p.getZ(i)];
    uv.set([u * INCH, v * INCH], i * 2);
  }
  g.setAttribute("uv", new BufferAttribute(uv, 2));
}

export class Kit {
  private parts = new Map<Material, BufferGeometry[]>();
  /** From inches of the present part to metres of the field */
  base = new Matrix4().makeScale(INCH, INCH, INCH);

  put(m: Material, g: BufferGeometry, own?: Matrix4) {
    if (own) g.applyMatrix4(own);
    if (!g.index) g.setIndex([...Array(g.getAttribute("position").count).keys()]);
    lay(g);
    g.applyMatrix4(this.base);
    this.parts.set(m, [...(this.parts.get(m) ?? []), g]);
  }

  /** From one corner to the other one */
  box(m: Material, x0: number, x1: number, y0: number, y1: number, z0: number, z1: number) {
    this.put(m, new BoxGeometry(Math.abs(x1 - x0), Math.abs(y1 - y0), Math.abs(z1 - z0)).translate((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2));
  }

  /** A round bar between two points */
  bar(m: Material, a: P3, b: P3, diameter: number, sides = 14) {
    this.put(m, new CylinderGeometry(diameter / 2, diameter / 2, new Vector3(...a).distanceTo(new Vector3(...b)), sides), this.along(a, b));
  }

  /** A square tube between two points */
  beam(m: Material, a: P3, b: P3, w: number, h = w) {
    this.put(m, new BoxGeometry(w, new Vector3(...a).distanceTo(new Vector3(...b)), h), this.along(a, b));
  }

  private along(a: P3, b: P3) {
    const [from, to] = [new Vector3(...a), new Vector3(...b)];
    const y = to.clone().sub(from).normalize();
    const x = (Math.abs(y.z) > 0.99 ? new Vector3(1, 0, 0) : new Vector3(-y.y, y.x, 0)).normalize();
    return new Matrix4().makeBasis(x, y, new Vector3().crossVectors(x, y)).setPosition(from.add(to).multiplyScalar(0.5));
  }

  /** A round tube along points, with round corners */
  pipe(m: Material, points: readonly P3[], diameter: number, round: number, closed = false) {
    const p = points.map((x) => new Vector3(...x));
    const path = new CurvePath<Vector3>();
    const corner = (i: number) => {
      const [a, b, c] = [p.at((i - 1) % p.length)!, p[i]!, p[(i + 1) % p.length]!];
      const near = (o: Vector3) => b.clone().add(o.clone().sub(b).setLength(Math.min(round, o.distanceTo(b) * 0.49)));
      return new QuadraticBezierCurve3(near(a), b.clone(), near(c));
    };
    let last = p[0]!;
    for (let i = closed ? 0 : 1; i < p.length - (closed ? 0 : 1); i++) {
      const c = corner(i);
      if (!closed || i) path.add(new LineCurve3(last, c.v0));
      path.add(c);
      last = c.v2;
    }
    path.add(new LineCurve3(last, closed ? corner(0).v0 : p.at(-1)!));
    this.put(m, new TubeGeometry(path as never, 12 * p.length, diameter / 2, 10, closed));
  }

  /** A flat shape with a thickness: `side` is the plane of the points, `one` and `two` are along the third axis */
  prism(m: Material, side: "xz" | "yz" | "xy", points: readonly P2[], one: number, two: number, holes: readonly (readonly P2[])[] = []) {
    const [from, to] = [Math.min(one, two), Math.max(one, two)];
    const s = new Shape(points.map(([a, b]) => new Vector2(a, b)));
    s.holes.push(...holes.map((h) => new Path(h.map(([a, b]) => new Vector2(a, b)))));
    const g = new ExtrudeGeometry(s, { depth: to - from, bevelEnabled: false });
    const [x, y, z] = [new Vector3(1, 0, 0), new Vector3(0, 1, 0), new Vector3(0, 0, 1)];
    const turn = new Matrix4();
    if (side === "xz") turn.makeBasis(x, z, y.clone().negate()).setPosition(0, to, 0);
    else if (side === "yz") turn.makeBasis(y, z, x).setPosition(from, 0, 0);
    else turn.setPosition(0, 0, from);
    this.put(m, g, turn);
  }

  /** A thin flat sheet through points in space */
  face(m: Material, points: readonly P3[], holes: readonly (readonly P3[])[] = []) {
    const p = points.map((x) => new Vector3(...x));
    const u = p[1]!.clone().sub(p[0]!).normalize();
    const n = new Vector3().crossVectors(u, p.at(-1)!.clone().sub(p[0]!)).normalize();
    const v = new Vector3().crossVectors(n, u);
    const flat = (q: Vector3) => new Vector2(q.clone().sub(p[0]!).dot(u), q.clone().sub(p[0]!).dot(v));
    const s = new Shape(p.map(flat));
    s.holes.push(...holes.map((h) => new Path(h.map((x) => flat(new Vector3(...x))))));
    this.put(m, new ShapeGeometry(s), new Matrix4().makeBasis(u, v, n).setPosition(p[0]!));
  }

  /** One mesh for each material */
  finish(group: Object3D = new Group()) {
    for (const [m, list] of this.parts) {
      const mesh = new Mesh(mergeGeometries(list)!, m);
      list.forEach((g) => g.dispose());
      dressed(mesh);
      group.add(mesh);
    }
    this.parts.clear();
    return group;
  }
}

/** Shadows and layer of a mesh from its material */
export function dressed<T extends Mesh>(mesh: T): T {
  const { transparent } = mesh.material as Material;
  mesh.castShadow = !transparent;
  mesh.receiveShadow = true;
  if (transparent) mesh.layers.set(CLEAR);
  return mesh;
}

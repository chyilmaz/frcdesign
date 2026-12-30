/** Flights of the pieces in the simulation: their ways, the forces on the newest one, where they were shot, and from where a shot goes in */
import {
  CanvasTexture, CircleGeometry, Color, ConeGeometry, CylinderGeometry, Group, InstancedBufferAttribute, InstancedMesh, type InterleavedBufferAttribute, Matrix4, Mesh, MeshBasicMaterial, PlaneGeometry, Quaternion, SphereGeometry, SRGBColorSpace, Vector3,
} from "three";
import { LineMaterial } from "three/addons/lines/LineMaterial.js";
import { LineSegments2 } from "three/addons/lines/LineSegments2.js";
import { LineSegmentsGeometry } from "three/addons/lines/LineSegmentsGeometry.js";
import type { SimField, SimShot } from "./types";

type Point = [x: number, y: number, z: number, speed: number];

/** Slow is blue and fast is red */
const FAST = 14;
const paint = new Color();
const tone = (speed: number) => paint.setHSL(0.62 * (1 - Math.min(1, speed / FAST)), 0.95, 0.55);

/** Seconds until the way of a piece and the mark at its end are gone */
const LIFE = 1.6;

/** Thick soft lines in one buffer that has always the same size; the oldest pieces of the line make room for new ones */
class Trail {
  readonly lines: LineSegments2;
  private n = 0;
  private readonly born: InstancedBufferAttribute;
  private newest = -1e9;
  private readonly clock = { value: 0 };
  /** Without `life` the line does not fade */
  constructor(private readonly most: number, width: number, opacity: number, private readonly life = 0) {
    const g = new LineSegmentsGeometry();
    g.setPositions(new Float32Array(most * 6));
    g.setColors(new Float32Array(most * 6));
    g.setAttribute("born", (this.born = new InstancedBufferAttribute(new Float32Array(most), 1)));
    const m = new LineMaterial({ linewidth: width, vertexColors: true, transparent: true, opacity, depthWrite: false });
    m.onBeforeCompile = (s) => {
      Object.assign(s.uniforms, { clock: this.clock, life: { value: life || 1e9 } });
      const put = (text: string, at: string, more: string) => text.replace(at, more);
      s.vertexShader = put(s.vertexShader, "void main() {", "attribute float born;\nuniform float clock;\nuniform float life;\nvarying float vLeft;\nvoid main() {\nfloat age = clock - born;\nvLeft = age < 0.0 ? 0.0 : clamp( 1.0 - age / life, 0.0, 1.0 );");
      s.fragmentShader = put(s.fragmentShader, "void main() {", "varying float vLeft;\nvoid main() {\nif ( vLeft <= 0.0 || abs( vUv.y ) > 1.0 ) discard;");
      s.fragmentShader = put(s.fragmentShader, "gl_FragColor = vec4( diffuseColor.rgb, alpha );", "gl_FragColor = vec4( diffuseColor.rgb, alpha * vLeft * vLeft * ( 1.0 - smoothstep( 0.2, 1.0, abs( vUv.x ) ) ) );");
    };
    this.lines = new LineSegments2(g, m);
    this.lines.frustumCulled = false;
    this.lines.renderOrder = 4;
    this.clear();
  }
  clear() {
    this.n = 0;
    this.newest = -1e9;
    this.lines.geometry.instanceCount = 0;
  }
  /** Time of the picture */
  tick(time: number) {
    this.clock.value = time;
    if (this.life && this.n && time - this.newest > this.life) this.clear();
  }
  add(a: Point, b: Point, time = 0) {
    const g = this.lines.geometry;
    const i = this.n++ % this.most;
    const at = i * 6;
    this.born.setX(i, time);
    this.born.needsUpdate = true;
    this.newest = Math.max(this.newest, time);
    const data = (name: string) => (g.attributes[name] as InterleavedBufferAttribute).data;
    const [place, color] = [data("instanceStart"), data("instanceColorStart")];
    (place.array as Float32Array).set([a[0], a[1], a[2], b[0], b[1], b[2]], at);
    for (const [k, p] of [a, b].entries()) tone(p[3]).toArray(color.array as Float32Array, at + 3 * k);
    place.needsUpdate = color.needsUpdate = true;
    g.instanceCount = Math.min(this.n, this.most);
  }
}

const UP = new Vector3(0, 1, 0);
class Arrow {
  readonly group = new Group();
  private readonly shaft: Mesh;
  private readonly head: Mesh;
  constructor(color: number) {
    const m = new MeshBasicMaterial({ color, depthTest: false, transparent: true });
    this.shaft = new Mesh(new CylinderGeometry(0.011, 0.011, 1, 8).translate(0, 0.5, 0), m);
    this.head = new Mesh(new ConeGeometry(0.034, 0.09, 12), m);
    this.shaft.renderOrder = this.head.renderOrder = 7;
    this.group.add(this.shaft, this.head);
  }
  set(at: Vector3, way: Vector3) {
    const long = way.length();
    this.group.visible = long > 0.02;
    if (!this.group.visible) return;
    this.group.position.copy(at);
    this.group.quaternion.setFromUnitVectors(UP, way.clone().divideScalar(long));
    this.shaft.scale.y = long;
    this.head.position.y = long;
  }
}

/** In this order: speed, drag, lift of the spin, weight. The card uses the same colours. */
export const FORCES = [0xffffff, 0xff6a4d, 0x4db8ff, 0xffc93c];
/** Metres on the screen for 1 m/s and for 1 m/s² */
const [PER_SPEED, PER_FORCE] = [0.09, 0.06];
const DOTS = 200;

export class Shots {
  readonly group = new Group();
  path = true;
  forces = false;
  private readonly past = new Trail(3000, 7, 0.6, LIFE);
  private readonly next = new Trail(240, 5, 0.32);
  private readonly arrows = FORCES.map((c) => new Arrow(c));
  private readonly ends = new InstancedMesh(new SphereGeometry(0.05, 16, 10), new MeshBasicMaterial({ transparent: true, opacity: 0.55, depthWrite: false }), 40);
  /** Where and when the last ways ended */
  private marks: { at: Vector3; time: number; color: Color }[] = [];
  private time = 0;
  private readonly from = new InstancedMesh(new CircleGeometry(0.05, 16), new MeshBasicMaterial({ transparent: true, opacity: 0.85, depthWrite: false, polygonOffset: true, polygonOffsetFactor: -3, polygonOffsetUnits: -6 }), DOTS);
  private floor: Mesh | null = null;
  /** Newest point of each piece that flies */
  private readonly last = new Map<number, Point>();
  private done = 0;

  constructor() {
    this.group.add(this.past.lines, this.next.lines, this.ends, this.from, ...this.arrows.map((a) => a.group));
    this.ends.frustumCulled = this.from.frustumCulled = false;
    this.clear();
  }

  clear() {
    this.past.clear();
    this.next.clear();
    this.last.clear();
    this.marks = [];
    this.ends.count = this.from.count = this.done = this.time = 0;
    for (const a of this.arrows) a.group.visible = false;
    this.map([], null);
  }

  /** `map` is on: the places of the shots are part of it */
  show(path: boolean, forces: boolean, map: boolean) {
    [this.path, this.forces] = [path, forces];
    this.past.lines.visible = this.next.lines.visible = this.ends.visible = path;
    this.from.visible = map;
    if (this.floor) this.floor.visible = map;
  }

  /** Lets the old ways fade. `time` is the one of the picture; a jump back in the recording takes them away. */
  tick(time: number) {
    if (time < this.time - 0.5) {
      this.past.clear();
      this.marks = [];
    }
    this.time = time;
    this.past.tick(time);
    if (!this.marks.length && !this.ends.count) return;
    this.marks = this.marks.filter((m) => time - m.time < LIFE).slice(-40);
    this.marks.forEach((m, i) => {
      const left = 1 - Math.max(0, time - m.time) / LIFE;
      // It opens quickly and closes slowly
      const size = time < m.time ? 0 : Math.sqrt(left) * Math.min(1, 0.3 + (time - m.time) * 6);
      this.ends.setMatrixAt(i, new Matrix4().makeScale(size, size, size).setPosition(m.at));
      this.ends.setColorAt(i, m.color);
    });
    this.ends.count = this.marks.length;
    this.ends.instanceMatrix.needsUpdate = true;
    if (this.ends.instanceColor) this.ends.instanceColor.needsUpdate = true;
  }

  /** `time` is the one of the state that brings the points */
  update(shots: SimShot[], ahead: Point[] | undefined, time: number) {
    let flying: SimShot | null = null;
    for (const s of shots) {
      for (const p of s.way) {
        const old = this.last.get(s.id);
        if (old) this.past.add(old, p, time);
        this.last.set(s.id, p);
      }
      if (s.hit === null) flying = s;
      else this.finish(s, time);
    }
    this.next.clear();
    ahead?.forEach((p, i) => i && this.next.add(ahead[i - 1]!, p));
    const at = flying && this.last.get(flying.id);
    this.arrows.forEach((a, i) => {
      a.group.visible = false;
      if (!this.forces || !flying || !at) return;
      const way = i < 3 ? new Vector3(...flying.now[i as 0]) : new Vector3(0, 0, -9.80665);
      a.set(new Vector3(at[0], at[1], at[2]), way.multiplyScalar(i ? PER_FORCE : PER_SPEED));
    });
  }

  private finish(s: SimShot, time: number) {
    const color = new Color(s.hit ? 0x2fd07a : 0xff4b3e);
    const end = this.last.get(s.id);
    if (end) this.marks.push({ at: new Vector3(end[0], end[1], end[2]), time, color });
    const i = this.done % DOTS;
    this.from.setMatrixAt(i, new Matrix4().makeTranslation(s.from[0], s.from[1], 0.012));
    this.from.setColorAt(i, color);
    this.from.count = Math.min(this.done + 1, DOTS);
    this.from.instanceMatrix.needsUpdate = this.from.instanceColor!.needsUpdate = true;
    this.done++;
    this.last.delete(s.id);
  }

  /** Colours the floor: green where the speed can be wrong by some percent and the shot still goes in, red where it must be exact */
  map(rows: number[][], field: SimField | null, alliance = "blue") {
    if (this.floor) {
      ((this.floor.material as MeshBasicMaterial).map as CanvasTexture).dispose();
      (this.floor.material as MeshBasicMaterial).dispose();
      this.floor.geometry.dispose();
      this.floor.removeFromParent();
      this.floor = null;
    }
    const goal = field?.goals.find((g) => g.alliance === alliance);
    if (!field || !goal || !rows.length) return;
    const fine = 20;
    const [w, h] = field.size.map((v) => Math.round(v * fine)) as [number, number];
    const canvas = Object.assign(document.createElement("canvas"), { width: w, height: h });
    const c = canvas.getContext("2d")!;
    const data = c.createImageData(w, h);
    const by = new Map(rows.map((r) => [Math.round(r[0]! * 10), r[4]!]));
    for (let y = 0; y < h; y++)
      for (let x = 0; x < w; x++) {
        const d = Math.hypot((x + 0.5) / fine - goal.at[0], field.size[1] - (y + 0.5) / fine - goal.at[1]);
        const spare = by.get(Math.round(d * 10));
        if (spare === undefined) continue;
        const k = Math.min(1, spare / 4);
        const at = (y * w + x) * 4;
        data.data.set([Math.round(235 - 190 * k), Math.round(70 + 135 * k), 80, 85], at);
      }
    c.putImageData(data, 0, 0);
    const map = Object.assign(new CanvasTexture(canvas), { colorSpace: SRGBColorSpace });
    this.floor = new Mesh(new PlaneGeometry(...field.size), new MeshBasicMaterial({ map, transparent: true, depthWrite: false, polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -5 }));
    this.floor.position.set(field.size[0] / 2, field.size[1] / 2, 0.006);
    this.floor.visible = this.from.visible;
    this.group.add(this.floor);
  }

  /** Numbers for the tests */
  about() {
    return { lines: this.past.lines.geometry.instanceCount, ahead: this.next.lines.geometry.instanceCount, ends: this.ends.count, map: !!this.floor?.visible, arrows: this.arrows.filter((a) => a.group.visible).length };
  }
}

/** The rotation and the place of a group of items as the core sends them */
export const poseOf = (p: number[]) => [new Vector3(p[0], p[1], p[2]), new Quaternion(p[3], p[4], p[5], p[6])] as const;

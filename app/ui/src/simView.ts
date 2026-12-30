/** The picture of the simulation. Units are metres, Z is up and the origin is the blue corner at the scoring table. */
import {
  BoxGeometry, BufferAttribute, BufferGeometry, CanvasTexture, CircleGeometry, Color, CylinderGeometry, DirectionalLight, DoubleSide, ExtrudeGeometry, Fog, Group,
  HemisphereLight, InstancedMesh, Line, LineBasicMaterial, type Material, MathUtils, Matrix4, Mesh, MeshBasicMaterial, MeshStandardMaterial, NeutralToneMapping, type Object3D, PCFSoftShadowMap,
  PerspectiveCamera, PlaneGeometry, PMREMGenerator, Quaternion, Raycaster, RepeatWrapping, Scene, Shape, SphereGeometry, Sprite, SpriteMaterial, SRGBColorSpace, Vector2, Vector3, WebGLRenderer,
} from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { RoomEnvironment } from "three/addons/environments/RoomEnvironment.js";
import { tag } from "./tags";
import { coarse } from "./coarse";
import { poseOf, Shots } from "./shots";
import type { Alliance, Body, SceneData, SimField, SimPoint, SimRole, SimSolid, SimStart, SimState } from "./types";

export type CameraMode = "free" | "follow" | "station" | "top";
export const TEAM: Record<Alliance, number> = { blue: 0x1c63d5, red: 0xd9262f };
/** Large parts of the field are darker than the bumpers, so the robots stand out */
const FIELD: Record<Alliance, number> = { blue: 0x1d4a94, red: 0xa3262c };
/** Width of the numbers at the right side, in pixels */
const HUD = 170;
const [CARPET, DARK, STEEL, HDPE] = [0x6d7178, 0x24272c, 0xaab0b8, 0x3a3e45];

const surface = (color: number | string, roughness = 0.75, metalness = 0, more: object = {}) => new MeshStandardMaterial({ color, roughness, metalness, ...more });
const glass = (color: number, opacity: number) => surface(color, 0.15, 0, { transparent: true, opacity, side: DoubleSide, depthWrite: false });

function picture(w: number, h: number, draw: (c: CanvasRenderingContext2D) => void) {
  const canvas = document.createElement("canvas");
  [canvas.width, canvas.height] = [w, h];
  draw(canvas.getContext("2d")!);
  const map = new CanvasTexture(canvas);
  map.colorSpace = SRGBColorSpace;
  map.anisotropy = 8;
  return map;
}

/** A little uneven, like carpet; the same picture every time */
const carpet = () =>
  picture(256, 256, (c) => {
    const data = c.createImageData(256, 256);
    let n = 7;
    for (let i = 0; i < data.data.length; i += 4) {
      n = (n * 1103515245 + 12345) & 0x7fffffff;
      const v = 226 + ((n >> 16) % 30);
      data.data.set([v, v, v, 255], i);
    }
    c.putImageData(data, 0, 0);
  });

const words = (text: string, color: string, size = 150) =>
  picture(1024, 256, (c) => {
    c.font = `700 ${size}px system-ui`;
    c.textAlign = "center";
    c.textBaseline = "middle";
    c.fillStyle = color;
    c.fillText(text, 512, 132);
  });

/** Material of a field element by its look and its side */
function dress(s: SimSolid): Material {
  if (s.look === "metal") return surface(STEEL, 0.35, 0.8);
  if (s.look === "clear") return glass(0xdfe8f2, 0.28);
  if (s.look === "net") {
    const map = picture(64, 64, (c) => {
      c.strokeStyle = "#15171a";
      c.lineWidth = 7;
      c.strokeRect(0, 0, 64, 64);
    });
    map.wrapS = map.wrapT = RepeatWrapping;
    map.repeat.set(20, 20);
    return new MeshBasicMaterial({ map, transparent: true, depthWrite: false, side: DoubleSide });
  }
  if (s.color) return surface(s.color);
  return s.alliance ? surface(FIELD[s.alliance], 0.7) : surface(HDPE);
}

function solid(s: SimSolid): Object3D {
  const all = new Group();
  const material = dress(s);
  const add = (g: BufferGeometry, m: Material = material) => {
    const mesh = new Mesh(g, m);
    mesh.castShadow = !(m as MeshStandardMaterial).transparent;
    mesh.receiveShadow = true;
    all.add(mesh);
    return mesh;
  };
  if ("box" in s.shape) {
    const [x, y, z] = s.shape.box;
    if (s.look === "net") {
      const net = add(new PlaneGeometry(y, z));
      net.rotation.set(Math.PI / 2, Math.PI / 2, 0);
      net.position.z = z / 2;
      net.castShadow = false;
      for (const k of [-1, 1]) add(new BoxGeometry(0.03, 0.03, z), surface(STEEL, 0.4, 0.7)).position.set(0, (k * y) / 2, z / 2);
      add(new BoxGeometry(0.03, y, 0.03), surface(STEEL, 0.4, 0.7)).position.z = z;
    } else {
      const block = add(new BoxGeometry(x, y, z));
      block.position.z = z / 2;
      // Large blocks are grey panels with coloured edges
      if (s.alliance && x > 1 && z > 1) {
        block.material = surface(0x8b929b, 0.8);
        for (const [i, j] of [[-1, -1], [-1, 1], [1, -1], [1, 1]] as const) add(new BoxGeometry(0.07, 0.07, z)).position.set((i * x) / 2, (j * y) / 2, z / 2);
        for (const k of [0.04, z - 0.04]) for (const j of [-1, 1]) {
          add(new BoxGeometry(x, 0.07, 0.08)).position.set(0, (j * y) / 2, k);
          add(new BoxGeometry(0.07, y, 0.08)).position.set((j * x) / 2, 0, k);
        }
      }
    }
  } else if ("profile" in s.shape) {
    const [points, width] = s.shape.profile;
    const shape = new Shape(points.map(([x, z]) => new Vector2(x, z)));
    const mesh = add(new ExtrudeGeometry(shape, { depth: width, bevelEnabled: false }));
    mesh.rotation.x = Math.PI / 2;
    mesh.position.y = width / 2;
  } else if ("rung" in s.shape) {
    const [d, l] = s.shape.rung;
    add(new CylinderGeometry(d / 2, d / 2, l, 20), surface(STEEL, 0.3, 0.9));
  } else {
    // Six walls with two corners along X, and a rim that can shine
    const [across, rim] = s.shape.hex;
    const high = rim - s.at[2];
    const wall = new CylinderGeometry(across / Math.sqrt(3), across / Math.sqrt(3), high, 6, 1, true);
    const mesh = add(wall, glass(s.alliance ? TEAM[s.alliance] : 0xffffff, 0.45));
    mesh.geometry.rotateY(Math.PI / 2);
    mesh.rotation.x = Math.PI / 2;
    mesh.position.z = high / 2;
  }
  all.position.set(...s.at);
  all.rotation.z = s.yaw;
  all.userData.name = s.name;
  return all;
}

/** Pose without scale */
const place = (o: Object3D, at: Vector3, q: Quaternion) => (o.position.copy(at), o.quaternion.copy(q));

/** What the core sent for one time */
type Snap = { state: SimState; pieces: Float32Array };
const mix = (a: number, b: number, k: number) => a + (b - a) * k;
/** The short way around */
const mixAngle = (a: number, b: number, k: number) => a + (MathUtils.euclideanModulo(b - a + Math.PI, 2 * Math.PI) - Math.PI) * k;

type Bot = { group: Group; wheels: Group[]; arrows: Mesh[]; hook: Group | null };

export class SimView {
  readonly renderer = new WebGLRenderer({ antialias: true, powerPreference: "high-performance" });
  readonly camera = new PerspectiveCamera(50, 1, 0.05, 120);
  readonly controls: OrbitControls;
  mode: CameraMode = "follow";
  arrows = false;
  /** The camera that follows also turns with the robot; without it, ahead is away from the own wall */
  turns = false;
  /** A click on the floor, in metres */
  onFloor: ((x: number, y: number) => void) | null = null;
  frames = 0;

  private scene = new Scene();
  private stage = new Group();
  private path = new Group();
  private sun = new DirectionalLight(0xffffff, 2.6);
  private bots: Bot[] = [];
  private balls: InstancedMesh | null = null;
  private batches: { mesh: InstancedMesh; leaves: number[] }[] = [];
  /** The right button was pressed and released at one place */
  onMenu: (x: number, y: number) => void = () => {};
  private rims: { mesh: Mesh; alliance: Alliance }[] = [];
  /** The parts of the drawing that a mechanism moves */
  private movers: Group[] = [];
  readonly shots = new Shots();
  private field: SimField | null = null;
  private alliance: Alliance = "blue";
  private look = new Vector3();
  private eye = new Vector3();
  private heading = 0;
  private jump = true;
  /** Place of the driver along the wall: the outer station that is nearer to the start */
  private stand = 0;
  /** Width of the panel over the left side; the robot stays in the middle of the free part */
  inset = 0;
  private shift = 0;
  private climber = -1;
  /** Glass and posts over the alliance walls; they are hidden while the camera is behind them */
  private walls: { x: number; upper: Mesh[] }[] = [];
  private down = new Vector2();
  /** Usual time of a picture in seconds, and the pictures since the last change of the resolution */
  private slow = 0.016;
  private since = 0;
  private watch: ResizeObserver;

  constructor(private readonly parent: HTMLElement) {
    const canvas = this.renderer.domElement;
    parent.append(canvas);
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    this.renderer.toneMapping = NeutralToneMapping;
    this.renderer.toneMappingExposure = 0.95;
    this.renderer.shadowMap.enabled = true;
    this.renderer.shadowMap.type = PCFSoftShadowMap;
    this.camera.up.set(0, 0, 1);
    this.controls = new OrbitControls(this.camera, canvas);
    Object.assign(this.controls, { maxPolarAngle: Math.PI * 0.495, minDistance: 0.6, maxDistance: 30, enableDamping: true });
    const maker = new PMREMGenerator(this.renderer);
    this.scene.environment = maker.fromScene(new RoomEnvironment(), 0.04).texture;
    this.scene.environmentIntensity = 0.35;
    maker.dispose();
    this.sun.castShadow = true;
    this.sun.shadow.mapSize.set(2048, 2048);
    this.sun.shadow.bias = -0.0004;
    this.sun.shadow.normalBias = 0.02;
    Object.assign(this.sun.shadow.camera, { left: -9.5, right: 9.5, top: 6.5, bottom: -6.5, near: 1, far: 30 });
    this.scene.add(new HemisphereLight(0xffffff, 0x8d8f96, 1.1), this.sun, this.sun.target, this.stage, this.path, this.shots.group);
    this.watch = new ResizeObserver(() => this.resize());
    this.watch.observe(parent);
    canvas.addEventListener("pointerdown", (e) => this.down.set(e.clientX, e.clientY));
    canvas.addEventListener("pointerup", (e) => (e.button === 2 || (e.button === 0 && e.ctrlKey)) && this.down.distanceTo(new Vector2(e.clientX, e.clientY)) < 4 && this.onMenu(e.clientX, e.clientY));
    canvas.addEventListener("click", (e) => {
      if (!this.onFloor || this.down.distanceTo(new Vector2(e.clientX, e.clientY)) > 5) return;
      const p = this.floor(e.clientX, e.clientY);
      if (p) this.onFloor(p.x, p.y);
    });
    this.resize();
  }

  floor(x: number, y: number): Vector3 | null {
    const r = this.renderer.domElement.getBoundingClientRect();
    const ray = new Raycaster();
    ray.setFromCamera(new Vector2(((x - r.left) / r.width) * 2 - 1, 1 - ((y - r.top) / r.height) * 2), this.camera);
    const k = -ray.ray.origin.z / ray.ray.direction.z;
    if (!this.field || !(k > 0)) return null;
    const p = ray.ray.at(k, new Vector3());
    return p.x > 0 && p.y > 0 && p.x < this.field.size[0] && p.y < this.field.size[1] ? p : null;
  }

  /** Where a point of the field is in the window, for tests and labels */
  onScreen(x: number, y: number, z = 0) {
    const r = this.renderer.domElement.getBoundingClientRect();
    const p = new Vector3(x, y, z).project(this.camera);
    return [r.left + ((p.x + 1) / 2) * r.width, r.top + ((1 - p.y) / 2) * r.height] as const;
  }

  close() {
    this.watch.disconnect();
    this.clear(this.stage);
    this.clear(this.path);
    this.controls.dispose();
    this.renderer.dispose();
    this.renderer.domElement.remove();
  }

  private clear(g: Group) {
    g.traverse((o) => {
      const m = o as Mesh;
      m.geometry?.dispose();
      for (const x of [m.material].flat()) (x as MeshStandardMaterial | undefined)?.map?.dispose(), (x as Material | undefined)?.dispose();
    });
    g.clear();
  }

  /** Builds everything for a new start */
  show(start: SimStart, alliance: Alliance, data: SceneData, bodies: Map<string, Body>) {
    this.clear(this.stage);
    [this.field, this.alliance, this.bots, this.batches, this.rims, this.balls] = [start.field, alliance, [], [], [], null];
    this.shots.clear();
    this.movers = [];
    this.climber = start.robot.mechanisms.findIndex((m) => m.role === "climber");
    this.walls = [];
    this.hall(start.field);
    for (const s of start.field.solids) {
      const o = solid(s);
      this.stage.add(o);
      if ("hex" in s.shape && s.alliance) {
        // The rim of the goal shines while pieces count
        const r = s.shape.hex[0] / Math.sqrt(3);
        const rim = new Mesh(new CylinderGeometry(r + 0.03, r + 0.03, 0.05, 6, 1, true).rotateY(Math.PI / 2).rotateX(Math.PI / 2), new MeshStandardMaterial({ color: 0x111111, emissive: TEAM[s.alliance], emissiveIntensity: 2.5, side: DoubleSide }));
        rim.position.set(s.at[0], s.at[1], s.shape.hex[1]);
        this.stage.add(rim);
        this.rims.push({ mesh: rim, alliance: s.alliance });
      }
    }
    if (start.field.piece && start.state) {
      this.balls = new InstancedMesh(new SphereGeometry(start.field.piece.radius, 20, 14), surface(start.field.piece.color, 0.85), 600);
      this.balls.castShadow = this.balls.receiveShadow = true;
      this.balls.frustumCulled = false;
      this.balls.count = 0;
      this.stage.add(this.balls);
    }
    start.state.robots.forEach((_, i) => {
      const own = i === 0;
      const side = own ? alliance : alliance === "blue" ? "red" : "blue";
      this.bots.push(this.build(start, own && data.leaves.some((l) => !l.hidden && bodies.get(data.shapes[l.shape]?.key ?? "")?.solid), side, data, bodies));
    });
    // The camera is at the robot from the first picture on
    this.bots.forEach(({ group }, i) => place(group, new Vector3(...start.state.robots[i]!.at), new Quaternion(...start.state.robots[i]!.rotation)));
    const [, y] = start.state.robots[0]!.at;
    this.stand = start.field.size[1] * (Math.abs(y / start.field.size[1] - 1 / 6) < Math.abs(y / start.field.size[1] - 5 / 6) ? 1 / 6 : 5 / 6);
    this.jump = true;
  }

  private hall(f: SimField) {
    const [l, w] = f.size;
    const add = (g: BufferGeometry, m: Material, x: number, y: number, z: number, shadow = false) => {
      const mesh = new Mesh(g, m);
      mesh.position.set(x, y, z);
      mesh.receiveShadow = true;
      mesh.castShadow = shadow;
      this.stage.add(mesh);
      return mesh;
    };
    const dark = matchMedia("(prefers-color-scheme: dark)").matches && document.documentElement.dataset.theme !== "light" || document.documentElement.dataset.theme === "dark";
    const [air, ground] = dark ? [0x17191d, 0x1f2226] : [0xbcc5d0, 0x8f97a2];
    this.scene.background = new Color(air);
    this.scene.fog = new Fog(air, 22, 60);
    add(new CircleGeometry(60, 48), surface(ground, 1, 0, { envMapIntensity: 0 }), l / 2, w / 2, -0.012);
    const map = carpet();
    map.wrapS = map.wrapT = RepeatWrapping;
    map.repeat.set(l * 1.5, w * 1.5);
    add(new PlaneGeometry(l, w), surface(CARPET, 1, 0, { map }), l / 2, w / 2, 0);
    for (const s of f.tapes) {
      const color = s.alliance ? TEAM[s.alliance] : 0xf2f2f2;
      add(new PlaneGeometry(s.size[0], s.size[1]), surface(color, 0.8, 0, { polygonOffset: true, polygonOffsetFactor: -1, polygonOffsetUnits: -4 }), s.at[0], s.at[1], 0.002);
    }
    // Guardrails: a bar below, clear plastic and a bar above
    const [side, end, thick] = f.rails;
    for (const y of [-thick / 2, w + thick / 2]) {
      add(new BoxGeometry(l, thick, 0.06), surface(STEEL, 0.4, 0.7), l / 2, y, 0.03, true);
      add(new BoxGeometry(l, thick, 0.05), surface(STEEL, 0.4, 0.7), l / 2, y, side - 0.025, true);
      add(new BoxGeometry(l, 0.01, side - 0.11), glass(0xe9f0f7, 0.22), l / 2, y, side / 2);
      for (let x = 0; x <= l + 0.01; x += l / 8) add(new BoxGeometry(0.05, thick, side), surface(STEEL, 0.4, 0.7), x, y, side / 2, true);
    }
    // Alliance walls with three driver stations; without goals there are no teams
    const teams = f.goals.length > 0;
    for (const a of ["blue", "red"] as const) {
      const x = a === "blue" ? -0.04 : l + 0.04;
      const color = teams ? FIELD[a] : 0x767c85;
      add(new BoxGeometry(0.08, w, 0.94), surface(teams ? color : HDPE, 0.55, 0.1), x, w / 2, 0.47, true);
      const upper = [add(new BoxGeometry(0.02, w, end - 1.0), glass(0xe9f0f7, 0.16), x, w / 2, 0.94 + (end - 1.0) / 2), add(new BoxGeometry(0.08, w, 0.06), surface(STEEL, 0.4, 0.7), x, w / 2, end - 0.03, true)];
      for (let i = 0; i <= 6; i += 2) upper.push(add(new BoxGeometry(0.05, 0.05, end), surface(STEEL, 0.4, 0.7), x, (w * i) / 6, end / 2, true));
      this.walls.push({ x, upper });
      if (!teams) continue;
      for (let i = 0; i < 3; i++) {
        const sign = add(new PlaneGeometry(1.6, 0.4), new MeshBasicMaterial({ map: words(`${a.toUpperCase()} ${i + 1}`, "#fff"), transparent: true }), x + (a === "blue" ? 0.045 : -0.045), (w * (2 * (a === "blue" ? i : 2 - i) + 1)) / 6, 0.62);
        sign.rotation.set(Math.PI / 2, a === "blue" ? Math.PI / 2 : -Math.PI / 2, 0, "XYZ");
        sign.receiveShadow = false;
      }
    }
    for (const t of f.tags) {
      const cells = tag(t.id);
      const map = picture(160, 160, (c) => cells.forEach((row, y) => row.forEach((white, x) => ((c.fillStyle = white ? "#fff" : "#000"), c.fillRect(x * 16, y * 16, 16, 16)))));
      // The size is the one of the black square; the white border is outside
      const mesh = add(new PlaneGeometry(f.tag_size * 1.25, f.tag_size * 1.25), new MeshBasicMaterial({ map, side: DoubleSide }), t.at[0] + Math.cos(t.yaw) * 0.008, t.at[1] + Math.sin(t.yaw) * 0.008, t.at[2]);
      mesh.rotation.set(Math.PI / 2, 0, 0);
      const about = new Quaternion().setFromAxisAngle(new Vector3(0, 0, 1), t.yaw + Math.PI / 2);
      mesh.quaternion.premultiply(about);
      mesh.receiveShadow = false;
      // The plate that carries it; at a wall it is inside of the wall
      const plate = add(new BoxGeometry(0.008, f.tag_size * 1.3, f.tag_size * 1.8), surface(DARK, 0.7), t.at[0] - Math.cos(t.yaw) * 0.006, t.at[1] - Math.sin(t.yaw) * 0.006, t.at[2] - f.tag_size * 0.25, true);
      plate.rotation.z = t.yaw;
    }
    for (const g of f.feeders) {
      // A box with the opening of the feeder, seen from the field
      const back = g.yaw === 0 ? -1 : 1;
      add(new BoxGeometry(0.02, g.width + 0.08, 0.5), surface(DARK), g.at[0] - back * 0.012, g.at[1], g.at[2] + 0.12);
      add(new BoxGeometry(1.1, g.width, 0.02), glass(0xffffff, 0.35), g.at[0] + back * 0.55, g.at[1], g.at[2] + 0.1).rotation.y = back * g.slope;
    }
    this.sun.position.set(l / 2 - 4, w / 2 - 5, 13);
    this.sun.target.position.set(l / 2, w / 2, 0);
  }

  private shapeOf(body: Body): [BufferGeometry, number] {
    const g = new BufferGeometry();
    const { low, high } = body.solid!;
    const radius = Math.hypot(...low.map((v, k) => high[k]! - v)) / 2;
    const { positions, normals, indices } = coarse(body, radius);
    g.setAttribute("position", new BufferAttribute(positions, 3));
    g.setAttribute("normal", new BufferAttribute(normals, 3));
    g.setIndex(new BufferAttribute(indices, 1));
    return [g, radius];
  }

  private build(start: SimStart, drawn: boolean, side: Alliance, data: SceneData, bodies: Map<string, Body>): Bot {
    const r = start.robot;
    const group = new Group();
    const add = (g: BufferGeometry, m: Material, x: number, y: number, z: number) => {
      const mesh = new Mesh(g, m);
      mesh.position.set(x, y, z);
      mesh.castShadow = mesh.receiveShadow = true;
      group.add(mesh);
      return mesh;
    };
    const [fx, fy] = [r.frame[0] / 2, r.frame[1] / 2];
    const wheels: Group[] = [];
    const corners = [[1, 1], [1, -1], [-1, 1], [-1, -1]].map(([x, y]) => [(x! * r.wheel_base) / 2, (y! * r.track_width) / 2] as const);
    if (drawn) {
      const inner = new Group();
      inner.scale.setScalar(0.001);
      inner.position.set(-start.origin_mm[0] / 1000, -start.origin_mm[1] / 1000, -start.origin_mm[2] / 1000);
      group.add(inner);
      // One mesh for each shape and each group that moves, so a moving arm is only one matrix
      const places = new Map<number, Group>([[-1, inner]]);
      for (const g of [...new Set(start.groups)].filter((g) => g >= 0).sort((a, b) => a - b)) {
        places.set(g, (this.movers[g] = new Group()));
        inner.add(this.movers[g]!);
      }
      const sets = new Map<string, number[]>();
      data.leaves.forEach((l, k) => {
        if (l.hidden) return;
        const key = `${l.shape} ${start.groups[k] ?? -1}`;
        sets.get(key)?.push(k) ?? sets.set(key, [k]);
      });
      const shapes = new Map<number, [BufferGeometry, number]>();
      for (const [key, leaves] of sets) {
        const [i, g_] = key.split(" ").map(Number) as [number, number];
        const body = bodies.get(data.shapes[i]!.key ?? "");
        if (!body?.solid) continue;
        const known = shapes.get(i);
        const [g, radius] = known ?? this.shapeOf(body);
        if (!known) shapes.set(i, [g, radius]);
        const mesh = new InstancedMesh(g, surface(0xffffff, 0.45, 0.25), leaves.length);
        // The shadows of screws and other small items cannot be seen on the field, and each one is drawn a second time
        mesh.castShadow = radius > 40;
        mesh.receiveShadow = true;
        mesh.frustumCulled = false;
        leaves.forEach((k, n) => (mesh.setMatrixAt(n, new Matrix4().fromArray(data.leaves[k]!.matrix)), mesh.setColorAt(n, new Color(data.leaves[k]!.bumper ? TEAM[side] : data.leaves[k]!.color))));
        places.get(g_)!.add(mesh);
        this.batches.push({ mesh, leaves });
      }
      if (start.robot.capacity > 0) {
        // The pieces need their space to be seen
        const [low, high] = start.space;
        const size = low.map((v, i) => high[i]! - v);
        const box = new Mesh(new BoxGeometry(...(size as [number, number, number])), glass(0xcfe0f2, 0.1));
        box.position.set(...(low.map((v, i) => v + size[i]! / 2) as [number, number, number]));
        group.add(box);
      }
    } else {
      // A plain robot: frame of tubes, plate, wheels, and what the roles need
      const tube = surface(STEEL, 0.4, 0.6);
      const z = r.clearance + 0.0254;
      for (const s of [-1, 1]) {
        add(new BoxGeometry(r.frame[0], 0.0254, 0.0508), tube, 0, s * (fy - 0.0127), z);
        add(new BoxGeometry(0.0254, r.frame[1], 0.0508), tube, s * (fx - 0.0127), 0, z);
      }
      add(new BoxGeometry(r.frame[0] - 0.05, r.frame[1] - 0.05, 0.006), surface(DARK, 0.5), 0, 0, r.clearance + 0.003);
      for (const [x, y] of corners) {
        const g = new Group();
        const spin = new Group();
        const tyre = new Mesh(new CylinderGeometry(r.wheel_radius, r.wheel_radius, 0.038, 28), surface(0x16181b, 0.9));
        const rim = new Mesh(new CylinderGeometry(r.wheel_radius * 0.6, r.wheel_radius * 0.6, 0.042, 6), surface(STEEL, 0.4, 0.6));
        tyre.castShadow = true;
        spin.add(tyre, rim);
        g.add(spin);
        g.position.set(x, y, r.wheel_radius);
        group.add(g);
        wheels.push(g);
      }
    }
    // Mechanisms that are not in the drawing, as simple blocks
    // The drawing of a complete robot has them already, only without joints
    const complete = drawn && data.leaves.length > 300;
    const lent = (role: SimRole) => !drawn || (!complete && start.lent.includes(role));
    if (lent("shooter") || (lent("intake") && r.intake)) {
      const tube = surface(STEEL, 0.4, 0.6);
      for (const s of [-1, 1]) add(new BoxGeometry(0.03, 0.03, r.height - r.clearance), tube, -0.1, s * (fy - 0.06), (r.height + r.clearance) / 2);
      add(new BoxGeometry(0.03, r.frame[1] - 0.09, 0.03), tube, -0.1, 0, r.height - 0.015);
      const [hx, hy, hz] = [r.frame[0] * 0.8, r.frame[1] * 0.84, Math.max(0.12, r.height - 0.26)];
      if (r.capacity && !drawn) add(new BoxGeometry(hx, hy, hz), glass(0xcfe0f2, 0.2), 0, 0, 0.17 + hz / 2).castShadow = false;
    }
    if (r.shooter && lent("shooter")) add(new BoxGeometry(0.2, 0.36, 0.14), surface(DARK, 0.4), r.shooter.exit[0], r.shooter.exit[1], r.shooter.exit[2] - 0.08);
    if (r.intake && lent("intake")) {
      // A roller in front of the bumpers on two arms
      const g = new Group();
      const roller = new Mesh(new CylinderGeometry(0.03, 0.03, r.intake.width, 20), surface(0x2e9e5b, 0.6));
      const out = (r.intake.side === "left" || r.intake.side === "right" ? fy : fx) + r.bumper + r.intake.reach * 0.7;
      roller.position.set(out, 0, 0.16);
      g.add(roller);
      for (const s of [-1, 1]) {
        const arm = new Mesh(new BoxGeometry(out - 0.15, 0.012, 0.03), surface(DARK, 0.4));
        arm.position.set((out + 0.15) / 2, (s * r.intake.width) / 2, 0.2);
        arm.rotation.y = 0.12;
        g.add(arm);
      }
      g.rotation.z = { front: 0, left: Math.PI / 2, back: Math.PI, right: -Math.PI / 2 }[r.intake.side];
      g.traverse((o) => (o.castShadow = true));
      group.add(g);
    }
    let hook: Group | null = null;
    if (r.hook && lent("climber")) {
      const tube = surface(STEEL, 0.4, 0.6);
      hook = new Group();
      for (const s of [-1, 1]) {
        add(new BoxGeometry(0.04, 0.03, r.hook.at[1] - 0.1), tube, fx - 0.03, (s * r.hook.width) / 2, (r.hook.at[1] + 0.1) / 2);
        const post = new Mesh(new BoxGeometry(0.025, 0.02, 0.5), tube);
        post.position.set(fx - 0.03, (s * r.hook.width) / 2, r.hook.at[1] - 0.24);
        const top = new Mesh(new BoxGeometry(r.hook.at[0] - fx + 0.07, 0.02, 0.02), surface(0xd08a1e, 0.5));
        top.position.set((r.hook.at[0] + fx) / 2, (s * r.hook.width) / 2, r.hook.at[1] + 0.015);
        hook.add(post, top);
      }
      hook.traverse((o) => (o.castShadow = true));
      group.add(hook);
    }
    if (r.bumper > 0) {
      const [low, high] = r.bumper_z;
      const pad = surface(TEAM[side], 0.9);
      const z = (low + high) / 2;
      for (const s of [-1, 1]) {
        add(new BoxGeometry(r.frame[0] + 2 * r.bumper, r.bumper, high - low), pad, 0, s * (fy + r.bumper / 2), z);
        add(new BoxGeometry(r.bumper, r.frame[1], high - low), pad, s * (fx + r.bumper / 2), 0, z);
      }
      const front = add(new PlaneGeometry(0.5, 0.125), new MeshBasicMaterial({ map: words("FRC", "#fff", 190), transparent: true, polygonOffset: true, polygonOffsetFactor: -2 }), 0, -fy - r.bumper - 0.001, z);
      front.rotation.x = Math.PI / 2;
      const back = add(front.geometry, front.material, 0, fy + r.bumper + 0.001, z);
      back.rotation.set(Math.PI / 2, Math.PI, 0);
      front.castShadow = back.castShadow = false;
    }
    // Arrows of the wheels on the floor: direction, speed and slip
    const shape = new Shape([[0, -0.012], [0.8, -0.012], [0.8, -0.035], [1, 0], [0.8, 0.035], [0.8, 0.012], [0, 0.012]].map(([x, y]) => new Vector2(x, y)));
    const arrows = corners.map(([x, y]) => {
      const m = new Mesh(new ExtrudeGeometry(shape, { depth: 0.002, bevelEnabled: false }), new MeshBasicMaterial({ color: 0x35d07f, depthTest: false, transparent: true, opacity: 0.9 }));
      m.position.set(x, y, 0.02);
      m.renderOrder = 5;
      group.add(m);
      return m;
    });
    this.stage.add(group);
    return { group, wheels, arrows, hook };
  }

  /** Shows a state at once, for a new start and for the recording */
  update(state: SimState, pieces: Float32Array) {
    this.snaps = [];
    this.feed(state, pieces);
    this.show_(this.snaps[0]!, this.snaps[0]!, 1);
  }

  /** A new state. The picture gets there with the time, see [`at`]. */
  feed(state: SimState, pieces: Float32Array) {
    const last = this.snaps.at(-1);
    if (last && (state.t < last.state.t || state.t > last.state.t + 0.4)) this.snaps = [];
    if (last?.state.t === state.t) this.snaps.pop();
    this.snaps.push({ state, pieces });
    if (state.shots) this.shots.update(state.shots, state.way_ahead);
  }

  /** Time of the newest state */
  get newest() {
    return this.snaps.at(-1)?.state.t ?? 0;
  }

  /** Moves everything to where it is at a time: between two states, so each picture is a new one at any number of pictures in a second */
  at(time: number) {
    while (this.snaps.length > 2 && this.snaps[1]!.state.t <= time) this.snaps.shift();
    const [a, b] = [this.snaps[0], this.snaps[1] ?? this.snaps[0]];
    if (!a || !b) return;
    const long = b.state.t - a.state.t;
    this.show_(a, b, long > 0 ? MathUtils.clamp((time - a.state.t) / long, 0, 1) : 1);
  }
  private snaps: Snap[] = [];

  private show_({ state: old, pieces: from }: Snap, { state: s, pieces }: Snap, part: number) {
    const [p, p2, q, q2] = [new Vector3(), new Vector3(), new Quaternion(), new Quaternion()];
    s.robots.forEach((r, i) => {
      const bot = this.bots[i];
      const was = old.robots[i];
      if (!bot || !was) return;
      place(bot.group, p.set(...was.at).lerp(p2.set(...r.at), part), q.set(...was.rotation).slerp(q2.set(...r.rotation), part));
      if (bot.hook && i === 0) bot.hook.position.z = this.climber < 0 ? 0 : mix(old.mechanisms[this.climber]!.at, s.mechanisms[this.climber]!.at, part);
      r.wheels.forEach(([to, turned], k) => {
        const w = bot.wheels[k];
        const angle = mixAngle(was.wheels[k]![0], to, part);
        if (w) (w.rotation.z = angle), (w.children[0]!.rotation.y = mix(was.wheels[k]![1], turned, part) % (2 * Math.PI));
        const a = bot.arrows[k]!;
        const speed = i === 0 ? s.wheels[k]!.speed : 0;
        a.visible = this.arrows && Math.abs(speed) > 0.05;
        a.rotation.z = angle + (speed < 0 ? Math.PI : 0);
        a.scale.set(Math.abs(speed) * 0.2, 1.4, 1);
        (a.material as MeshBasicMaterial).color.set(i === 0 && s.wheels[k]!.slips ? 0xff4b3e : 0x35d07f);
      });
    });
    if (this.balls) {
      const n = Math.min(600, pieces.length / 3);
      const m = this.balls.instanceMatrix.array as Float32Array;
      // A piece that is suddenly somewhere else, for example out of the goal, does not fly there
      const far = 0.2 + 30 * (s.t - old.t);
      for (let i = 0; i < n; i++) {
        const [x, y, z] = [pieces[i * 3]!, pieces[i * 3 + 1]!, pieces[i * 3 + 2]!];
        const [dx, dy, dz] = [x - (from[i * 3] ?? x), y - (from[i * 3 + 1] ?? y), z - (from[i * 3 + 2] ?? z)];
        const back = Math.abs(dx) + Math.abs(dy) + Math.abs(dz) > far ? 0 : 1 - part;
        m[i * 16] = m[i * 16 + 5] = m[i * 16 + 10] = m[i * 16 + 15] = 1;
        [m[i * 16 + 12], m[i * 16 + 13], m[i * 16 + 14]] = [x - dx * back, y - dy * back, z - dz * back];
      }
      this.balls.count = n;
      this.balls.instanceMatrix.needsUpdate = true;
    }
    s.moved.forEach((to, i) => {
      if (!this.movers[i]) return;
      const [[at, turn], [at0, turn0]] = [poseOf(to), poseOf(old.moved[i] ?? to)];
      // Between two far angles the straight way would leave the axis, and a fast wheel looks the same without it
      if (turn0.angleTo(turn) < 0.2) (at.lerpVectors(at0, at, part), turn.slerpQuaternions(turn0, turn, part));
      place(this.movers[i]!, at, turn);
    });
    for (const r of this.rims) (r.mesh.material as MeshStandardMaterial).emissiveIntensity = s.active[r.alliance === "blue" ? 0 : 1] ? 2.5 : 0;
  }

  /** Heights of the drawn items above the origin of the drawing in mm, for the tests */
  heights() {
    return this.batches.flatMap(({ mesh, leaves }) => {
      const up = mesh.parent!;
      const at = new Matrix4();
      up.updateMatrix();
      return leaves.map((_, i) => (mesh.getMatrixAt(i, at), at.premultiply(up.matrix.clone().makeRotationFromQuaternion(up.quaternion).setPosition(this.movers.includes(up as Group) ? up.position : new Vector3())).elements[14]!));
    });
  }

  /** The points of the autonomous drive */
  points(from: readonly [number, number] | null, points: SimPoint[], next: number) {
    this.clear(this.path);
    if (!from || !points.length) return;
    const line = [from, ...points.map((p) => [p.x, p.y] as const)].map(([x, y]) => new Vector3(x, y, 0.03));
    this.path.add(new Line(new BufferGeometry().setFromPoints(line), new LineBasicMaterial({ color: 0xffd84a })));
    const color = { none: "#ffd84a", stop: "#ffffff", intake: "#35d07f", shoot: "#ff7a45" };
    points.forEach((p, i) => {
      const map = picture(128, 128, (c) => {
        c.fillStyle = color[p.act];
        c.globalAlpha = i < next ? 0.4 : 1;
        c.beginPath();
        c.arc(64, 64, 58, 0, 7);
        c.fill();
        c.fillStyle = "#16181b";
        c.font = "700 72px system-ui";
        c.textAlign = "center";
        c.textBaseline = "middle";
        c.fillText(String(i + 1), 64, 69);
      });
      const s = new Sprite(new SpriteMaterial({ map, depthTest: false }));
      s.position.set(p.x, p.y, 0.16);
      s.scale.setScalar(0.28);
      s.renderOrder = 6;
      this.path.add(s);
    });
  }

  watchFrom(mode: CameraMode) {
    [this.mode, this.jump] = [mode, true];
  }

  /** Moves the camera and draws. `seconds` since the last picture. */
  draw(seconds: number) {
    this.keepUp(seconds);
    const [f, bot] = [this.field, this.bots[0]];
    if (f && bot) {
      const at = bot.group.position;
      const ahead = new Vector3(1, 0, 0).applyQuaternion(bot.group.quaternion);
      const yaw = Math.atan2(ahead.y, ahead.x);
      const soft = this.jump ? 1 : 1 - Math.exp(-seconds * 6);
      const flip = this.alliance === "red" ? -1 : 1;
      this.controls.enabled = this.mode === "free";
      this.camera.fov = this.mode === "station" ? 58 : this.mode === "top" ? 40 : 50;
      if (this.mode === "follow") {
        const way = this.turns ? yaw : flip > 0 ? 0 : Math.PI;
        if (this.jump) this.heading = way;
        this.heading += (MathUtils.euclideanModulo(way - this.heading + Math.PI, 2 * Math.PI) - Math.PI) * soft * 0.35;
        this.eye.lerp(new Vector3(at.x - Math.cos(this.heading) * 3.2, at.y - Math.sin(this.heading) * 3.2, at.z + 2), soft);
        this.look.lerp(new Vector3(at.x + Math.cos(this.heading) * 0.9, at.y + Math.sin(this.heading) * 0.9, at.z + 0.35), soft);
      } else if (this.mode === "station") {
        // The eyes of a driver behind the own wall, who looks at the robot
        this.eye.set(flip > 0 ? -0.4 : f.size[0] + 0.4, this.stand, 1.62);
        this.look.lerp(new Vector3(MathUtils.lerp(f.size[0] / 2, at.x, 0.35), MathUtils.lerp(f.size[1] / 2, at.y, 0.45), 0.2), soft);
      } else if (this.mode === "top") {
        // The panel and the numbers at the right cover a part of the picture
        const part = 1 - (this.inset + HUD) / this.parent.clientWidth;
        const high = Math.max(f.size[1] / 2, f.size[0] / 2 / this.camera.aspect / Math.max(0.4, part)) / Math.tan(MathUtils.degToRad(20)) * 1.12;
        this.eye.set(f.size[0] / 2, f.size[1] / 2 - 0.02 * flip, high);
        this.look.set(f.size[0] / 2, f.size[1] / 2, 0);
      } else if (this.jump) {
        this.controls.target.copy(at).setZ(0.3);
        this.camera.position.set(at.x - 3.6 * flip, at.y - 3.2, 2.8);
      }
      if (this.mode === "free") this.controls.update(seconds);
      else {
        this.camera.position.copy(this.eye);
        this.camera.lookAt(this.look);
      }
      const { clientWidth: w, clientHeight: h } = this.parent;
      const to = (this.inset - (this.mode === "top" ? HUD : 0)) / 2;
      this.shift += (to - this.shift) * soft;
      this.camera.setViewOffset(w, h, -this.shift, 0, w, h);
      this.jump = false;
    }
    for (const { x, upper } of this.walls) for (const m of upper) m.visible = x < 1 ? this.camera.position.x > x + 0.1 : this.camera.position.x < x - 0.1;
    this.frames++;
    this.renderer.render(this.scene, this.camera);
  }

  /** Fewer pixels when the graphics card does not reach a smooth picture; a slow picture is worse than a soft one */
  private keepUp(seconds: number) {
    this.slow += (seconds - this.slow) * 0.03;
    const ratio = this.renderer.getPixelRatio();
    if (++this.since < 90 || this.slow < 0.0185 || ratio <= 1) return;
    [this.since, this.slow] = [0, 0.016];
    this.renderer.setPixelRatio(Math.max(1, ratio - 0.25));
  }

  private resize() {
    const { clientWidth: w, clientHeight: h } = this.parent;
    if (!w || !h) return;
    this.camera.aspect = w / h;
    this.renderer.setSize(w, h);
    this.draw(0);
  }
}

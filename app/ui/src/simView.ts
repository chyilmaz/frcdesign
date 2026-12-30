/** The picture of the simulation. Units are metres, Z is up and the origin is the blue corner at the scoring table. */
import {
  BoxGeometry, BufferGeometry, Color, CylinderGeometry, DirectionalLight, ExtrudeGeometry, Fog, Group, HemisphereLight, InstancedBufferAttribute, InstancedMesh, Line, LineBasicMaterial,
  type Material, MathUtils, Matrix4, Mesh, MeshBasicMaterial, MeshStandardMaterial, NeutralToneMapping, type Object3D, PCFSoftShadowMap, PerspectiveCamera, PlaneGeometry, PMREMGenerator,
  Quaternion, Raycaster, Scene, Shape, SphereGeometry, Sprite, SpriteMaterial, Vector2, Vector3, WebGLRenderer,
} from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { RoomEnvironment } from "three/addons/environments/RoomEnvironment.js";
import { build, type Built, glass, picture, surface, TEAM } from "./simField";
import { geometry, surface as painted } from "./stage";
import { poseOf, Shots } from "./shots";
import type { Alliance, Body, SceneData, SimField, SimPoint, SimRole, SimStart, SimState } from "./types";

export type CameraMode = "free" | "follow" | "station" | "top";
/** Width of the numbers at the right side, in pixels */
const HUD = 170;
const [DARK, STEEL] = [0x24272c, 0xaab0b8];

const words = (text: string, color: string, size = 150) =>
  picture(1024, 256, (c) => {
    c.font = `700 ${size}px system-ui`;
    c.textAlign = "center";
    c.textBaseline = "middle";
    c.fillStyle = color;
    c.fillText(text, 512, 132);
  });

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
  private lights: Built["lights"] | null = null;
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
  private walls: Built["walls"] = [];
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
    this.air();
    this.reflections();
    this.scene.environmentIntensity = 0.35;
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
    canvas.addEventListener("wheel", this.wheel, { passive: false });
    canvas.addEventListener("pointerdown", (e) => e.pointerType === "touch" && this.touches.set(e.pointerId, [e.clientX, e.clientY]));
    canvas.addEventListener("pointermove", this.pinch);
    for (const name of ["pointerup", "pointercancel"] as const) canvas.addEventListener(name, (e) => this.touches.delete(e.pointerId));
    // The graphics card can take everything away, for example after the computer slept
    canvas.addEventListener("webglcontextrestored", () => (this.reflections(), this.onRestored()));
    this.resize();
  }

  /** The picture can be made again after the graphics card lost it */
  onRestored: () => void = () => {};

  /** Colour of the air behind the field */
  private air() {
    const dark = (matchMedia("(prefers-color-scheme: dark)").matches && document.documentElement.dataset.theme !== "light") || document.documentElement.dataset.theme === "dark";
    const air = dark ? 0x17191d : 0xbcc5d0;
    this.scene.background = new Color(air);
    this.scene.fog = new Fog(air, 22, 60);
    return dark;
  }

  private reflections() {
    this.scene.environment?.dispose();
    const maker = new PMREMGenerator(this.renderer);
    this.scene.environment = maker.fromScene(new RoomEnvironment(), 0.04).texture;
    maker.dispose();
  }

  /** Distance of the cameras that the program moves; 1 is the usual one */
  private zooms: Record<CameraMode, number> = { follow: 1, station: 1, top: 1, free: 1 };
  private touches = new Map<number, [number, number]>();
  zoomBy(k: number) {
    const [low, high] = { follow: [0.35, 5], station: [0.35, 1.5], top: [0.25, 1.6], free: [1, 1] }[this.mode] as [number, number];
    this.zooms[this.mode] = MathUtils.clamp(this.zooms[this.mode] * k, low, high);
  }
  private wheel = (e: WheelEvent) => {
    if (this.mode === "free") return;
    e.preventDefault();
    const way = e.deltaY * [1, 16, 100][e.deltaMode]!;
    // Two fingers that spread on a trackpad come as a wheel with small steps
    this.zoomBy(Math.exp(MathUtils.clamp(way, -150, 150) * (e.ctrlKey ? 0.01 : 0.0016)));
  };
  private pinch = (e: PointerEvent) => {
    if (!this.touches.has(e.pointerId)) return;
    const long = () => { const [a, b] = [...this.touches.values()]; return a && b ? Math.hypot(a[0] - b[0], a[1] - b[1]) : 0; };
    const old = long();
    this.touches.set(e.pointerId, [e.clientX, e.clientY]);
    if (this.mode !== "free" && old > 10 && long() > 10) this.zoomBy(old / long());
  };

  /** The graphics card gets everything before the first picture, so the window does not stand still while it is shown */
  async warm() {
    this.waits = true;
    try {
      await Promise.race([this.renderer.compileAsync(this.scene, this.camera), new Promise((r) => setTimeout(r, 4000))]);
    } finally {
      this.waits = false;
    }
  }
  private waits = false;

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
    [this.field, this.alliance, this.bots, this.batches, this.balls] = [start.field, alliance, [], [], null];
    this.shots.clear();
    this.movers = [];
    this.climber = start.robot.mechanisms.findIndex((m) => m.role === "climber");
    const dark = this.air();
    const built = build(start.field, dark);
    this.stage.add(built.group);
    [this.lights, this.walls] = [built.lights, built.walls];
    const [l, w] = start.field.size;
    this.sun.position.set(l / 2 - 4, w / 2 - 5, 13);
    this.sun.target.position.set(l / 2, w / 2, 0);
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

  /** The coarsest mesh of a body that looks the same some metres away, with the colours of its faces */
  private shapeOf(body: Body): [BufferGeometry, number] {
    const { levels } = geometry(body);
    const { g } = levels.filter((l) => l.error <= 1).at(-1)!;
    return [g, g.boundingSphere!.radius];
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
      const [material, clear] = [painted(), painted(true)];
      for (const [key, leaves] of sets) {
        const [i, g_] = key.split(" ").map(Number) as [number, number];
        const body = bodies.get(data.shapes[i]!.key ?? "");
        if (!body?.solid) continue;
        const known = shapes.get(i);
        const [g, radius] = known ?? this.shapeOf(body);
        if (!known) shapes.set(i, [g, radius]);
        const own = new BufferGeometry();
        for (const name of ["position", "normal", "paint"]) own.setAttribute(name, g.getAttribute(name));
        own.setIndex(g.index);
        const base = new Float32Array(leaves.length * 3);
        leaves.forEach((k, n) => new Color(data.leaves[k]!.bumper ? TEAM[side] : data.leaves[k]!.color).toArray(base, n * 3));
        own.setAttribute("base", new InstancedBufferAttribute(base, 3));
        own.setAttribute("tint", new InstancedBufferAttribute(new Float32Array(leaves.length * 4), 4));
        const mesh = new InstancedMesh(own, data.shapes[i]!.glass ? clear : material, leaves.length);
        // The shadows of screws and other small items cannot be seen on the field, and each one is drawn a second time
        mesh.castShadow = radius > 40 && !data.shapes[i]!.glass;
        mesh.receiveShadow = true;
        mesh.frustumCulled = false;
        leaves.forEach((k, n) => mesh.setMatrixAt(n, new Matrix4().fromArray(data.leaves[k]!.matrix)));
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
    if (r.bumper > 0 && !start.bumpers) {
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
    if (state.shots) this.shots.update(state.shots, state.way_ahead, state.t);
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
    this.shots.tick(mix(old.t, s.t, part));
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
    if (this.lights) for (const [i, a] of (["blue", "red"] as const).entries()) this.lights[a].emissiveIntensity = s.active[i] ? 2.5 : 0;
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
    if (this.waits) return;
    this.keepUp(seconds);
    const [f, bot] = [this.field, this.bots[0]];
    if (f && bot) {
      const at = bot.group.position;
      const ahead = new Vector3(1, 0, 0).applyQuaternion(bot.group.quaternion);
      const yaw = Math.atan2(ahead.y, ahead.x);
      const soft = this.jump ? 1 : 1 - Math.exp(-seconds * 6);
      const flip = this.alliance === "red" ? -1 : 1;
      this.controls.enabled = this.mode === "free";
      const zoom = this.zooms[this.mode];
      this.camera.fov = this.mode === "station" ? 58 * zoom : this.mode === "top" ? 40 : 50;
      if (this.mode === "follow") {
        const way = this.turns ? yaw : flip > 0 ? 0 : Math.PI;
        if (this.jump) this.heading = way;
        this.heading += (MathUtils.euclideanModulo(way - this.heading + Math.PI, 2 * Math.PI) - Math.PI) * soft * 0.35;
        this.eye.lerp(new Vector3(at.x - Math.cos(this.heading) * 3.2 * zoom, at.y - Math.sin(this.heading) * 3.2 * zoom, at.z + 0.35 + 1.65 * zoom), soft);
        this.look.lerp(new Vector3(at.x + Math.cos(this.heading) * 0.9, at.y + Math.sin(this.heading) * 0.9, at.z + 0.35), soft);
      } else if (this.mode === "station") {
        // The eyes of a driver behind the own wall, who looks at the robot
        this.eye.set(flip > 0 ? -0.4 : f.size[0] + 0.4, this.stand, 1.62);
        this.look.lerp(new Vector3(MathUtils.lerp(f.size[0] / 2, at.x, 0.35), MathUtils.lerp(f.size[1] / 2, at.y, 0.45), 0.2), soft);
      } else if (this.mode === "top") {
        // The panel and the numbers at the right cover a part of the picture
        const part = 1 - (this.inset + HUD) / this.parent.clientWidth;
        const high = Math.max(f.size[1] / 2, f.size[0] / 2 / this.camera.aspect / Math.max(0.4, part)) / Math.tan(MathUtils.degToRad(20)) * 1.12 * zoom;
        // Near the floor it looks at the robot
        const near = MathUtils.clamp((1 - zoom) * 2.5, 0, 1);
        const [x, y] = [MathUtils.lerp(f.size[0] / 2, at.x, near), MathUtils.lerp(f.size[1] / 2, at.y, near)];
        this.eye.set(x, y - 0.02 * flip, high);
        this.look.set(x, y, 0);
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
    for (const { x, upper } of this.walls) upper.visible = x < 1 ? this.camera.position.x > x + 0.1 : this.camera.position.x < x - 0.1;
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

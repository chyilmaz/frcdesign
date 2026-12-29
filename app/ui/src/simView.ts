/** The picture of the simulation. Units are metres, Z is up and the origin is the blue corner at the scoring table. */
import {
  BoxGeometry, BufferGeometry, Color, CylinderGeometry, DirectionalLight, ExtrudeGeometry, Fog, type Frustum, Group, HemisphereLight, InstancedMesh, Line, LineBasicMaterial, LineDashedMaterial,
  type Material, MathUtils, Matrix4, Mesh, MeshBasicMaterial, MeshStandardMaterial, NeutralToneMapping, type Object3D, PCFShadowMap, PerspectiveCamera, PlaneGeometry, PMREMGenerator, Quaternion,
  Raycaster, Scene, Shape, SphereGeometry, Sprite, SpriteMaterial, Vector2, Vector3, WebGLRenderer, type WebGLRenderTarget,
} from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { RoomEnvironment } from "three/addons/environments/RoomEnvironment.js";
import { Arena, TEAM } from "./field/arena";
import { CLEAR, dice, picture, sheet, surface } from "./field/kit";
import { chosen, type Level, Pace, type Quality } from "./field/look";
import { Batch, edgeMaterial, geometry, Occlusion, surface as painted } from "./stage";
import type { Alliance, Body, SceneData, SimField, SimLook, SimPoint, SimRobot, SimRole, SimStart, SimState } from "./types";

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

/** Foam ball with the small print of its maker as two dark lines, so that one sees it roll */
const foam = () =>
  picture(256, 128, (c) => {
    const next = dice(5);
    c.fillStyle = "#fff";
    c.fillRect(0, 0, 256, 128);
    for (let i = 0; i < 700; i++) {
      c.fillStyle = `rgb(120 90 0 / ${next() * 0.12})`;
      c.fillRect(next() * 256, next() * 128, 2, 2);
    }
    c.fillStyle = "rgb(40 34 10 / 0.8)";
    for (const x of [40, 168]) for (const y of [58, 66]) c.fillRect(x, y, 26, 3);
  });

/** Pose without scale */
const place = (o: Object3D, at: Vector3, q: Quaternion) => (o.position.copy(at), o.quaternion.copy(q));

/** Every part is seen */
const ALL = { intersectsSphere: () => true } as unknown as Frustum;

type Bot = { group: Group; wheels: Group[]; arrows: Mesh[]; hook: Group | null };

export class SimView {
  readonly renderer = new WebGLRenderer({ antialias: true, powerPreference: "high-performance", preserveDrawingBuffer: true });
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
  private sun = new DirectionalLight(0xfffaf2, 1.9);
  private sky = new HemisphereLight(0xffffff, 0x77797e, 0.55);
  private arena: Arena | null = null;
  private maker: PMREMGenerator;
  private room: WebGLRenderTarget;
  private mirror: WebGLRenderTarget | null = null;
  private occlusion: Occlusion | null = null;
  private pace = new Pace();
  private quality: Quality;
  /** The level that the automatic choice has now */
  level: Level = "high";
  onLevel: ((level: Level) => void) | null = null;
  private bots: Bot[] = [];
  private balls: InstancedMesh | null = null;
  /** Turn and last place of each piece: the pieces roll on the carpet and keep their spin in the air */
  private rolls: { q: Quaternion; at: Vector3; axis: Vector3; angle: number }[] = [];
  private batches: Batch[] = [];
  private inner = new Group();
  /** Finish of the drawn robot; its edges are not drawn */
  private readonly finish = painted();
  private readonly edges = edgeMaterial();
  private arc = new Line(new BufferGeometry(), new LineDashedMaterial({ color: 0xffd84a, dashSize: 0.12, gapSize: 0.08 }));
  private field: SimField | null = null;
  private robot: SimRobot | null = null;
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
  private down = new Vector2();
  private watch: ResizeObserver;

  constructor(private readonly parent: HTMLElement, private look_: SimLook) {
    this.quality = chosen(look_, this.level);
    const canvas = this.renderer.domElement;
    parent.append(canvas);
    this.renderer.toneMapping = NeutralToneMapping;
    this.renderer.toneMappingExposure = 1.3;
    this.renderer.shadowMap.type = PCFShadowMap;
    this.camera.up.set(0, 0, 1);
    this.camera.layers.enable(CLEAR);
    this.controls = new OrbitControls(this.camera, canvas);
    Object.assign(this.controls, { maxPolarAngle: Math.PI * 0.495, minDistance: 0.6, maxDistance: 30, enableDamping: true });
    this.maker = new PMREMGenerator(this.renderer);
    this.room = this.maker.fromScene(new RoomEnvironment(), 0.04);
    this.sun.shadow.bias = -0.0002;
    this.sun.shadow.normalBias = 0.012;
    this.sun.shadow.radius = 4;
    Object.assign(this.sun.shadow.camera, { left: -9.6, right: 9.6, top: 6.6, bottom: -6.6, near: 1, far: 30 });
    this.arc.frustumCulled = false;
    this.scene.add(this.sky, this.sun, this.sun.target, this.stage, this.path, this.arc);
    this.watch = new ResizeObserver(() => this.resize());
    this.watch.observe(parent);
    canvas.addEventListener("pointerdown", (e) => this.down.set(e.clientX, e.clientY));
    canvas.addEventListener("click", (e) => {
      if (!this.onFloor || this.down.distanceTo(new Vector2(e.clientX, e.clientY)) > 5) return;
      const p = this.floor(e.clientX, e.clientY);
      if (p) this.onFloor(p.x, p.y);
    });
    this.apply(look_);
  }

  /** Another look; the light and the reflections are made again */
  apply(look: SimLook) {
    this.look_ = look;
    this.quality = chosen(look, this.level);
    const { shadows, resolution, corners } = this.quality;
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio, resolution));
    this.renderer.shadowMap.enabled = shadows > 0;
    this.sun.castShadow = shadows > 0;
    if (shadows && this.sun.shadow.mapSize.x !== shadows) {
      this.sun.shadow.mapSize.set(shadows, shadows);
      this.sun.shadow.map?.dispose();
      this.sun.shadow.map = null;
    }
    this.occlusion?.dispose();
    this.occlusion = corners ? new Occlusion(corners, 0.5) : null;
    this.pace.reset();
    this.roundness();
    this.surround();
    this.resize();
  }

  private slower(seconds: number) {
    if (this.look_.level) return;
    const next = this.pace.add(seconds, this.level);
    if (!next) return;
    this.level = next;
    this.apply(this.look_);
    this.onLevel?.(next);
  }

  /** What metal and clear sheets show: the field with the lamps of the hall, or a plain room */
  private surround() {
    this.mirror?.dispose();
    this.mirror = null;
    const { scene } = this;
    if (this.quality.reflections && this.field) {
      const [l, w] = this.field.size;
      const air = scene.background;
      const hidden = [...this.bots.map((b) => b.group), this.path, this.arc].filter((o) => o.visible);
      hidden.forEach((o) => (o.visible = false));
      // The ceiling gives soft light from everywhere
      scene.background = new Color(0.8, 0.8, 0.82);
      scene.environment = this.room.texture;
      scene.environmentRotation.set(Math.PI / 2, 0, 0);
      this.mirror = this.maker.fromScene(scene, 0, 0.1, 60, { size: 256, position: new Vector3(l / 2, w / 2 - 0.6, 1.1) });
      scene.background = air;
      hidden.forEach((o) => (o.visible = true));
    }
    scene.environment = (this.mirror ?? this.room).texture;
    // Z is up here and Y in the room
    scene.environmentRotation.set(this.mirror ? 0 : Math.PI / 2, 0, 0);
    scene.environmentIntensity = this.mirror ? 1 : 0.6;
    this.sky.intensity = 0.9;
  }

  private roundness() {
    if (!this.balls || !this.field?.piece) return;
    const { pieces } = this.quality;
    this.balls.geometry.dispose();
    this.balls.geometry = new SphereGeometry(this.field.piece.radius, pieces ? 24 : 12, pieces ? 16 : 8);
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
    this.batches.forEach((b) => b.dispose());
    this.clear(this.stage);
    this.clear(this.path);
    if (this.arena) this.clear(this.arena.group);
    for (const x of [this.maker, this.room, this.mirror, this.occlusion, this.finish, this.edges, this.sun]) x?.dispose();
    this.controls.dispose();
    this.renderer.dispose();
    this.renderer.domElement.remove();
  }

  private clear(g: Group) {
    g.traverse((o) => {
      const m = o as Mesh;
      m.geometry?.dispose();
      for (const x of [m.material].flat() as (MeshStandardMaterial | undefined)[]) if (x !== this.finish) x?.map?.dispose(), x?.bumpMap?.dispose(), x?.dispose();
    });
    g.clear();
  }

  /** Builds everything for a new start */
  show(start: SimStart, alliance: Alliance, data: SceneData, bodies: Map<string, Body>) {
    this.batches.forEach((b) => b.dispose());
    this.clear(this.stage);
    [this.field, this.robot, this.alliance, this.bots, this.batches, this.balls, this.rolls] = [start.field, start.robot, alliance, [], [], null, []];
    this.climber = start.robot.mechanisms.findIndex((m) => m.role === "climber");
    const theme = document.documentElement.dataset.theme;
    const dark = theme === "dark" || (theme !== "light" && matchMedia("(prefers-color-scheme: dark)").matches);
    const other = this.arena?.name !== `${start.field.id} ${dark}`;
    if (other) {
      if (this.arena) this.clear(this.arena.group), this.arena.group.removeFromParent();
      this.arena = new Arena(start.field, dark);
      this.scene.add(this.arena.group);
      const air = new Color(dark ? 0x121417 : 0x47505b);
      this.scene.background = air;
      this.scene.fog = new Fog(air, 16, 42);
      const [l, w] = start.field.size;
      this.sun.position.set(l / 2 - 3.5, w / 2 - 4.5, 13);
      this.sun.target.position.set(l / 2, w / 2, 0);
      this.surround();
    }
    if (start.field.piece && start.state) {
      this.balls = new InstancedMesh(new SphereGeometry(start.field.piece.radius, 24, 16), surface(start.field.piece.color, 0.82, 0, { map: foam(), envMapIntensity: 0.7 }), 600);
      this.balls.castShadow = this.balls.receiveShadow = true;
      this.balls.frustumCulled = false;
      this.balls.count = 0;
      this.roundness();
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
      const inner = (this.inner = new Group());
      inner.scale.setScalar(0.001);
      inner.position.set(-start.origin_mm[0] / 1000, -start.origin_mm[1] / 1000, -start.origin_mm[2] / 1000);
      group.add(inner);
      data.shapes.forEach((shape, i) => {
        const leaves = data.leaves.flatMap((l, k) => (l.shape === i && !l.hidden ? [k] : []));
        const body = bodies.get(shape.key ?? "");
        if (!body?.solid || !leaves.length) return;
        const batch = new Batch(body, geometry(body), leaves, this.finish, this.edges, { faces: true, lines: false });
        leaves.forEach((k, n) => {
          batch.matrix(n, new Float32Array(data.leaves[k]!.matrix), 0);
          batch.paint(n, new Color(data.leaves[k]!.color), new Color(), 0);
        });
        inner.add(...batch.objects());
        this.batches.push(batch);
      });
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
    const lent = (role: SimRole) => !drawn || start.lent.includes(role);
    if (lent("shooter") || (lent("intake") && r.intake)) {
      const tube = surface(STEEL, 0.4, 0.6);
      for (const s of [-1, 1]) add(new BoxGeometry(0.03, 0.03, r.height - r.clearance), tube, -0.1, s * (fy - 0.06), (r.height + r.clearance) / 2);
      add(new BoxGeometry(0.03, r.frame[1] - 0.09, 0.03), tube, -0.1, 0, r.height - 0.015);
      const [hx, hy, hz] = [r.frame[0] * 0.8, r.frame[1] * 0.84, Math.max(0.12, r.height - 0.26)];
      if (r.capacity) add(new BoxGeometry(hx, hy, hz), sheet(0xcfe0f2, 0.2), 0, 0, 0.17 + hz / 2).layers.set(CLEAR);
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

  /** New places of the robots and the pieces */
  update(s: SimState, pieces: Float32Array) {
    s.robots.forEach((r, i) => {
      const bot = this.bots[i];
      if (!bot) return;
      const at = new Vector3(...r.at);
      const q = new Quaternion(...r.rotation);
      if (i === 0) {
        // The physics has steps of 5 ms; the rest of the time goes on with the same speed
        at.x += s.velocity[0] * s.rest;
        at.y += s.velocity[1] * s.rest;
        q.premultiply(new Quaternion().setFromAxisAngle(new Vector3(0, 0, 1), s.spin * s.rest));
      }
      place(bot.group, at, q);
      if (bot.hook && i === 0) bot.hook.position.z = this.climber < 0 ? 0 : s.mechanisms[this.climber]!.at;
      r.wheels.forEach(([angle, turned], k) => {
        const w = bot.wheels[k];
        if (w) (w.rotation.z = angle), (w.children[0]!.rotation.y = turned % (2 * Math.PI));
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
      const radius = this.field!.piece!.radius;
      const [m, at, turn, one] = [new Matrix4(), new Vector3(), new Quaternion(), new Vector3(1, 1, 1)];
      for (let i = 0; i < n; i++) {
        at.fromArray(pieces, i * 3);
        const r = (this.rolls[i] ??= { q: new Quaternion().setFromAxisAngle(new Vector3(0.6, 0.64, 0.48), i * 2.4), at: at.clone(), axis: new Vector3(1, 0, 0), angle: 0 });
        const far = at.distanceTo(r.at);
        if (far > 1e-4 && far < 0.5) {
          if (at.z < radius * 1.5) (r.axis.set(r.at.y - at.y, at.x - r.at.x, 0).normalize(), (r.angle = Math.hypot(at.x - r.at.x, at.y - r.at.y) / radius));
          r.q.premultiply(turn.setFromAxisAngle(r.axis, r.angle));
        }
        r.at.copy(at);
        this.balls.setMatrixAt(i, m.compose(at, r.q, one));
      }
      this.balls.count = n;
      this.balls.instanceMatrix.needsUpdate = true;
    }
    this.arena?.update(s, performance.now());
  }

  /** Heights of the drawn items above the origin of the robot in mm, for the tests */
  heights() {
    return this.batches.flatMap((b) => b.leaves.map((_, k) => b.height(k)));
  }

  /** Places of the leaves of the drawing, when a joint moved */
  pose(matrices: Float32Array) {
    for (const b of this.batches) b.leaves.forEach((leaf, n) => b.matrix(n, matrices, leaf * 16));
  }

  /** Light of the hub of an alliance, for the tests */
  light(a: Alliance) {
    return this.arena!.light(a);
  }

  /** The calculated way of a piece to the goal, or nothing */
  aim(s: SimState | null) {
    const [f, r] = [this.field, this.robot];
    this.arc.visible = !!(s?.aim.possible && f?.piece && r?.shooter);
    if (!this.arc.visible || !s || !f?.piece || !r?.shooter) return;
    const goal = f.goals.find((g) => g.alliance === this.alliance)!;
    const from = new Vector3(...r.shooter.exit).applyQuaternion(new Quaternion(...s.robots[0]!.rotation)).add(new Vector3(...s.robots[0]!.at));
    const way = Math.atan2(goal.at[1] - from.y, goal.at[0] - from.x);
    const k = (0.5 * 1.204 * f.piece.drag * Math.PI * f.piece.radius ** 2) / f.piece.mass_kg;
    const v = new Vector3(Math.cos(way) * Math.cos(s.aim.angle), Math.sin(way) * Math.cos(s.aim.angle), Math.sin(s.aim.angle)).multiplyScalar(s.aim.speed);
    const points = [from.clone()];
    for (let t = 0; t < s.aim.time && points.length < 200; t += 0.02) {
      const speed = v.length();
      v.addScaledVector(v.clone(), -k * speed * 0.02);
      v.z -= 9.80665 * 0.02;
      points.push(points.at(-1)!.clone().addScaledVector(v, 0.02));
    }
    this.arc.geometry.dispose();
    this.arc.geometry = new BufferGeometry().setFromPoints(points);
    this.arc.computeLineDistances();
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
        // Near a wall the camera stays on the field and goes up instead
        const behind = new Vector3(at.x - Math.cos(this.heading) * 3.2, at.y - Math.sin(this.heading) * 3.2, at.z + 2);
        const inside = new Vector3(MathUtils.clamp(behind.x, 0.25, f.size[0] - 0.25), MathUtils.clamp(behind.y, 0.1, f.size[1] - 0.1), behind.z);
        inside.z += behind.distanceTo(inside) * 0.75;
        this.eye.lerp(inside, soft);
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
    this.slower(seconds);
    this.arena?.tick(seconds, performance.now());
    // The mesh of each part follows the distance; parts outside of the picture still have a shadow
    if (this.batches.length) {
      this.inner.updateWorldMatrix(true, false);
      const eye = this.inner.worldToLocal(this.camera.position.clone());
      const scale = this.renderer.domElement.height / 2 / Math.tan(MathUtils.degToRad(this.camera.fov / 2));
      for (const b of this.batches) b.arrange(eye, ALL, scale, 1);
    }
    this.frames++;
    this.renderer.render(this.scene, this.camera);
    if (!this.occlusion || !f) return;
    this.camera.layers.disable(CLEAR);
    const shown = [this.path.visible, this.arc.visible];
    const { background } = this.scene;
    this.scene.background = null;
    this.path.visible = this.arc.visible = false;
    const arrows = this.bots.flatMap((b) => b.arrows).filter((x) => x.visible);
    arrows.forEach((x) => (x.visible = false));
    this.occlusion.draw(this.renderer, this.scene, this.camera, this.renderer.getDrawingBufferSize(new Vector2()), 0.22);
    arrows.forEach((x) => (x.visible = true));
    [this.path.visible, this.arc.visible] = shown as [boolean, boolean];
    this.scene.background = background;
    this.camera.layers.enable(CLEAR);
  }

  private resize() {
    const { clientWidth: w, clientHeight: h } = this.parent;
    if (!w || !h) return;
    this.camera.aspect = w / h;
    this.renderer.setSize(w, h);
    this.draw(0);
  }
}

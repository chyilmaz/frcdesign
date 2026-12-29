import {
  AxesHelper, Box3, BoxGeometry, BufferAttribute, BufferGeometry, CanvasTexture, Color, DoubleSide, Frustum, GridHelper, Group, Line, LineBasicMaterial, Matrix4, Mesh,
  MeshBasicMaterial, MeshStandardMaterial, Object3D, PerspectiveCamera, Quaternion, Raycaster, Scene, Sprite, SpriteMaterial, Vector2, Vector3, WebGLRenderer,
} from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { TransformControls } from "three/addons/controls/TransformControls.js";
import { Batch, dispose, edgeMaterial, geometry, MOTION, REST, Stage, surface } from "./stage";
import type { Body, DriveStart, DriveState, Pick, Pose, SceneData, Transform, V3 } from "./types";

const v = (p: V3) => new Vector3(...p);

/** The viewport. Units are millimetres, Z is up. It draws only when something changed. */
export class View {
  readonly renderer = new WebGLRenderer({ antialias: true, powerPreference: "high-performance", preserveDrawingBuffer: true });
  readonly camera = new PerspectiveCamera(35, 1, 1, 100000);
  readonly controls: OrbitControls;
  readonly gizmo: TransformControls;
  onClick: (pick: Pick | null, event: MouseEvent) => void = () => {};
  /** The person moved the selection with the gizmo */
  onMove: (by: Transform) => void = () => {};
  /** Before each picture; true asks for another one */
  onFrame: ((seconds: number) => boolean) | null = null;
  frames = 0;
  data: SceneData = { shapes: [], leaves: [], places: {} };

  private readonly scene = new Scene();
  private readonly robot = new Group();
  private readonly marks = new Group();
  private readonly field = new Group();
  private readonly grid = new Group();
  private readonly geometries = new Map<string, ReturnType<typeof geometry>>();
  private readonly material = surface();
  private readonly stage: Stage;
  private readonly edges = edgeMaterial();
  /** Lines of bought parts are weak, because they have many */
  private readonly fine = edgeMaterial();
  private readonly handle = new Object3D();
  private readonly ray = new Raycaster();
  private batches: Batch[] = [];
  private slot: ([Batch, number] | null)[] = [];
  private selected = new Set<number>();
  private tint = new Map<number, string>();
  private moving: { leaves: number[]; start: Matrix4 } | null = null;
  private blocks: Mesh[] = [];
  private accent = new Color();
  private waiting = false;
  private last = 0;
  private down = new Vector2();

  constructor(private readonly parent: HTMLElement) {
    const canvas = this.renderer.domElement;
    parent.append(canvas);
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    this.scene.add(this.camera, this.robot, this.marks, this.field, this.grid, this.handle);
    this.stage = new Stage(this.renderer, this.scene, this.camera);
    this.camera.up.set(0, 0, 1);
    this.camera.position.set(-1100, -1500, 1100);
    this.controls = new OrbitControls(this.camera, canvas);
    this.controls.target.set(0, 0, 150);
    this.controls.addEventListener("change", () => this.invalidate());
    this.gizmo = new TransformControls(this.camera, canvas);
    this.gizmo.setSize(0.8);
    this.scene.add(this.gizmo.getHelper());
    this.gizmo.addEventListener("change", () => this.invalidate());
    this.gizmo.addEventListener("objectChange", () => this.drag());
    this.gizmo.addEventListener("dragging-changed", (e) => {
      this.controls.enabled = !e.value;
      if (!e.value) this.drop();
    });
    const axes = new AxesHelper(120);
    (axes.material as LineBasicMaterial).depthTest = false;
    this.marks.add(axes);
    new ResizeObserver(() => this.resize()).observe(parent);
    canvas.addEventListener("pointerdown", (e) => this.down.set(e.clientX, e.clientY));
    canvas.addEventListener("click", (e) => {
      if (this.down.distanceTo(new Vector2(e.clientX, e.clientY)) < 4 && !this.moved) this.onClick(this.pick(e.clientX, e.clientY), e);
      this.moved = false;
    });
    this.theme();
    this.resize();
  }
  private moved = false;

  /** Takes the colours of the page */
  theme() {
    const css = getComputedStyle(document.documentElement);
    const color = (name: string) => new Color(css.getPropertyValue(name).trim() || "#888");
    this.scene.background = color("--view");
    this.edges.uniforms.color!.value = this.fine.uniforms.color!.value = color("--edge");
    this.fine.uniforms.strength!.value = 0.3;
    this.accent = color("--select");
    this.grid.clear();
    const lines = new GridHelper(4000, 40, color("--grid-strong"), color("--grid"));
    lines.rotation.x = Math.PI / 2;
    lines.position.z = -0.5;
    this.grid.add(lines);
    this.paint();
    this.invalidate();
  }

  invalidate() {
    if (this.waiting) return;
    this.waiting = true;
    requestAnimationFrame((now) => {
      this.waiting = false;
      const again = this.onFrame?.(Math.min((now - this.last) / 1000, 0.1)) ?? false;
      this.last = now;
      this.draw();
      if (again) this.invalidate();
      clearTimeout(this.rest);
      this.rest = window.setTimeout(() => this.waiting || this.finish(), 160);
    });
  }
  private rest = 0;
  private triangles = 0;

  /** The better picture, when nothing moves any more */
  private finish() {
    this.draw(REST);
    if (this.batches.length) this.stage.corners([this.grid, this.marks, this.gizmo.getHelper(), this.stage.ground, ...this.batches.map((b) => b.lines)], this.size * 0.045);
  }
  private size = 1000;

  draw(limit = MOTION) {
    // Near and far follow the distance, so the depth stays exact enough for thin walls
    const far = this.camera.position.distanceTo(this.controls.target);
    this.camera.near = Math.max(1, far / 60);
    this.camera.far = far * 20 + 20000;
    this.camera.updateProjectionMatrix();
    this.camera.updateMatrixWorld();
    this.robot.updateMatrixWorld();
    const back = this.robot.matrixWorld.clone().invert();
    const eye = this.camera.position.clone().applyMatrix4(back);
    const seen = new Frustum().setFromProjectionMatrix(this.camera.projectionMatrix.clone().multiply(this.camera.matrixWorldInverse).multiply(this.robot.matrixWorld));
    const scale = this.renderer.domElement.height / (2 * Math.tan((this.camera.fov * Math.PI) / 360));
    for (const b of this.batches) b.arrange(eye, seen, scale, limit);
    this.renderer.render(this.scene, this.camera);
    this.triangles = this.renderer.info.render.triangles;
    this.frames++;
  }

  /** What draws the picture, for error reports */
  about() {
    const gl = this.renderer.getContext();
    const info = gl.getExtension("WEBGL_debug_renderer_info");
    return { renderer: String(gl.getParameter(info?.UNMASKED_RENDERER_WEBGL ?? gl.RENDERER)), triangles: this.triangles };
  }

  /** `tint` colours leaves of a proposal */
  load(data: SceneData, bodies: Map<string, Body>, tint = new Map<number, string>()) {
    this.gizmo.detach();
    this.moving = null;
    for (const b of this.batches) {
      this.robot.remove(...b.objects());
      b.dispose();
    }
    this.data = data;
    this.tint = tint;
    this.slot = data.leaves.map(() => null);
    const users = data.shapes.map((): number[] => []);
    data.leaves.forEach((l, i) => !l.hidden && users[l.shape]!.push(i));
    this.batches = [];
    data.shapes.forEach((s, i) => {
      const body = s.key ? bodies.get(s.key) : undefined;
      const leaves = users[i]!;
      if (!body?.solid || !leaves.length) return;
      let g = this.geometries.get(s.key!);
      if (!g) this.geometries.set(s.key!, (g = geometry(body)));
      const batch = new Batch(body, g, leaves, this.material, g.bought ? this.fine : this.edges);
      leaves.forEach((leaf, k) => (this.slot[leaf] = [batch, k]));
      this.batches.push(batch);
      this.robot.add(...batch.objects());
    });
    for (const key of this.geometries.keys()) {
      if (bodies.has(key)) continue;
      dispose(this.geometries.get(key)!);
      this.geometries.delete(key);
    }
    this.place(new Float32Array(data.leaves.flatMap((l) => l.matrix)));
    this.selected = new Set([...this.selected].filter((i) => i < data.leaves.length));
    this.paint();
  }

  /** Takes the colours of `load` away */
  untint() {
    this.tint = new Map();
    this.paint();
  }

  /** Loads another scene for one piece of work, and then the present one again */
  aside<T>(data: SceneData, bodies: Map<string, Body>, work: () => T): T {
    const [old, tint, selected] = [this.data, this.tint, this.selected];
    this.selected = new Set();
    try {
      this.load(data, bodies);
      return work();
    } finally {
      this.load(old, bodies, tint);
      this.select(selected);
    }
  }

  /** Matrices of all leaves in their order */
  place(matrices: Float32Array) {
    this.matrices = matrices;
    for (const b of this.batches) b.leaves.forEach((leaf, k) => b.matrix(k, matrices, leaf * 16));
    const box = this.bounds();
    if (!box.isEmpty()) {
      const center = box.getCenter(new Vector3());
      this.size = box.getSize(new Vector3()).length();
      this.stage.around(center, this.size / 2, box.min.z);
    }
    this.invalidate();
  }
  private matrices: Float32Array = new Float32Array();

  matrix(leaf: number) {
    return new Matrix4().fromArray(this.matrices, leaf * 16);
  }

  private paint() {
    const [base, tint] = [new Color(), new Color()];
    for (const b of this.batches) {
      b.leaves.forEach((leaf, k) => {
        const green = this.tint.get(leaf);
        const chosen = this.selected.has(leaf);
        b.paint(k, base.set(this.data.leaves[leaf]!.color), tint.set(chosen ? this.accent : (green ?? 0)), chosen ? 0.72 : green ? 0.85 : 0);
      });
    }
    this.invalidate();
  }

  select(leaves: Iterable<number>) {
    this.selected = new Set(leaves);
    this.paint();
  }

  /** `moving` are the leaves that go with the selection */
  handleOn(mode: "translate" | "rotate" | null, moving: number[] = [], at?: Matrix4) {
    this.gizmo.detach();
    this.moving = null;
    if (mode && at && moving.length) {
      const [p, q, s] = [new Vector3(), new Quaternion(), new Vector3()];
      at.decompose(p, q, s);
      this.handle.position.copy(p);
      this.handle.quaternion.copy(q);
      this.handle.updateMatrix();
      this.moving = { leaves: moving, start: this.handle.matrix.clone() };
      this.gizmo.setMode(mode);
      this.gizmo.setSpace("world");
      this.gizmo.attach(this.handle);
    }
    this.invalidate();
  }

  snap(mm: number | null, degrees: number | null) {
    this.gizmo.setTranslationSnap(mm);
    this.gizmo.setRotationSnap(degrees === null ? null : (degrees * Math.PI) / 180);
  }

  private change() {
    this.handle.updateMatrix();
    return this.handle.matrix.clone().multiply(this.moving!.start.clone().invert());
  }

  private drag() {
    if (!this.moving) return;
    const by = this.change();
    const all = this.matrices.slice();
    for (const leaf of this.moving.leaves) by.clone().multiply(this.matrix(leaf)).toArray(all, leaf * 16);
    const keep = this.matrices;
    this.place(all);
    this.matrices = keep;
    this.moved = true;
  }

  private drop() {
    if (!this.moving || !this.moved) return;
    const by = this.change();
    const [p, q, s] = [new Vector3(), new Quaternion(), new Vector3()];
    by.decompose(p, q, s);
    this.onMove({ at: [p.x, p.y, p.z], rotation: [q.x, q.y, q.z, q.w] });
  }

  private aim(x: number, y: number) {
    const r = this.renderer.domElement.getBoundingClientRect();
    this.camera.updateMatrixWorld();
    this.ray.setFromCamera(new Vector2(((x - r.left) / r.width) * 2 - 1, 1 - ((y - r.top) / r.height) * 2), this.camera);
  }

  /** The point is in the coordinates of the robot */
  pick(x: number, y: number): Pick | null {
    this.aim(x, y);
    const ray = this.ray.ray.clone().applyMatrix4(this.robot.matrixWorld.clone().invert());
    let [batch, hit] = [null as Batch | null, null as ReturnType<Batch["hit"]>];
    for (const b of this.batches) {
      const h = b.hit(ray, hit?.distance ?? Infinity);
      if (h) [batch, hit] = [b, h];
    }
    if (!batch || !hit) return null;
    let [face, left] = [0, hit.face];
    for (const f of batch.body.solid!.faces) {
      if (left < f.triangles) break;
      left -= f.triangles;
      face++;
    }
    const p = hit.point;
    const eye = this.robot.worldToLocal(this.camera.position.clone());
    return { leaf: batch.leaves[hit.k]!, face, point: [p.x, p.y, p.z], eye: [eye.x, eye.y, eye.z] };
  }

  /** The nearest edge of one leaf on the screen, at most 10 pixels away */
  pickEdge(leaf: number, x: number, y: number): number | null {
    const slot = this.slot[leaf];
    if (!slot) return null;
    const { body } = slot[0];
    const r = this.renderer.domElement.getBoundingClientRect();
    const m = this.robot.matrixWorld.clone().multiply(this.matrix(leaf));
    const screen = (i: number) => {
      const p = new Vector3().fromArray(body.edges, i * 3).applyMatrix4(m);
      const depth = p.distanceTo(this.camera.position);
      p.project(this.camera);
      return { x: ((p.x + 1) / 2) * r.width + r.left, y: ((1 - p.y) / 2) * r.height + r.top, depth };
    };
    let [best, score, at] = [null as number | null, Infinity, 0];
    body.solid!.edges.forEach((e, n) => {
      for (let i = at; i < at + e.points - 1; i++) {
        const [a, b] = [screen(i), screen(i + 1)];
        const [dx, dy] = [b.x - a.x, b.y - a.y];
        const k = Math.max(0, Math.min(1, ((x - a.x) * dx + (y - a.y) * dy) / (dx * dx + dy * dy || 1)));
        const d = Math.hypot(a.x + k * dx - x, a.y + k * dy - y);
        // Of two edges at the same place on the screen the near one wins
        if (d < 10 && d + a.depth / 1e3 < score) [best, score] = [n, d + a.depth / 1e3];
      }
      at += e.points;
    });
    return best;
  }

  /** Coloured faces, edges, points and lines over the model, all in the coordinates of the robot */
  mark(items: { faces?: { leaf: number; face: number }[]; edges?: { leaf: number; edge: number }[]; line?: [V3, V3]; label?: string; point?: V3 }) {
    for (const o of [...this.marks.children].slice(1)) {
      this.marks.remove(o);
      (o as Mesh).geometry?.dispose();
    }
    for (const { leaf, face } of items.faces ?? []) {
      const slot = this.slot[leaf];
      if (!slot) continue;
      const { body } = slot[0];
      const start = body.solid!.faces.slice(0, face).reduce((n, f) => n + f.triangles, 0);
      const g = new BufferGeometry();
      g.setAttribute("position", new BufferAttribute(body.positions, 3));
      g.setIndex(new BufferAttribute(body.indices.slice(start * 3, (start + body.solid!.faces[face]!.triangles) * 3), 1));
      const mesh = new Mesh(g, new MeshBasicMaterial({ color: this.accent, side: DoubleSide, transparent: true, opacity: 0.75, polygonOffset: true, polygonOffsetFactor: -2, polygonOffsetUnits: -2 }));
      mesh.applyMatrix4(this.matrix(leaf));
      this.marks.add(mesh);
    }
    for (const { leaf, edge } of items.edges ?? []) {
      const slot = this.slot[leaf];
      const e = slot?.[0].body.solid!.edges[edge];
      if (!slot || !e) continue;
      const start = slot[0].body.solid!.edges.slice(0, edge).reduce((n, x) => n + x.points, 0);
      const line = this.line(slot[0].body.edges.slice(start * 3, (start + e.points) * 3));
      line.applyMatrix4(this.matrix(leaf));
      this.marks.add(line);
    }
    if (items.line) {
      this.marks.add(this.line(new Float32Array(items.line.flat())));
      if (items.label) this.marks.add(this.label(items.label, v(items.line[0]).add(v(items.line[1])).multiplyScalar(0.5)));
    }
    if (items.point) {
      const m = new Mesh(new BoxGeometry(18, 18, 18), new MeshBasicMaterial({ color: this.accent, depthTest: false, transparent: true, opacity: 0.8 }));
      m.position.copy(v(items.point));
      this.marks.add(m);
    }
    this.invalidate();
  }

  private line(points: Float32Array) {
    const g = new BufferGeometry();
    g.setAttribute("position", new BufferAttribute(points, 3));
    const line = new Line(g, new LineBasicMaterial({ color: this.accent, depthTest: false }));
    line.renderOrder = 2;
    return line;
  }

  private label(text: string, at: Vector3) {
    const canvas = document.createElement("canvas");
    [canvas.width, canvas.height] = [512, 96];
    const c = canvas.getContext("2d")!;
    c.font = "600 52px system-ui";
    const w = c.measureText(text).width + 48;
    c.fillStyle = `#${this.accent.getHexString()}`;
    c.beginPath();
    c.roundRect((512 - w) / 2, 4, w, 88, 24);
    c.fill();
    c.fillStyle = "#fff";
    c.textAlign = "center";
    c.fillText(text, 256, 66);
    const s = new Sprite(new SpriteMaterial({ map: new CanvasTexture(canvas), depthTest: false, sizeAttenuation: false }));
    s.scale.set(0.2, 0.0375, 1);
    s.position.copy(at);
    s.renderOrder = 3;
    return s;
  }

  bounds() {
    const box = new Box3();
    for (const b of this.batches) {
      const own = new Box3(v(b.body.solid!.low), v(b.body.solid!.high));
      for (const leaf of b.leaves) box.union(own.clone().applyMatrix4(this.matrix(leaf)));
    }
    return box;
  }

  /** PNG as base64, seen from the direction `from`; `wanted` has the leaves that fill it. The view stays as it is. */
  picture(from: V3, wanted: boolean[] | null, width: number, height: number): string {
    const { camera, renderer, controls: { target } } = this;
    const box = new Box3();
    this.slot.forEach((slot, leaf) => {
      const solid = slot && (!wanted || wanted[leaf]) && slot[0].body.solid;
      if (solid) box.union(new Box3(v(solid.low), v(solid.high)).applyMatrix4(this.matrix(leaf)));
    });
    if (box.isEmpty()) box.set(new Vector3(-400, -400, 0), new Vector3(400, 400, 400));
    box.applyMatrix4(this.robot.matrixWorld);
    const old = { place: camera.position.clone(), turn: camera.quaternion.clone(), up: camera.up.clone(), target: target.clone(), aspect: camera.aspect, ratio: renderer.getPixelRatio(), size: renderer.getSize(new Vector2()) };
    const way = v(from).normalize();
    box.getCenter(target);
    camera.position.copy(target).addScaledVector(way, box.getSize(new Vector3()).length() * 1.75 * Math.max(1, height / width));
    // Seen from above, forward is up
    if (Math.abs(way.z) > 0.999) camera.up.set(1, 0, 0);
    camera.lookAt(target);
    camera.aspect = width / height;
    this.marks.visible = false;
    renderer.setPixelRatio(1);
    renderer.setSize(width, height, false);
    this.finish();
    const png = renderer.domElement.toDataURL("image/png").split(",")[1]!;
    camera.position.copy(old.place);
    camera.quaternion.copy(old.turn);
    camera.up.copy(old.up);
    target.copy(old.target);
    camera.aspect = old.aspect;
    this.marks.visible = !this.field.children.length;
    renderer.setPixelRatio(old.ratio);
    renderer.setSize(old.size.x, old.size.y);
    this.draw();
    return png;
  }

  /** `from` is the direction to the camera */
  fit(from?: V3) {
    const box = this.bounds();
    if (box.isEmpty()) box.set(new Vector3(-400, -400, 0), new Vector3(400, 400, 400));
    const way = (from ? v(from) : this.camera.position.clone().sub(this.controls.target)).normalize();
    box.getCenter(this.controls.target);
    this.camera.position.copy(this.controls.target).add(way);
    this.controls.update();
    this.camera.updateMatrixWorld();
    // The nearest place from which all corners of the box are in the picture
    const up = Math.tan((this.camera.fov * Math.PI) / 360) * 0.88;
    let far = 0;
    for (let i = 0; i < 8; i++) {
      const p = new Vector3(i & 1 ? box.max.x : box.min.x, i & 2 ? box.max.y : box.min.y, i & 4 ? box.max.z : box.min.z).applyMatrix4(this.camera.matrixWorldInverse);
      far = Math.max(far, p.z + 1 + Math.abs(p.y) / up, p.z + 1 + Math.abs(p.x) / (up * this.camera.aspect));
    }
    this.camera.position.copy(this.controls.target).add(way.multiplyScalar(Math.max(far, 20)));
    this.controls.update();
    this.invalidate();
  }

  /** Field, walls and blocks of the driving simulation; null shows the drawing again */
  drive(start: DriveStart | null) {
    this.field.clear();
    this.blocks = [];
    this.robot.matrix.identity();
    this.robot.matrixAutoUpdate = false;
    this.origin = start ? new Matrix4().makeTranslation(-start.origin_mm[0], -start.origin_mm[1], -start.origin_mm[2]) : new Matrix4();
    this.grid.visible = !start;
    this.marks.visible = !start;
    if (start) {
      const [l, w] = start.setup.field.map((m) => m * 1000) as [number, number];
      const lines = new GridHelper(20000, 40, 0x7a7a80, 0x7a7a80);
      (lines.material as LineBasicMaterial).transparent = true;
      (lines.material as LineBasicMaterial).opacity = 0.35;
      lines.rotation.x = Math.PI / 2;
      this.field.add(lines);
      const wall = (x: number, y: number, dx: number, dy: number) => {
        const m = new Mesh(new BoxGeometry(dx, dy, 500), new MeshStandardMaterial({ color: this.accent, transparent: true, opacity: 0.35 }));
        m.position.set(x, y, 250);
        this.field.add(m);
      };
      wall(l / 2 + 25, 0, 50, w + 100);
      wall(-l / 2 - 25, 0, 50, w + 100);
      wall(0, w / 2 + 25, l, 50);
      wall(0, -w / 2 - 25, l, 50);
      this.blocks = start.setup.blocks.map(([, edge]) => {
        const m = new Mesh(new BoxGeometry(edge * 1000, edge * 1000, edge * 1000), new MeshStandardMaterial({ color: 0xe0a72e, roughness: 0.8 }));
        this.field.add(m);
        return m;
      });
      this.driven(start.state);
      this.controls.target.set(0, 0, 200);
      this.camera.position.set(-3300, -1500, 2300);
      this.controls.update();
    }
    this.invalidate();
  }
  private origin = new Matrix4();

  driven(state: DriveState) {
    const matrix = (p: Pose) =>
      new Matrix4().compose(v(p.at).multiplyScalar(1000), new Quaternion(...p.rotation), new Vector3(1, 1, 1));
    const before = new Vector3().setFromMatrixPosition(this.robot.matrix.clone().multiply(this.origin.clone().invert()));
    this.robot.matrix.copy(matrix(state.robot)).multiply(this.origin);
    this.robot.matrixWorldNeedsUpdate = true;
    // The camera goes with the robot
    const by = v(state.robot.at).multiplyScalar(1000).sub(before);
    by.z = 0;
    this.controls.target.add(by);
    this.camera.position.add(by);
    this.controls.update();
    state.blocks.forEach((p, i) => {
      const b = this.blocks[i]!;
      b.position.copy(v(p.at).multiplyScalar(1000));
      b.quaternion.set(...p.rotation);
    });
    this.invalidate();
  }

  private resize() {
    const { clientWidth: w, clientHeight: h } = this.parent;
    if (!w || !h) return;
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
    this.renderer.setSize(w, h);
    this.draw(); // a new size clears the canvas
  }
}

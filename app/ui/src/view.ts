import {
  AxesHelper, Box3, BoxGeometry, BufferAttribute, BufferGeometry, CanvasTexture, Color, DoubleSide, FrontSide, Frustum, GridHelper, Group, Line,
  LineBasicMaterial, Matrix4, Mesh, MeshBasicMaterial, MeshStandardMaterial, Object3D, PerspectiveCamera, Plane, Quaternion, Raycaster, Scene, Sprite,
  SpriteMaterial, SRGBColorSpace, Texture, Vector2, Vector3, WebGLRenderer,
} from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { TransformControls } from "three/addons/controls/TransformControls.js";
import { Batch, cut, dispose, edgeMaterial, COARSE, FINE, geometry, GLASS, Stage, surface } from "./stage";
import { WireLayer } from "./wires";
import { follow } from "./mouse";
import type { Body, Look, Mouse, Pick, SceneData, Section, Transform, V3 } from "./types";

const v = (p: V3) => new Vector3(...p);
/** Angles of the picture. The small one far away looks like a parallel projection, and all tools work as before. */
const NORMAL = 35, FLAT = 1;
/** Backgrounds that are the same in a light and in a dark window: sky, lines of the grid */
const PAPER: Record<string, [string, string, string]> = { white: ["#ffffff", "#b4b9c2", "#d6dae1"], black: ["#000000", "#3b3f46", "#26292e"] };
const DETAIL: Record<string, number> = { fine: 0.35, coarse: 3 };
const spread = (fov: number) => Math.tan((fov * Math.PI) / 360);
/** These draw with the processor, so the picture must be simple */
const SLOW = /swiftshader|llvmpipe|softpipe|basic render|software/i;

/** Smooth edges cost a processor that draws alone most of its time */
function slow(): boolean {
  const gl = document.createElement("canvas").getContext("webgl2");
  const info = gl?.getExtension("WEBGL_debug_renderer_info");
  const name = gl && info ? String(gl.getParameter(info.UNMASKED_RENDERER_WEBGL)) : "";
  gl?.getExtension("WEBGL_lose_context")?.loseContext();
  return SLOW.test(name);
}

/** A click with Ctrl is a right click there */
const MAC = navigator.platform.startsWith("Mac");

/** The viewport. Units are millimetres, Z is up. It draws only when something changed. */
export class View {
  private readonly weak = slow();
  readonly renderer = new WebGLRenderer({ antialias: !this.weak, powerPreference: "high-performance", preserveDrawingBuffer: true });
  readonly camera = new PerspectiveCamera(NORMAL, 1, 1, 100000);
  readonly controls: OrbitControls;
  readonly gizmo: TransformControls;
  onClick: (pick: Pick | null, event: MouseEvent) => void = () => {};
  /** The right button was pressed and released at one place */
  onMenu: (x: number, y: number) => void = () => {};
  /** The person moved the selection with the gizmo */
  onMove: (by: Transform) => void = () => {};
  /** The handle was taken with these leaves, or it was released */
  onGrab: (moving: number[] | null) => void = () => {};
  /** Gives a way to add while the person drags */
  adjust: (by: V3) => V3 | null = () => null;
  /** Pictures over the model from other files */
  readonly extra = new Group();
  /** Before each picture; true asks for another one */
  onFrame: ((seconds: number) => boolean) | null = null;
  /** The camera has another direction */
  onTurn: ((camera: PerspectiveCamera) => void) | null = null;
  frames = 0;
  readonly wires = new WireLayer();
  data: SceneData = { shapes: [], leaves: [], places: {} };

  private readonly scene = new Scene();
  private readonly robot = new Group();
  private readonly marks = new Group();
  private readonly grid = new Group();
  private readonly geometries = new Map<string, ReturnType<typeof geometry>>();
  private readonly material = surface();
  private readonly glass = surface(true);
  private readonly stage: Stage;
  private readonly edges = edgeMaterial();
  /** Lines of bought parts are weak, because they have many */
  private readonly fine = edgeMaterial();
  private readonly handle = new Object3D();
  private readonly ray = new Raycaster();
  private batches: Batch[] = [];
  private readonly style = { faces: true, lines: true };
  /** Selected items in the clear view, where all others can be looked through */
  private readonly solid = new Group();
  private readonly chosen = new MeshStandardMaterial({ roughness: 0.5 });
  private look: Look | null = null;
  private slot: ([Batch, number] | null)[] = [];
  private selected = new Set<number>();
  private tint = new Map<number, string>();
  private moving: { leaves: number[]; start: Matrix4 } | null = null;
  private accent = new Color();
  private waiting = false;
  private last = 0;
  private down = new Vector2();

  constructor(private readonly parent: HTMLElement) {
    const canvas = this.renderer.domElement;
    parent.append(canvas);
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    this.scene.add(this.camera, this.robot, this.marks, this.grid, this.handle, this.solid, this.extra);
    this.robot.add(this.wires.group);
    this.renderer.localClippingEnabled = true;
    this.stage = new Stage(this.renderer, this.scene, this.camera);
    this.camera.up.set(0, 0, 1);
    this.camera.position.set(-1100, -1500, 1100);
    this.controls = new OrbitControls(this.camera, canvas);
    this.controls.target.set(0, 0, 150);
    this.controls.addEventListener("change", () => this.invalidate());
    this.controls.addEventListener("start", () => (this.way = null));
    this.controls.dampingFactor = 0.16;
    canvas.addEventListener("wheel", () => (this.way = null), { passive: true });
    this.mouse = follow(parent, this.controls);
    this.gizmo = new TransformControls(this.camera, canvas);
    this.gizmo.setSize(0.8);
    this.scene.add(this.gizmo.getHelper());
    this.gizmo.addEventListener("change", () => this.invalidate());
    this.gizmo.addEventListener("objectChange", () => this.drag());
    this.gizmo.addEventListener("dragging-changed", (e) => {
      this.controls.enabled = !e.value;
      if (e.value) this.onGrab(this.moving?.leaves ?? null);
      else (this.drop(), this.onGrab(null));
    });
    const axes = new AxesHelper(120);
    (axes.material as LineBasicMaterial).depthTest = false;
    this.marks.add(axes);
    this.watch.observe(parent);
    canvas.addEventListener("pointerdown", (e) => this.down.set(e.clientX, e.clientY));
    canvas.addEventListener("click", (e) => {
      if (this.down.distanceTo(new Vector2(e.clientX, e.clientY)) < 4 && !this.moved) this.onClick(this.pick(e.clientX, e.clientY), e);
      this.moved = false;
    });
    // Not the event of the browser: macOS sends it when the button goes down, and a drag with this button moves the view
    canvas.addEventListener("pointerup", (e) => {
      const right = e.button === 2 || (e.button === 0 && e.ctrlKey && MAC);
      if (right && this.down.distanceTo(new Vector2(e.clientX, e.clientY)) < 4) this.onMenu(e.clientX, e.clientY);
    });
    this.theme();
    this.resize();
  }
  private moved = false;
  private readonly mouse: (mouse: Mouse) => void;
  private readonly watch = new ResizeObserver(() => this.resize());

  /** Gives the graphics memory back; a page can have only some of these */
  dispose() {
    this.watch.disconnect();
    this.waiting = true;
    clearTimeout(this.rest);
    this.load({ shapes: [], leaves: [], places: {} }, new Map());
    this.controls.dispose();
    this.gizmo.dispose();
    this.renderer.dispose();
    this.renderer.forceContextLoss();
    this.renderer.domElement.remove();
  }

  /** Takes the colours of the page. `paper` is for pictures in files: always the sky. */
  theme(paper = false) {
    const css = getComputedStyle(document.documentElement);
    const color = (name: string) => new Color(css.getPropertyValue(name).trim() || "#888");
    const sky = Object.assign(document.createElement("canvas"), { width: 2, height: 256 });
    const brush = sky.getContext("2d")!;
    const fall = brush.createLinearGradient(0, 0, 0, 256);
    const kind = paper ? "" : (this.look?.background ?? "");
    const own = PAPER[kind];
    fall.addColorStop(0, own?.[0] ?? `#${color(kind === "plain" ? "--view" : "--view-high").getHexString()}`);
    fall.addColorStop(1, own?.[0] ?? `#${color("--view").getHexString()}`);
    brush.fillStyle = fall;
    brush.fillRect(0, 0, 2, 256);
    (this.scene.background as Texture | null)?.dispose();
    this.scene.background = Object.assign(new CanvasTexture(sky), { colorSpace: SRGBColorSpace });
    this.edges.uniforms.color!.value = this.fine.uniforms.color!.value = color("--edge");
    this.edges.uniforms.strength!.value = this.look?.lines ?? 1;
    this.fine.uniforms.strength!.value = 0.3 * (this.look?.lines ?? 1);
    this.accent = color("--select");
    this.chosen.color = this.accent;
    // The shader writes this colour as it is on the screen
    cut.color.value = color("--cut").convertLinearToSRGB();
    this.wires.theme(this.accent);
    this.grid.clear();
    const lines = new GridHelper(4000, Math.round(2000 / (this.look?.grid_mm ?? 100)) * 2, own ? new Color(own[1]) : color("--grid-strong"), own ? new Color(own[2]) : color("--grid"));
    lines.rotation.x = Math.PI / 2;
    lines.position.z = -0.5;
    // The floor has no visible end
    const drawn = lines.material as LineBasicMaterial;
    Object.assign(drawn, { transparent: true, depthWrite: false });
    drawn.onBeforeCompile = (x) => {
      x.vertexShader = x.vertexShader.replace("void main() {", "varying vec2 vFloor; void main() { vFloor = position.xz;");
      x.fragmentShader = x.fragmentShader.replace("void main() {", "varying vec2 vFloor; void main() {").replace("#include <opaque_fragment>", "diffuseColor.a *= smoothstep(1950.0, 500.0, length(vFloor));\n#include <opaque_fragment>");
    };
    this.grid.add(lines);
    this.paint();
    this.invalidate();
  }

  /** Takes the settings of the person. `still` is without movement of the camera. */
  apply(look: Look, still: boolean, speed: number, toPointer: boolean, mouse?: Mouse) {
    const old = this.look;
    this.look = look;
    if (old?.background !== look.background || old.grid_mm !== look.grid_mm || old.lines !== look.lines) this.theme();
    if (mouse) this.mouse(mouse);
    this.marks.children[0]!.visible = look.axes;
    this.still = still || !look.travel_ms;
    this.controls.enableDamping = !still;
    this.controls.rotateSpeed = speed;
    this.controls.zoomToCursor = toPointer;
    this.grid.visible = look.grid;
    const clear = look.mode === "clear";
    Object.assign(this.style, { faces: look.mode !== "wires", lines: look.mode !== "plain" });
    if (this.material.transparent !== clear) {
      Object.assign(this.material, { transparent: clear, opacity: clear ? 0.16 : 1, depthWrite: !clear });
      this.material.needsUpdate = true;
      this.glass.opacity = clear ? 0.16 : GLASS;
    }
    const simple = look.quality === "fast" || (!look.quality && this.weak);
    this.simple = simple;
    this.stage.sun.castShadow = this.stage.ground.visible = look.shadows && !simple && this.style.faces;
    this.renderer.shadowMap.needsUpdate = true;
    this.full = (simple ? 1 : Math.min(window.devicePixelRatio, 2)) * look.resolution;
    this.rough = simple;
    // What a slow computer can draw stays known when another setting changes
    if (!old || ["quality", "resolution", "shadows", "corners", "detail"].some((k) => old[k as keyof Look] !== look[k as keyof Look])) (this.light = this.full, this.bare = false);
    this.fine.visible = !simple;
    this.ratio(this.full);
    this.lens(look.flat);
    this.paint();
  }
  private still = true;
  private simple = false;
  /** Pixels for one point of the window: at rest, and while something moves on a slow computer */
  private full = Math.min(window.devicePixelRatio, 2);
  private light = this.full;
  /** Coarse meshes, only when the person wants a fast picture */
  private rough = false;
  /** Without dark corners on a computer that is too slow for them */
  private bare = false;
  private pace = 16;

  private ratio(r: number) {
    if (this.renderer.getPixelRatio() !== r) this.renderer.setPixelRatio(r);
  }

  /** Changes the angle of the picture; the robot keeps its size on the screen */
  private lens(flat: boolean) {
    const fov = flat ? FLAT : (this.look?.angle ?? NORMAL);
    if (this.camera.fov === fov) return;
    const by = spread(this.camera.fov) / spread(fov);
    this.way = null;
    this.camera.fov = fov;
    this.camera.position.sub(this.controls.target).multiplyScalar(by).add(this.controls.target);
    for (const o of this.marks.children) if (o instanceof Sprite) o.scale.divideScalar(by);
    this.edges.uniforms.closer!.value = this.fine.uniforms.closer!.value = 1 - 0.0006 * (spread(fov) / spread(NORMAL));
    this.controls.update();
    this.invalidate();
  }

  /** Cuts the robot; the answer has the lowest and the highest place of the cut */
  section(cutAt: Section | null): [number, number] {
    const box = this.bounds();
    const [low, high] = cutAt && !box.isEmpty() ? [box.min.getComponent(cutAt.axis), box.max.getComponent(cutAt.axis)] : [0, 0];
    this.plane = null;
    if (cutAt) {
      const n = new Vector3().setComponent(cutAt.axis, cutAt.flip ? 1 : -1);
      const at = cutAt.at ?? (low + high) / 2;
      this.plane = new Plane(n, cutAt.flip ? -at : at);
    }
    const planes = this.plane ? [this.plane] : null;
    for (const m of [this.edges, this.fine, this.material, this.glass, this.chosen]) m.clippingPlanes = planes;
    const side = this.plane ? DoubleSide : FrontSide;
    for (const m of [this.material, this.glass])
      if (m.side !== side) Object.assign(m, { side, needsUpdate: true });
    cut.on.value = +!!this.plane;
    this.invalidate();
    return [low, high];
  }
  private plane: Plane | null = null;

  invalidate() {
    if (this.waiting) return;
    this.waiting = true;
    let asked = performance.now();
    const step = (now: number) => {
      // Fewer pictures in a second, if the person wants it; 2 ms are for a screen that is not exact
      if (this.look?.pictures_s && now - this.last < 1000 / this.look.pictures_s - 2) {
        asked = performance.now();
        return void requestAnimationFrame(step);
      }
      this.waiting = false;
      const passed = now - this.last;
      this.last = now;
      const again = this.onFrame?.(Math.min(passed / 1000, 0.1)) ?? false;
      const goes = this.glide(now);
      if (!goes && this.controls.enableDamping) this.controls.update(); // turns on a little; it asks for the next picture
      // A slow computer gets fewer pixels while something moves, and all of them again at rest
      if (!this.look?.quality) {
        this.pace += (Math.min(performance.now() - asked, 200) - this.pace) * 0.15;
        if (this.pace > 32) {
          if (!this.bare) this.bare = true;
          else this.light = Math.max(Math.min(1, this.full), this.light * 0.75);
          this.pace = 20;
        } else if (this.pace < 12 && this.light < this.full) {
          this.light = Math.min(this.full, this.light * 1.15);
          this.pace = 20;
        }
      }
      this.ratio(this.light);
      this.show();
      if (again || goes) this.invalidate();
      clearTimeout(this.rest);
      if (this.light < this.full) this.rest = window.setTimeout(() => this.waiting || (this.ratio(this.full), this.show()), 160);
    };
    requestAnimationFrame(step);
  }
  /** Another shape in the picture, so its shadow is another one too */
  changed() {
    this.renderer.shadowMap.needsUpdate = true;
    this.invalidate();
  }
  private rest = 0;
  private triangles = 0;

  /** The same picture at rest and in motion */
  private show() {
    this.draw(this.rough ? COARSE : FINE);
    const plain = this.simple || this.bare || !this.look?.corners || this.plane || this.material.transparent || !this.style.faces;
    if (this.batches.length && !plain) this.stage.corners([this.grid, this.marks, this.gizmo.getHelper(), this.stage.ground, ...this.batches.map((b) => b.lines)], this.size * 0.045);
  }
  private size = 1000;

  /** A move of the camera: angles, distance and target at its start and at its end */
  private way: { from: number[]; to: number[]; began: number } | null = null;

  private place3(): number[] {
    const [d, t] = [this.camera.position.clone().sub(this.controls.target), this.controls.target];
    const far = d.length();
    return [Math.atan2(d.y, d.x), Math.acos(Math.max(-1, Math.min(1, d.z / far))), Math.log(far), t.x, t.y, t.z];
  }

  private glide(now: number): boolean {
    if (!this.way) return false;
    const { from, to, began } = this.way;
    const k = Math.min(1, Math.max(0, (now - began) / (this.look?.travel_ms || 320)));
    const e = 1 - (1 - k) ** 3;
    const [turn, tilt, far, x, y, z] = from.map((a, i) => a + (to[i]! - a) * e) as [number, number, number, number, number, number];
    this.controls.target.set(x, y, z);
    const r = Math.exp(far);
    this.camera.position.set(x + r * Math.sin(tilt) * Math.cos(turn), y + r * Math.sin(tilt) * Math.sin(turn), z + r * Math.cos(tilt));
    this.camera.lookAt(this.controls.target);
    if (k >= 1) (this.way = null, this.controls.update());
    return true;
  }

  /** The camera is at its new place; brings it there from the old one */
  private travel(from: number[]) {
    if (this.still) return;
    const to = this.place3();
    // The short way around
    from[0]! += Math.round((to[0]! - from[0]!) / (2 * Math.PI)) * 2 * Math.PI;
    if (from.every((a, i) => Math.abs(a - to[i]!) < 1e-6)) return;
    this.way = { from, to, began: performance.now() };
    this.glide(this.way.began);
  }

  /** Looks at the same place from another side */
  from(side: V3) {
    const old = this.place3();
    const far = this.camera.position.distanceTo(this.controls.target);
    this.camera.position.copy(this.controls.target).add(v(side).normalize().multiplyScalar(far));
    this.controls.update();
    this.travel(old);
    this.invalidate();
  }

  draw(limit = FINE) {
    // Near and far follow the distance, so the depth stays exact enough for thin walls
    const far = this.camera.position.distanceTo(this.controls.target);
    this.camera.near = this.camera.fov === FLAT ? Math.max(far / 60, far - Math.max(6000, this.size * 3)) : Math.max(1, far / 60);
    this.camera.far = this.camera.fov === FLAT ? far + 30000 : far * 20 + 20000;
    this.camera.updateProjectionMatrix();
    this.camera.updateMatrixWorld();
    this.robot.updateMatrixWorld();
    const back = this.robot.matrixWorld.clone().invert();
    const eye = this.camera.position.clone().applyMatrix4(back);
    const seen = new Frustum().setFromProjectionMatrix(this.camera.projectionMatrix.clone().multiply(this.camera.matrixWorldInverse).multiply(this.robot.matrixWorld));
    const scale = this.renderer.domElement.height / (2 * Math.tan((this.camera.fov * Math.PI) / 360));
    // In points of the page: a sharper display does not show more lines
    this.edges.uniforms.scale!.value = this.fine.uniforms.scale!.value = scale / this.renderer.getPixelRatio();
    for (const b of this.batches) b.arrange(eye, seen, scale, limit === COARSE ? limit : limit * (DETAIL[this.look?.detail ?? ""] ?? 1));
    this.renderer.render(this.scene, this.camera);
    this.onTurn?.(this.camera);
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
    this.data = data;
    this.tint = tint;
    this.slot = data.leaves.map(() => null);
    const users = data.shapes.map((): number[] => []);
    data.leaves.forEach((l, i) => !l.hidden && users[l.shape]!.push(i));
    // A batch with the same shape and number of uses stays, because a new one sends its whole mesh to the graphics card again
    const before = this.batches;
    this.batches = [];
    data.shapes.forEach((s, i) => {
      const body = s.key ? bodies.get(s.key) : undefined;
      const leaves = users[i]!;
      if (!body?.solid || !leaves.length) return;
      let g = this.geometries.get(s.key!);
      if (!g) this.geometries.set(s.key!, (g = geometry(body)));
      const material = s.glass ? this.glass : this.material;
      const at = before.findIndex((b) => b.body === body && b.leaves.length === leaves.length && b.material === material);
      const batch = at < 0 ? new Batch(body, g, leaves, material, g.bought ? this.fine : this.edges, this.style) : before.splice(at, 1)[0]!;
      batch.leaves = leaves;
      leaves.forEach((leaf, k) => (this.slot[leaf] = [batch, k]));
      this.batches.push(batch);
      if (at < 0) this.robot.add(...batch.objects());
    });
    for (const b of before) (this.robot.remove(...b.objects()), b.dispose());
    for (const key of this.geometries.keys()) {
      if (bodies.has(key)) continue;
      dispose(this.geometries.get(key)!);
      this.geometries.delete(key);
    }
    this.place(new Float32Array(data.leaves.flatMap((l) => l.matrix)));
    this.selected = new Set([...this.selected].filter((i) => i < data.leaves.length));
    this.paint();
  }

  /** Colours leaves, for example by their stress */
  colour(tint: Map<number, string>) {
    this.tint = tint;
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
        b.paint(k, base.set(this.data.leaves[leaf]!.color), tint.set(chosen ? this.accent : (green ?? 0)), chosen ? (this.selected.size > 12 ? 0.2 : 0.5) : green ? 0.85 : 0);
      });
    }
    this.solid.clear();
    if (this.material.transparent)
      for (const leaf of [...this.selected].slice(0, 400)) {
        const slot = this.slot[leaf];
        if (!slot) continue;
        const m = new Mesh(slot[0].shape.levels.at(-1)!.g, this.chosen);
        m.matrixAutoUpdate = false;
        m.matrix.copy(this.matrix(leaf));
        this.solid.add(m);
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
    let by = this.change();
    if (this.gizmo.mode === "translate") {
      const more = this.adjust(new Vector3().setFromMatrixPosition(by).toArray());
      if (more) (this.handle.position.add(v(more)), (by = this.change()));
    }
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
    // What is cut away cannot be clicked
    let [near, far] = [0, Infinity];
    if (this.plane) {
      const [here, along] = [this.plane.distanceToPoint(ray.origin), this.plane.normal.dot(ray.direction)];
      if (here < 0 && along <= 0) return null;
      if (here < 0) near = -here / along;
      else if (along < 0) far = -here / along;
    }
    for (const b of this.batches) {
      const h = b.hit(ray, hit?.distance ?? far, near);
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

  /** A wire in front of all parts at this place */
  pickWire(x: number, y: number): string | null {
    const part = this.pick(x, y);
    this.aim(x, y);
    const ray = this.ray.ray.clone().applyMatrix4(this.robot.matrixWorld.clone().invert());
    return this.wires.hit(ray, part ? v(part.point).distanceTo(ray.origin) : Infinity)?.wire ?? null;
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
    s.scale.set(0.2, 0.0375, 1).multiplyScalar(spread(this.camera.fov) / spread(NORMAL));
    s.position.copy(at);
    s.renderOrder = 3;
    return s;
  }

  bounds(only?: Set<number>) {
    const box = new Box3();
    for (const b of this.batches) {
      const own = new Box3(v(b.body.solid!.low), v(b.body.solid!.high));
      for (const leaf of b.leaves) if (!only || only.has(leaf)) box.union(own.clone().applyMatrix4(this.matrix(leaf)));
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
    camera.position.copy(target).addScaledVector(way, box.getSize(new Vector3()).length() * 1.75 * Math.max(1, height / width) * (spread(NORMAL) / spread(camera.fov)));
    // Seen from above, forward is up
    if (Math.abs(way.z) > 0.999) camera.up.set(1, 0, 0);
    camera.lookAt(target);
    camera.aspect = width / height;
    this.marks.visible = false;
    // A picture for a file or for Claude is complete also on a slow computer
    const { full, bare } = this;
    [this.full, this.bare] = [1, false];
    renderer.setSize(width, height, false);
    this.ratio(this.full);
    this.show();
    [this.full, this.bare] = [full, bare];
    const png = renderer.domElement.toDataURL("image/png").split(",")[1]!;
    camera.position.copy(old.place);
    camera.quaternion.copy(old.turn);
    camera.up.copy(old.up);
    target.copy(old.target);
    camera.aspect = old.aspect;
    renderer.setPixelRatio(old.ratio);
    renderer.setSize(old.size.x, old.size.y);
    this.draw();
    return png;
  }

  /** `from` is the direction to the camera. With `leaves` only these are in the picture. */
  fit(from?: V3, leaves?: number[], still = false) {
    const old = this.place3();
    const box = this.bounds(leaves && new Set(leaves));
    if (this.next && !leaves) box.union(new Box3().setFromObject(this.next));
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
    this.camera.position.copy(this.controls.target).add(way.multiplyScalar(Math.max(far, 20 / spread(this.camera.fov) * spread(NORMAL))));
    this.controls.update();
    if (still) this.way = null;
    else this.travel(old);
    this.invalidate();
  }

  /** Shows everything at once when one of these leaves is not in the picture. Without a flight, because the person did not ask for one. */
  see(leaves: number[]) {
    const box = this.bounds(new Set(leaves));
    if (box.isEmpty()) return;
    this.camera.updateMatrixWorld();
    const at = box.getCenter(new Vector3()).project(this.camera);
    if (Math.max(Math.abs(at.x), Math.abs(at.y)) > 0.9 || at.z > 1) this.fit(undefined, undefined, true);
  }

  /** The place where the next item of a lesson goes */
  ghost(body: Body | null, matrix?: number[]) {
    this.next?.geometry.dispose();
    this.next?.removeFromParent();
    this.next = null;
    if (body) {
      const g = new BufferGeometry();
      g.setAttribute("position", new BufferAttribute(body.positions, 3));
      g.setAttribute("normal", new BufferAttribute(body.normals, 3));
      g.setIndex(new BufferAttribute(body.indices, 1));
      this.next = new Mesh(g, new MeshStandardMaterial({ color: "#2f7df6", transparent: true, opacity: 0.38, depthWrite: false, roughness: 0.6 }));
      this.next.applyMatrix4(new Matrix4().fromArray(matrix!));
      this.next.renderOrder = 1;
      this.scene.add(this.next);
    }
    this.invalidate();
  }
  private next: Mesh<BufferGeometry> | null = null;

  private resize() {
    const { clientWidth: w, clientHeight: h } = this.parent;
    if (!w || !h) return;
    this.camera.aspect = w / h;
    this.camera.updateProjectionMatrix();
    this.renderer.setSize(w, h);
    this.draw(); // a new size clears the canvas
  }
}

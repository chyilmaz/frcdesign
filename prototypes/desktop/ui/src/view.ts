import {
  AmbientLight, Box3, BufferAttribute, BufferGeometry, Color, DirectionalLight, InstancedMesh, MeshStandardMaterial,
  PerspectiveCamera, Raycaster, Scene, Vector2, Vector3, WebGLRenderer,
} from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { leaves, type Model, type Node } from "./model";

const PLAIN = new Color(0xb4bcc8);
const SELECTED = new Color(0xf08a24);

/** Viewport: draws each part once with all its instances. Units are millimetres, Z is up. */
export class View {
  readonly renderer = new WebGLRenderer({ antialias: true, powerPreference: "high-performance" });
  readonly camera = new PerspectiveCamera(40, 1, 1, 50000);
  readonly controls: OrbitControls;
  meshes: InstancedMesh[] = [];
  onSelect: (node: Node | null) => void = () => {};
  private readonly scene = new Scene();
  private readonly ray = new Raycaster();
  private model: Model | null = null;
  private selected: Node[] = [];
  private waiting = false;
  private down = new Vector2();

  constructor(private readonly parent: HTMLElement) {
    const canvas = this.renderer.domElement;
    parent.append(canvas);
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2)); // cap the drawing buffer on hiDPI to save graphics memory
    this.scene.background = new Color(0xe9ecf1);
    this.scene.add(new AmbientLight(0xffffff, 1.2), this.camera);
    const light = new DirectionalLight(0xffffff, 2.2);
    light.position.set(-0.4, 0.6, 1);
    this.camera.add(light); // the light moves with the viewer
    this.camera.up.set(0, 0, 1);
    this.controls = new OrbitControls(this.camera, canvas);
    this.controls.addEventListener("change", () => this.invalidate());
    new ResizeObserver(() => this.resize()).observe(parent);
    canvas.addEventListener("pointerdown", (e) => this.down.set(e.clientX, e.clientY));
    canvas.addEventListener("click", (e) => {
      if (this.down.distanceTo(new Vector2(e.clientX, e.clientY)) < 4) this.onSelect(this.pick(e.clientX, e.clientY));
    });
    this.resize();
  }

  /** Draws before the next screen update; nothing is drawn while nothing changes */
  invalidate() {
    if (this.waiting) return;
    this.waiting = true;
    requestAnimationFrame(() => {
      this.waiting = false;
      this.draw();
    });
  }

  draw() {
    this.renderer.render(this.scene, this.camera);
  }

  load(model: Model) {
    for (const m of this.meshes) {
      m.removeFromParent();
      m.geometry.dispose();
      (m.material as MeshStandardMaterial).dispose();
      m.dispose();
    }
    this.model = model;
    this.selected = [];
    this.meshes = model.parts.map((p) => {
      const g = new BufferGeometry();
      g.setAttribute("position", new BufferAttribute(p.positions, 3));
      g.setAttribute("normal", new BufferAttribute(p.normals, 3));
      g.setIndex(new BufferAttribute(p.indices, 1));
      const mesh = new InstancedMesh(g, new MeshStandardMaterial({ metalness: 0.1, roughness: 0.6 }), p.instances.length);
      p.instances.forEach((node, i) => {
        mesh.setMatrixAt(i, node.world);
        mesh.setColorAt(i, PLAIN);
      });
      mesh.computeBoundingSphere();
      this.scene.add(mesh);
      return mesh;
    });
    this.invalidate();
  }

  fit() {
    const box = new Box3();
    for (const m of this.meshes) box.expandByObject(m);
    const size = box.getSize(new Vector3()).length();
    box.getCenter(this.controls.target);
    this.camera.position.copy(this.controls.target).add(new Vector3(-0.5, -0.9, 0.75).normalize().multiplyScalar(size));
    this.controls.update();
    this.invalidate();
  }

  pick(x: number, y: number): Node | null {
    const r = this.renderer.domElement.getBoundingClientRect();
    this.camera.updateMatrixWorld();
    this.ray.setFromCamera(new Vector2(((x - r.left) / r.width) * 2 - 1, 1 - ((y - r.top) / r.height) * 2), this.camera);
    const hit = this.ray.intersectObjects(this.meshes, false)[0];
    if (!hit || hit.instanceId === undefined) return null;
    return this.model!.parts[this.meshes.indexOf(hit.object as InstancedMesh)]!.instances[hit.instanceId]!;
  }

  highlight(node: Node | null) {
    const paint = (nodes: Node[], color: Color) => {
      for (const { instance } of nodes) {
        const mesh = this.meshes[instance!.part]!;
        mesh.setColorAt(instance!.index, color);
        mesh.instanceColor!.needsUpdate = true;
      }
    };
    paint(this.selected, PLAIN);
    this.selected = node ? leaves(node) : [];
    paint(this.selected, SELECTED);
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

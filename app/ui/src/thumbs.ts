/** Small pictures of library parts. One small canvas draws them one after the other, only while the window has nothing else to do. */
import { BufferAttribute, BufferGeometry, Color, LineBasicMaterial, LineSegments, Mesh, PerspectiveCamera, Scene, ShaderMaterial, Vector3, WebGLRenderer } from "three";
import { raw } from "./api";
import { geometry } from "./stage";
import { unpack } from "./store";
import type { Body } from "./types";

const SIZE = 184;
const FROM = new Vector3(-1, -1.3, 0.9).normalize();

type Sample = { body: Body & { color?: string }; at: number };
const samples = new Map<string, Promise<Sample["body"]>>();
/** The shape of a component; the last ones stay, because a click on a part comes right after its picture */
export function sample(key: string, length?: number): Promise<Sample["body"]> {
  const name = `${key} ${length ?? ""}`;
  const known = samples.get(name);
  if (known) return known;
  const found = raw("sample", { key, length }).then(unpack);
  samples.set(name, found);
  found.catch(() => samples.delete(name));
  if (samples.size > 24) samples.delete(samples.keys().next().value!);
  return found;
}

let studio: { renderer: WebGLRenderer; scene: Scene; camera: PerspectiveCamera; faces: ShaderMaterial; lines: LineBasicMaterial } | null = null;
function open() {
  const renderer = new WebGLRenderer({ antialias: true, alpha: true, preserveDrawingBuffer: true });
  renderer.setPixelRatio(1);
  renderer.setSize(SIZE, SIZE, false);
  const faces = new ShaderMaterial({
    uniforms: { base: { value: new Color() } },
    polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1,
    vertexShader: "attribute vec4 paint; varying vec3 n; varying vec4 p; void main() { n = normal; p = paint; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }",
    fragmentShader: `uniform vec3 base; varying vec3 n; varying vec4 p;
      void main() {
        vec3 m = normalize(gl_FrontFacing ? n : -n);
        float light = 0.42 + 0.3 * max(0.0, m.z) + 0.34 * max(0.0, dot(m, normalize(vec3(-0.35, -1.0, 0.5)))) + 0.12 * max(0.0, -m.x);
        gl_FragColor = vec4(mix(base, pow(p.rgb, vec3(2.2)), p.a) * light, 1.0);
        #include <colorspace_fragment>
      }`,
  });
  return (studio = { renderer, scene: new Scene(), camera: new PerspectiveCamera(22, 1, 1, 1e5), faces, lines: new LineBasicMaterial({ color: 0x101215, transparent: true, opacity: 0.5 }) });
}

function draw(body: Sample["body"]): string {
  const { renderer, scene, camera, faces, lines } = studio ?? open();
  const shape = geometry(body);
  const level = shape.levels[Math.min(1, shape.levels.length - 1)]!.g;
  const edges = new BufferGeometry().setAttribute("position", new BufferAttribute(shape.edges, 3));
  faces.uniforms.base!.value.set(body.color ?? "#a7adb5");
  const mesh = new Mesh(level, faces);
  // Thousands of lines on a small picture are only black
  const wires = shape.edges.length < 60000 ? [new LineSegments(edges, lines)] : [];
  const ball = level.boundingSphere!;
  camera.up.set(0, 0, 1);
  camera.position.copy(ball.center).addScaledVector(FROM, (ball.radius * 1.02) / Math.sin((11 * Math.PI) / 180));
  camera.lookAt(ball.center);
  camera.near = ball.radius;
  camera.far = ball.radius * 12;
  camera.updateProjectionMatrix();
  scene.add(mesh, ...wires);
  renderer.render(scene, camera);
  scene.clear();
  edges.dispose();
  for (const l of shape.levels) l.g.dispose();
  return renderer.domElement.toDataURL("image/webp", 0.85);
}

const pictures = new Map<string, string>();
const wanted = new Map<string, (picture: string) => void>();
let busy = false;
let quiet = 0;
/** No picture is drawn while the list moves */
export const pause = () => void (quiet = performance.now() + 180);
const idle = () => new Promise<void>((r) => ("requestIdleCallback" in window ? requestIdleCallback(() => r(), { timeout: 400 }) : setTimeout(r, 30)));

async function work() {
  if (busy) return;
  busy = true;
  // The newest request is what the person looks at
  for (let one = [...wanted].at(-1); one; one = [...wanted].at(-1)) {
    const [key, done] = one;
    try {
      const body = await sample(key);
      await idle();
      while (performance.now() < quiet) await new Promise((r) => setTimeout(r, 60));
      if (!wanted.has(key)) continue;
      if (body.solid) pictures.set(key, draw(body));
    } catch {
      pictures.set(key, "");
    }
    wanted.delete(key);
    done(pictures.get(key) ?? "");
  }
  busy = false;
}

export const known = (key: string) => pictures.get(key);
/** Asks for a picture; the answer is a function that takes the request back */
export function ask(key: string, done: (picture: string) => void): () => void {
  wanted.set(key, done);
  void work();
  return () => void wanted.delete(key);
}
/** Other files of makers give other pictures */
export const forget = () => (pictures.clear(), samples.clear());

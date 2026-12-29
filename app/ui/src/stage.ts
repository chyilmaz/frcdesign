/** Material, light and detail of the 3D picture. A shape is drawn once for all its uses, in the coarsest mesh that looks the same. */
import {
  BufferAttribute, BufferGeometry, Color, CustomBlending, DepthTexture, DirectionalLight, DynamicDrawUsage, FloatType, Frustum, InstancedBufferAttribute,
  InstancedBufferGeometry, InstancedMesh, LineSegments, Matrix4, Mesh, MeshBasicMaterial, MeshStandardMaterial, Object3D, OrthographicCamera, PCFShadowMap,
  PerspectiveCamera, PlaneGeometry, PMREMGenerator, Ray, Scene, ShaderMaterial, ShadowMaterial, Sphere, SrcColorFactor, Vector2, Vector3, WebGLRenderer,
  WebGLRenderTarget, ZeroFactor,
} from "three";
import { RoomEnvironment } from "three/addons/environments/RoomEnvironment.js";
import { MeshBVH } from "three-mesh-bvh";
import type { Body } from "./types";

/** Error on the screen that nobody sees, in pixels of the display. The same at rest and in motion, so nothing jumps. */
const FINE = 0.6;
/** For a computer that is too slow for that: what is smaller than this is not drawn */
const COARSE = 5;

/** The cut of the section view: the colour of the inside, and 1 while there is a cut */
export const cut = { on: { value: 0 }, color: { value: new Color() } };

/** Clear plastic */
export const GLASS = 0.32;

/** `paint` has the colour of the file of the maker, with alpha 0 where the colour of the item counts. `tint` is mixed over both. */
export const surface = (glass = false) => {
  const m = new MeshStandardMaterial({ ...(glass && { transparent: true, opacity: GLASS, depthWrite: false }), polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 });
  m.onBeforeCompile = (s) => {
    s.uniforms.cutOn = cut.on;
    s.uniforms.cutColor = cut.color;
    s.vertexShader = s.vertexShader
      .replace("#include <common>", "#include <common>\nattribute vec4 paint; attribute vec3 base; attribute vec4 tint; varying vec3 vPaint; varying float vMetal;\nvec3 linear(vec3 c) { return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(0.04045, c)); }")
      .replace("#include <begin_vertex>", `#include <begin_vertex>
        vec3 c = mix(base, linear(paint.rgb), paint.a);
        float high = max(c.r, max(c.g, c.b)), low = min(c.r, min(c.g, c.b));
        // Bare metal is drawn in a light grey; a colour, black and white are paint or plastic
        vMetal = (1.0 - smoothstep(0.08, 0.25, (high - low) / max(high, 0.001))) * smoothstep(0.16, 0.3, high) * (1.0 - smoothstep(0.82, 0.95, low)) * (1.0 - tint.a);
        vPaint = mix(c, tint.rgb, tint.a);`);
    s.fragmentShader = s.fragmentShader
      .replace("#include <common>", "#include <common>\nvarying vec3 vPaint; varying float vMetal; uniform float cutOn; uniform vec3 cutColor;")
      // The back of a face is the inside of a solid that is cut. A flat colour with thin lines looks like a filled cut.
      .replace("#include <dithering_fragment>", `#include <dithering_fragment>
        if (cutOn > 0.5 && !gl_FrontFacing) gl_FragColor = vec4(cutColor * (mod(gl_FragCoord.x + gl_FragCoord.y, 12.0) < 1.6 ? 0.72 : 1.0), 1.0);`)
      .replace("#include <color_fragment>", "diffuseColor.rgb = vPaint;")
      .replace("#include <roughnessmap_fragment>", "float roughnessFactor = mix(0.78, 0.36, vMetal);")
      .replace("#include <metalnessmap_fragment>", "float metalnessFactor = 0.75 * vMetal;");
  };
  return m;
};

/** Edges of all uses of a shape in one draw call */
export const edgeMaterial = () =>
  new ShaderMaterial({
    // `closer` brings the lines before their faces
    uniforms: { color: { value: new Color() }, strength: { value: 1 }, closer: { value: 0.9994 }, scale: { value: 0 } }, transparent: true, clipping: true,
    vertexShader: `#include <clipping_planes_pars_vertex>
      attribute mat4 place; uniform float closer; uniform float scale; varying float vSeen;
      void main() {
        // The last row of the matrix is not used, so it brings the size of the item. Lines that would lie side by side fade:
        // all of them with the distance, and those of a small item first.
        mat4 m = place; float size = m[0][3]; m[0][3] = 0.0;
        vec4 mvPosition = modelViewMatrix * m * vec4(position, 1.0);
        float pixels = scale / max(1.0, -mvPosition.z);
        vSeen = scale > 0.0 && size > 0.0 ? mix(0.18, 1.0, smoothstep(0.35, 1.7, pixels)) * smoothstep(5.0, 45.0, size * pixels) : 1.0; mvPosition.xyz *= closer; gl_Position = projectionMatrix * mvPosition; #include <clipping_planes_vertex>
      }`.replace("; #include", ";\n#include"),
    fragmentShader: `#include <clipping_planes_pars_fragment>
      uniform vec3 color; uniform float strength; varying float vSeen;
      void main() {
        #include <clipping_planes_fragment>
        gl_FragColor = vec4(color, strength * vSeen);
      }`,
  });

type Level = { mesh: InstancedMesh; tint: InstancedBufferAttribute; base: InstancedBufferAttribute; error: number };
type Geometry = { levels: { g: BufferGeometry; error: number }[]; edges: Float32Array; bvh: MeshBVH | null; bought: boolean };

/** What is drawn of each item */
export type Style = { faces: boolean; lines: boolean };

/** Graphics data of a body, shared by all scenes */
export function geometry(body: Body): Geometry {
  const solid = body.solid!;
  const position = new BufferAttribute(body.positions, 3);
  const normal = new BufferAttribute(body.normals, 3);
  const paint = new Uint8Array((body.positions.length / 3) * 4);
  let at = 0;
  for (const f of solid.faces) {
    if (f.color) {
      const [r, g, b] = [(f.color >> 16) & 255, (f.color >> 8) & 255, f.color & 255];
      for (let i = at * 3; i < (at + f.triangles) * 3; i++) paint.set([r, g, b, 255], body.indices[i]! * 4);
    }
    at += f.triangles;
  }
  const color = new BufferAttribute(paint, 4, true);
  const make = (indices: Uint32Array, error: number) => {
    const g = new BufferGeometry();
    g.setAttribute("position", position);
    g.setAttribute("normal", normal);
    g.setAttribute("paint", color);
    g.setIndex(new BufferAttribute(indices, 1));
    const middle = new Vector3().fromArray(solid.low).add(new Vector3().fromArray(solid.high)).multiplyScalar(0.5);
    g.boundingSphere = new Sphere(middle, middle.distanceTo(new Vector3().fromArray(solid.high)));
    return { g, error };
  };
  // The points of each edge are a chain; the graphics card wants pairs
  const pairs = new Float32Array(solid.edges.reduce((n, e) => n + Math.max(0, e.points - 1) * 6, 0));
  let [from, to] = [0, 0];
  for (const e of solid.edges) {
    for (let i = from; i < from + e.points - 1; i++, to += 6) pairs.set(body.edges.subarray(i * 3, i * 3 + 6), to);
    from += e.points;
  }
  return { levels: [make(body.indices, 0), ...body.coarse.map((c) => make(c.indices, c.error))], edges: pairs, bvh: null, bought: body.coarse.length > 0 };
}

export function dispose(g: Geometry) {
  for (const l of g.levels) l.g.dispose();
}

/** All uses of one shape */
export class Batch {
  readonly levels: Level[];
  readonly lines: LineSegments;
  private readonly place: InstancedBufferAttribute;
  private readonly matrices: Matrix4[];
  private readonly spheres: Sphere[];
  private readonly colors: { base: Color; tint: Color; mix: number }[];
  /** Mesh of each use now; -1 is outside of the picture */
  private now: Int8Array;
  /** Size of 1 mm at each use when the meshes were chosen */
  private pixels: Float32Array;

  constructor(readonly body: Body, readonly shape: Geometry, public leaves: number[], readonly material: MeshStandardMaterial, edges: ShaderMaterial, private readonly style: Style) {
    const n = leaves.length;
    this.levels = shape.levels.map(({ g, error }) => {
      const own = new BufferGeometry();
      for (const name of ["position", "normal", "paint"]) own.setAttribute(name, g.getAttribute(name));
      own.setIndex(g.index);
      own.boundingSphere = g.boundingSphere;
      const [tint, base] = [new InstancedBufferAttribute(new Float32Array(n * 4), 4), new InstancedBufferAttribute(new Float32Array(n * 3), 3)];
      own.setAttribute("tint", tint);
      own.setAttribute("base", base);
      const mesh = new InstancedMesh(own, material, n);
      mesh.instanceMatrix.setUsage(DynamicDrawUsage);
      mesh.frustumCulled = false; // each use is tested alone
      mesh.castShadow = mesh.receiveShadow = !material.transparent;
      mesh.count = 0;
      mesh.visible = false;
      return { mesh, tint, base, error };
    });
    const wires = new InstancedBufferGeometry();
    wires.setAttribute("position", new BufferAttribute(shape.edges, 3));
    wires.setAttribute("place", (this.place = new InstancedBufferAttribute(new Float32Array(n * 16), 16)));
    wires.instanceCount = 0;
    this.lines = new LineSegments(wires, edges);
    this.lines.frustumCulled = false;
    this.matrices = leaves.map(() => new Matrix4());
    this.spheres = leaves.map(() => new Sphere());
    this.colors = leaves.map(() => ({ base: new Color(), tint: new Color(), mix: 0 }));
    this.now = new Int8Array(n).fill(-2);
    this.pixels = new Float32Array(n);
  }

  objects(): Object3D[] {
    return [...this.levels.map((l) => l.mesh), this.lines];
  }

  matrix(k: number, m: Float32Array, at: number) {
    this.matrices[k]!.fromArray(m, at);
    this.spheres[k]!.copy(this.shape.levels[0]!.g.boundingSphere!).applyMatrix4(this.matrices[k]!);
    this.now[k] = -2;
  }

  paint(k: number, base: Color, tint: Color, mix: number) {
    const c = this.colors[k]!;
    c.base.copy(base);
    c.tint.copy(tint);
    c.mix = mix;
    this.now[k] = -2;
  }

  /** Chooses the mesh of each use. `scale` is pixels for 1 mm in the distance of 1 mm. */
  arrange(eye: Vector3, seen: Frustum, scale: number, limit: number): boolean {
    let changed = false;
    for (let k = 0; k < this.leaves.length; k++) {
      const s = this.spheres[k]!;
      let level = -1;
      const pixels = scale / Math.max(1, eye.distanceTo(s.center) - s.radius);
      if (seen.intersectsSphere(s) && !(limit === COARSE && s.radius * 2 * pixels < COARSE)) {
        for (level = this.levels.length - 1; level > 0 && this.levels[level]!.error * pixels > limit; level--);
      }
      // Crossing the size at which the lines go away counts as a change
      if (s.radius * pixels > 5 !== s.radius * this.pixels[k]! > 5) changed = true;
      this.pixels[k] = pixels;
      if (level !== this.now[k]) [this.now[k], changed] = [level, true];
    }
    if (changed) this.fill();
    return changed;
  }

  private fill() {
    const counts = this.levels.map(() => 0);
    let near = 0;
    for (let k = 0; k < this.leaves.length; k++) {
      const level = this.now[k]!;
      if (level < 0) continue;
      const [l, n, c] = [this.levels[level]!, counts[level]!++, this.colors[k]!];
      l.mesh.setMatrixAt(n, this.matrices[k]!);
      l.base.setXYZ(n, c.base.r, c.base.g, c.base.b);
      l.tint.setXYZW(n, c.tint.r, c.tint.g, c.tint.b, c.mix);
      if (!this.style.lines || (this.style.faces && this.spheres[k]!.radius * this.pixels[k]! <= 5)) continue;
      this.matrices[k]!.toArray(this.place.array, near * 16);
      // With lines alone nothing fades
      this.place.array[near++ * 16 + 3] = this.style.faces ? this.spheres[k]!.radius : 0;
    }
    this.levels.forEach((l, i) => {
      l.mesh.count = counts[i]!;
      l.mesh.visible = this.style.faces && counts[i]! > 0;
      l.mesh.instanceMatrix.needsUpdate = l.base.needsUpdate = l.tint.needsUpdate = true;
    });
    (this.lines.geometry as InstancedBufferGeometry).instanceCount = near;
    this.lines.visible = near > 0;
    this.place.needsUpdate = true;
  }

  /** Nearest hit of a ray in the coordinates of the robot, on the finest mesh */
  hit(ray: Ray, best: number, from = 0): { k: number; face: number; distance: number; point: Vector3 } | null {
    let found = null;
    const { shape } = this;
    for (let k = 0; k < this.leaves.length; k++) {
      if (!ray.intersectsSphere(this.spheres[k]!)) continue;
      const m = this.matrices[k]!;
      const own = ray.clone().applyMatrix4(m.clone().invert());
      shape.bvh ??= new MeshBVH(shape.levels[0]!.g, { indirect: true });
      const h = shape.bvh.raycastFirst(own, 2, from, best);
      if (h && h.distance < best) found = { k, face: h.faceIndex!, distance: (best = h.distance), point: h.point.clone().applyMatrix4(m) };
    }
    return found;
  }

  dispose() {
    for (const l of this.levels) (l.mesh.dispose(), l.mesh.geometry.dispose());
    this.lines.geometry.dispose();
  }
}

/** Light, ground shadow and the better picture when nothing moves */
export class Stage {
  readonly sun = new DirectionalLight(0xffffff, 1.9);
  readonly ground = new Mesh(new PlaneGeometry(1, 1), new ShadowMaterial({ opacity: 0.22 }));
  private occlusion: Occlusion | null = null;

  constructor(private readonly renderer: WebGLRenderer, private readonly scene: Scene, private readonly camera: PerspectiveCamera) {
    const light = new PMREMGenerator(renderer);
    scene.environment = light.fromScene(new RoomEnvironment(), 0.04).texture;
    scene.environmentRotation.set(Math.PI / 2, 0, 0); // Z is up here
    scene.environmentIntensity = 0.72;
    light.dispose();
    renderer.shadowMap.enabled = true;
    renderer.shadowMap.type = PCFShadowMap;
    renderer.shadowMap.autoUpdate = false;
    this.sun.castShadow = true;
    this.sun.shadow.mapSize.set(2048, 2048);
    this.sun.shadow.bias = -0.0004;
    this.sun.shadow.normalBias = 1.2;
    this.ground.receiveShadow = true;
    scene.add(this.sun, this.sun.target, this.ground);
  }

  /** The light and its shadow follow the size of the robot */
  around(center: Vector3, radius: number, floor: number) {
    const r = Math.max(radius, 50);
    this.sun.target.position.copy(center);
    this.sun.position.copy(center).add(new Vector3(-0.45, -0.55, 1.15).normalize().multiplyScalar(r * 3));
    Object.assign(this.sun.shadow.camera, { left: -r * 1.05, right: r * 1.05, top: r * 1.05, bottom: -r * 1.05, near: r, far: r * 6 });
    this.sun.shadow.camera.updateProjectionMatrix();
    this.ground.position.set(center.x, center.y, floor - 0.6);
    this.ground.scale.setScalar(r * 12);
    this.renderer.shadowMap.needsUpdate = true;
  }

  /** Soft dark corners where parts touch, drawn over the finished picture. `without` has no surface, for example lines. */
  corners(without: Object3D[], radius: number) {
    const { renderer, camera, scene } = this;
    const size = renderer.getDrawingBufferSize(new Vector2());
    this.occlusion ??= new Occlusion();
    const shown = without.map((o) => o.visible);
    without.forEach((o) => (o.visible = false));
    const background = scene.background;
    scene.background = null;
    this.occlusion.draw(renderer, scene, camera, size, radius);
    scene.background = background;
    without.forEach((o, i) => (o.visible = shown[i]!));
  }
}

const screen = "varying vec2 vUv; void main() { vUv = uv; gl_Position = vec4(position.xy, 0.0, 1.0); }";

/** Ambient occlusion from the depth of the picture */
class Occlusion {
  private readonly depth = new WebGLRenderTarget(1, 1, { depthTexture: new DepthTexture(1, 1, FloatType) });
  private readonly dark = new WebGLRenderTarget(1, 1);
  private readonly plain = new MeshBasicMaterial();
  private readonly eye = new OrthographicCamera(-1, 1, 1, -1, 0, 1);
  private readonly find = new ShaderMaterial({
    depthTest: false, depthWrite: false, vertexShader: screen,
    uniforms: { depth: { value: null }, back: { value: new Matrix4() }, ahead: { value: new Matrix4() }, size: { value: new Vector2() }, radius: { value: 1 } },
    fragmentShader: `
      varying vec2 vUv; uniform sampler2D depth; uniform mat4 back, ahead; uniform vec2 size; uniform float radius;
      vec3 at(vec2 uv) { vec4 p = back * vec4(vec3(uv, texture2D(depth, uv).x) * 2.0 - 1.0, 1.0); return p.xyz / p.w; }
      vec3 slope(vec3 p, vec2 d) { vec3 a = at(vUv + d) - p, b = p - at(vUv - d); return abs(a.z) < abs(b.z) ? a : b; }
      void main() {
        if (texture2D(depth, vUv).x >= 1.0) { gl_FragColor = vec4(1.0); return; }
        vec3 p = at(vUv);
        vec3 n = normalize(cross(slope(p, vec2(1.0 / size.x, 0.0)), slope(p, vec2(0.0, 1.0 / size.y))));
        float turn = 6.2832 * fract(52.9829 * fract(dot(floor(mod(gl_FragCoord.xy, 4.0)), vec2(0.0671, 0.5837)) + dot(floor(mod(gl_FragCoord.xy, 4.0)), vec2(0.25, 0.0625))));
        float sum = 0.0;
        for (int i = 0; i < 48; i++) {
          float k = (float(i) + 0.5) / 48.0, a = float(i) * 2.39996 + turn;
          float z = 1.0 - k, r = sqrt(1.0 - z * z);
          vec3 d = vec3(cos(a) * r, sin(a) * r, z);
          vec3 t = normalize(abs(n.x) > 0.5 ? cross(n, vec3(0.0, 1.0, 0.0)) : cross(n, vec3(1.0, 0.0, 0.0)));
          float far = radius * mix(0.03, 1.0, fract(k * 7.13) * fract(k * 7.13));
          vec3 q = p + (t * d.x + cross(n, t) * d.y + n * d.z) * far;
          vec4 c = ahead * vec4(q, 1.0);
          vec2 uv = c.xy / c.w * 0.5 + 0.5;
          float over = at(uv).z - q.z;
          sum += step(0.02 * far, over) * smoothstep(1.0, 0.0, over / (radius * 1.5)) * mix(0.6, 1.0, z);
        }
        gl_FragColor = vec4(vec3(clamp(1.0 - 1.15 * sum / 48.0, 0.0, 1.0)), 1.0);
      }`,
  });
  /** Removes the pattern of 4 x 4 pixels and multiplies the picture */
  private readonly put = new ShaderMaterial({
    depthTest: false, depthWrite: false, transparent: true, blending: CustomBlending, blendSrc: ZeroFactor, blendDst: SrcColorFactor, vertexShader: screen,
    uniforms: { dark: { value: null }, depth: { value: null }, size: { value: new Vector2() } },
    fragmentShader: `
      varying vec2 vUv; uniform sampler2D dark, depth; uniform vec2 size;
      void main() {
        float here = texture2D(depth, vUv).x, sum = 0.0, all = 0.0;
        for (int x = -2; x < 2; x++) for (int y = -2; y < 2; y++) {
          vec2 uv = vUv + (vec2(float(x), float(y)) + 0.5) / size;
          float w = exp(-abs(texture2D(depth, uv).x - here) * 2000.0 / max(1.0 - here, 0.001) * 0.05) + 0.001;
          sum += w * texture2D(dark, uv).x;
          all += w;
        }
        gl_FragColor = vec4(vec3(sum / all), 1.0);
      }`,
  });
  private readonly sheet = new Mesh(new PlaneGeometry(2, 2), this.find);

  draw(renderer: WebGLRenderer, scene: Scene, camera: PerspectiveCamera, size: Vector2, radius: number) {
    this.sheet.frustumCulled = false;
    for (const t of [this.depth, this.dark]) if (t.width !== size.x || t.height !== size.y) t.setSize(size.x, size.y);
    const [f, p] = [this.find.uniforms, this.put.uniforms];
    f.depth!.value = p.depth!.value = this.depth.depthTexture;
    f.back!.value.copy(camera.projectionMatrixInverse);
    f.ahead!.value.copy(camera.projectionMatrix);
    f.size!.value.copy(size);
    p.size!.value.copy(size);
    f.radius!.value = radius;
    p.dark!.value = this.dark.texture;
    const clear = renderer.autoClear;
    scene.overrideMaterial = this.plain;
    renderer.setRenderTarget(this.depth);
    renderer.clear();
    renderer.render(scene, camera);
    scene.overrideMaterial = null;
    this.sheet.material = this.find;
    renderer.setRenderTarget(this.dark);
    renderer.render(this.sheet, this.eye);
    renderer.setRenderTarget(null);
    renderer.autoClear = false;
    this.sheet.material = this.put;
    renderer.render(this.sheet, this.eye);
    renderer.autoClear = clear;
  }
}

export { COARSE, FINE };

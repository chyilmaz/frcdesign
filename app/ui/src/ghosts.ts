/** Pictures of items at places where they are not yet, and the marks of the centre of mass */
import { BufferAttribute, BufferGeometry, CanvasTexture, DoubleSide, Group, InstancedMesh, Matrix4, MeshLambertMaterial, Sprite, SpriteMaterial } from "three";
import type { Body, V3 } from "./types";
import type { View } from "./view";

const drawn = new WeakMap<View, { ghosts: Group; marks: Group }>();

function groups(view: View) {
  let g = drawn.get(view);
  if (!g) {
    g = { ghosts: new Group(), marks: new Group() };
    view.overlay.add(g.ghosts, g.marks);
    drawn.set(view, g);
  }
  return g;
}

/** Shows leaves at other places; an empty list removes all. One call of the graphics card for each shape. */
export function ghosts(view: View, list: { leaf: number; matrix: number[] }[], bodyOf: (leaf: number) => Body | undefined) {
  const { ghosts: group } = groups(view);
  for (const o of [...group.children] as InstancedMesh[]) {
    group.remove(o);
    o.geometry.dispose();
    (o.material as MeshLambertMaterial).dispose();
    o.dispose();
  }
  const shapes = new Map<Body, number[][]>();
  for (const { leaf, matrix } of list) {
    const body = bodyOf(leaf);
    if (!body?.solid) continue;
    const have = shapes.get(body);
    if (have) have.push(matrix);
    else shapes.set(body, [matrix]);
  }
  for (const [body, matrices] of shapes) {
    const g = new BufferGeometry();
    g.setAttribute("position", new BufferAttribute(body.positions, 3));
    g.setAttribute("normal", new BufferAttribute(body.normals, 3));
    // A coarse mesh is enough for many copies
    const coarse = matrices.length > 20 ? body.coarse?.[0]?.indices : undefined;
    g.setIndex(new BufferAttribute(coarse ?? body.indices, 1));
    const m = new InstancedMesh(g, new MeshLambertMaterial({ color: 0x30a46c, transparent: true, opacity: 0.55, side: DoubleSide, depthWrite: false }), matrices.length);
    matrices.forEach((x, i) => m.setMatrixAt(i, new Matrix4().fromArray(x)));
    m.renderOrder = 1;
    m.frustumCulled = false;
    group.add(m);
  }
  view.invalidate();
}

/** A round mark with four fields, as on drawings, and a text beside it */
function centre(at: V3, text: string, color: string, view: View): Sprite[] {
  const canvas = Object.assign(document.createElement("canvas"), { width: 96, height: 96 });
  const c = canvas.getContext("2d")!;
  c.translate(48, 48);
  for (let i = 0; i < 4; i++) {
    c.beginPath();
    c.moveTo(0, 0);
    c.arc(0, 0, 40, (i * Math.PI) / 2, ((i + 1) * Math.PI) / 2);
    c.fillStyle = i % 2 ? "#fff" : color;
    c.fill();
  }
  c.beginPath();
  c.arc(0, 0, 40, 0, 7);
  c.lineWidth = 6;
  c.strokeStyle = color;
  c.stroke();
  const s = new Sprite(new SpriteMaterial({ map: new CanvasTexture(canvas), depthTest: false, sizeAttenuation: false }));
  s.scale.setScalar(0.03 * view.spriteScale());
  s.position.set(...at);
  s.renderOrder = 7;
  const l = view.label(text, s.position, color);
  l.center.set(0.5, -0.9);
  l.renderOrder = 7;
  return [s, l];
}

export function centres(view: View, list: { at: V3; text: string; color: string }[]) {
  const { marks } = groups(view);
  for (const o of [...marks.children] as Sprite[]) {
    marks.remove(o);
    o.material.map?.dispose();
    o.material.dispose();
  }
  for (const m of list) marks.add(...centre(m.at, m.text, m.color, view));
  view.invalidate();
}

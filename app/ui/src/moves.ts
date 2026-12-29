/** Movement of the joints in the view, without a change of the project */
import { Matrix4, Vector3 } from "three";
import { call, raw } from "./api";
import { showDrives } from "./belts";
import { number } from "./i18n";
import { clear, label } from "./snapping";
import { doc, instanceAt, s, set, viewport } from "./store";
import type { Joint, SceneData, V3 } from "./types";
import { showWires } from "./Wiring";

export type Values = Record<string, number>;
export type Stop = { names: [string, string]; point: V3 };

/** Joints that a person moves: no other joint and no chain moves them */
export const freeJoints = () => doc().assemblies.flatMap((a) => a.joints.filter((j) => j.kind !== "fixed" && !j.follows && !a.loops?.some((l) => l.sets.includes(j.id))));
export const rangeOf = (j: Joint): [number, number] => j.limits ?? (j.kind === "slider" ? [-500, 500] : [-180, 180]);
export const unitOf = (j: { kind: string }) => (j.kind === "slider" ? "mm" : "°");
export const nowOf = (j: Joint) => s.values[j.id] ?? j.value;

let marked = false;
/** A label at a point of the robot */
export function point(p: V3 | null, text = "", color = "#dc2626") {
  const view = viewport.view;
  if (!view || (!p && !marked)) return;
  marked = !!p;
  clear(view.extra);
  if (p) view.extra.add(label(text, p, color));
  view.invalidate();
}

const hit = (at: Stop | null | undefined) => (at ? point(at.point, `${at.names[0]} · ${at.names[1]}`) : point(null));

let resting = 0;
/** Shows positions of joints without a change of the project, fast enough for a slider */
export async function pose(values: Values) {
  set({ values: { ...s.values, ...values } });
  viewport.view?.place(new Float32Array(await raw("poses", { values: s.values })));
  void showDrives();
  clearTimeout(resting);
  resting = window.setTimeout(rest, 250);
}

/** After a movement the wires and the numbers of the items also know the new places */
async function rest() {
  if (s.playing || s.preview) return;
  const { values, state } = s;
  const scene = await call<SceneData>("scene", { values });
  if (s.values === values && s.state === state && !s.preview) set({ scene });
  void showWires();
}

/** What touches when a movement begins does not stop it */
let [base, last] = [{} as Values, 0];
function start(): Values {
  if (performance.now() - last > 600) base = { ...s.values };
  last = performance.now();
  return base;
}

let [wanted, working] = [null as Values | null, null as Promise<void> | null];
/** Goes to these positions, or to the first collision before them if the person wants it. The newest positions win. */
export function move(values: Values): Promise<void> {
  wanted = { ...wanted, ...values };
  return (working ??= (async () => {
    try {
      while (wanted) {
        const to = wanted;
        wanted = null;
        hit(await step(to));
      }
    } finally {
      working = null;
    }
  })());
}

async function step(to: Values): Promise<Stop | null> {
  if (!s.stops) {
    await pose(to);
    return null;
  }
  const r = await call<{ values: Values; stop: Stop | null }>("advance", { values: s.values, to, base: start() });
  await pose(r.values);
  return r.stop;
}

let turn = 0;
const frame = () => new Promise<number>(requestAnimationFrame);
/** Ends every movement that goes by itself */
export const stop = () => (turn++, s.playing && set({ playing: null }), point(null));

/** Goes to a pose, together with all joints */
export async function go(values: Values, ms = 900) {
  stop();
  const mine = turn;
  const from = Object.fromEntries(freeJoints().map((j) => [j.id, nowOf(j)]));
  const names = Object.keys(values).filter((id) => Math.abs((from[id] ?? 0) - values[id]!) > 1e-9);
  if (document.documentElement.dataset.motion === "off") ms = 0;
  if (!names.length) return pose(values);
  const began = await frame();
  for (let k = ms ? 0 : 1; ; ) {
    if (ms) k = Math.min(1, ((await frame()) - began) / ms);
    if (mine !== turn) return;
    const part = k * k * (3 - 2 * k);
    const at = await step(k === 1 ? values : Object.fromEntries(names.map((id) => [id, (from[id] ?? 0) + (values[id]! - (from[id] ?? 0)) * part])));
    if (at) return hit(at);
    if (k === 1) return;
  }
}

/** Moves one joint from end to end until `stop`; it turns at its ends, and at a collision if joints stop there */
export async function play(joint: Joint, speed: () => number) {
  stop();
  const mine = turn;
  set({ playing: joint.id });
  const [low, high] = rangeOf(joint);
  let [way, before] = [1, await frame()];
  while (mine === turn) {
    const now = await frame();
    if (mine !== turn) return;
    const by = Math.min(0.1, (now - before) / 1000) * speed() * way;
    before = now;
    const to = Math.min(high, Math.max(low, nowOf(joint) + by));
    if (to === low) way = 1;
    if (to === high) way = -1;
    const at = await step({ [joint.id]: to });
    hit(at);
    if (at) way = -way;
  }
}

/** If a joint can move the item at this path */
function moves(path: string[]): boolean {
  return path.some((_, i) => {
    const at = instanceAt(path.slice(0, i + 1));
    for (let id: string | undefined = at?.instance.id, n = 0; id && n < 1000; n++) {
      const j: Joint | undefined = at!.assembly.joints.find((x) => x.child === id);
      if (j && j.kind !== "fixed") return true;
      id = j?.parent;
    }
    return false;
  });
}

/** Lets the person pull parts in the view. The joints find their positions, inside the limits and with everything that follows them. */
export function pulling() {
  const view = viewport.view!;
  const canvas = view.renderer.domElement;
  let held: { leaf: number; path: string[]; local: Vector3 } | null = null;
  let [mouse, busy] = [null as [number, number] | null, false];
  const follow = async () => {
    if (busy) return;
    busy = true;
    try {
      while (held && mouse) {
        const [x, y] = mouse;
        mouse = null;
        const at = held.local.clone().applyMatrix4(view.matrix(held.leaf)).toArray();
        const r = await call<{ values: Values; stop?: Stop | null } | null>("pull", { path: held.path, point: at, ray: view.line(x, y), values: s.values, ...(s.stops && { base: start() }) });
        if (!r) break;
        await pose(r.values);
        const names = freeJoints().filter((j) => j.id in r.values).map((j) => `${j.name} ${number(nowOf(j), 1)} ${unitOf(j)}`);
        if (!held) break;
        if (r.stop) hit(r.stop);
        else point(held.local.clone().applyMatrix4(view.matrix(held.leaf)).toArray() as V3, names.slice(0, 2).join(", "), "#30a46c");
      }
    } finally {
      busy = false;
    }
  };
  // Before the camera takes the pointer
  canvas.parentElement!.addEventListener("pointerdown", (e) => {
    if (!s.pull || e.target !== canvas || e.button || s.preview || s.driving || view.gizmo.axis) return;
    const pick = view.pick(e.clientX, e.clientY);
    const path = pick && s.scene.leaves[pick.leaf]?.path;
    if (!path || !moves(path)) return;
    stop();
    held = { leaf: pick.leaf, path, local: new Vector3(...pick.point).applyMatrix4(new Matrix4().copy(view.matrix(pick.leaf)).invert()) };
    view.controls.enabled = false;
    canvas.style.cursor = "grabbing";
  }, true);
  addEventListener("pointermove", (e) => held && ((mouse = [e.clientX, e.clientY]), void follow().catch(() => {})));
  const drop = () => {
    if (!held) return;
    [held, view.controls.enabled] = [null, true];
    canvas.style.cursor = "";
    window.setTimeout(() => held || point(null), 1200);
  };
  addEventListener("pointerup", drop);
  addEventListener("pointercancel", drop);
}

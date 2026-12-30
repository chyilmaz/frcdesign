import { useSyncExternalStore } from "react";
import { call, raw } from "./api";
import { error, setLanguage } from "./i18n";
import type {
  Analysis, Assembly, Body, Component, Doc, Edge, Face, Imported, Instance, Look, McpState, Offer, Overlaps, Pick, SceneData, Section, Settings, State, Transform,
} from "./types";
import type { TeamState } from "./Team";
import type { View } from "./view";
import { effective } from "./power";
import type { OpenMenu } from "./Menu";
import { showWires } from "./Wiring";

export type Side = "lighten" | "plate" | "wire" | "check";
export type Tool = "select" | "move" | "rotate" | "mate" | "measure" | "edges";
export type Tab = "checks" | "fits" | "motion" | "strength" | "bom" | "simulate" | "wiring" | "history" | "log";
/** The sketch of a feature that is open */
export type SketchEdit = { part: string; feature: string };

export type Store = {
  state: State | null;
  scene: SceneData;
  bodies: Map<string, Body>;
  /** Path of the selected instance */
  selected: string[] | null;
  wire: string | null;
  /** More instances in the same assembly */
  also: string[][];
  feature: string | null;
  joint: string | null;
  tool: Tool;
  picks: Pick[];
  edges: number[];
  analysis: Analysis | null;
  analysing: boolean;
  /** Result for the drawing as it is now; a change removes it */
  overlaps: Overlaps | "busy" | null;
  library: Map<string, Component>;
  settings: Settings | null;
  /** The ones of a new installation, for the reset */
  standard: Settings | null;
  /** A change that a client proposes and the person has not decided about */
  offer: Offer | null;
  mcp: McpState | null;
  /** What the core knows about the server of the team */
  team: TeamState | null;
  /** The view shows the proposal and not the project */
  preview: { document: Doc; scene: SceneData; /** A comparison: colours of all leaves, and the window from which it came */ look?: { title: string; tint: string[]; back: Store["dialog"] } } | null;
  tab: Tab;
  /** The lower side is open */
  panel: boolean;
  /** The columns are open */
  left: boolean;
  right: boolean;
  /** Tool in the right column; without one it shows the selection */
  side: Side | null;
  /** Page of the left column */
  list: "tree" | "library";
  /** Menu of the right button */
  menu: OpenMenu | null;
  /** Page of the start menu, or null while the person works on the robot */
  home: "projects" | "new" | "learn" | "profile" | null;
  sketch: SketchEdit | null;
  driving: boolean;
  values: Record<string, number>;
  message: { text: string; kind: "error" | "info" } | null;
  busy: number;
  /** Numbers of something that was made and is made again */
  making: { id: string; name: string; old: string; values: Record<string, number | string | boolean> } | null;
  dialog: "make" | "robot" | "calculate" | "settings" | "palette" | "template" | "export" | "recovery" | "parts" | "about" | "versions" | "merge" | "team" | "backups" | "imported" | "onshape" | null;
  /** Page of the settings */
  page: string;
  section: Section | null;
  /** Differences of the opened project of the older application */
  imported: Imported[];
  snap: boolean;
  /** A dragged part snaps to holes, shafts and faces */
  magnet: boolean;
  /** The guide for the first robot is open */
  lesson: boolean;
  /** Number of a newer version of the application */
  update: string | null;
};

export let s: Store = {
  state: null, scene: { shapes: [], leaves: [], places: {} }, bodies: new Map(), selected: null, wire: null, also: [], feature: null, joint: null, tool: "select", picks: [],
  edges: [], analysis: null, analysing: false, overlaps: null, library: new Map(), settings: null, standard: null, offer: null, mcp: null, team: null, preview: null, tab: "checks", panel: false, left: true, right: true, side: null, list: "library", menu: null, home: null, sketch: null,
  driving: false, values: {}, message: null, busy: 0, making: null, dialog: null, page: "general", section: null, imported: [], snap: true, magnet: true, lesson: false, update: null,
};
const listeners = new Set<() => void>();

export function set(change: Partial<Store>) {
  // Who asks for a page of the lower side wants to see it
  s = { ...s, ...(change.tab && { panel: true }), ...(change.side && { right: true }), ...(change.list && { left: true }), ...change };
  for (const l of listeners) l();
}

export function useStore<T>(pick: (s: Store) => T): T {
  return useSyncExternalStore((l) => (listeners.add(l), () => listeners.delete(l)), () => pick(s));
}

/** Set by the viewport */
export const viewport: { view: View | null } = { view: null };

let gone = 0;
export function say(text: string, kind: "error" | "info" = "info") {
  set({ message: { text, kind } });
  clearTimeout(gone);
  gone = window.setTimeout(() => set({ message: null }), kind === "error" ? 9000 : 3500);
}

/** Runs something and shows an error instead of throwing it */
export async function attempt<T>(work: () => Promise<T>): Promise<T | undefined> {
  set({ busy: s.busy + 1 });
  try {
    return await work();
  } catch (e) {
    say(error(String(e instanceof Error ? e.message : e)), "error");
  } finally {
    set({ busy: s.busy - 1 });
  }
}

export function unpack(data: ArrayBuffer): Body {
  const size = new DataView(data).getUint32(0, true);
  const head = JSON.parse(new TextDecoder().decode(new Uint8Array(data, 4, size)));
  const none = { positions: new Float32Array(), normals: new Float32Array(), indices: new Uint32Array(), edges: new Float32Array(), coarse: [] };
  if (!head.solid) return { ...head, ...none };
  const { vertices, triangles, edge_points } = head.solid;
  let at = 4 + size;
  const floats = (n: number) => new Float32Array(data, (at += n * 4) - n * 4, n);
  const positions = floats(vertices * 3);
  const normals = floats(vertices * 3);
  const indices = new Uint32Array(data, (at += triangles * 12) - triangles * 12, triangles * 3);
  const edges = floats(edge_points * 3);
  const coarse = (head.solid.coarse ?? []).map((c: { triangles: number; error: number }) => ({ error: c.error, indices: new Uint32Array(data, (at += c.triangles * 12) - c.triangles * 12, c.triangles * 3) }));
  return { ...head, positions, normals, indices, edges, coarse };
}

/** Loads the shapes of a scene that are not here yet. A failed one is asked again, because a missing file can be there now. */
export async function shapes(scene: SceneData, known = s.bodies): Promise<Map<string, Body>> {
  const wanted = [...new Set(scene.shapes.map((x) => x.key).filter((k): k is string => !!k))];
  const bodies = new Map<string, Body>();
  await Promise.all(wanted.map(async (key) => bodies.set(key, (known.get(key)?.solid ? known.get(key)! : unpack(await raw("body", { key }))))));
  return bodies;
}

const GREEN = "#30a46c";
let turn = 0;

let fading = 0;
/** Reads the scene again and shows it; only the newest request counts. `outside`: another program made the change, so its items are green for some seconds. */
export async function redraw(outside = false) {
  const mine = ++turn;
  const preview = s.preview;
  const scene = preview ? preview.scene : await call<SceneData>("scene", { values: s.values });
  const bodies = await shapes(scene);
  if (mine !== turn) return;
  // The bodies of the project stay loaded while a proposal is shown
  if (preview) for (const [k, b] of s.bodies) bodies.has(k) || bodies.set(k, b);
  const tint = new Map<number, string>();
  if (preview?.look) {
    preview.look.tint.forEach((color, i) => tint.set(i, color));
    set({ bodies });
  } else if (preview || outside) {
    const known = new Map(s.scene.leaves.map((l) => [l.path.join(), l]));
    scene.leaves.forEach((l, i) => {
      const old = known.get(l.path.join());
      const same = old && s.scene.shapes[old.shape]?.key === scene.shapes[l.shape]?.key && old.matrix.every((x, k) => Math.abs(x - l.matrix[k]!) < 1e-6);
      if (!same) tint.set(i, GREEN);
    });
  }
  set(preview ? { bodies } : { scene, bodies });
  viewport.view?.load(scene, bodies, tint);
  clearTimeout(fading);
  if (!preview && tint.size) fading = window.setTimeout(() => viewport.view?.untint(), 5000);
  void showWires();
  mark();
}

/** Goes up with every state of a document. A revision is not enough: two projects can have the same one. */
let states = 0;
export async function overlaps() {
  const mine = states;
  set({ overlaps: "busy" });
  const found = await attempt(() => call<Overlaps>("overlaps", { values: s.values }));
  if (mine === states) set({ overlaps: found ?? null });
}

let later = 0;
/** Checks the project after a short time. `asked`: the person wants it, also when the settings do not. */
export function analyse(asked = false) {
  clearTimeout(later);
  if (!asked && s.settings && !s.settings.check_auto) return set({ analysis: null, analysing: false });
  later = window.setTimeout(async () => {
    const mine = states;
    set({ analysing: true });
    const analysis = await call<Analysis>("analysis").catch(() => null);
    if (mine !== states) return;
    set({ analysis, analysing: false });
    if (s.settings && effective(s.settings).overlaps_auto && !s.overlaps && s.scene.leaves.length > 1) void overlaps();
  }, 250);
}

let saving = 0;
/** Saves the project file by itself some time after the last change, if the person wants it */
export function saveLater() {
  clearTimeout(saving);
  const { settings, state } = s;
  if (!settings?.save_project || !state?.path || !state.dirty) return;
  saving = window.setTimeout(() => attempt(async () => {
    const saved = await call<State>("save_auto");
    // A newer change is on its way, and it starts the next save
    if (s.state && saved.project === s.state.project && saved.revision === s.state.revision) set({ state: saved });
  }), settings.save_after_s * 1000);
}

/** Takes a new state of the document. An answer that comes after a newer one is not taken. */
export async function take(state: State, outside = false) {
  if (s.state?.project === state.project && state.revision < s.state.revision) return;
  states++;
  const other = s.state && (s.state.document.root !== state.document.root || s.state.project !== state.project);
  const empty = !s.scene.leaves.length;
  // A change is a change of the project, so the view shows the project again
  set({ state, preview: null, ...(other ? { selected: null, wire: null, also: [], values: {}, picks: [], sketch: null, analysis: null, joint: null, feature: null } : {}) });
  const alive = (p: string[]) => !!instanceAt(p);
  if (s.selected && !alive(s.selected)) set({ selected: null, feature: null, also: [] });
  set({ also: s.also.filter(alive), picks: [], edges: [], overlaps: null });
  if (s.sketch && !state.document.parts.find((p) => p.id === s.sketch!.part)?.features.some((f) => f.id === s.sketch!.feature)) set({ sketch: null });
  saveLater();
  await redraw(outside);
  analyse();
  if (other || empty) viewport.view?.fit(undefined, undefined, true);
}

export async function run(command: object): Promise<string[] | undefined> {
  return attempt(async () => {
    const r = await call<{ touched: string[]; state: State }>("run", { command });
    await take(r.state);
    return r.touched;
  });
}

/** A request that gives a state, with or without more */
export async function change(name: string, args: object = {}) {
  return attempt(async () => {
    const r = await call(name, args);
    await take(r.state ?? r);
    return r;
  });
}

// ---- reading the document --------------------------------------------------------------------------------------------

export const doc = () => s.state!.document;
export const assemblyOf = (d: Doc, id: string) => d.assemblies.find((a) => a.id === id);

/** The instance at a path with the assembly that has it */
export function instanceAt(path: string[], d = s.state?.document): { assembly: Assembly; instance: Instance } | null {
  let assembly = d && assemblyOf(d, d.root);
  let found: { assembly: Assembly; instance: Instance } | null = null;
  for (const id of path) {
    const instance = assembly?.instances.find((i) => i.id === id);
    if (!assembly || !instance) return null;
    found = { assembly, instance };
    assembly = instance.source.type === "assembly" ? assemblyOf(d!, instance.source.id) : undefined;
  }
  return found;
}

/** Path to an instance by its ID alone; an assembly that is used twice gives the first use */
export const pathOf = (id: string) => {
  const leaf = s.scene.leaves.find((l) => l.path.includes(id));
  return leaf?.path.slice(0, leaf.path.indexOf(id) + 1) ?? null;
};

const starts = (path: string[], with_: string[]) => with_.every((id, i) => path[i] === id);
export const leavesUnder = (path: string[]) => s.scene.leaves.flatMap((l, i) => (starts(l.path, path) ? [i] : []));

/** The instance and everything that is joined below it */
function movesWith(path: string[]): string[][] {
  const at = instanceAt(path);
  if (!at) return [];
  const [out, next] = [new Set<string>(), [path.at(-1)!]];
  for (let id = next.pop(); id; id = next.pop()) {
    if (out.has(id)) continue;
    out.add(id);
    next.push(...at.assembly.joints.filter((j) => j.parent === id).map((j) => j.child));
  }
  return [...out].map((id) => [...path.slice(0, -1), id]);
}

export const selection = () => (s.selected ? [s.selected, ...s.also] : []);

/** Shows the selection, the picks and the gizmo in the viewport */
export function mark() {
  const view = viewport.view;
  view?.wires.select(s.wire);
  if (!view || s.preview || s.driving) return void view?.handleOn(null);
  const paths = selection();
  view.select(paths.flatMap(leavesUnder));
  const label = measured();
  view.mark({
    faces: s.picks.map(({ leaf, face }) => ({ leaf, face })),
    edges: s.edges.map((edge) => ({ leaf: s.selected ? leavesUnder(s.selected)[0]! : 0, edge })),
    ...(label && { line: label.line, label: label.text }),
  });
  if ((s.tool === "move" || s.tool === "rotate") && s.selected) {
    const first = leavesUnder(s.selected)[0];
    if (first === undefined) return view.handleOn(null);
    const moving = [...new Set(paths.flatMap(movesWith).flatMap(leavesUnder))];
    view.handleOn(s.tool === "move" ? "translate" : "rotate", moving, view.matrix(first));
  } else view.handleOn(null);
}

export function select(path: string[] | null, more = false) {
  if (more && path && s.selected) {
    const same = (a: string[], b: string[]) => a.join() === b.join();
    if (same(path, s.selected)) set({ selected: s.also[0] ?? null, also: s.also.slice(1) });
    else if (path.length === s.selected.length && starts(path, s.selected.slice(0, -1)))
      set({ also: s.also.some((p) => same(p, path)) ? s.also.filter((p) => !same(p, path)) : [...s.also, path] });
  } else set({ selected: path, wire: null, also: [], feature: null, joint: null, edges: [], picks: [] });
  mark();
}

/** The person clicks an item to see it, so a tool that does not work with it makes room */
export function choose(path: string[] | null, more = false) {
  if (path && s.side && s.side !== "lighten") set({ side: null });
  select(path, more);
}

export const bodyOf = (leaf: number): Body | undefined => s.bodies.get(s.scene.shapes[s.scene.leaves[leaf]?.shape ?? -1]?.key ?? "");
export const faceOf = (p: Pick): Face | undefined => bodyOf(p.leaf)?.solid?.faces[p.face];
export const edgeOf = (leaf: number, edge: number): Edge | undefined => bodyOf(leaf)?.solid?.edges[edge];

/** A measured length with the digits and the units of the settings */
export const length = (mm: number) => `${mm.toFixed(s.settings?.decimals ?? 3)} mm${s.settings?.inches ? ` · ${(mm / 25.4).toFixed(Math.min(4, (s.settings.decimals ?? 3) + 1))} in` : ""}`;

/** Distance between two picks: along the normal for parallel planes, between axes for parallel cylinders */
export function measured(): { text: string; line: [[number, number, number], [number, number, number]] } | null {
  if (s.tool !== "measure" || s.picks.length !== 2) return null;
  const [a, b] = s.picks as [Pick, Pick];
  const [fa, fb] = [faceOf(a), faceOf(b)];
  const view = viewport.view!;
  const place = (p: Pick, q: number[], w: 0 | 1) => {
    const m = view.matrix(p.leaf).elements;
    return [0, 1, 2].map((i) => m[i]! * q[0]! + m[i + 4]! * q[1]! + m[i + 8]! * q[2]! + w * m[i + 12]!) as [number, number, number];
  };
  const dot = (x: number[], y: number[]) => x[0]! * y[0]! + x[1]! * y[1]! + x[2]! * y[2]!;
  const sub = (x: number[], y: number[]) => x.map((v, i) => v - y[i]!) as [number, number, number];
  if (fa?.surface === "plane" && fb?.surface === "plane") {
    const n = place(a, fa.normal, 0);
    if (Math.abs(dot(n, place(b, fb.normal, 0))) > 1 - 1e-9) {
      const d = dot(n, sub(b.point, a.point));
      return { text: length(Math.abs(d)), line: [a.point, [0, 1, 2].map((i) => a.point[i]! + n[i]! * d) as [number, number, number]] };
    }
    return { text: `${((Math.acos(Math.min(1, Math.abs(dot(n, place(b, fb.normal, 0))))) * 180) / Math.PI).toFixed(s.settings?.decimals ?? 3)}°`, line: [a.point, b.point] };
  }
  if (fa?.surface === "cylinder" && fb?.surface === "cylinder") {
    const [ca, cb, n] = [place(a, fa.center, 1), place(b, fb.center, 1), place(a, fa.axis, 0)];
    if (Math.abs(dot(n, place(b, fb.axis, 0))) > 1 - 1e-9) {
      const d = sub(cb, ca);
      const along = dot(d, n);
      const end = cb.map((v, i) => v - along * n[i]!) as [number, number, number];
      return { text: length(Math.hypot(...sub(end, ca))), line: [ca, end] };
    }
  }
  return { text: length(Math.hypot(...sub(b.point, a.point))), line: [a.point, b.point] };
}

export const moveSelection = (by: Transform) => change("move", { paths: selection(), by, values: s.values });

// ---- settings and proposals ------------------------------------------------------------------------------------------

export async function loadSettings() {
  const r = await call<{ settings: Settings; standard: Settings }>("settings");
  set({ standard: r.standard });
  takeSettings(r.settings);
}

/** Uses settings that the core has already */
export function takeSettings(settings: Settings) {
  setLanguage(settings.language);
  if (settings.theme) document.documentElement.dataset.theme = settings.theme;
  else delete document.documentElement.dataset.theme;
  const { look } = effective(settings);
  const still = look.motion === "off" || (!look.motion && matchMedia("(prefers-reduced-motion: reduce)").matches);
  Object.assign(document.documentElement.dataset, { motion: still ? "off" : "on", accent: look.accent, density: look.density });
  document.documentElement.style.fontSize = `${13 * look.size}px`;
  set({ settings, magnet: settings.magnet });
  const { view } = viewport;
  view?.theme();
  view?.apply(look, still, settings.turn_speed, settings.zoom_to_pointer, settings.mouse);
  snapping();
}

/** Steps of the handle: the ones of the settings, or none */
export const snapping = () => viewport.view?.snap((s.snap && s.settings?.step_mm) || null, (s.snap && s.settings?.step_degrees) || null);

/** Changes the picture and remembers it */
export const look = (change: Partial<Look>) => saveSettings({ ...s.settings!, look: { ...s.settings!.look, ...change } });

let saved: Promise<unknown> = Promise.resolve();

export const saveSettings = (settings: Settings) =>
  attempt(async () => {
    const old = s.settings;
    // At once in the window: a second change before the answer must start from this one
    takeSettings(settings);
    const now = (saved = saved.catch(() => {}).then(() => call("set_settings", { settings })));
    try {
      await now;
    } catch (e) {
      if (old && s.settings === settings) takeSettings(old);
      throw e;
    }
    if (old?.rules !== settings.rules || old.check_auto !== settings.check_auto || old.overlaps_auto !== settings.overlaps_auto) analyse();
    saveLater();
  });

export async function loadLibrary() {
  const all = await call<Component[]>("library", { text: "" });
  set({ library: new Map(all.map((c) => [c.id, c])) });
}

/** Reads the change that Claude proposes, if the person wants to be asked */
export const readOffer = async () => set({ offer: (await call<{ proposal: Offer | null }>("assistant")).proposal });

export async function showProposal(on: boolean) {
  await attempt(async () => {
    set({ preview: on ? await call("proposal_scene") : null });
    await redraw();
  });
}

export async function decide(name: "accept" | "reject") {
  await attempt(async () => {
    const r = await call(name);
    set({ preview: null });
    if (name === "accept") await take(r);
    else await redraw();
    await readOffer();
  });
}

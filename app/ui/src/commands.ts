/** Everything that the person can start: the bar, the keys and the command list use the same entries */
import { call, chooseFile, confirm } from "./api";
import { arrange, isLocked } from "./Arrange";
import { startBuilding } from "./Building";
import { mayLeave } from "./Dialogs";
import { BASE, make } from "./features";
import { error, t } from "./i18n";
import { KEYS, keyOf, pressed, shown } from "./keys";
import { cutWith } from "./Look";
import { analyse, assemblyOf, change, leavesUnder, loadLibrary, look, mark, moveSelection, redraw, run, s, say, select, selection, set, attempt, instanceAt, type Tool, viewport } from "./store";
import type { Imported } from "./types";

export type Command = { id: string; name: string; key?: string; run: () => void; off?: boolean };
const PROJECT = [{ name: "FRCDesign", extensions: ["frcdesign"] }];
/** A project of the older application is `proje.json`, alone or in its folder */
const OLD = { name: "FRC Tasarım", extensions: ["json"] };

/** The list of what a project of the older application lost */
export async function showImported() {
  const imported = await call<Imported[] | null>("import_notes");
  if (imported) set({ imported, dialog: "imported" });
}

export async function open(path?: string, old = false) {
  if (!(await mayLeave())) return;
  const chosen = path ?? (await chooseFile("open", t("Open project"), old ? [OLD] : [...PROJECT, OLD]));
  if (!chosen) return;
  const r = await change("open", { path: chosen });
  if (r?.recovered) say(t("An interrupted save was completed."));
  if (r?.migrated_from) say(t("The project has an older format. The next save updates it and keeps a copy of the old one."));
  if (r) await showImported();
}

export async function save(as = false) {
  const d = s.state!;
  const path = !as && d.path ? d.path : await chooseFile("save", t("Save project"), PROJECT, `${d.document.name}.frcdesign`);
  if (!path) return;
  await attempt(async () => {
    set({ state: await call("save", { path }) });
    say(t("Saved"));
  });
}

/** In all holes of the selection that continue each other; without a selection in the whole robot */
export async function addScrews(quiet = false) {
  const r = await change("add_screws", { paths: selection() });
  if (!r) return;
  const { added, already, failed } = r.screws as { added: number; already: number; failed: Record<string, number> };
  const why = Object.entries(failed).map(([text, n]) => `${error(text)} (${n})`);
  if (quiet && !added) return;
  if (!added && !already && !why.length) return say(t("No holes of two items are on one axis."));
  say([t("{0} screws with nuts added.", added), ...why].join(" "), why.length ? "error" : "info");
}

export function tool(next: Tool) {
  set({ tool: next, picks: [], edges: [], ...(next !== "select" && { explode: null }) });
  mark();
}

const ids = () => selection().map((p) => p.at(-1)!);

/** Asks first when other items are joined to the ones that go */
async function remove() {
  const { assembly } = instanceAt(s.selected!)!;
  const gone = new Set(ids());
  const joined = assembly.joints.filter((j) => gone.has(j.parent) !== gone.has(j.child));
  const names = [...new Set(joined.map((j) => assembly.instances.find((i) => i.id === (gone.has(j.parent) ? j.child : j.parent))?.name))];
  if (joined.length && s.settings?.ask_delete && !(await confirm(t("These items are joined to it and stay without a joint: {0}. Delete?", names.slice(0, 4).join(", ") + (names.length > 4 ? " …" : "")), t("Delete"), t("Cancel")))) return;
  await run({ do: "delete", ids: ids() });
}

/** Everything that is joined to the selection, in both directions */
function linked() {
  const { assembly } = instanceAt(s.selected!)!;
  const [found, next] = [new Set(ids()), ids()];
  for (let id = next.pop(); id; id = next.pop())
    for (const j of assembly.joints)
      if (j.parent === id || j.child === id) for (const other of [j.parent, j.child]) if (!found.has(other)) (found.add(other), next.push(other));
  const at = s.selected!.slice(0, -1);
  const paths = [...found].map((id) => [...at, id]);
  set({ selected: s.selected, also: paths.filter((p) => p.join() !== s.selected!.join()) });
  mark();
}

/** Turns the selection a quarter about its middle */
function quarter(axis: 0 | 2) {
  const leaves = leavesUnder(s.selected!);
  const box = viewport.view!.bounds(new Set(leaves));
  if (box.isEmpty()) return; // all of it is hidden
  const { min, max } = box;
  const [x, y, z] = [(min.x + max.x) / 2, (min.y + max.y) / 2, (min.z + max.z) / 2];
  const h = Math.SQRT1_2;
  moveSelection(axis === 2 ? { at: [x + y, y - x, 0], rotation: [0, 0, h, h] } : { at: [0, y + z, z - y], rotation: [h, 0, 0, h] });
}

const others = () => {
  const keep = new Set(ids());
  return instanceAt(s.selected!)!.assembly.instances.filter((i) => !keep.has(i.id) && !i.hidden).map((i) => i.id);
};
const hidden = () => s.state?.document.assemblies.flatMap((a) => a.instances.filter((i) => i.hidden).map((i) => i.id)) ?? [];
const paste = () => change("paste", { assembly: s.state!.document.root, by: { at: [50, 0, 0], rotation: [0, 0, 0, 1] } }).then((r) => r?.touched?.[0] && (select([r.touched[0]]), set({ also: r.touched.slice(1).map((id: string) => [id]) }), mark()));

/** The chosen items become one item; nothing moves */
async function group() {
  const [path, { assembly }] = [s.selected!, instanceAt(s.selected!)!];
  const r = await run({ do: "group", assembly: assembly.id, instances: ids(), name: t("Group {0}", s.state!.document.assemblies.length) });
  if (r?.[0]) select([...path.slice(0, -1), r[0]]);
}

async function ungroup() {
  const [path, { assembly }] = [s.selected!, instanceAt(s.selected!)!];
  const r = await run({ do: "ungroup", assembly: assembly.id, instance: path.at(-1) });
  const paths = r?.map((id) => [...path.slice(0, -1), id]).filter((p) => instanceAt(p));
  if (paths?.length) (set({ selected: paths[0]!, also: paths.slice(1) }), mark());
}

const lock = (locked: boolean) => run({ do: "lock", ids: ids(), locked });

const fold = (change: Partial<typeof s.folded>) => {
  const folded = { ...s.folded, ...change };
  set({ folded });
  try {
    localStorage.setItem("folded", JSON.stringify(folded));
  } catch {
    // only a convenience
  }
};

const X: [number, number, number][] = [[0, -1, 0.0001], [-1, 0, 0.0001], [0, -0.0001, 1], [-1, -1.3, 0.9]];

export function commands(): Command[] {
  const has = !!s.selected;
  const at = s.selected && instanceAt(s.selected);
  const joints = at ? at.assembly.joints.filter((j) => ids().some((id) => j.child === id)) : [];
  const several = selection().length > 1;
  const locks = selection().map(isLocked);
  const panel = (id: string, tool: typeof s.arrange, name: string): Command => ({ id, name, off: !has, run: () => set({ arrange: s.arrange === tool ? null : tool, explode: null }) });
  const all: Command[] = [
    { id: "new", name: t("New project"), run: () => set({ dialog: "new" }) },
    { id: "open", name: t("Open project"), run: () => open() },
    { id: "save", name: t("Save"), run: () => save() },
    { id: "save_as", name: t("Save as"), run: () => save(true) },
    { id: "undo", name: t("Undo"), off: !s.state?.undo.length || !!s.sketch, run: () => change("undo") },
    { id: "redo", name: t("Redo"), off: !s.state?.redo.length || !!s.sketch, run: () => change("redo") },
    { id: "template", name: t("Add from a template"), run: () => set({ dialog: "template" }) },
    { id: "make", name: t("Make a part"), run: () => set({ dialog: "make" }) },
    { id: "robot", name: t("Robot wizard"), run: () => set({ dialog: "robot" }) },
    { id: "calculate", name: t("Calculators"), run: () => set({ dialog: "calculate" }) },
    { id: "part", name: t("New part"), run: async () => {
      const f = { ...make("extrude"), frame: BASE };
      f.name = t(f.name);
      const r = await run({ do: "put_part", part: { name: t("Part {0}", s.state!.document.parts.length + 1), material: "aluminium_6061", features: [f] }, place: { assembly: s.state!.document.root } });
      if (r?.[1]) (select([r[1]]), set({ feature: f.id, sketch: { part: r[0]!, feature: f.id } }));
    } },
    { id: "import", name: t("Import STEP"), run: async () => {
      const path = await chooseFile("open", t("Import STEP"), [{ name: "STEP", extensions: ["step", "stp"] }]);
      if (path) (await change("import_step", { path })) && viewport.view?.fit();
    } },
    { id: "onshape", name: "Onshape", run: () => set({ dialog: "onshape" }) },
    { id: "export", name: t("Export"), run: () => set({ dialog: "export" }) },
    { id: "open-old", name: t("Open a project of FRC Tasarım"), run: () => open(undefined, true) },
    { id: "library", name: t("Import team library"), run: async () => {
      const path = await chooseFile("open", t("Import team library"), [{ name: "JSON", extensions: ["json"] }]);
      if (path) attempt(async () => (say(t("{0} components added", (await call("import_library", { path })).added)), await loadLibrary(), await redraw(), analyse()));
    } },
    { id: "select", name: t("Select"), run: () => tool("select") },
    { id: "move", name: t("Move"), run: () => tool("move") },
    { id: "rotate", name: t("Rotate"), run: () => tool("rotate") },
    { id: "mate", name: t("Put a face or a hole on another one"), run: () => tool("mate") },
    { id: "screws", name: t("Put screws in holes"), run: () => addScrews() },
    { id: "measure", name: t("Measure"), run: () => tool("measure") },
    { id: "duplicate", name: t("Duplicate"), off: !has, run: () => run({ do: "duplicate", assembly: at!.assembly.id, instances: selection().map((p) => p.at(-1)), by: { at: [50, 0, 0], rotation: [0, 0, 0, 1] } }) },
    { id: "delete", name: t("Delete"), off: !has, run: remove },
    { id: "copy", name: t("Copy items"), off: !has, run: () => attempt(async () => say(t("{0} items copied. You can paste them in another project too.", await call("copy", { assembly: at!.assembly.id, ids: ids() })))) },
    { id: "paste", name: t("Paste"), run: paste },
    { id: "all", name: t("Select everything"), run: () => {
      const paths = assemblyOf(s.state!.document, s.state!.document.root)!.instances.filter((i) => !i.hidden).map((i) => [i.id]);
      select(paths[0] ?? null);
      set({ also: paths.slice(1) });
      mark();
    } },
    { id: "linked", name: t("Select everything that is joined"), off: !has, run: linked },
    { id: "detach", name: t("Take off: remove the joints of the selection"), off: !joints.length, run: () => run({ do: "batch", label: "Take off", commands: joints.map((j) => ({ do: "delete_joint", assembly: at!.assembly.id, joint: j.id })) }) },
    panel("arrange", "linear", t("Arrange: rows, circles, align")),
    panel("mirror", "mirror", t("Mirror")),
    panel("align", "align", t("Align")),
    panel("angle", "turn", t("Turn by an angle")),
    { id: "straighten", name: t("Straighten"), off: !has, run: () => void arrange({ tool: "straighten" }) },
    { id: "replace", name: t("Replace with another part"), off: !at || selection().some((p) => instanceAt(p)?.instance.source.type === "assembly"), run: () => set({ dialog: "replace" }) },
    { id: "group", name: t("Make a group"), off: !several, run: group },
    { id: "ungroup", name: t("Dissolve the group"), off: several || at?.instance.source.type !== "assembly", run: ungroup },
    { id: "lock", name: t("Lock"), off: !has || locks.every(Boolean), run: () => lock(true) },
    { id: "unlock", name: t("Unlock"), off: !selection().some((p) => instanceAt(p)?.instance.locked), run: () => lock(false) },
    { id: "box", name: t("Box that keeps a place free"), run: () => set({ dialog: "box" }) },
    { id: "explode", name: t("Pieces apart"), run: () => (tool("select"), set({ explode: s.explode === "pieces" ? null : "pieces", arrange: null })) },
    { id: "steps", name: t("Steps of the assembly in 3D"), run: () => (tool("select"), set({ explode: s.explode === "steps" ? null : "steps", arrange: null })) },
    { id: "balance", name: t("Show the centre of mass"), run: () => set({ balance: !s.balance }) },
    { id: "fold", name: t("Hide or show the side panels"), run: () => fold(s.folded.left && s.folded.right ? { left: false, right: false } : { left: true, right: true }) },
    { id: "fold_left", name: t("Hide or show the left panel"), run: () => fold({ left: !s.folded.left }) },
    { id: "fold_right", name: t("Hide or show the right panel"), run: () => fold({ right: !s.folded.right }) },
    { id: "turn", name: t("Turn 90°"), off: !has, run: () => quarter(2) },
    { id: "tilt", name: t("Tilt 90°"), off: !has, run: () => quarter(0) },
    { id: "hide", name: t("Hide the selection"), off: !has, run: () => run({ do: "hide", ids: ids(), hidden: true }) },
    { id: "isolate", name: t("Show only the selection"), off: !has, run: () => run({ do: "hide", ids: others(), hidden: true }).then(() => viewport.view?.fit()) },
    { id: "show", name: t("Show hidden items"), off: !hidden().length, run: () => run({ do: "hide", ids: hidden(), hidden: false }) },
    { id: "fit", name: has ? t("Go to the selection") : t("Show everything"), run: () => viewport.view?.fit(undefined, has ? selection().flatMap(leavesUnder) : undefined) },
    { id: "fit_all", name: t("Show everything"), run: () => viewport.view?.fit() },
    { id: "clear", name: t("See through"), run: () => look({ mode: s.settings!.look.mode === "clear" ? "edges" : "clear" }) },
    { id: "section", name: t("Cut"), run: () => cutWith(s.section ? null : { axis: 1, at: null, flip: false }) },
    { id: "flat", name: t("Parallel view"), run: () => look({ flat: !s.settings!.look.flat }) },
    ...(["View from the right", "View from behind", "View from above", "View from a corner"] as const).map((name, i) => ({ id: `view${i}`, name: t(name), run: () => viewport.view?.fit(X[i]) })),
    { id: "parts", name: t("Parts of makers"), run: () => set({ dialog: "parts" }) },
    { id: "recovery", name: t("Recover unsaved work"), run: () => set({ dialog: "recovery" }) },
    { id: "exercises", name: t("Exercises"), run: () => set({ dialog: "exercises" }) },
    { id: "versions", name: t("Versions"), run: () => set({ dialog: "versions" }) },
    { id: "team", name: t("Team"), run: () => set({ dialog: "team" }) },
    { id: "building", name: t("Build a robot, item by item"), run: () => void startBuilding() },
    { id: "lesson", name: t("First robot, step by step"), run: () => set({ lesson: true }) },
    { id: "settings", name: t("Settings"), run: () => set({ dialog: "settings" }) },
    { id: "keys", name: t("Keys"), run: () => set({ dialog: "settings", page: "keys" }) },
    { id: "palette", name: t("Commands"), run: () => set({ dialog: "palette" }) },
    { id: "about", name: t("About FRCDesign"), run: () => set({ dialog: "about" }) },
  ];
  return all.map((c) => ({ ...c, key: c.id in KEYS && keyOf(c.id) ? shown(keyOf(c.id)) : undefined }));
}

/** Keys that work when no field has the focus */
export function onKey(e: KeyboardEvent) {
  if (s.sketch || s.dialog || (e.target as HTMLElement).closest?.("input:not([type=range]), textarea, select")) return;
  const key = pressed(e);
  // The person does not see the project while a proposal is shown
  if (!key || s.driving || (s.preview && e.key !== "Escape")) return;
  const id = key === "escape" ? key : key === "mod+y" ? "redo" : Object.keys(KEYS).find((k) => keyOf(k) === key);
  if (!id || (id === "copy" && getSelection()?.toString())) return;
  e.preventDefault();
  if (id === "escape") return s.arrange ? set({ arrange: null }) : s.explode ? set({ explode: null }) : s.section && !s.selected && s.tool === "select" ? cutWith(null) : s.tool === "select" ? select(null) : tool("select");
  const c = commands().find((x) => x.id === id);
  if (c && !c.off) c.run();
}

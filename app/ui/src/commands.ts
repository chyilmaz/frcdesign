/** Everything that the person can start: the bar, the keys and the command list use the same entries */
import { call, chooseFile, confirm } from "./api";
import { startBuilding } from "./Building";
import { mayLeave } from "./Dialogs";
import { BASE, make } from "./features";
import { error, t } from "./i18n";
import { KEYS, keyOf, pressed, shown } from "./keys";
import { cutWith } from "./Look";
import { keepPicture } from "./Home";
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
  if (!r) return;
  set({ home: null });
  await showImported();
}

export async function save(as = false) {
  const d = s.state!;
  const path = !as && d.path ? d.path : await chooseFile("save", t("Save project"), PROJECT, `${d.document.name}.frcdesign`);
  if (!path) return;
  await attempt(async () => {
    set({ state: await call("save", { path }) });
    say(t("Saved"));
    void keepPicture();
  });
}

/** In all holes of the selection that continue each other; without a selection in the whole robot */
async function addScrews() {
  const r = await change("add_screws", { paths: selection() });
  if (!r) return;
  const { added, already, failed } = r.screws as { added: number; already: number; failed: Record<string, number> };
  const why = Object.entries(failed).map(([text, n]) => `${error(text)} (${n})`);
  if (!added && !already && !why.length) return say(t("No holes of two items are on one axis."));
  say([t("{0} screws with nuts added.", added), ...why].join(" "), why.length ? "error" : "info");
}

export function tool(next: Tool) {
  set({ tool: next, picks: [], edges: [] });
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

const X: [number, number, number][] = [[0, -1, 0.0001], [-1, 0, 0.0001], [0, -0.0001, 1], [-1, -1.3, 0.9]];

export function commands(): Command[] {
  const has = !!s.selected;
  const at = s.selected && instanceAt(s.selected);
  const joints = at ? at.assembly.joints.filter((j) => ids().some((id) => j.child === id)) : [];
  const all: Command[] = [
    { id: "new", name: t("New project"), run: () => set({ home: "new" }) },
    { id: "open", name: t("Open project"), run: () => open() },
    { id: "projects", name: t("Projects"), run: () => set({ home: "projects" }) },
    { id: "save", name: t("Save"), run: () => save() },
    { id: "save_as", name: t("Save as"), run: () => save(true) },
    { id: "undo", name: t("Undo"), off: !s.state?.undo.length || !!s.sketch, run: () => change("undo") },
    { id: "redo", name: t("Redo"), off: !s.state?.redo.length || !!s.sketch, run: () => change("redo") },
    { id: "template", name: t("Add from a template"), run: () => set({ dialog: "template" }) },
    { id: "make", name: t("Make a part"), run: () => set({ dialog: "make" }) },
    { id: "robot", name: t("Robot wizard"), run: () => set({ dialog: "robot" }) },
    { id: "from_library", name: t("Add a part from the library"), run: () => set({ list: "library", left: true }) },
    { id: "lighten", name: t("Make lighter"), run: () => set({ side: "lighten" }) },
    { id: "plate", name: t("Plate"), run: () => set({ side: "plate" }) },
    { id: "wire", name: t("Wires"), run: () => set({ side: "wire" }) },
    { id: "check", name: t("Check"), run: () => set({ side: "check" }) },
    { id: "fits", name: t("What fits here"), run: () => set({ tab: "fits" }) },
    ...([["motion", "Move joints"], ["strength", "Strength"], ["bom", "Parts list"], ["simulate", "Mechanisms"], ["wiring", "All wires"], ["checks", "All checks"], ["history", "History"], ["log", "Log"]] as const).map(([tab, name]) => ({ id: `page_${tab}`, name: t(name), run: () => set({ tab }) })),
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
    { id: "screws", name: t("Put screws in holes"), run: addScrews },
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
    { id: "parts", name: t("Real shapes of parts"), run: () => set({ dialog: "parts" }) },
    { id: "recovery", name: t("Recover unsaved work"), run: () => set({ dialog: "recovery" }) },
    { id: "exercises", name: t("Exercises"), run: () => set({ home: "learn" }) },
    { id: "versions", name: t("Versions"), run: () => set({ dialog: "versions" }) },
    { id: "team", name: t("Team"), run: () => set({ dialog: "team" }) },
    { id: "building", name: t("Build a robot, item by item"), run: () => void startBuilding() },
    { id: "lesson", name: t("First robot, step by step"), run: () => set({ lesson: true }) },
    { id: "settings", name: t("Settings"), run: () => set({ dialog: "settings" }) },
    { id: "keys", name: t("Keys"), run: () => set({ dialog: "settings", page: "keys" }) },
    { id: "palette", name: t("Commands"), run: () => set({ dialog: "palette" }) },
    { id: "info", name: t("Information about this computer"), run: () => set({ dialog: "settings", page: "info" }) },
    { id: "about", name: t("About FRCDesign"), run: () => set({ dialog: "about" }) },
  ];
  return all.map((c) => ({ ...c, key: c.id in KEYS && keyOf(c.id) ? shown(keyOf(c.id)) : undefined }));
}

/** Keys that work when no field has the focus */
export function onKey(e: KeyboardEvent) {
  if (s.sketch || s.dialog || s.home || (e.target as HTMLElement).closest?.("input, textarea, select")) return;
  const key = pressed(e);
  // The person does not see the project while a proposal is shown
  if (!key || s.driving || (s.preview && e.key !== "Escape")) return;
  const id = key === "escape" ? key : key === "mod+y" ? "redo" : Object.keys(KEYS).find((k) => keyOf(k) === key);
  if (!id || (id === "copy" && getSelection()?.toString())) return;
  e.preventDefault();
  if (id === "escape") return s.section && !s.selected && s.tool === "select" ? cutWith(null) : s.tool === "select" ? select(null) : tool("select");
  const c = commands().find((x) => x.id === id);
  if (c && !c.off) c.run();
}

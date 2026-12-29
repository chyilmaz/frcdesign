/** Everything that the person can start: the bar, the keys and the command list use the same entries */
import { call, chooseFile } from "./api";
import { mayLeave } from "./Dialogs";
import { BASE, make } from "./features";
import { error, t } from "./i18n";
import { analyse, change, loadLibrary, mark, redraw, run, s, say, select, selection, set, attempt, instanceAt, type Tool, viewport } from "./store";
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

const X: [number, number, number][] = [[0, -1, 0.0001], [-1, 0, 0.0001], [0, -0.0001, 1], [-1, -1.3, 0.9]];

export function commands(): Command[] {
  const cmd = navigator.platform.startsWith("Mac") ? "⌘" : "Ctrl+";
  const has = !!s.selected;
  const at = s.selected && instanceAt(s.selected);
  return [
    { id: "new", name: t("New project"), key: `${cmd}N`, run: () => set({ dialog: "new" }) },
    { id: "open", name: t("Open project"), key: `${cmd}O`, run: () => open() },
    { id: "save", name: t("Save"), key: `${cmd}S`, run: () => save() },
    { id: "save_as", name: t("Save as"), key: `⇧${cmd}S`, run: () => save(true) },
    { id: "undo", name: t("Undo"), key: `${cmd}Z`, off: !s.state?.undo.length || !!s.sketch, run: () => change("undo") },
    { id: "redo", name: t("Redo"), key: `⇧${cmd}Z`, off: !s.state?.redo.length || !!s.sketch, run: () => change("redo") },
    { id: "template", name: t("Add from a template"), run: () => set({ dialog: "template" }) },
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
    { id: "export", name: t("Export"), key: `${cmd}E`, run: () => set({ dialog: "export" }) },
    { id: "open-old", name: t("Open a project of FRC Tasarım"), run: () => open(undefined, true) },
    { id: "library", name: t("Import team library"), run: async () => {
      const path = await chooseFile("open", t("Import team library"), [{ name: "JSON", extensions: ["json"] }]);
      if (path) attempt(async () => (say(t("{0} components added", (await call("import_library", { path })).added)), await loadLibrary(), await redraw(), analyse()));
    } },
    { id: "select", name: t("Select"), key: "S", run: () => tool("select") },
    { id: "move", name: t("Move"), key: "M", run: () => tool("move") },
    { id: "rotate", name: t("Rotate"), key: "R", run: () => tool("rotate") },
    { id: "mate", name: t("Put a face or a hole on another one"), key: "J", run: () => tool("mate") },
    { id: "screws", name: t("Put screws in holes"), run: addScrews },
    { id: "measure", name: t("Measure"), key: "D", run: () => tool("measure") },
    { id: "duplicate", name: t("Duplicate"), key: `${cmd}D`, off: !has, run: () => run({ do: "duplicate", assembly: at!.assembly.id, instances: selection().map((p) => p.at(-1)), by: { at: [50, 0, 0], rotation: [0, 0, 0, 1] } }) },
    { id: "delete", name: t("Delete"), key: "⌫", off: !has, run: () => run({ do: "delete", ids: selection().map((p) => p.at(-1)) }) },
    { id: "fit", name: t("Show everything"), key: "F", run: () => viewport.view?.fit() },
    ...(["View from the right", "View from behind", "View from above", "View from a corner"] as const).map((name, i) => ({ id: `view${i}`, name: t(name), key: String(i + 1), run: () => viewport.view?.fit(X[i]) })),
    { id: "parts", name: t("Parts of makers"), run: () => set({ dialog: "parts" }) },
    { id: "recovery", name: t("Recover unsaved work"), run: () => set({ dialog: "recovery" }) },
    { id: "lesson", name: t("First robot, step by step"), run: () => set({ lesson: true }) },
    { id: "settings", name: t("Settings"), key: `${cmd},`, run: () => set({ dialog: "settings" }) },
    { id: "about", name: t("About FRCDesign"), run: () => set({ dialog: "about" }) },
  ];
}

/** Keys that work when no field has the focus */
export function onKey(e: KeyboardEvent) {
  if (s.sketch || s.dialog || (e.target as HTMLElement).closest?.("input, textarea, select")) return;
  const ctrl = e.metaKey || e.ctrlKey;
  const key = e.key.toLowerCase();
  // The person does not see the project while a proposal is shown
  if (s.driving || (s.preview && e.key !== "Escape")) return;
  const id = ctrl
    ? { n: "new", o: "open", s: e.shiftKey ? "save_as" : "save", z: e.shiftKey ? "redo" : "undo", y: "redo", e: "export", d: "duplicate", ",": "settings", k: "palette" }[key]
    : { s: "select", m: "move", r: "rotate", j: "mate", d: "measure", f: "fit", delete: "delete", backspace: "delete", escape: "escape", "1": "view0", "2": "view1", "3": "view2", "4": "view3" }[key];
  if (!id) return;
  e.preventDefault();
  if (id === "palette") return set({ dialog: "palette" });
  if (id === "escape") return s.tool === "select" ? select(null) : tool("select");
  const c = commands().find((x) => x.id === id);
  if (c && !c.off) c.run();
}

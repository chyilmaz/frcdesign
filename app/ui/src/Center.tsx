/** The viewport with its tools */
import { useEffect, useRef } from "react";
import { number, t } from "./i18n";
import { LookTools, SectionBar } from "./Look";
import { McpBar } from "./Mcp";
import { itemEntries, itemMenu, openMenu, placeEntries } from "./Menu";
import { follow } from "./snapping";
import { SketchEditor } from "./Sketch";
import { change, run, faceOf, leavesUnder, loadSettings, mark, measured, moveSelection, s, say, select, set, choose as choosePath, showProposal, type Tool, useStore, viewport } from "./store";
import { Legend } from "./Versions";
import type { Pick } from "./types";
import { View } from "./view";
import { selectWire } from "./Wiring";

/** A click goes one level deeper each time it hits the same item */
function choose(pick: Pick, more: boolean) {
  const path = s.scene.leaves[pick.leaf]!.path;
  const now = s.selected;
  let depth = 1;
  if (now) {
    let shared = 0;
    while (shared < now.length && now[shared] === path[shared]) shared++;
    depth = Math.min(path.length, more ? now.length : shared === now.length ? now.length + 1 : shared + 1);
  }
  choosePath(path.slice(0, depth), more);
  if (depth === path.length && !more) (set({ picks: [pick] }), mark());
}

async function click(pick: Pick | null, e: MouseEvent) {
  if (s.preview || s.driving) return;
  if (s.tool === "edges") {
    const leaf = s.selected ? leavesUnder(s.selected)[0] : undefined;
    const edge = leaf === undefined ? null : viewport.view!.pickEdge(leaf, e.clientX, e.clientY);
    if (edge !== null) set({ edges: s.edges.includes(edge) ? s.edges.filter((x) => x !== edge) : [...s.edges, edge] });
    return mark();
  }
  if (s.tool === "mate" || s.tool === "measure") {
    if (!pick) return (set({ picks: [] }), mark());
    if (s.tool === "mate" && faceOf(pick)?.surface === "other") return say(t("Choose a flat or a round face."), "error");
    set({ picks: s.picks.length === 2 ? [pick] : [...s.picks, pick] });
    mark();
    if (s.tool === "mate" && s.picks.length === 2) {
      const [first, second] = s.picks as [Pick, Pick];
      if ([first, second].every((p) => faceOf(p)!.hole)) {
        const paths = [first, second].map((p) => s.scene.leaves[p.leaf]!.path);
        const found = await change("mate_holes", { path: paths[0], point: first.point, eye: first.eye, to_path: paths[1], to_point: second.point, to_eye: second.eye, values: s.values });
        if (found) say(found.holes > 1 ? t("Joined; {0} holes meet.", found.holes) : t("Joined at one hole. No other holes meet."));
        set({ picks: [] });
        return mark();
      }
      const [a, b] = s.picks.map((p) => {
        const f = faceOf(p)!;
        return { path: s.scene.leaves[p.leaf]!.path, frame: { origin: f.center, z: f.surface === "plane" ? f.normal : f.axis, x: f.x } };
      }) as [{ path: string[]; frame: object }, { path: string[]; frame: object }];
      const done = await change("mate", { ...a, to_path: b.path, to_frame: b.frame, join: true, values: s.values });
      if (done) say(t("Joined. Release it on the right side to move it alone."));
      set({ picks: [] });
      mark();
    }
    return;
  }
  const wire = viewport.view!.pickWire(e.clientX, e.clientY);
  if (wire) return selectWire(wire);
  if (!pick) return e.shiftKey || select(null);
  choose(pick, e.shiftKey || e.metaKey || e.ctrlKey);
}

/** The right button: the menu of the item below it, of the wire, or of the empty place */
function menu(x: number, y: number) {
  if (s.preview || s.driving || s.sketch) return;
  const at = { clientX: x, clientY: y };
  const view = viewport.view!;
  const wire = view.pickWire(x, y);
  if (wire) return (selectWire(wire), openMenu(at, [{ name: t("Show in the list"), icon: "cable", run: () => set({ tab: "wiring" }) }, null, { name: t("Delete"), icon: "trash", danger: true, run: () => void run({ do: "delete", ids: [wire] }) }]));
  const pick = view.pick(x, y);
  if (!pick) return openMenu(at, placeEntries());
  const path = s.scene.leaves[pick.leaf]!.path;
  // An item of the selection opens the menu of all of it
  const own = [s.selected, ...s.also].find((p) => p?.every((id, i) => path[i] === id));
  own ? openMenu(at, itemEntries()) : itemMenu(at, path.slice(0, 1));
}

export function Center() {
  const box = useRef<HTMLDivElement>(null);
  const sketch = useStore((x) => x.sketch);
  const preview = useStore((x) => !!x.preview);
  const proposal = useStore((x) => !!x.preview && !x.preview.look);
  const driving = useStore((x) => x.driving);
  const now = useStore((x) => x.tool);
  const picks = useStore((x) => x.picks);
  useStore((x) => x.settings?.language);
  useEffect(() => {
    const view = new View(box.current!);
    viewport.view = view;
    Object.assign(window, { view }); // for the tests
    view.onClick = (p, e) => void click(p, e);
    view.onMenu = menu;
    view.onMove = (by) => void moveSelection(by);
    follow(view, () => s.magnet, () => s.values, () => s.settings?.magnet_px ?? 12);
    const dark = matchMedia("(prefers-color-scheme: dark)");
    dark.addEventListener("change", () => view.theme());
    if (s.settings) loadSettings();
  }, []);
  // The digits and the inches of a measured length
  useStore((x) => x.settings);
  const help: Partial<Record<Tool, string>> = {
    mate: picks.length ? t("Now click the face where it goes.") : t("Click a face of the part that moves."),
    measure: t("Click two faces."), edges: t("Click edges of the part."),
  };
  const result = now === "measure" && picks.length === 2 ? measured() : null;
  const face = now === "select" && picks[0] ? faceOf(picks[0]) : undefined;
  return (
    <main className="center">
      <div ref={box} className="view" />
      {!sketch && !driving && <LookTools />}
      {!sketch && !driving && <SectionBar />}
      {!sketch && !preview && (result || help[now]) && <p className="float">{result ? result.text : help[now]}</p>}
      {!sketch && face && <p className="float">{face.surface === "cylinder" ? `${face.hole ? t("Hole") : t("Round face")}, Ø ${number(face.radius * 2, 3)} mm` : face.surface === "plane" ? t("Flat face, {0} mm²", number(face.area, 1)) : t("Curved face")}</p>}
      <Legend />
      {proposal && <p className="float">{t("Preview of the proposal. New and changed items are green.")} <button className="link" onClick={() => showProposal(false)}>{t("Show project")}</button></p>}
      {sketch && <SketchEditor key={sketch.feature} edit={sketch} />}
      <McpBar />
    </main>
  );
}


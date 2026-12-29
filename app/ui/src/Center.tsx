/** The viewport with its tools */
import { useEffect, useRef, useState } from "react";
import { call } from "./api";
import { drive, driven } from "./Bottom";
import { commands, tool } from "./commands";
import { number, t } from "./i18n";
import { LookTools, SectionBar } from "./Look";
import { McpBar } from "./Mcp";
import { Icon } from "./parts";
import { follow } from "./snapping";
import { SketchEditor } from "./Sketch";
import { change, faceOf, leavesUnder, loadSettings, mark, measured, moveSelection, s, say, select, set, showProposal, snapping, type Tool, useStore, viewport } from "./store";
import { Legend } from "./Versions";
import type { DriveState, Pick } from "./types";
import { View } from "./view";
import { selectWire, WireSwitch } from "./Wiring";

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
  select(path.slice(0, depth), more);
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

/** Names on the buttons of the simple window */
const SHORT: Partial<Record<Tool, string>> = { select: "Select", move: "Move", rotate: "Rotate", mate: "Join", measure: "Measure" };

export function Center() {
  const box = useRef<HTMLDivElement>(null);
  const sketch = useStore((x) => x.sketch);
  const preview = useStore((x) => !!x.preview);
  const proposal = useStore((x) => !!x.preview && !x.preview.look);
  const driving = useStore((x) => x.driving);
  const now = useStore((x) => x.tool);
  const picks = useStore((x) => x.picks);
  const snap = useStore((x) => x.snap);
  const pull = useStore((x) => x.magnet);
  const settings = useStore((x) => x.settings);
  const simple = !!settings?.simple;
  const steps = t("Steps of {0} mm and {1}°", settings?.step_mm ?? 1, settings?.step_degrees ?? 5);
  useStore((x) => x.settings?.language);
  useEffect(() => {
    const view = new View(box.current!);
    viewport.view = view;
    Object.assign(window, { view }); // for the tests
    view.onClick = (p, e) => void click(p, e);
    view.onMove = (by) => void moveSelection(by);
    follow(view, () => s.magnet, () => s.values);
    const dark = matchMedia("(prefers-color-scheme: dark)");
    dark.addEventListener("change", () => view.theme());
    if (s.settings) loadSettings();
  }, []);
  const tools: [Tool, string, string][] = [["select", "select", t("Select")], ["move", "move", t("Move")], ["rotate", "rotate", t("Rotate")], ["mate", "mate", t("Put a face or a hole on another one")], ["measure", "measure", t("Measure")]];
  const help: Partial<Record<Tool, string>> = {
    mate: picks.length ? t("Now click the face where it goes.") : t("Click a face of the part that moves."),
    measure: t("Click two faces."), edges: t("Click edges of the part."),
  };
  const result = now === "measure" && picks.length === 2 ? measured() : null;
  const face = now === "select" && picks[0] ? faceOf(picks[0]) : undefined;
  return (
    <main className="center">
      <div ref={box} className="view" />
      {!sketch && !driving && !preview && (
        <div className={`tools${simple ? " named" : ""}`}>
          {tools.map(([id, icon, name]) => <button key={id} title={`${name} (${commands().find((c) => c.id === id)?.key})`} aria-label={name} aria-pressed={now === id} onClick={() => tool(id)}><Icon name={icon} size={18} />{simple && <span>{t(SHORT[id]!)}</span>}</button>)}
          <hr />
          <button title={steps} aria-label={steps} aria-pressed={snap} onClick={() => (set({ snap: !snap }), snapping())}><Icon name="dot" size={18} /></button>
          <button title={t("Snap to holes, shafts and faces; Alt turns it off for the moment")} aria-label={t("Snap to holes, shafts and faces; Alt turns it off for the moment")} aria-pressed={pull} onClick={() => set({ magnet: !pull })}><Icon name="magnet" size={18} /></button>
          <WireSwitch />
          <button title={`${t("Show everything")} (${commands().find((c) => c.id === "fit_all")?.key})`} aria-label={t("Show everything")} onClick={() => viewport.view!.fit()}><Icon name="fit" size={18} /></button>
        </div>
      )}
      {!sketch && !driving && <LookTools simple={simple} />}
      {!sketch && !driving && <SectionBar />}
      {!sketch && !preview && (result || help[now]) && <p className="float">{result ? result.text : help[now]}</p>}
      {!sketch && face && <p className="float">{face.surface === "cylinder" ? `${face.hole ? t("Hole") : t("Round face")}, Ø ${number(face.radius * 2, 3)} mm` : face.surface === "plane" ? t("Flat face, {0} mm²", number(face.area, 1)) : t("Curved face")}</p>}
      <Legend />
      {proposal && <p className="float">{t("Preview of the proposal. New and changed items are green.")} <button className="link" onClick={() => showProposal(false)}>{t("Show project")}</button></p>}
      {driving && <Driving />}
      {sketch && <SketchEditor key={sketch.feature} edit={sketch} />}
      <McpBar />
    </main>
  );
}

function Driving() {
  const [state, setState] = useState<DriveState | null>(null);
  const [field, setField] = useState(true);
  const [swerve, setSwerve] = useState(true);
  const [drawn, setDrawn] = useState(false);
  const relative = useRef(field);
  relative.current = field;
  useEffect(() => {
    const view = viewport.view!;
    const down = new Set<string>();
    const key = (e: KeyboardEvent) => {
      if ((e.target as HTMLElement).closest?.("input, textarea, select")) return;
      const code = e.code;
      if (!/^(Key[WASDQE]|Arrow\w+|Escape)$/.test(code)) return;
      e.preventDefault();
      if (code === "Escape" && e.type === "keydown") return void drive(false);
      if (e.type === "keydown") down.add(code);
      else down.delete(code);
    };
    const on = (...codes: string[]) => +codes.some((c) => down.has(c));
    let [busy, live, left] = [false, true, 0];
    view.onFrame = (seconds) => {
      left = Math.min(left + seconds, 0.1);
      if (busy || !live) return live;
      busy = true;
      const input = { forward: on("KeyW", "ArrowUp") - on("KeyS", "ArrowDown"), left: on("KeyA") - on("KeyD"), turn: on("KeyQ", "ArrowLeft") - on("KeyE", "ArrowRight"), field_relative: relative.current };
      const step = left;
      left = 0;
      call<DriveState>("drive_step", { input, seconds: step }).then((r) => live && (view.driven(r), setState(r)), () => {}).finally(() => (busy = false));
      return true;
    };
    const lost = () => down.clear();
    addEventListener("keydown", key);
    addEventListener("keyup", key);
    addEventListener("blur", lost);
    view.invalidate();
    return () => {
      live = false;
      view.onFrame = null;
      removeEventListener("keydown", key);
      removeEventListener("keyup", key);
      removeEventListener("blur", lost);
    };
  }, []);
  const again = (o: object) => drive(true, driven, { swerve, from_drawing: drawn, ...o });
  return (
    <div className="driving">
      <div className="line">
        <b>{t("Driving simulation")}</b><span className="grow" />
        <button className="soft" onClick={() => again({})}>{t("Start again")}</button><button className="main" onClick={() => drive(false)}>{t("Stop driving")}</button>
      </div>
      <p className="small muted">{t("W S A D drive, Q E turn. Contacts, wheel grip, battery and tipping are simulated.")}</p>
      <div className="line small">
        <label className="check"><input type="checkbox" checked={field} onChange={(e) => setField(e.target.checked)} /><span>{t("Directions of the field")}</span></label>
        <label className="check"><input type="checkbox" checked={swerve} onChange={(e) => (setSwerve(e.target.checked), again({ swerve: e.target.checked }))} /><span>Swerve</span></label>
        <label className="check"><input type="checkbox" checked={drawn} onChange={(e) => (setDrawn(e.target.checked), again({ from_drawing: e.target.checked }))} /><span>{t("Mass from the drawing")}</span></label>
      </div>
      {state && (
        <div className="facts">
          <div><small>{t("Speed")}</small><b>{number(state.speed, 2)} m/s</b></div>
          <div><small>{t("Battery")}</small><b>{number(state.battery_v, 1)} V, {number(state.supply_a, 0)} A</b></div>
          <div><small>{t("Wheel loads")}</small><b className="num">{state.loads.map((l) => number(l, 0)).join(" ")} N</b></div>
          <div><small>{t("Grip")}</small><b className={state.tipped || state.slipping.some(Boolean) ? "err" : ""}>{state.tipped ? t("tipped over") : state.slipping.some(Boolean) ? t("slipping") : t("holds")}</b></div>
        </div>
      )}
    </div>
  );
}


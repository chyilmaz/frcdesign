import { useEffect, useRef, useState } from "react";
import { call } from "./api";
import { BackupChip } from "./Backup";
import { Bottom } from "./Bottom";
import { Center } from "./Center";
import { commands, onKey, open, save, showImported } from "./commands";
import { Dialogs } from "./Dialogs";
import { Building } from "./Building";
import { Exercise } from "./Exercises";
import { firstPage, Home } from "./Home";
import { number, t } from "./i18n";
import icon from "./icon.png";
import { Left } from "./Left";
import { Lesson } from "./Lesson";
import { Toast } from "./Pages";
import { cutWith } from "./Look";
import { Icon } from "./parts";
import { MATERIALS, Right } from "./Right";
import { openSimulation, Simulation } from "./Sim";
import { analyse, attempt, loadLibrary, loadSettings, s, set, type Tab, take, useStore, viewport } from "./store";
import { followTeam, TeamChip } from "./Team";

async function start() {
  await loadSettings();
  set({ panel: s.settings!.full });
  const [materials] = await Promise.all([call("materials"), loadLibrary()]);
  MATERIALS.splice(0, Infinity, ...materials);
  await take(await call("state"));
  if ((await call<unknown[]>("recovery")).length) set({ dialog: "recovery" });
  else await firstPage();
  followTeam();
  await showImported();
  document.documentElement.dataset.ready = "";
  // For projects that are opened from the Finder or the command line
  Object.assign(window, { openProject: open, readAgain: async () => (await take(await call("state")), await showImported()) });
  const { leaves, shapes } = s.scene;
  viewport.view?.draw();
  await call("started", { ms: Math.round(performance.now()), items: leaves.length, shapes: shapes.length, picture: viewport.view?.about() });
}

/** Width or height that the person drags, remembered on this computer */
function useSize(name: string, first: number, low: number, high: number) {
  const [size, setSize] = useState(() => {
    try {
      return Number(localStorage.getItem(name)) || first;
    } catch {
      return first;
    }
  });
  const grab = (e: React.PointerEvent<HTMLElement>, way: 1 | -1, vertical = false) => {
    const from = vertical ? e.clientY : e.clientX;
    e.currentTarget.setPointerCapture(e.pointerId);
    const move = (m: PointerEvent) => setSize(Math.min(high, Math.max(low, size + way * ((vertical ? m.clientY : m.clientX) - from))));
    const el = e.currentTarget;
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", () => el.removeEventListener("pointermove", move), { once: true });
  };
  useEffect(() => {
    try {
      localStorage.setItem(name, String(size));
    } catch {
      // only a convenience
    }
  }, [size]);
  return [size, grab] as const;
}

export function App() {
  const lesson = useStore((x) => x.lesson && !x.sketch);
  const ready = useStore((x) => !!x.state && !!x.settings);
  const project = useStore((x) => x.state?.project);
  const [left, grabLeft] = useSize("left", 270, 220, 520);
  const [right, grabRight] = useSize("right", 290, 250, 520);
  const [bottom, grabBottom] = useSize("bottom", 230, 90, 560);
  const driving = useStore((x) => x.driving);
  const panel = useStore((x) => x.panel);
  const home = useStore((x) => x.home);
  const [sides, setSides] = useState(true);
  const once = useRef(false);
  useEffect(() => {
    if (once.current) return;
    once.current = true;
    attempt(start);
    addEventListener("keydown", onKey);
  }, []);
  const [l, r, low] = [sides ? left : 0, sides ? right : 0, panel ? bottom : 0];
  const over = { left: l + 14, bottom: low + 40 };
  return (
    <div className="app" style={{ gridTemplateColumns: `${l}px minmax(0, 1fr) ${r}px`, gridTemplateRows: `var(--top) minmax(0, 1fr) ${low}px 26px` }}>
      {ready ? <Top sides={sides} onSides={() => setSides(!sides)} /> : <header className="top" />}
      {ready ? <Left /> : <aside className="left" />}
      <Center />
      {ready ? <Right /> : <aside className="right" />}
      {ready && panel ? <Bottom /> : <section className="bottom" hidden={!panel} />}
      {ready ? <Status /> : <footer className="status" />}
      {sides && <div className="grab v" style={{ left: l - 3 }} onPointerDown={(e) => grabLeft(e, 1)} />}
      {sides && <div className="grab v" style={{ right: r - 3 }} onPointerDown={(e) => grabRight(e, -1)} />}
      {panel && <div className="grab h" style={{ bottom: low + 23, left: l, right: r }} onPointerDown={(e) => grabBottom(e, -1, true)} />}
      {ready && lesson && <div className="over" style={over}><Lesson /></div>}
      {ready && !lesson && <div className="over" style={over}><Exercise /><Building key={project} /></div>}
      {ready && driving && <Simulation />}
      {ready && home && <Home page={home} />}
      {ready && <Dialogs />}
      <Toast />
    </div>
  );
}

/** Commands of the menu behind the name of the project */
const MENU = ["new", "projects", "open", "open-old", "save", "save_as", "import", "onshape", "library", "versions", "team", "recovery", "exercises", "lesson", "building", "calculate", "settings", "info", "about"];
const FULL = new Set(["open-old", "onshape", "library", "versions", "recovery", "calculate", "info"]);

function Top({ sides, onSides }: { sides: boolean; onSides: () => void }) {
  const state = useStore((x) => x.state!);
  const { recent, full, team_number } = useStore((x) => x.settings!);
  const busy = useStore((x) => x.busy > 0);
  const driving = useStore((x) => x.driving);
  const section = useStore((x) => !!x.section);
  const tool = useStore((x) => x.tool);
  const panel = useStore((x) => (x.panel ? x.tab : null));
  const bad = useStore((x) => x.analysis?.findings.filter((f) => f.level === "error").length ?? 0);
  useStore((x) => !!x.sketch); // some commands are off while a sketch is open
  const [menu, setMenu] = useState(false);
  useEffect(() => {
    if (!menu) return;
    const close = () => setMenu(false);
    // Later, because the click that opened the menu is still on its way to the window
    const wait = setTimeout(() => addEventListener("click", close));
    return () => (clearTimeout(wait), removeEventListener("click", close));
  }, [menu]);
  const all = commands();
  const get = (id: string) => all.find((c) => c.id === id)!;
  const button = (id: string, icon: string) => {
    const c = get(id);
    return <button className="icon" title={`${c.name}${c.key ? ` (${c.key})` : ""}`} aria-label={c.name} disabled={c.off} onClick={c.run}><Icon name={icon} size={18} /></button>;
  };
  const big = (label: string, icon: string, run: () => void, on = false, count = 0, aria = label) => (
    <button aria-label={aria} aria-pressed={on} onClick={run}><Icon name={icon} size={20} /><span>{label}</span>{count > 0 && <b className="count">{count}</b>}</button>
  );
  /** Opens a page of the lower side, or closes it again */
  const page = (tab: Tab) => () => (panel === tab ? set({ panel: false }) : set({ tab }));
  return (
    <header className="top">
      <div className="bar">
        <button className="brand" title={t("Start menu")} aria-label={t("Start menu")} onClick={() => set({ home: "projects" })}><img src={icon} alt="" width={24} height={24} /><b>{team_number || "FRC"}</b></button>
        <div className="menu">
          <button className="title" aria-label={t("Menu")} aria-expanded={menu} onClick={() => setMenu(!menu)}><h1 className="cut" title={state.path ?? t("not saved yet")}>{state.document.name}{state.dirty && <i title={t("Not saved")}> •</i>}</h1><Icon name="down" size={13} /></button>
          {menu && (
            <div className="popup">
              {MENU.filter((id) => full || !FULL.has(id)).map((id) => <button key={id} onClick={get(id).run}><span className="grow">{get(id).name}</span><kbd>{get(id).key}</kbd></button>)}
              {recent.length > 0 && <h4>{t("Recent projects")}</h4>}
              {recent.slice(0, 6).map((p) => <button key={p} title={p} onClick={() => open(p)}><span className="cut">{p.split(/[/\\]/).at(-1)}</span></button>)}
            </div>
          )}
        </div>
        {button("undo", "undo")}{button("redo", "redo")}
        <button className="icon" title={t("Save")} aria-label={t("Save")} onClick={() => save()}><Icon name="save" size={18} /></button>
        <TeamChip /><BackupChip />
        <span className="grow">{busy && <i className="busy" />}</span>
        <button className="play" onClick={() => openSimulation(!driving)}><Icon name={driving ? "pen" : "play"} />{driving ? t("Design") : t("Simulation")}</button>
        <button className="plain" onClick={get("export").run}><Icon name="out" />{t("Export")}</button>
        <button className="icon" title={t("Commands")} aria-label={t("Commands")} onClick={() => set({ dialog: "palette" })}><Icon name="search" size={18} /></button>
        <button className="icon" title={t("Settings")} aria-label={t("Settings")} onClick={get("settings").run}><Icon name="gear" size={18} /></button>
      </div>
      {!driving && (
        <nav className="ribbon" aria-label={t("Tools")}>
          {big(t("Draw"), "pen", () => (set({ panel: false }), get("select").run()), !panel)}
          {big(t("Move joints"), "arm", page("motion"), panel === "motion")}
          <hr />
          {big(t("Plate"), "plate", get("make").run, false, 0, t("Make"))}
          {big(t("Model"), "cube", get("part").run, false, 0, t("Part"))}
          {big(t("Template"), "group", get("template").run)}
          {big(t("Wizard"), "wand", get("robot").run)}
          <hr />
          {big(t("Calculate"), "calc", get("calculate").run)}
          {big(t("Check"), "shield", page("checks"), panel === "checks", bad)}
          {big(t("Wire it"), "plug", page("wiring"), panel === "wiring")}
          <hr />
          <div className="views">
            {[["Front", [1, 0, 0]], ["Top", [-0.0001, 0, 1]], ["Right", [0, -1, 0]], ["Corner", [-1, -1.3, 0.9]]].map(([name, from]) => <button key={name as string} onClick={() => viewport.view!.fit(from as [number, number, number])}>{t(name as string)}</button>)}
          </div>
          <hr />
          {big(t("Measure"), "measure", get("measure").run, tool === "measure")}
          {big(t("Cut"), "cut", () => cutWith(section ? null : { axis: 1, at: null, flip: false }), section)}
          {full && <>{big(t("Strength"), "bolt", page("strength"), panel === "strength")}{big(t("Import STEP"), "folder", get("import").run)}</>}
          <span className="grow" />
          <button className="icon" title={t("Show or hide the sides")} aria-label={t("Show or hide the sides")} aria-pressed={sides} onClick={onSides}><Icon name="side" size={18} /></button>
        </nav>
      )}
    </header>
  );
}

/** One line below the robot */
function Status() {
  const a = useStore((x) => x.analysis);
  const analysing = useStore((x) => x.analysing);
  const state = useStore((x) => x.state!);
  const bad = a?.findings.filter((f) => f.level === "error").length ?? 0;
  const look = () => (a || analyse(true), set({ tab: "checks" }));
  return (
    <footer className="status">
      <span>{t("Parts")}: {a?.parts ?? 0}</span>
      {!!a?.parts && <><span>{t("Size")}: {a.extent.high.map((v, i) => number(v - a.extent.low[i]!, 0)).join(" × ")} mm</span>
      <span>{t("Mass")}: {number(a.mass.mass_kg, 2)} kg</span>
      <button className={bad ? "err" : "ok"} onClick={look}>{bad ? t("{0} errors", bad) : t("No errors")}</button></>}
      {analysing && <span>{t("Calculating…")}</span>}
      <span className="grow" />
      <span>{state.dirty ? t("Not saved") : state.path ? t("Saved") : ""}</span>
    </footer>
  );
}

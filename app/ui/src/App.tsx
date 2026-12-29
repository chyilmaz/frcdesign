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
import { ContextMenu } from "./Menu";
import { Working } from "./Mcp";
import { Left } from "./Left";
import { Lesson } from "./Lesson";
import { Toast } from "./Pages";
import { Icon } from "./parts";
import { MATERIALS, Right } from "./Right";
import { openSimulation, Simulation } from "./Sim";
import { analyse, attempt, loadLibrary, loadSettings, s, set, take, useStore, viewport } from "./store";
import { followTeam, TeamChip } from "./Team";
import { Ribbon } from "./Tools";

const SIDES = "columns";
/** The columns and the lower side are as the person left them on this computer */
function columns(): { left?: boolean; right?: boolean; panel?: boolean } {
  try {
    return JSON.parse(localStorage.getItem(SIDES) ?? "{}");
  } catch {
    return {};
  }
}

/** The opening goes when the program can be used, but not in the middle of its short movement */
function opened() {
  const box = document.getElementById("opening");
  if (!box) return;
  const still = s.settings?.look.motion === "off" || matchMedia("(prefers-reduced-motion: reduce)").matches;
  setTimeout(() => (box.classList.add("done"), setTimeout(() => box.remove(), 240)), still ? 0 : Math.max(0, 700 - performance.now()));
}

async function start() {
  await loadSettings();
  set({ left: true, right: true, list: s.settings!.full ? "tree" : "library", panel: false, ...columns() });
  const [materials] = await Promise.all([call("materials"), loadLibrary()]);
  MATERIALS.splice(0, Infinity, ...materials);
  await take(await call("state"));
  if ((await call<unknown[]>("recovery")).length) set({ dialog: "recovery" });
  else await firstPage();
  followTeam();
  await showImported();
  document.documentElement.dataset.ready = "";
  opened();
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
  const isLeft = useStore((x) => x.left);
  const isRight = useStore((x) => x.right);
  useEffect(() => {
    if (!ready) return;
    try {
      localStorage.setItem(SIDES, JSON.stringify({ left: isLeft, right: isRight, panel }));
    } catch {
      // only a convenience
    }
  }, [ready, isLeft, isRight, panel]);
  const once = useRef(false);
  useEffect(() => {
    if (once.current) return;
    once.current = true;
    attempt(start);
    addEventListener("keydown", onKey);
  }, []);
  const [l, r, low] = [isLeft ? left : 0, isRight ? right : 0, panel ? bottom : 0];
  const over = { left: l + 14, bottom: low + 40 };
  return (
    <div className="app" style={{ gridTemplateColumns: `${l}px minmax(0, 1fr) ${r}px`, gridTemplateRows: `var(--top) minmax(0, 1fr) ${low}px 26px` }}>
      {ready ? <Top /> : <header className="top" />}
      {ready ? <Left hidden={!isLeft} /> : <aside className="left" hidden={!isLeft} />}
      <Center />
      {ready ? <Right hidden={!isRight} /> : <aside className="right" hidden={!isRight} />}
      {ready && panel ? <Bottom /> : <section className="bottom" hidden={!panel} />}
      {ready ? <Status /> : <footer className="status" />}
      {!driving && <button className="edge" style={{ left: l }} aria-label={isLeft ? t("Close the left side") : t("Open the left side")} title={isLeft ? t("Close the left side") : t("Open the left side")} onClick={() => set({ left: !isLeft })}><Icon name={isLeft ? "back" : "right"} size={12} /></button>}
      {!driving && <button className="edge other" style={{ right: r }} aria-label={isRight ? t("Close the right side") : t("Open the right side")} title={isRight ? t("Close the right side") : t("Open the right side")} onClick={() => set({ right: !isRight })}><Icon name={isRight ? "right" : "back"} size={12} /></button>}
      {isLeft && <div className="grab v" style={{ left: l - 3 }} onPointerDown={(e) => grabLeft(e, 1)} />}
      {isRight && <div className="grab v" style={{ right: r - 3 }} onPointerDown={(e) => grabRight(e, -1)} />}
      {panel && <div className="grab h" style={{ bottom: low + 23, left: l, right: r }} onPointerDown={(e) => grabBottom(e, -1, true)} />}
      {ready && lesson && <div className="over" style={over}><Lesson /></div>}
      {ready && !lesson && <div className="over" style={over}><Exercise /><Building key={project} /></div>}
      {ready && driving && <Simulation />}
      {ready && home && <Home page={home} />}
      {ready && <Dialogs />}
      <ContextMenu />
      <Toast />
    </div>
  );
}

/** Commands of the menu behind the name of the project */
const MENU = ["new", "open", "projects", "save", "save_as", "export", "versions", "team"];
const RARE = ["import", "onshape", "open-old", "library", "recovery", "exercises", "lesson", "building", "keys", "info", "about"];

function Top() {
  const state = useStore((x) => x.state!);
  const { recent, team_number } = useStore((x) => x.settings!);
  const busy = useStore((x) => x.busy > 0);
  const driving = useStore((x) => x.driving);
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
  const item = (id: string) => <button key={id} aria-label={get(id).name} onClick={get(id).run}><span className="grow">{get(id).name}</span><kbd>{get(id).key}</kbd></button>;
  return (
    <header className="top">
      <div className="bar">
        <button className="brand" title={t("Start menu")} aria-label={t("Start menu")} onClick={() => set({ home: "projects" })}><img src={icon} alt="" width={24} height={24} /><b>{team_number || "FRC"}</b></button>
        <div className="menu">
          <button className="title" aria-label={t("Menu")} aria-expanded={menu} onClick={() => setMenu(!menu)}><h1 className="cut" title={state.path ?? t("not saved yet")}>{state.document.name}{state.dirty && <i title={t("Not saved")}> •</i>}</h1><Icon name="down" size={13} /></button>
          {menu && (
            <div className="popup">
              {MENU.map(item)}
              <details onClick={(e) => (e.target as HTMLElement).closest("summary") && e.stopPropagation()}><summary>{t("More")}</summary>{RARE.map(item)}</details>
              {recent.length > 0 && <h4>{t("Recent projects")}</h4>}
              {recent.slice(0, 6).map((p) => <button key={p} title={p} onClick={() => open(p)}><span className="cut">{p.split(/[/\\]/).at(-1)}</span></button>)}
            </div>
          )}
        </div>
        {button("undo", "undo")}{button("redo", "redo")}
        <button className="icon" title={t("Save")} aria-label={t("Save")} onClick={() => save()}><Icon name="save" size={18} /></button>
        <TeamChip /><BackupChip />
        <span className="grow line-now">{busy && <i className="busy" />}<Working /></span>
        <button className="play" onClick={() => openSimulation(!driving)}><Icon name={driving ? "pen" : "play"} />{driving ? t("Design") : t("Simulation")}</button>
        <button className="icon" title={t("Commands")} aria-label={t("Commands")} onClick={() => set({ dialog: "palette" })}><Icon name="search" size={18} /></button>
        <button className="icon" title={t("Settings")} aria-label={t("Settings")} onClick={get("settings").run}><Icon name="gear" size={18} /></button>
      </div>
      {!driving && <Ribbon />}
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

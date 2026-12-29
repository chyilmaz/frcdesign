import { useEffect, useRef, useState } from "react";
import { call } from "./api";
import { BackupChip } from "./Backup";
import { Bottom } from "./Bottom";
import { Center } from "./Center";
import { commands, onKey, open, save, showImported } from "./commands";
import { Dialogs } from "./Dialogs";
import { t } from "./i18n";
import { Building } from "./Building";
import { Exercise } from "./Exercises";
import { Left } from "./Left";
import { Lesson } from "./Lesson";
import { Toast } from "./Pages";
import { Icon, Pick } from "./parts";
import { MATERIALS, Right } from "./Right";
import { openSimulation, Simulation } from "./Sim";
import { attempt, loadLibrary, loadSettings, run, s, set, take, useStore, viewport } from "./store";
import { followTeam, TeamChip } from "./Team";
import type { Season } from "./types";

async function start() {
  await loadSettings();
  const [materials] = await Promise.all([call("materials"), loadLibrary()]);
  MATERIALS.splice(0, Infinity, ...materials);
  await take(await call("state"));
  if ((await call<unknown[]>("recovery")).length) set({ dialog: "recovery" });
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
  const [left, grabLeft] = useSize("left", 290, 220, 520);
  const [right, grabRight] = useSize("right", 310, 250, 520);
  const [bottom, grabBottom] = useSize("bottom", 230, 90, 560);
  const driving = useStore((x) => x.driving);
  const folded = useStore((x) => x.folded);
  const [l, r] = [folded.left ? 0 : left, folded.right ? 0 : right];
  const once = useRef(false);
  useEffect(() => {
    if (once.current) return;
    once.current = true;
    try {
      set({ folded: { left: false, right: false, ...JSON.parse(localStorage.getItem("folded") ?? "{}") } });
    } catch {
      // only a convenience
    }
    attempt(start);
    addEventListener("keydown", onKey);
  }, []);
  return (
    <div className="app" style={{ gridTemplateColumns: `${l}px minmax(0, 1fr) ${r}px`, gridTemplateRows: `44px minmax(0, 1fr) ${bottom}px` }}>
      {ready ? <Top /> : <header className="top" />}
      {ready ? <Left /> : <aside className="left" />}
      <Center />
      {ready ? <Right /> : <aside className="right" />}
      {ready ? <Bottom /> : <section className="bottom" />}
      {!folded.left && <div className="grab v" style={{ left: left - 3 }} onPointerDown={(e) => grabLeft(e, 1)} />}
      {!folded.right && <div className="grab v" style={{ right: right - 3 }} onPointerDown={(e) => grabRight(e, -1)} />}
      <div className="grab h" style={{ bottom: bottom - 3, left: l, right: r }} onPointerDown={(e) => grabBottom(e, -1, true)} />
      {ready && lesson && <div className="over" style={{ left: l + 14, bottom: bottom + 14 }}><Lesson /></div>}
      {ready && !lesson && <div className="over" style={{ left: l + 14, bottom: bottom + 14 }}><Exercise /><Building key={project} /></div>}
      {ready && driving && <Simulation />}
      {ready && <Dialogs />}
      <Toast />
    </div>
  );
}

function Top() {
  const state = useStore((x) => x.state!);
  const recent = useStore((x) => x.settings!.recent);
  const busy = useStore((x) => x.busy > 0);
  const driving = useStore((x) => x.driving);
  useStore((x) => !!x.sketch); // some commands are off while a sketch is open
  const [seasons, setSeasons] = useState<Season[]>([]);
  const [menu, setMenu] = useState(false);
  useEffect(() => void call("seasons").then(setSeasons), []);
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
    return <button className="icon" title={`${c.name}${c.key ? ` (${c.key})` : ""}`} aria-label={c.name} disabled={c.off} onClick={c.run}><Icon name={icon} /></button>;
  };
  const folded = useStore((x) => x.folded);
  const panel = (side: "left" | "right") => {
    const c = get(`fold_${side}`);
    return <button className="icon" title={`${c.name}${get("fold").key ? ` (${t("both")}: ${get("fold").key})` : ""}`} aria-label={c.name} aria-pressed={!folded[side]} onClick={c.run}><Icon name={`panel_${side}`} /></button>;
  };
  const season = seasons.find((x) => x.year === state.document.season);
  return (
    <header className="top">
      <div className="menu">
        <button className="soft" aria-expanded={menu} onClick={() => setMenu(!menu)}>{t("Menu")}</button>
        {menu && (
          <div className="popup">
            {["new", "open", "open-old", "save", "save_as", "import", "export", "onshape", "library", "versions", "team", "recovery", "robot", "calculate", "building", "lesson", "exercises", "settings", "about"].map((id) => <button key={id} onClick={get(id).run}><span className="grow">{get(id).name}</span><kbd>{get(id).key}</kbd></button>)}
            {recent.length > 0 && <h4>{t("Recent projects")}</h4>}
            {recent.slice(0, 6).map((p) => <button key={p} title={p} onClick={() => open(p)}><span className="cut">{p.split(/[/\\]/).at(-1)}</span></button>)}
          </div>
        )}
      </div>
      <h1 className="cut" title={state.path ?? t("not saved yet")}>{state.document.name}{state.dirty && <i title={t("Not saved")}> •</i>}</h1>
      {button("undo", "undo")}{button("redo", "redo")}
      <button className="icon" title={t("Save")} aria-label={t("Save")} onClick={() => save()}><Icon name="save" /></button>
      {panel("left")}{panel("right")}
      <TeamChip /><BackupChip />
      <span className="grow">{busy && <i className="busy" />}</span>
      <span className="screens" role="group" aria-label={t("Screen")}>
        <button aria-pressed={!driving} onClick={() => openSimulation(false)}>{t("Design")}</button><button aria-pressed={driving} onClick={() => openSimulation(true)}>{t("Simulation")}</button>
      </span>
      <span className="grow" />
      {!driving && <>
      <button className="soft" onClick={get("part").run}><Icon name="plus" />{t("Part")}</button>
      <button className="soft" onClick={get("make").run}><Icon name="gear" />{t("Make")}</button>
      <button className="soft" onClick={get("template").run}><Icon name="group" />{t("Template")}</button>
      <button className="soft" onClick={get("import").run}>{t("Import STEP")}</button>
      <button className="soft" onClick={get("export").run}><Icon name="out" />{t("Export")}</button>
      </>}
      <Pick label={t("Season")} value={String(state.document.season ?? "")} onChange={(y) => run({ do: "set_project", season: y ? +y : null })} options={[["", t("No season")], ...seasons.map((x) => [String(x.year), `${x.year} ${x.game}`] as const)]} />
      {season?.manual && <a className="small" href={season.manual} target="_blank" rel="noreferrer">{t("Manual")}</a>}
      <button className="icon" title={t("Commands")} aria-label={t("Commands")} onClick={() => set({ dialog: "palette" })}><Icon name="search" /></button>
      <button className="icon" title={t("Settings")} aria-label={t("Settings")} onClick={get("settings").run}><Icon name="gear" /></button>
    </header>
  );
}


/** The row of tools over the robot, and the tools that open in the right column */
import { type ReactNode, useEffect, useState } from "react";
import { commands } from "./commands";
import { t } from "./i18n";
import { LightenPanel } from "./Lighten";
import { PlatePanel } from "./Make";
import { Icon } from "./parts";
import { CheckPanel } from "./Bottom";
import { cutWith } from "./Look";
import { look, s, saveSettings, set, snapping, type Side, type Tab, useStore, viewport } from "./store";
import { WirePanel, wiresShown } from "./Wiring";

/** A button with a box below it; a click anywhere closes the box */
export function Popup({ label, button, wide, children }: { label: string; button: (open: boolean) => ReactNode; wide?: boolean; children: ReactNode }) {
  const [open, setOpen] = useState<{ left: number; top: number } | null>(null);
  useEffect(() => {
    if (!open) return;
    const close = () => setOpen(null);
    const key = (e: KeyboardEvent) => e.key === "Escape" && (e.stopImmediatePropagation(), close());
    // Later, because the click that opened it is still on its way to the window
    const wait = setTimeout(() => addEventListener("click", close));
    addEventListener("keydown", key, true);
    return () => (clearTimeout(wait), removeEventListener("click", close), removeEventListener("keydown", key, true));
  }, [open]);
  const toggle = (e: React.MouseEvent<HTMLElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    setOpen(open ? null : { left: Math.max(6, Math.min(r.left, innerWidth - (wide ? 560 : 300))), top: r.bottom + 4 });
  };
  return (
    <>
      <button aria-label={label} title={label} aria-expanded={!!open} aria-haspopup="menu" onClick={toggle}>{button(!!open)}</button>
      {open && <div className={`popup${wide ? " wide" : ""}`} style={open}>{children}</div>}
    </>
  );
}

const MODES = [["edges", "cube", "Faces with edges"], ["plain", "solid", "Faces only"], ["wires", "wires", "Edges only"], ["clear", "clear", "See through"]] as const;
const VIEWS = [["Front", [1, 0, 0]], ["Top", [-0.0001, 0, 1]], ["Right", [0, -1, 0]], ["Corner", [-1, -1.3, 0.9]]] as const;

export function Ribbon() {
  const side = useStore((x) => x.side);
  const tool = useStore((x) => x.tool);
  const panel = useStore((x) => (x.panel ? x.tab : null));
  const settings = useStore((x) => x.settings!);
  const section = useStore((x) => !!x.section);
  const snap = useStore((x) => x.snap);
  const bad = useStore((x) => x.analysis?.findings.filter((f) => f.level === "error").length ?? 0);
  const [wires, setWires] = useState(wiresShown());
  const all = commands();
  const get = (id: string) => all.find((c) => c.id === id)!;
  const open = (id: NonNullable<Side>, name: string, icon: string, count = 0) => (
    <button aria-label={name} title={name} aria-pressed={side === id} onClick={() => set({ side: side === id ? null : id })}><Icon name={icon} size={20} /><span>{name}</span>{count > 0 && <b className="count">{count}</b>}</button>
  );
  const row = (id: string, icon: string, name = get(id).name, about = "") => (
    <button key={id} aria-label={name} disabled={get(id).off} onClick={get(id).run}><Icon name={icon} size={18} /><span className="grow"><b>{name}</b>{about && <small>{about}</small>}</span></button>
  );
  /** A small button of the box "More" */
  const small = (name: string, icon: string, run: () => void, on?: boolean, off?: boolean) => <button key={name} aria-pressed={on} disabled={off} onClick={run}><Icon name={icon} size={17} /><span>{name}</span></button>;
  const page = (tab: Tab) => () => (panel === tab ? set({ panel: false }) : set({ tab }));
  return (
    <nav className="ribbon" aria-label={t("Tools")}>
      <Popup label={t("Part")} button={() => <><Icon name="plus" size={20} /><span>{t("Part")}</span></>}>
        {row("from_library", "bolt", t("From the library"), t("Motors, wheels, tubes, screws…"))}
        {row("make", "gear", t("Ready-made part"), t("Gears, brackets and more from a few numbers"))}
        {row("part", "sketch", t("Draw a new part"), t("Start with a sketch"))}
        {row("template", "group", t("Template"), t("Chassis, arm, elevator, intake…"))}
        {row("robot", "wand", t("Robot wizard"), t("A whole robot in some questions"))}
        {row("import", "folder", t("Import STEP"), t("A file of another program"))}
      </Popup>
      {open("plate", t("Plate"), "plate")}
      {open("lighten", t("Make lighter"), "lighten")}
      {open("wire", t("Wires"), "cable")}
      {open("check", t("Check"), "shield", bad)}
      <Popup wide label={t("More")} button={() => <><Icon name="more" size={20} /><span>{t("More")}</span></>}>
        <h4>{t("Tools")}</h4>
        <div className="smalls">
          {small(t("Move joints"), "arm", page("motion"), panel === "motion")}
          {small(t("Measure"), "measure", get("measure").run, tool === "measure")}
          {small(t("Join parts"), "mate", get("mate").run, tool === "mate")}
          {small(t("Screws"), "bolt", get("screws").run)}
          {small(t("Cut"), "cut", () => cutWith(section ? null : { axis: 1, at: null, flip: false }), section)}
          {small(t("Calculate"), "calc", get("calculate").run)}
          {small(t("Strength"), "tube", page("strength"), panel === "strength")}
          {small(t("What fits"), "bulb", page("fits"), panel === "fits")}
          {small(t("Mechanisms"), "gear", page("simulate"), panel === "simulate")}
          {small(t("Export"), "out", get("export").run)}
        </div>
        <h4>{t("Lists")}</h4>
        <div className="smalls">
          {small(t("Parts list"), "keys", page("bom"), panel === "bom")}
          {small(t("All checks"), "check", page("checks"), panel === "checks")}
          {small(t("All wires"), "cable", page("wiring"), panel === "wiring")}
          {small(t("History"), "undo", page("history"), panel === "history")}
          {small(t("Log"), "info", page("log"), panel === "log")}
        </div>
        <h4>{t("Picture")}</h4>
        <div className="smalls">
          {MODES.map(([mode, icon, name]) => small(t(name), icon, () => look({ mode }), settings.look.mode === mode))}
          {VIEWS.map(([name, from]) => small(t(name), "eye", () => viewport.view!.fit([...from])))}
          {small(t("Parallel view"), "flat", () => look({ flat: !settings.look.flat }), settings.look.flat)}
          {small(t("Show wires"), "cable", () => setWires(wiresShown(!wires)), wires)}
          {small(t("Snap to parts"), "magnet", () => saveSettings({ ...s.settings!, magnet: !settings.magnet }), settings.magnet)}
          {small(t("Move in steps"), "dot", () => (set({ snap: !snap }), snapping()), snap)}
        </div>
      </Popup>
    </nav>
  );
}

const TITLES: Record<NonNullable<Side>, [string, string]> = { lighten: ["Make lighter", "lighten"], plate: ["Plate", "plate"], wire: ["Wires", "cable"], check: ["Check", "shield"] };

/** The open tool in the right column */
export function SidePanel({ side }: { side: NonNullable<Side> }) {
  const [name, icon] = TITLES[side];
  return (
    <div className="tool" key={side}>
      <header><Icon name={icon} size={18} /><h2 className="grow">{t(name)}</h2><button className="icon" aria-label={t("Close the tool")} title={t("Close")} onClick={() => set({ side: null })}><Icon name="x" /></button></header>
      {side === "lighten" ? <LightenPanel /> : side === "plate" ? <PlatePanel /> : side === "wire" ? <WirePanel /> : <CheckPanel />}
    </div>
  );
}

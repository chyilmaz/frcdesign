/** All settings that are one value: their names, their kinds and how they are drawn. The pages, the search and the reset use the same list. */
import { type ReactNode, useEffect, useState } from "react";
import { t } from "./i18n";
import { Check, Icon, Num, Pick, Text } from "./parts";
import { LOW } from "./power";
import { s, saveSettings, useStore } from "./store";
import type { Settings } from "./types";

type Value = string | number | boolean;
type Kind =
  | { kind: "check" }
  | { kind: "choice" | "pick"; options: [string, string][] }
  | { kind: "slide"; min: number; max: number; step: number; text: (v: number) => string }
  | { kind: "num"; unit?: string; min: number; max: number; whole?: boolean; /** Empty is 0 and means automatic */ empty?: boolean }
  | { kind: "text" }
  | { kind: "colours"; options: [string, string, string][] };
export type Option = { id: string; name: string; help?: string; /** Name for the reader of the screen, if it is not the name */ label?: string } & Kind;
export type Group = { title?: string; options: Option[] };

const percent = (v: number) => `${Math.round(v * 100)} %`;

/** By the page. The texts are made new with each call, because the language can change. */
export function options(): Record<string, Group[]> {
  const check = (id: string, name: string, help?: string): Option => ({ id, name, help, kind: "check" });
  const speed = (id: string, name: string, max = 2): Option => ({ id, name, kind: "slide", min: 0.3, max, step: 0.1, text: percent });
  return {
    general: [
      { options: [
        { id: "language", name: t("Language"), kind: "pick", options: [["", t("System")], ["tr", "Türkçe"], ["en", "English"]] },
        { id: "theme", name: t("Appearance"), kind: "choice", options: [["", t("System")], ["light", t("Light")], ["dark", t("Dark")]] },
        { id: "look.accent", name: t("Colour"), kind: "colours", options: [["", t("Red"), "#de0136"], ["blue", t("Blue"), "#0a6cd6"], ["teal", t("Teal"), "#00807a"], ["purple", t("Purple"), "#7a3fd0"], ["orange", t("Orange"), "#c2500a"], ["grey", t("Grey"), "#5b6068"]] },
        { id: "look.size", name: t("Size of texts"), kind: "slide", min: 0.85, max: 1.4, step: 0.05, text: percent },
        { id: "look.density", name: t("Space between lines"), kind: "choice", options: [["compact", t("Compact")], ["", t("Normal")], ["roomy", t("Roomy")]] },
        { id: "look.motion", name: t("Movement"), kind: "choice", options: [["", t("System")], ["full", t("On")], ["off", t("Off")]] },
        check("simple", t("Simple window: fewer buttons, and their names are shown")),
      ] },
      { title: t("Start"), options: [
        { id: "start", name: t("At the start"), kind: "pick", options: [["", t("New project")], ["last", t("Open the last project")], ["list", t("Show the list of projects")]] },
      ] },
      { title: t("Units"), options: [
        check("inches", t("Show inches too")),
        { id: "decimals", name: t("Digits after the point when you measure"), kind: "num", whole: true, min: 0, max: 4 },
      ] },
      { title: t("Weak computer"), options: [
        check("low_power", t("Low power mode"), t("Simple pictures without shadows and movement, one geometry process and less memory. The other settings stay for later.")),
      ] },
    ],
    view: [
      { options: [
        { id: "look.quality", name: t("Quality"), help: t("Automatic draws fewer pixels while something moves on a slow computer. The picture at rest is always complete."), kind: "choice", options: [["", t("Automatic")], ["best", t("Best")], ["fast", t("Fast")]] },
        { id: "look.resolution", name: t("Resolution"), kind: "slide", min: 0.5, max: 1, step: 0.05, text: percent },
        { id: "look.detail", name: t("Round shapes far away"), kind: "choice", options: [["coarse", t("Simple")], ["", t("Normal")], ["fine", t("Fine")]] },
        { id: "look.pictures_s", name: t("Most pictures in a second"), kind: "pick", options: [["0", t("No limit")], ["60", "60"], ["30", "30"], ["15", "15"]] },
      ] },
      { title: t("Items"), options: [
        { id: "look.mode", name: t("Items"), kind: "pick", options: [["edges", t("Faces with edges")], ["plain", t("Faces only")], ["wires", t("Edges only")], ["clear", t("See through")]] },
        { id: "look.lines", name: t("Strength of the edges"), kind: "slide", min: 0.1, max: 1, step: 0.05, text: percent },
        check("look.shadows", t("Shadows")),
        check("look.corners", t("Dark corners where parts touch")),
      ] },
      { title: t("Surroundings"), options: [
        { id: "look.background", name: t("Background"), kind: "choice", options: [["", t("Sky")], ["plain", t("Plain")], ["white", t("White")], ["black", t("Black")]] },
        check("look.grid", t("Grid on the floor")),
        { id: "look.grid_mm", name: t("Lines of the grid every"), kind: "num", unit: "mm", min: 25, max: 1000 },
        check("look.axes", t("Axes in the middle of the robot")),
      ] },
      { title: t("Camera"), options: [
        check("look.flat", t("Parallel view")),
        { id: "look.angle", name: t("Angle of the picture"), kind: "slide", min: 15, max: 75, step: 5, text: (v) => `${v}°` },
        { id: "look.travel_ms", name: t("Time of a move to another side"), kind: "slide", min: 0, max: 1000, step: 40, text: (v) => `${v} ms` },
      ] },
    ],
    mouse: [
      { options: [
        { id: "mouse.buttons", name: t("Buttons as in"), kind: "pick", options: [["", "FRCDesign"], ["onshape", "Onshape"], ["fusion", "Fusion"], ["solidworks", "SolidWorks"], ["blender", "Blender"]] },
        speed("turn_speed", t("Speed of turning")),
        speed("mouse.pan_speed", t("Speed of moving"), 3),
        speed("mouse.zoom_speed", t("Speed of the wheel"), 3),
        check("zoom_to_pointer", t("The wheel goes to the pointer")),
        check("mouse.reverse", t("The wheel goes the other way")),
      ] },
      { title: t("Touchpad"), options: [
        check("mouse.touchpad", t("Two fingers move the view"), t("Pinch to go nearer. A mouse wheel then moves the view too; hold Ctrl to go nearer with it.")),
      ] },
    ],
    work: [
      { title: t("Steps when you move or turn"), options: [
        { id: "step_mm", name: t("Move"), label: t("Step of moves"), kind: "num", unit: "mm", min: 0, max: 100 },
        { id: "step_degrees", name: t("Turn"), label: t("Step of turns"), kind: "num", unit: "°", min: 0, max: 90 },
      ] },
      { title: t("Snapping"), options: [
        check("magnet", t("A moved item snaps to holes, shafts and faces")),
        { id: "magnet_px", name: t("From this distance on the screen"), kind: "num", unit: "px", whole: true, min: 4, max: 40 },
      ] },
      { title: t("Safety"), options: [check("ask_delete", t("Ask before joined items are deleted"))] },
      { title: t("Geometry"), options: [
        { id: "processes", name: t("Geometry processes"), help: t("Empty follows the computer. More processes read part files faster and need more memory."), kind: "num", whole: true, min: 1, max: 12, empty: true },
        { id: "memory_mb", name: t("Memory for finished shapes"), kind: "num", unit: "MB", whole: true, min: 20, max: 4000 },
      ] },
    ],
    saving: [
      { title: t("Project file"), options: [
        check("save_project", t("Save changes into the project file by themselves"), t("For projects that were saved once. Every 10 minutes such a save also makes a version.")),
        { id: "save_after_s", name: t("After the last change"), kind: "num", unit: "s", whole: true, min: 5, max: 3600 },
        { id: "versions", name: t("Versions that stay"), help: t("Of older versions one for each day stays, for 60 days. Versions with a note always stay."), kind: "num", whole: true, min: 5, max: 500 },
      ] },
      { title: t("After a crash"), options: [{ id: "autosave_s", name: t("Recovery copy every"), kind: "num", unit: "s", whole: true, min: 1, max: 600 }] },
    ],
    checks: [
      { options: [
        check("check_auto", t("Check after each change"), t("When it is off, “Checks” has a button.")),
        check("overlaps_auto", t("Look for items in the same place too"), t("This can take some seconds for a large robot.")),
      ] },
    ],
    exports: [
      { options: [
        { id: "exports.format", name: t("First choice"), kind: "pick", options: [["step", "STEP"], ["3mf", "3MF"], ["stl", "STL"], ["obj", "OBJ"], ["dxf", "DXF"], ["guide", t("Building guide")], ["csv", t("Parts list")]] },
        { id: "exports.name", name: t("Name of the file"), help: t("{project}, {item} and {date} take their values."), kind: "text" },
        check("exports.fine", t("Fine triangles in STL, OBJ and 3MF"), t("Off makes smaller files, and round faces have flat pieces that you can see.")),
      ] },
    ],
    privacy: [
      { options: [
        check("remember", t("Keep the list of projects that I opened")),
        check("local_only", t("Use only models on this computer or in this network")),
      ] },
    ],
  };
}

// ---- values ----------------------------------------------------------------------------------------------------------

export const read = (x: Settings, id: string): Value => id.split(".").reduce((v: any, k) => v?.[k], x);

/** The settings with other values; the old ones stay as they are */
export function write(x: Settings, values: Record<string, Value>): Settings {
  const out: any = { ...x };
  for (const [id, v] of Object.entries(values)) {
    const [a, b] = id.split(".") as [string, string?];
    out[a] = b ? { ...out[a], [b]: v } : v;
  }
  return out;
}

const put = (id: string, v: Value) => saveSettings(write(s.settings!, { [id]: v }));
export const isStandard = (x: Settings, id: string) => !s.standard || read(x, id) === read(s.standard, id);
export const reset = (ids: string[]) => saveSettings(write(s.settings!, Object.fromEntries(ids.map((id) => [id, read(s.standard!, id)]))));

// ---- controls --------------------------------------------------------------------------------------------------------

/** Some possibilities side by side */
export function Choice<T extends string>({ value, options, onChange, label }: { value: T; options: readonly (readonly [T, string])[]; onChange: (v: T) => void; label: string }) {
  return <span className="choice" role="group" aria-label={label}>{options.map(([v, name]) => <button key={v} aria-pressed={v === value} onClick={() => onChange(v)}>{name}</button>)}</span>;
}

/** A slider that changes the setting when it is released */
export function Slide({ value, min, max, step, text, onChange, label }: { value: number; min: number; max: number; step: number; text: (v: number) => string; onChange: (v: number) => void; label: string }) {
  const [now, setNow] = useState(value);
  useEffect(() => setNow(value), [value]);
  const done = () => now !== value && onChange(now);
  return <><input type="range" aria-label={label} {...{ min, max, step }} value={now} onChange={(e) => setNow(+e.target.value)} onPointerUp={done} onKeyUp={done} onBlur={done} /><span className="num">{text(now)}</span></>;
}

export function OptionRow({ option: o }: { option: Option }) {
  const x = useStore((x) => x.settings!);
  const low = x.low_power && o.id in LOW;
  const v = low ? (LOW[o.id] as Value) : read(x, o.id);
  const change = (v: Value) => void put(o.id, v);
  const label = o.label ?? o.name;
  let field: ReactNode;
  switch (o.kind) {
    case "check": field = <Check value={v as boolean} onChange={change}>{o.name}</Check>; break;
    case "choice": field = <Choice label={label} value={v as string} options={o.options} onChange={change} />; break;
    case "pick": field = <Pick label={label} value={String(v)} options={o.options.some(([k]) => k === String(v)) ? o.options : [...o.options, [String(v), String(v)]]} onChange={(k) => change(typeof v === "number" ? +k : k)} />; break;
    case "slide": field = <Slide label={label} {...o} value={v as number} onChange={change} />; break;
    case "num": field = <Num label={label} {...o} value={o.empty ? (v as number) || null : (v as number)} onChange={(n) => change(n ?? 0)} />; break;
    case "text": field = <Text label={label} value={v as string} onChange={(text) => text.trim() && change(text.trim())} />; break;
    case "colours": field = <span className="colours">{o.options.map(([id, name, color]) => <button key={id} style={{ background: color }} title={name} aria-label={name} aria-pressed={v === id} onClick={() => change(id)} />)}</span>; break;
  }
  return (
    <div className={`option${low ? " faint" : ""}`} data-option={o.id}>
      <fieldset disabled={low}>
        {o.kind === "check" ? field : <div className="row"><span>{o.name}</span><span className="field">{field}</span></div>}
        {(o.help || low) && <p className="small muted">{low ? t("Low power mode decides this now.") : o.help}</p>}
      </fieldset>
      <button className="icon back" title={t("Standard value")} aria-label={t("Standard value of {0}", label)} hidden={low || isStandard(x, o.id)} onClick={() => reset([o.id])}><Icon name="undo" size={14} /></button>
    </div>
  );
}

export const Groups = ({ groups }: { groups: Group[] }) => <>{groups.map((g, i) => <section key={i}>{g.title && <h4>{g.title}</h4>}{g.options.map((o) => <OptionRow key={o.id} option={o} />)}</section>)}</>;

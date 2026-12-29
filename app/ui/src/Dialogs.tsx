import { useEffect, useState } from "react";
import { call, chooseFile, confirm } from "./api";
import { motorsOf } from "./Bottom";
import { startBuilding } from "./Building";
import { commands } from "./commands";
import { ExercisesDialog } from "./Exercises";
import { PartsFolder } from "./Files";
import { Backups } from "./Backup";
import { isTurkish, t } from "./i18n";
import { ImportedDialog } from "./Imported";
import { LANGUAGES, SettingsDialog } from "./Settings";
import { Icon, Check, Dialog, Num, Pick, Row } from "./parts";
import { attempt, change, s, saveSettings, say, selection, set, useStore, viewport } from "./store";
import { TeamDialog } from "./Team";
import { OnshapeDialog } from "./Onshape";
import type { Season, Settings } from "./types";
import { Merge, Versions } from "./Versions";

const close = () => set({ dialog: null });

export function Dialogs() {
  const dialog = useStore((x) => x.dialog);
  const welcomed = useStore((x) => x.settings?.welcomed ?? true);
  if (!welcomed) return <Welcome />;
  switch (dialog) {
    case "new": return <NewProject />;
    case "settings": return <SettingsDialog />;
    case "palette": return <Palette />;
    case "template": return <TemplateDialog />;
    case "export": return <ExportDialog />;
    case "recovery": return <RecoveryDialog />;
    case "parts": return <PartsFolder />;
    case "exercises": return <ExercisesDialog />;
    case "about": return <About />;
    case "versions": return <Versions />;
    case "merge": return <Merge />;
    case "team": return <TeamDialog />;
    case "backups": return <Backups />;
    case "onshape": return <OnshapeDialog />;
    case "imported": return <ImportedDialog />;
    default: return null;
  }
}

/** Asks before unsaved work is replaced */
export async function mayLeave() {
  return !s.state?.dirty || confirm(t("The project has changes that are not saved. Continue without saving?"), t("Continue"), t("Cancel"));
}

function Welcome() {
  const settings = useStore((x) => x.settings!);
  const put = (x: Partial<Settings>) => saveSettings({ ...settings, ...x });
  const ways: [string, string, string, () => void][] = [
    ["plus", t("New project"), t("Empty or from a template"), () => set({ dialog: "new" })],
    ["cube", t("Build a robot, item by item"), t("A guide for the first time"), () => startBuilding()],
    ["send", t("Set up the assistant"), t("Optional, with your own model"), () => set({ dialog: "settings", page: "assistant" })],
  ];
  return (
    <Dialog title="FRCDesign" onClose={() => put({ welcomed: true })}>
      <p className="muted">{t("Design, check and simulate a robot on this computer. No account is needed.")}</p>
      <div className="ways">
        {ways.map(([icon, name, what, go]) => (
          <button key={icon} aria-label={name} onClick={() => put({ welcomed: true }).then(go)}>
            <i><Icon name={icon} size={20} /></i><b>{name}</b><small>{what}</small>
          </button>
        ))}
      </div>
      <Row name={t("Language")}><Pick value={settings.language} onChange={(language) => put({ language })} options={LANGUAGES.map(([k, n]) => [k, k ? n : t("System")] as const)} /></Row>
      <Check value={settings.inches} onChange={(inches) => put({ inches })}>{t("Show inches too")}</Check>
      <Check value={settings.simple} onChange={(simple) => put({ simple })}>{t("Simple window: fewer buttons, and their names are shown")}</Check>
      <p className="small muted">{t("The assistant is optional and off. It works with a model on this computer or with your own API key. FRCDesign sends no usage data.")}</p>
    </Dialog>
  );
}

function NewProject() {
  const [seasons, setSeasons] = useState<Season[]>([]);
  const [name, setName] = useState(t("Robot"));
  const [year, setYear] = useState("");
  useEffect(() => void call<Season[]>("seasons").then((all) => (setSeasons(all), setYear(String(all.find((x) => x.final)?.year ?? "")))), []);
  const make = async (template: boolean) => {
    if (!(await mayLeave())) return;
    if (await change("new", { name, season: year ? +year : null })) set({ dialog: template ? "template" : null });
  };
  return (
    <Dialog title={t("New project")} onClose={close} actions={
      <><button className="soft" onClick={() => make(true)}>{t("Start from a template")}</button><button className="main" onClick={() => make(false)}>{t("Empty project")}</button></>
    }>
      <Row name={t("Name")}><input autoFocus value={name} onChange={(e) => setName(e.target.value)} /></Row>
      <Row name={t("Season")}><Pick value={year} onChange={setYear} options={[["", t("none")], ...seasons.map((x) => [String(x.year), `${x.year} ${x.game}`] as const)]} /></Row>
      <SeasonNotes season={seasons.find((x) => String(x.year) === year)} />
    </Dialog>
  );
}

export function SeasonNotes({ season }: { season?: Season }) {
  if (!season) return null;
  return (
    <div className="small muted">
      {!season.final && <p className="warn">{t("The manual of this season is not published. There are no limits to check yet.")}</p>}
      {season.manual && <p><a href={season.manual} target="_blank" rel="noreferrer">{t("Game manual")}</a>{season.drawings && <> · <a href={season.drawings} target="_blank" rel="noreferrer">{t("Field drawings")}</a></>}</p>}
    </div>
  );
}

const TEMPLATES = {
  swerve_chassis: { name: "Swerve chassis", fields: [["length_mm", "Length", 700], ["width_mm", "Width", 650]] },
  elevator: { name: "Elevator", fields: [["height_mm", "Height", 700], ["width_mm", "Width", 400], ["travel_mm", "Travel", 500], ["base_z_mm", "Lower end above the floor", 62], ["x_mm", "Forward of the middle", 0]] },
  arm: { name: "Arm", fields: [["length_mm", "Length", 500], ["pivot_z_mm", "Height of the axis", 450], ["x_mm", "Forward of the middle", 0], ["min_deg", "Lowest angle", -30], ["max_deg", "Highest angle", 90]] },
  gearbox: { name: "Gearbox plates", fields: [["width_mm", "Width", 180], ["height_mm", "Height", 100], ["spacing_mm", "Space between the plates", 50], ["thickness_mm", "Plate thickness", 6.35]] },
} as const;
type TemplateKey = keyof typeof TEMPLATES;

function TemplateDialog() {
  const library = useStore((x) => x.library);
  const [key, setKey] = useState<TemplateKey>("swerve_chassis");
  const [values, setValues] = useState<Record<string, number>>({});
  const [module, setModule] = useState("sds-mk4i");
  const [motor, setMotor] = useState("wcp-kraken-x60");
  const one = TEMPLATES[key];
  const get = (k: string, start: number) => values[`${key}.${k}`] ?? start;
  const make = async () => {
    const template = { template: key, ...Object.fromEntries(one.fields.map(([k, , v]) => [k, get(k, v)])), ...(key === "swerve_chassis" && { module, motor }) };
    if (await change("template", { template })) {
      close();
      viewport.view?.fit();
    }
  };
  return (
    <Dialog title={t("Add from a template")} onClose={close} actions={<button className="main" onClick={make}>{t("Add to robot")}</button>}>
      <div className="line">{(Object.keys(TEMPLATES) as TemplateKey[]).map((k) => <button key={k} className="soft" aria-pressed={k === key} onClick={() => setKey(k)}>{t(TEMPLATES[k].name)}</button>)}</div>
      {one.fields.map(([k, name, start]) => <Row key={`${key}${k}`} name={t(name)}><Num value={get(k, start)} unit={k.endsWith("deg") ? "deg" : "mm"} onChange={(v) => setValues({ ...values, [`${key}.${k}`]: v ?? 0 })} /></Row>)}
      {key === "swerve_chassis" && (
        <>
          <Row name={t("Module")}><Pick value={module} onChange={setModule} options={[...library.values()].filter((c) => c.shape?.kind === "swerve").map((c) => [c.id, `${c.manufacturer} ${c.name}`] as const)} /></Row>
          <Row name={t("Drive motor")}><Pick value={motor} onChange={setMotor} options={motorsOf(library)} /></Row>
        </>
      )}
      <p className="small muted">{t("Everything can be changed later. Vendor parts are simple shapes with the documented size.")}</p>
    </Dialog>
  );
}

const FORMATS = [
  ["step", "STEP", "Exact shapes and assemblies, for other CAD programs"], ["3mf", "3MF", "Triangles with names and colours, for 3D printing"], ["stl", "STL", "Triangles only"],
  ["obj", "OBJ", "Triangles with names"], ["dxf", "DXF", "Outline of the largest flat face, for laser and router"], ["svg", "SVG", "Outline of the largest flat face"], ["html", "Drill sheet", "A page to print, with the place of every hole"], ["drawing", "Drawing", "A page to print, with three views, hidden lines and sizes"], ["guide", "Assembly guide", "Pages to print: what goes on what, in which order"], ["csv", "CSV", "Parts list as a table"], ["wires", "Wire list", "Table of all wires to cut, with lengths and colours"],
] as const;

function ExportDialog() {
  const selected = useStore((x) => x.selected);
  const [format, setFormat] = useState<(typeof FORMATS)[number][0]>("step");
  const [only, setOnly] = useState(!!selected);
  const flat = format === "dxf" || format === "svg" || format === "html" || format === "drawing";
  const go = () => attempt(async () => {
    const d = s.state!.document;
    const end = format === "guide" || format === "drawing" ? "html" : format === "wires" ? "csv" : format;
    const path = await chooseFile("save", t("Export"), [{ name: end.toUpperCase(), extensions: [end] }], `${d.name}${format === "wires" ? ` ${t("wires")}` : ""}.${end}`);
    if (!path) return;
    const paths = selection();
    const leaf = s.scene.leaves.find((l) => l.path.join().startsWith(paths[0]?.join() ?? "-"));
    const part = leaf && s.scene.shapes[leaf.shape]?.origin.part;
    if (flat && !part) throw t("Choose one part first.");
    const args = flat ? { part, turkish: isTurkish(), face: s.picks.find((p) => s.scene.leaves[p.leaf]?.path.join() === leaf?.path.join())?.face } : format === "guide" ? { turkish: isTurkish() } : only && paths.length && format !== "csv" && format !== "wires" ? { items: paths.map((p) => p.at(-1)) } : {};
    const r = await call<{ path: string; bytes: number }>("export", { format, path, ...args });
    say(t("Written: {0}", r.path));
    close();
  });
  return (
    <Dialog title={t("Export")} onClose={close} actions={<button className="main" onClick={go}>{t("Export")}</button>}>
      <div className="choices">{FORMATS.map(([k, name, text]) => <button key={k} aria-pressed={k === format} onClick={() => setFormat(k)}><b>{t(name)}</b><span>{t(text)}</span></button>)}</div>
      {!flat && format !== "csv" && format !== "guide" && format !== "wires" && selected && <Check value={only} onChange={setOnly}>{t("Only the selection")}</Check>}
      {flat && <p className="small muted">{t("Uses the selected part. Click one of its faces first to export another face.")}</p>}
    </Dialog>
  );
}

function RecoveryDialog() {
  const [list, setList] = useState<{ id: string; name: string; path?: string; at: number; instances: number }[] | null>(null);
  useEffect(() => void call("recovery").then(setList), []);
  return (
    <Dialog title={t("Recover unsaved work")} onClose={close}>
      <p>{t("The application did not close normally. These copies have changes that were not saved.")}</p>
      {list?.map((x) => (
        <div key={x.id} className="line item">
          <span className="grow"><b>{x.name}</b><br /><small className="muted">{new Date(x.at * 1000).toLocaleString()} · {t("{0} items", x.instances)}</small></span>
          <button className="soft" onClick={() => attempt(async () => setList(await call("forget_recovery", { id: x.id })))}>{t("Delete")}</button>
          <button className="main" onClick={async () => (await mayLeave()) && (await change("recover", { id: x.id })) && close()}>{t("Open")}</button>
        </div>
      ))}
      {list && !list.length && <p className="muted">{t("There is nothing to recover.")}</p>}
    </Dialog>
  );
}

function Palette() {
  const [text, setText] = useState("");
  const [at, setAt] = useState(0);
  const found = commands().filter((c) => c.name.toLocaleLowerCase().includes(text.toLocaleLowerCase()));
  const go = (i: number) => {
    const c = found[i];
    if (!c || c.off) return;
    close();
    c.run();
  };
  return (
    <Dialog title={t("Commands")} onClose={close}>
      <input autoFocus value={text} placeholder={t("Type a command")} onChange={(e) => (setText(e.target.value), setAt(0))} onKeyDown={(e) => {
        if (e.key === "ArrowDown") (e.preventDefault(), setAt(Math.min(at + 1, found.length - 1)));
        if (e.key === "ArrowUp") (e.preventDefault(), setAt(Math.max(at - 1, 0)));
        if (e.key === "Enter") go(at);
      }} />
      <div className="palette">{found.map((c, i) => <button key={c.id} disabled={c.off} aria-current={i === at || undefined} onClick={() => go(i)}><span className="grow">{c.name}</span>{c.key && <kbd>{c.key}</kbd>}</button>)}</div>
    </Dialog>
  );
}

function About() {
  const [about, setAbout] = useState<{ version: string; format: number; data: string } | null>(null);
  useEffect(() => void call("about").then(setAbout), []);
  return (
    <Dialog title="FRCDesign" onClose={close}>
      <dl>
        <dt>{t("Version")}</dt><dd>{about?.version}</dd><dt>{t("Project format")}</dt><dd>{about?.format}</dd><dt>{t("Data on this computer")}</dt><dd className="cut">{about?.data}</dd>
      </dl>
      <p className="small muted">{t("The geometry comes from Open CASCADE Technology (LGPL 2.1). The licences are in the application package.")}</p>
      <p className="small muted">{t("FRCDesign is not connected with FIRST or a component maker.")}</p>
    </Dialog>
  );
}


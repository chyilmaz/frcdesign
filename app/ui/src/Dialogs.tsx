import { useEffect, useState } from "react";
import { call, chooseFile, confirm } from "./api";
import { motorsOf } from "./Bottom";
import { commands } from "./commands";
import { PartsFolder } from "./Files";
import { error, isTurkish, t } from "./i18n";
import { Backups } from "./Backup";
import { Pages } from "./Pages";
import { Check, Dialog, Num, Pick, Row, Text } from "./parts";
import { attempt, change, loadSettings, s, saveSettings, say, selection, set, useStore, viewport } from "./store";
import { TeamDialog } from "./Team";
import type { Provider, Season, Settings } from "./types";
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
    case "about": return <About />;
    case "versions": return <Versions />;
    case "merge": return <Merge />;
    case "team": return <TeamDialog />;
    case "backups": return <Backups />;
    default: return null;
  }
}

/** Asks before unsaved work is replaced */
export async function mayLeave() {
  return !s.state?.dirty || confirm(t("The project has changes that are not saved. Continue without saving?"), t("Continue"), t("Cancel"));
}

const LANGUAGES = [["", "System"], ["tr", "Türkçe"], ["en", "English"]] as const;

function Welcome() {
  const settings = useStore((x) => x.settings!);
  const put = (x: Partial<Settings>) => saveSettings({ ...settings, ...x });
  return (
    <Dialog title="FRCDesign" onClose={() => put({ welcomed: true })} actions={
      <>
        <button className="soft" onClick={() => put({ welcomed: true }).then(() => set({ dialog: "settings" }))}>{t("Set up the assistant")}</button>
        <button className="soft" onClick={() => put({ welcomed: true }).then(() => set({ dialog: "new", lesson: true }))}>{t("First robot, step by step")}</button>
        <button className="main" onClick={() => put({ welcomed: true }).then(() => set({ dialog: "new" }))}>{t("New project")}</button>
      </>
    }>
      <p>{t("Design, check and simulate a robot on this computer. No account is needed.")}</p>
      <Row name={t("Language")}><Pick value={settings.language} onChange={(language) => put({ language })} options={LANGUAGES.map(([k, n]) => [k, k ? n : t("System")] as const)} /></Row>
      <Check value={settings.inches} onChange={(inches) => put({ inches })}>{t("Show inches too")}</Check>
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
  ["obj", "OBJ", "Triangles with names"], ["dxf", "DXF", "Outline of the largest flat face, for laser and router"], ["svg", "SVG", "Outline of the largest flat face"], ["html", "Drill sheet", "A page to print, with the place of every hole"], ["drawing", "Drawing", "A page to print, with three views, hidden lines and sizes"], ["guide", "Assembly guide", "Pages to print: what goes on what, in which order"], ["csv", "CSV", "Parts list as a table"],
] as const;

function ExportDialog() {
  const selected = useStore((x) => x.selected);
  const [format, setFormat] = useState<(typeof FORMATS)[number][0]>("step");
  const [only, setOnly] = useState(!!selected);
  const flat = format === "dxf" || format === "svg" || format === "html" || format === "drawing";
  const go = () => attempt(async () => {
    const d = s.state!.document;
    const end = format === "guide" || format === "drawing" ? "html" : format;
    const path = await chooseFile("save", t("Export"), [{ name: end.toUpperCase(), extensions: [end] }], `${d.name}.${end}`);
    if (!path) return;
    const paths = selection();
    const leaf = s.scene.leaves.find((l) => l.path.join().startsWith(paths[0]?.join() ?? "-"));
    const part = leaf && s.scene.shapes[leaf.shape]?.origin.part;
    if (flat && !part) throw t("Choose one part first.");
    const args = flat ? { part, turkish: isTurkish(), face: s.picks.find((p) => s.scene.leaves[p.leaf]?.path.join() === leaf?.path.join())?.face } : format === "guide" ? { turkish: isTurkish() } : only && paths.length && format !== "csv" ? { items: paths.map((p) => p.at(-1)) } : {};
    const r = await call<{ path: string; bytes: number }>("export", { format, path, ...args });
    say(t("Written: {0}", r.path));
    close();
  });
  return (
    <Dialog title={t("Export")} onClose={close} actions={<button className="main" onClick={go}>{t("Export")}</button>}>
      <div className="choices">{FORMATS.map(([k, name, text]) => <button key={k} aria-pressed={k === format} onClick={() => setFormat(k)}><b>{t(name)}</b><span>{t(text)}</span></button>)}</div>
      {!flat && format !== "csv" && format !== "guide" && selected && <Check value={only} onChange={setOnly}>{t("Only the selection")}</Check>}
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

// ---- settings --------------------------------------------------------------------------------------------------------

function SettingsDialog() {
  const settings = useStore((x) => x.settings!);
  const put = (x: Partial<Settings>) => saveSettings({ ...settings, ...x });
  const provider = (i: number, x: Partial<Provider>) => put({ providers: settings.providers.map((p, k) => (k === i ? { ...p, ...x } : p)) });
  const move = (i: number) => {
    const providers = [...settings.providers];
    [providers[i - 1], providers[i]] = [providers[i]!, providers[i - 1]!];
    put({ providers });
  };
  return (
    <Dialog wide title={t("Settings")} onClose={close}>
      <Pages>
      <Row name={t("Language")}><Pick value={settings.language} onChange={(language) => put({ language })} options={LANGUAGES.map(([k, n]) => [k, k ? n : t("System")] as const)} /></Row>
      <Row name={t("Appearance")}><Pick value={settings.theme} onChange={(theme) => put({ theme })} options={[["", t("System")], ["light", t("Light")], ["dark", t("Dark")]]} /></Row>
      <Check value={settings.inches} onChange={(inches) => put({ inches })}>{t("Show inches too")}</Check>
      <h4>{t("Assistant")}</h4>
      <Check value={settings.local_only} onChange={(local_only) => put({ local_only })}>{t("Use only models on this computer or in this network")}</Check>
      {!settings.local_only && <p className="warn small">{t("The request, the project data that the assistant reads and your notes go to the provider that you switch on. The provider may charge for it.")}</p>}
      <p className="small muted">{t("The first provider that is on is used. If it fails, the next one is tried.")}</p>
      {settings.providers.map((p, i) => <ProviderCard key={p.id} p={p} blocked={settings.local_only && !p.local} first={i === 0} put={(x) => provider(i, x)} up={() => move(i)} />)}
      <Row name={t("Most steps for one request")}><Num value={settings.task_steps} whole min={1} max={200} onChange={(v) => put({ task_steps: v! })} /></Row>
      <Row name={t("Most tokens for one request")}><Num value={settings.task_tokens} whole min={1000} max={5000000} onChange={(v) => put({ task_tokens: v! })} /></Row>
      <h4>{t("What the assistant should always know")}</h4>
      <Text area value={settings.memory} onChange={(memory) => put({ memory })} placeholder={t("For example: our team has a router for 6 mm aluminium and prints PETG")} />
      </Pages>
    </Dialog>
  );
}

function ProviderCard({ p, blocked, first, put, up }: { p: Provider; blocked: boolean; first: boolean; put: (x: Partial<Provider>) => void; up: () => void }) {
  const known = useStore((x) => x.keys[p.id]);
  const [models, setModels] = useState<string[]>([]);
  const [status, setStatus] = useState("");
  const [key, setKey] = useState("");
  const test = async () => {
    setStatus(t("Connecting…"));
    try {
      const list = await call<string[]>("provider_models", { provider: p });
      setModels(list);
      setStatus(t("Connected, {0} models", list.length));
    } catch (e) {
      setStatus(error(String(e)));
    }
  };
  return (
    <div className={`provider${blocked ? " faint" : ""}`}>
      <div className="line">
        <Check value={p.enabled} onChange={(enabled) => (put({ enabled }), enabled && test())}><b>{p.name}</b></Check>
        <span className="grow small muted">{p.local ? t("on this computer or network") : t("on the internet")}</span>
        {!first && <button className="soft" onClick={up}>{t("Move up")}</button>}
        <button className="soft" onClick={test}>{t("Test")}</button>
      </div>
      {p.enabled && (
        <>
          {(p.id === "ollama" || p.id === "custom") && <Row name={t("Address")}><Text value={p.base_url} onChange={(base_url) => put({ base_url })} /></Row>}
          <Row name={t("Model")}>
            {models.length ? <Pick value={p.model} onChange={(model) => put({ model })} options={[...(models.includes(p.model) ? [] : [[p.model, p.model || t("choose")] as const]), ...models.map((m) => [m, m] as const)]} /> : <Text value={p.model} onChange={(model) => put({ model })} />}
          </Row>
          {!p.local && (
            <Row name={t("API key")}>
              <input type="password" autoComplete="off" value={key} placeholder={known ? t("saved in the key store of the system") : ""} onChange={(e) => setKey(e.target.value)} />
              <button className="soft" onClick={() => attempt(async () => (await call("set_key", { provider: p.id, key }), setKey(""), await loadSettings()))}>{key || !known ? t("Save") : t("Delete")}</button>
            </Row>
          )}
        </>
      )}
      {status && <p className="small muted">{status}</p>}
    </div>
  );
}


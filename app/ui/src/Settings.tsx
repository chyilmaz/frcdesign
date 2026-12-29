/** Settings of this computer. Every change counts at once. */
import { type ReactNode, useEffect, useState } from "react";
import { call } from "./api";
import { BackupSettings } from "./Backup";
import { commands } from "./commands";
import { error, number, t } from "./i18n";
import { KEYS, keyOf, pressed, shown } from "./keys";
import { McpSettings } from "./Mcp";
import { Check, Dialog, Icon, Num, Pick, Row, Text } from "./parts";
import { attempt, loadSettings, look, saveSettings, set, useStore } from "./store";
import { TeamSettings } from "./Team";
import type { Provider, Settings, TeamRule } from "./types";

export const LANGUAGES = [["", "System"], ["tr", "Türkçe"], ["en", "English"]] as const;
const ACCENTS: [string, string, string][] = [["", "Red", "#de0136"], ["blue", "Blue", "#0a6cd6"], ["teal", "Teal", "#00807a"], ["purple", "Purple", "#7a3fd0"], ["orange", "Orange", "#c2500a"], ["grey", "Grey", "#5b6068"]];

const PAGES: [id: string, icon: string, name: string, Page: () => ReactNode][] = [
  ["general", "gear", "General", General], ["view", "eye", "3D view", Picture], ["work", "move", "Work", Work], ["rules", "check", "Team rules", Rules], ["keys", "keys", "Keys", Keys],
  ["assistant", "send", "Assistant", Assistant], ["team", "group", "Team", () => <TeamSettings />], ["backup", "save", "Backup", () => <BackupSettings />], ["claude", "bolt", "Claude connection", () => <McpSettings />], ["storage", "folder", "Storage", Storage],
];

const put = (change: Partial<Settings>, now: Settings) => saveSettings({ ...now, ...change });
const useSettings = () => useStore((x) => x.settings!);

export function SettingsDialog() {
  const page = useStore((x) => x.page);
  const Page = PAGES.find((p) => p[0] === page)![3];
  return (
    <Dialog wide="settings" title={t("Settings")} onClose={() => set({ dialog: null })}>
      <nav>{PAGES.map(([id, icon, name]) => <button key={id} aria-current={id === page || undefined} onClick={() => set({ page: id })}><Icon name={icon} />{t(name)}</button>)}</nav>
      <div className="page" key={page}><Page /></div>
    </Dialog>
  );
}

/** Some possibilities side by side */
function Choice<T extends string>({ value, options, onChange, label }: { value: T; options: readonly (readonly [T, string])[]; onChange: (v: T) => void; label: string }) {
  return <span className="choice" role="group" aria-label={label}>{options.map(([v, name]) => <button key={v} aria-pressed={v === value} onClick={() => onChange(v)}>{name}</button>)}</span>;
}

/** A slider that changes the setting when it is released */
function Slide({ value, min, max, step, text, onChange, label }: { value: number; min: number; max: number; step: number; text: (v: number) => string; onChange: (v: number) => void; label: string }) {
  const [now, setNow] = useState(value);
  useEffect(() => setNow(value), [value]);
  const done = () => now !== value && onChange(now);
  return <><input type="range" aria-label={label} {...{ min, max, step }} value={now} onChange={(e) => setNow(+e.target.value)} onPointerUp={done} onKeyUp={done} onBlur={done} /><span className="num">{text(now)}</span></>;
}

function General() {
  const x = useSettings();
  return (
    <>
      <Row name={t("Language")}><Pick label={t("Language")} value={x.language} onChange={(language) => put({ language }, x)} options={LANGUAGES.map(([k, n]) => [k, k ? n : t("System")] as const)} /></Row>
      <Row name={t("Appearance")}><Choice label={t("Appearance")} value={x.theme} onChange={(theme) => put({ theme }, x)} options={[["", t("System")], ["light", t("Light")], ["dark", t("Dark")]]} /></Row>
      <Row name={t("Colour")}><span className="colours">{ACCENTS.map(([id, name, color]) => <button key={id} style={{ background: color }} title={t(name)} aria-label={t(name)} aria-pressed={x.look.accent === id} onClick={() => look({ accent: id })} />)}</span></Row>
      <Row name={t("Size of texts")}><Slide label={t("Size of texts")} value={x.look.size} min={0.85} max={1.4} step={0.05} text={(v) => `${Math.round(v * 100)} %`} onChange={(size) => look({ size })} /></Row>
      <Row name={t("Movement")}><Choice label={t("Movement")} value={x.look.motion} onChange={(motion) => look({ motion })} options={[["", t("System")], ["full", t("On")], ["off", t("Off")]]} /></Row>
      <Check value={x.inches} onChange={(inches) => put({ inches }, x)}>{t("Show inches too")}</Check>
      <Check value={x.simple} onChange={(simple) => put({ simple }, x)}>{t("Simple window: fewer buttons, and their names are shown")}</Check>
    </>
  );
}

function Picture() {
  const x = useSettings().look;
  return (
    <>
      <Row name={t("Quality")}><Choice label={t("Quality")} value={x.quality} onChange={(quality) => look({ quality })} options={[["", t("Automatic")], ["best", t("Best")], ["fast", t("Fast")]]} /></Row>
      <p className="small muted">{t("Automatic draws fewer pixels while something moves on a slow computer. The picture at rest is always complete.")}</p>
      <Row name={t("Items")}><Pick label={t("Items")} value={x.mode} onChange={(mode) => look({ mode })} options={[["edges", t("Faces with edges")], ["plain", t("Faces only")], ["wires", t("Edges only")], ["clear", t("See through")]]} /></Row>
      <Check value={x.shadows} onChange={(shadows) => look({ shadows })}>{t("Shadows")}</Check>
      <Check value={x.corners} onChange={(corners) => look({ corners })}>{t("Dark corners where parts touch")}</Check>
      <Check value={x.grid} onChange={(grid) => look({ grid })}>{t("Grid on the floor")}</Check>
      <Check value={x.flat} onChange={(flat) => look({ flat })}>{t("Parallel view")}</Check>
    </>
  );
}

function Work() {
  const x = useSettings();
  return (
    <>
      <h4>{t("Mouse")}</h4>
      <Check value={x.zoom_to_pointer} onChange={(zoom_to_pointer) => put({ zoom_to_pointer }, x)}>{t("The wheel goes to the pointer")}</Check>
      <Row name={t("Speed of turning")}><Slide label={t("Speed of turning")} value={x.turn_speed} min={0.3} max={2} step={0.1} text={(v) => `${Math.round(v * 100)} %`} onChange={(turn_speed) => put({ turn_speed }, x)} /></Row>
      <h4>{t("Steps when you move or turn")}</h4>
      <Row name={t("Move")}><Num label={t("Step of moves")} unit="mm" value={x.step_mm} min={0} max={100} onChange={(v) => put({ step_mm: v! }, x)} /></Row>
      <Row name={t("Turn")}><Num label={t("Step of turns")} unit="°" value={x.step_degrees} min={0} max={90} onChange={(v) => put({ step_degrees: v! }, x)} /></Row>
      <h4>{t("Safety")}</h4>
      <Check value={x.ask_delete} onChange={(ask_delete) => put({ ask_delete }, x)}>{t("Ask before joined items are deleted")}</Check>
      <Row name={t("Recovery copy every")}><Num label={t("Recovery copy every")} unit="s" value={x.autosave_s} whole min={1} max={600} onChange={(v) => put({ autosave_s: v! }, x)} /></Row>
      <Row name={t("Geometry processes")}><Num label={t("Geometry processes")} value={x.processes || null} empty whole min={1} max={12} onChange={(v) => put({ processes: v ?? 0 }, x)} /></Row>
      <p className="small muted">{t("Empty follows the computer. More processes read part files faster and need more memory. A change counts from the next start.")}</p>
    </>
  );
}

const MEASURES = [
  ["weight", "Weight without battery", "kg"], ["height", "Height as drawn", "mm"], ["perimeter", "Frame perimeter", "mm"], ["center_height", "Height of the centre of mass", "mm"],
  ["center_offset", "Centre of mass from the middle", "mm"], ["motors", "Motors of all mechanisms", ""], ["current", "Sum of all current limits", "A"], ["own_parts", "Different own parts", ""],
] as const;

/** Limits of the team; the checks show them with the rules of the season */
function Rules() {
  const x = useSettings();
  const change = (i: number, by: Partial<TeamRule>) => put({ rules: x.rules.map((r, n) => (n === i ? { ...r, ...by } : r)) }, x);
  return (
    <>
      <p className="small muted">{t("Own limits of the team, for example a weight reserve. “Checks” shows them for every project on this computer.")}</p>
      {x.rules.map((r, i) => {
        const unit = MEASURES.find((m) => m[0] === r.measure)?.[2] || undefined;
        return (
          <div key={i} className="rule">
            <div className="line"><span className="grow"><Text label={t("Name")} value={r.name} onChange={(name) => change(i, { name })} /></span><button className="icon" aria-label={t("Delete")} title={t("Delete")} onClick={() => put({ rules: x.rules.filter((_, n) => n !== i) }, x)}><Icon name="x" size={14} /></button></div>
            <Pick label={t("What is measured")} value={r.measure} onChange={(measure) => change(i, { measure })} options={MEASURES.map(([id, name]) => [id, t(name)] as const)} />
            <div className="line"><Num label={t("At least")} unit={unit} value={r.least ?? null} empty min={0} onChange={(least) => change(i, { least })} /><span className="muted">{t("to")}</span><Num label={t("At most")} unit={unit} value={r.most ?? null} empty min={0} onChange={(most) => change(i, { most })} /></div>
            <Check value={r.must} onChange={(must) => change(i, { must })}>{t("Fails the check; off gives only a warning")}</Check>
          </div>
        );
      })}
      <div><button className="soft" onClick={() => put({ rules: [...x.rules, { name: t("Weight reserve"), measure: "weight", most: 50, must: false }] }, x)}><Icon name="plus" />{t("Add a rule")}</button></div>
    </>
  );
}

function Keys() {
  const x = useSettings();
  const [waits, setWaits] = useState<string | null>(null);
  const [text, setText] = useState("");
  const all = commands().filter((c) => c.id in KEYS);
  const bind = (id: string, key: string | null) => {
    const keys = { ...x.keys };
    // The key goes away from the command that had it
    for (const c of all) if (key && c.id !== id && keyOf(c.id) === key) keys[c.id] = "";
    if (key === null || key === KEYS[id]) delete keys[id];
    else keys[id] = key;
    put({ keys }, x);
    setWaits(null);
  };
  useEffect(() => {
    if (!waits) return;
    const take = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopImmediatePropagation();
      if (e.key === "Escape") return setWaits(null);
      const key = pressed(e);
      if (key) bind(waits, key);
    };
    addEventListener("keydown", take, true);
    return () => removeEventListener("keydown", take, true);
  });
  const found = all.filter((c) => c.name.toLowerCase().includes(text.toLowerCase()));
  return (
    <>
      <div className="line">
        <div className="search grow"><Icon name="search" /><input value={text} placeholder={t("Search")} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => e.stopPropagation()} /></div>
        <button className="soft" disabled={!Object.keys(x.keys).length} onClick={() => put({ keys: {} }, x)}>{t("Standard keys")}</button>
      </div>
      <p className="small muted">{t("Click a key and press the new one. A key can start only one command.")}</p>
      <div className="keys">
        {found.map((c) => (
          <div key={c.id}>
            <span className="grow">{c.name}</span>
            {c.id in x.keys && <button className="icon" title={t("Standard key")} aria-label={t("Standard key")} onClick={() => bind(c.id, null)}><Icon name="undo" size={14} /></button>}
            <button className={`key${waits === c.id ? " waits" : ""}`} aria-label={t("Key of {0}", c.name)} onClick={() => setWaits(c.id)}>{waits === c.id ? t("press…") : keyOf(c.id) ? shown(keyOf(c.id)) : "–"}</button>
          </div>
        ))}
      </div>
    </>
  );
}

function Storage() {
  const [now, setNow] = useState<{ path: string; files: number; ready: number; processes: number; version: string } | null>(null);
  useEffect(() => void attempt(async () => setNow(await call("storage"))), []);
  if (!now) return null;
  const size = (b: number) => (b > 1e9 ? `${number(b / 1e9, 1)} GB` : `${number(b / 1e6, 0)} MB`);
  return (
    <>
      <dl>
        <dt>{t("Folder")}</dt><dd>{now.path}</dd>
        <dt>{t("Files of makers")}</dt><dd>{size(now.files)}</dd>
        <dt>{t("Prepared shapes")}</dt><dd>{size(now.ready)}</dd>
        <dt>{t("Geometry processes")}</dt><dd>{now.processes}</dd>
        <dt>{t("Version")}</dt><dd>{now.version}</dd>
      </dl>
      <p className="small muted">{t("Prepared shapes let a robot with files of makers open at once. Projects stay where you save them.")}</p>
      <button className="soft" onClick={() => set({ dialog: "parts" })}><Icon name="folder" />{t("Parts of makers")}</button>
    </>
  );
}

function Assistant() {
  const x = useSettings();
  const provider = (i: number, p: Partial<Provider>) => put({ providers: x.providers.map((old, k) => (k === i ? { ...old, ...p } : old)) }, x);
  const move = (i: number) => {
    const providers = [...x.providers];
    [providers[i - 1], providers[i]] = [providers[i]!, providers[i - 1]!];
    put({ providers }, x);
  };
  return (
    <>
      <Check value={x.local_only} onChange={(local_only) => put({ local_only }, x)}>{t("Use only models on this computer or in this network")}</Check>
      {!x.local_only && <p className="warn small">{t("The request, the project data that the assistant reads and your notes go to the provider that you switch on. The provider may charge for it.")}</p>}
      <p className="small muted">{t("The first provider that is on is used. If it fails, the next one is tried.")}</p>
      {x.providers.map((p, i) => <ProviderCard key={p.id} p={p} blocked={x.local_only && !p.local} first={i === 0} put={(change) => provider(i, change)} up={() => move(i)} />)}
      <Row name={t("Most steps for one request")}><Num value={x.task_steps} whole min={1} max={200} onChange={(v) => put({ task_steps: v! }, x)} /></Row>
      <Row name={t("Most tokens for one request")}><Num value={x.task_tokens} whole min={1000} max={5000000} onChange={(v) => put({ task_tokens: v! }, x)} /></Row>
      <h4>{t("What the assistant should always know")}</h4>
      <Text area value={x.memory} onChange={(memory) => put({ memory }, x)} placeholder={t("For example: our team has a router for 6 mm aluminium and prints PETG")} />
    </>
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

/** Settings of this computer. Every change counts at once. */
import { type ReactNode, useEffect, useState } from "react";
import { call, chooseFile, confirm } from "./api";
import { BackupSettings } from "./Backup";
import { commands } from "./commands";
import { number, t } from "./i18n";
import { Information } from "./Information";
import { KEYS, keyOf, pressed, shown } from "./keys";
import { McpSettings } from "./Mcp";
import { Groups, isStandard, OptionRow, options, reset } from "./options";
import { Check, Dialog, Icon, Num, Pick, Text } from "./parts";
import { attempt, loadSettings, s, saveSettings, say, set, takeSettings, useStore } from "./store";
import { TeamSettings } from "./Team";
import type { Settings, TeamRule } from "./types";

export const LANGUAGES = [["", "System"], ["tr", "Türkçe"], ["en", "English"]] as const;

/** `More` stands below the values of the page in `options`; `words` find the page in the search */
type Page = { id: string; icon: string; name: string; More?: () => ReactNode; words?: string[] };
const groups = (): [string, Page[]][] => [
  [t("Program"), [
    { id: "general", icon: "gear", name: t("General"), More: Everything, words: [t("Export settings"), t("Import settings"), t("Reset all settings")] },
    { id: "view", icon: "eye", name: t("3D view") },
  ]],
  [t("Use"), [
    { id: "mouse", icon: "select", name: t("Mouse and touchpad"), More: Buttons },
    { id: "keys", icon: "keys", name: t("Keys"), More: Keys, words: [t("Standard keys"), ...commands().filter((c) => c.id in KEYS).map((c) => c.name)] },
    { id: "work", icon: "move", name: t("Work and checks"), More: Rules, words: [t("Team rules"), t("Weight reserve")] },
  ]],
  [t("Files"), [
    { id: "saving", icon: "save", name: t("Saving and exports") },
    { id: "backup", icon: "copy", name: t("Backup"), More: () => <BackupSettings />, words: ["Google Drive"] },
  ]],
  [t("Connections"), [
    { id: "claude", icon: "bolt", name: "Claude", More: () => <McpSettings />, words: ["MCP", t("Copy the prompt")] },
    { id: "team", icon: "group", name: t("Team"), More: () => <TeamSettings /> },
  ]],
  [t("This computer"), [
    { id: "privacy", icon: "off", name: t("Privacy"), More: Privacy, words: [t("Forget all projects of the list")] },
    { id: "info", icon: "cube", name: t("Information"), More: () => <><Information /><Storage /></>, words: [t("Copy a report"), t("Version"), t("Graphics"), t("Memory"), t("Files of makers")] },
  ]],
];

const put = (change: Partial<Settings>, now: Settings) => saveSettings({ ...now, ...change });
const useSettings = () => useStore((x) => x.settings!);

export function SettingsDialog() {
  const x = useSettings();
  const page = useStore((x) => x.page);
  const [text, setText] = useState("");
  const [all, sorted] = [options(), groups()];
  const list = sorted.flatMap(([, pages]) => pages);
  const now = list.find((p) => p.id === page) ?? list[0]!;
  const go = (id: string) => (setText(""), set({ page: id }));
  const low = (a: string) => a.toLocaleLowerCase();
  const words = low(text.trim());
  const has = (a?: string) => !!a && low(a).includes(words);
  // The page of the open one stays below, so nothing in it is lost
  const found = words ? list.map((p) => ({ p, own: (all[p.id] ?? []).flatMap((g) => g.options.filter((o) => has(o.name) || has(o.help) || has(g.title) || (o.kind !== "slide" && "options" in o && o.options.some((v) => has(v[1]))))), more: (p.words ?? []).filter(has), name: has(p.name) })).filter((f) => f.own.length || f.more.length || f.name) : [];
  const ids = (all[now.id] ?? []).flatMap((g) => g.options.map((o) => o.id));
  const changed = ids.filter((id) => !isStandard(x, id));
  return (
    <Dialog wide="settings" title={t("Settings")} onClose={() => set({ dialog: null })}>
      <nav>
        <div className="search"><Icon name="search" /><input value={text} aria-label={t("Search in the settings")} placeholder={t("Search")} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => (e.stopPropagation(), e.key === "Escape" && text && (e.preventDefault(), setText("")))} /></div>
        {sorted.map(([title, pages]) => (
          <section key={title}>
            <h4>{title}</h4>
            {pages.map(({ id, icon, name }) => <button key={id} aria-current={(!words && id === now.id) || undefined} onClick={() => go(id)}><Icon name={icon} /><span className="grow">{name}</span></button>)}
          </section>
        ))}
      </nav>
      {words ? (
        <div className="page found">
          {found.map(({ p, own, more }) => (
            <section key={p.id}>
              <h4><button className="link" onClick={() => go(p.id)}>{p.name}</button></h4>
              {own.map((o) => <OptionRow key={o.id} option={o} />)}
              {more.map((name) => <button key={name} className="line item" onClick={() => go(p.id)}><span className="grow">{name}</span><Icon name="right" size={14} /></button>)}
            </section>
          ))}
          {!found.length && <p className="muted">{t("Nothing has this name.")}</p>}
        </div>
      ) : (
        <div className="page" key={now.id}>
          {ids.length > 0 && <header><h3 className="grow">{now.name}</h3><button className="soft" disabled={!changed.length} onClick={() => reset(changed)}>{t("Standard values")}</button></header>}
          <Groups groups={all[now.id] ?? []} />
          {now.More && <now.More />}
        </div>
      )}
    </Dialog>
  );
}

const FILE = [{ name: "JSON", extensions: ["json"] }];

/** All settings together: to a file, from a file, back to the first ones */
function Everything() {
  const x = useSettings();
  const save = async () => {
    const path = await chooseFile("save", t("Export settings"), FILE, "frcdesign-settings.json");
    if (path) attempt(async () => say(t("Written: {0}", (await call("settings_export", { path })).path)));
  };
  const open = async () => {
    const path = await chooseFile("open", t("Import settings"), FILE);
    if (path) attempt(async () => (takeSettings(await call("settings_import", { path })), say(t("The settings of the file are used now."))));
  };
  const first = async () => {
    if (!(await confirm(t("Reset all settings? Team rules and your notes for Claude stay."), t("Reset all"), t("Cancel")))) return;
    const { memory, rules, welcomed, recent, language, mcp, mcp_ask } = x;
    await saveSettings({ ...s.standard!, memory, rules, welcomed, recent, language, mcp, mcp_ask });
  };
  return (
    <section>
      <h4>{t("All settings")}</h4>
      <div className="line"><button className="soft" onClick={save}>{t("Export settings")}</button><button className="soft" onClick={open}>{t("Import settings")}</button><button className="soft" onClick={first}>{t("Reset all settings")}</button></div>
      <p className="small muted">{t("The file has no keys, no notes for Claude and no list of projects.")}</p>
    </section>
  );
}

/** What the buttons do with the present choice */
function Buttons() {
  const { buttons, touchpad } = useSettings().mouse;
  const ctrl = shown("mod+"), shift = shown("shift+");
  const rows: Record<string, [turn: string, move: string, near: string]> = {
    "": [t("left button"), t("right button"), t("wheel, or middle button")],
    onshape: [t("right button"), t("middle button, or {0} and right button", ctrl), t("wheel")],
    fusion: [t("{0} and middle button", shift), t("middle button"), t("wheel, or {0} and middle button", `${ctrl} ${shift}`)],
    solidworks: [t("middle button"), t("{0} and middle button", ctrl), t("wheel, or {0} and middle button", shift)],
    blender: [t("middle button"), t("{0} and middle button", shift), t("wheel, or {0} and middle button", ctrl)],
  };
  const [turn, move, near] = rows[buttons] ?? rows[""]!;
  return (
    <dl className="buttons">
      <dt>{t("Turn")}</dt><dd>{turn}</dd><dt>{t("Move")}</dt><dd>{touchpad ? `${move}, ${t("two fingers")}` : move}</dd><dt>{t("Nearer")}</dt><dd>{touchpad ? `${near.replace(t("wheel"), t("pinch"))}` : near}</dd>
    </dl>
  );
}

function Privacy() {
  const forget = async () => {
    if (!(await confirm(t("Forget all projects of the list? The projects stay where they are."), t("Forget"), t("Cancel")))) return;
    await attempt(async () => (await call("projects_forget"), await loadSettings()));
  };
  return (
    <>
      <div><button className="soft" onClick={forget}>{t("Forget all projects of the list")}</button></div>
      <h4>{t("What leaves this computer")}</h4>
      <ul className="small muted">
        <li>{t("FRCDesign sends no usage data and no error reports.")}</li>
        <li>{t("Claude reads project data only after you connect it. The data then goes to its provider.")}</li>
        <li>{t("Onshape, Google Drive and the server of the team get data only after you connect them.")}</li>
      </ul>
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
      <h4>{t("Team rules")}</h4>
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
  /** A key that another command has */
  const [clash, setClash] = useState<{ id: string; key: string; others: string[] } | null>(null);
  const [text, setText] = useState("");
  const all = commands().filter((c) => c.id in KEYS);
  const users = (key: string, not: string) => all.filter((c) => c.id !== not && keyOf(c.id) === key);
  const bind = (id: string, key: string | null) => {
    const keys = { ...x.keys };
    // The key goes away from the command that had it
    for (const c of key ? users(key, id) : []) keys[c.id] = "";
    if (key === null || key === KEYS[id]) delete keys[id];
    else keys[id] = key;
    put({ keys }, x);
    (setWaits(null), setClash(null));
  };
  const want = (id: string, key: string | null) => {
    const others = users(key ?? KEYS[id]!, id).map((c) => c.name);
    if (!others.length) return bind(id, key);
    (setWaits(null), setClash({ id, key: key ?? KEYS[id]!, others }));
  };
  useEffect(() => {
    if (!waits) return;
    const take = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopImmediatePropagation();
      if (e.key === "Escape") return setWaits(null);
      const key = pressed(e);
      if (key) want(waits, key);
    };
    addEventListener("keydown", take, true);
    return () => removeEventListener("keydown", take, true);
  });
  const words = text.toLocaleLowerCase();
  const same = (id: string) => !!keyOf(id) && [keyOf(id), shown(keyOf(id)).toLocaleLowerCase()].includes(words);
  // The command with exactly this key is first
  const found = [...all.filter((c) => same(c.id)), ...all.filter((c) => !same(c.id) && c.name.toLocaleLowerCase().includes(words))];
  // A file or an older version can have one key two times
  const double = all.filter((c) => keyOf(c.id) && users(keyOf(c.id), c.id).length);
  return (
    <>
      <div className="line">
        <div className="search grow"><Icon name="search" /><input value={text} placeholder={t("Search for a command or a key")} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => e.stopPropagation()} /></div>
        <button className="soft" disabled={!Object.keys(x.keys).length} onClick={() => put({ keys: {} }, x)}>{t("Standard keys")}</button>
      </div>
      <p className="small muted">{t("Click a key and press the new one. A key can start only one command.")}</p>
      {double.length > 0 && <p className="warn small">{t("Two commands have the same key: {0}", double.map((c) => c.name).join(", "))}</p>}
      <div className="keys">
        {found.map((c) => (
          <div key={c.id}>
            <span className="grow">{c.name}</span>
            {clash?.id === c.id ? (
              <span className="clash" role="alert">
                <span className="warn small">{t("{0} starts: {1}", shown(clash.key), clash.others.join(", "))}</span>
                <button className="soft" onClick={() => bind(c.id, clash.key)}>{t("Use it here")}</button><button className="soft" onClick={() => setClash(null)}>{t("Cancel")}</button>
              </span>
            ) : (
              <>
                {c.id in x.keys && <button className="icon" title={t("Standard key")} aria-label={t("Standard key of {0}", c.name)} onClick={() => want(c.id, null)}><Icon name="undo" size={14} /></button>}
                {keyOf(c.id) && <button className="icon hide" title={t("No key")} aria-label={t("No key for {0}", c.name)} onClick={() => put({ keys: { ...x.keys, [c.id]: "" } }, x)}><Icon name="x" size={14} /></button>}
                <button className={`key${waits === c.id ? " waits" : ""}`} aria-label={t("Key of {0}", c.name)} onClick={() => (setClash(null), setWaits(c.id))}>{waits === c.id ? t("press…") : keyOf(c.id) ? shown(keyOf(c.id)) : "–"}</button>
              </>
            )}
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
      <h4>{t("Storage")}</h4>
      <dl>
        <dt>{t("Folder")}</dt><dd>{now.path}</dd>
        <dt>{t("Files of makers")}</dt><dd>{size(now.files)}</dd>
        <dt>{t("Prepared shapes")}</dt><dd>{size(now.ready)}</dd>
      </dl>
      <p className="small muted">{t("Prepared shapes let a robot with files of makers open at once. Projects stay where you save them.")}</p>
      <button className="soft" onClick={() => set({ dialog: "parts" })}><Icon name="folder" />{t("Real shapes of parts")}</button>
    </>
  );
}


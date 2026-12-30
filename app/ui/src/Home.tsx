/** The start menu: projects with their pictures, a new robot, lessons, the profile */
import { useEffect, useState } from "react";
import { call, confirm } from "./api";
import { startBuilding } from "./Building";
import { open, showImported } from "./commands";
import { mayLeave, SeasonNotes } from "./Dialogs";
import { ExerciseList } from "./Exercises";
import { number, t } from "./i18n";
import icon from "./icon.png";
import { Icon, Pick, Row, Text } from "./parts";
import { projectPicture } from "./pictures";
import { openSimulation } from "./Sim";
import { attempt, change, loadSettings, s, saveSettings, set, type Store, take, useStore } from "./store";
import { TeamSettings } from "./Team";
import type { Season, Settings } from "./types";

type Project = { path: string; name: string; there: boolean; used: number; changed: number; parts: number; season: number | null; picture: string | null; open: boolean };
type Gone = { id: string; name: string; from: string; at: number };
type List = { projects: Project[]; trash: Gone[] };

/** Shows the picture of the open project in the list from now on. A problem here must not stop anything. */
export const keepPicture = async () => {
  const png = projectPicture();
  if (png) await call("project_picture", { png }).catch(() => {});
};

function ago(at: number): string {
  const min = Math.round((Date.now() / 1000 - at) / 60);
  if (min < 1) return t("now");
  if (min < 60) return t("{0} min ago", min);
  if (min < 24 * 60) return t("{0} h ago", Math.round(min / 60));
  return new Date(at * 1000).toLocaleDateString();
}
const folder = (path: string) => path.split(/[/\\]/).slice(0, -1).at(-1) ?? "";
const close = () => set({ home: null });

export function Home({ page }: { page: NonNullable<Store["home"]> }) {
  const settings = useStore((x) => x.settings!);
  const has = useStore((x) => x.scene.leaves.length > 0);
  const pages = [["projects", "folder", t("Projects")], ["new", "plus", t("New robot")], ["learn", "bulb", t("Learn")]] as const;
  return (
    <div className="home" role="dialog" aria-label={t("Start menu")} onKeyDown={(e) => { e.stopPropagation(); if (e.key === "Escape") close(); }}>
      <nav>
        <h1><img src={icon} alt="" width={34} height={34} />FRCDesign</h1>
        {pages.map(([id, sign, name]) => <button key={id} aria-current={page === id || undefined} onClick={() => set({ home: id })}><Icon name={sign} size={19} />{name}</button>)}
        <button disabled={!has} onClick={() => (close(), openSimulation(true))}><Icon name="play" size={19} />{t("Simulation")}</button>
        <span className="grow" />
        <button aria-current={page === "profile" || undefined} onClick={() => set({ home: "profile" })}><Icon name="person" size={19} /><span className="cut">{settings.person || t("Profile")}</span></button>
        <button onClick={() => set({ dialog: "settings" })}><Icon name="gear" size={19} />{t("Settings")}</button>
      </nav>
      <main>
        {page === "projects" && <Projects />}
        {page === "new" && <NewRobot />}
        {page === "learn" && <Learn />}
        {page === "profile" && <Profile />}
      </main>
      <button className="icon leave" title={t("Back to the robot")} aria-label={t("Back to the robot")} onClick={close}><Icon name="x" size={20} /></button>
    </div>
  );
}

function Projects() {
  const [list, setList] = useState<List | null>(null);
  const [text, setText] = useState("");
  const [sort, setSort] = useState<"used" | "changed" | "name">("used");
  const [trash, setTrash] = useState(false);
  const [names, setNames] = useState<string | null>(null);
  useEffect(() => void attempt(async () => (setList(await call("projects")), await keepPicture(), setList(await call("projects")))), []);
  /** The answer of every change is the new list */
  const act = (name: string, args: object) => attempt(async () => {
    setList(await call(name, args));
    await loadSettings();
    if (name === "project_rename") await take(await call("state"));
  });
  const words = text.toLocaleLowerCase();
  const found = (list?.projects ?? []).filter((p) => `${p.name} ${p.path}`.toLocaleLowerCase().includes(words))
    .sort((a, b) => (sort === "name" ? a.name.localeCompare(b.name, undefined, { numeric: true }) : (sort === "used" ? +b.open - +a.open : 0) || b[sort] - a[sort]));
  const start = async (p: Project) => {
    if (p.open) return close();
    if (p.there) await open(p.path);
  };
  if (trash) return (
    <>
      <header><h2>{t("Trash")}</h2><button className="soft" onClick={() => setTrash(false)}>{t("Projects")}</button></header>
      <div className="grid1">
        {list?.trash.map((g) => (
          <div key={g.id} className="line item">
            <span className="grow"><b>{g.name}</b><br /><small className="muted">{ago(g.at)} · {folder(g.from)}</small></span>
            <button className="soft" onClick={() => act("trash_restore", { id: g.id })}>{t("Put back")}</button>
            <button className="soft danger" onClick={async () => (await confirm(t("Delete {0} for ever? This cannot be undone.", g.name), t("Delete"), t("Cancel"))) && act("trash_delete", { id: g.id })}>{t("Delete for ever")}</button>
          </div>
        ))}
        {list && !list.trash.length && <p className="muted">{t("The trash is empty.")}</p>}
      </div>
    </>
  );
  return (
    <>
      <header>
        <h2>{t("Projects")}</h2>
        <div className="search"><Icon name="search" /><input value={text} placeholder={t("Search for a project")} aria-label={t("Search for a project")} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter" && found[0]) void start(found[0]); }} /></div>
        <Pick label={t("Order")} value={sort} onChange={setSort} options={[["used", t("Last used")], ["changed", t("Last changed")], ["name", t("Name")]]} />
        <button className="soft" onClick={() => void open()}><Icon name="open" />{t("Open a file")}</button>
      </header>
      <div className="shelf">
        <button className="fresh" onClick={() => set({ home: "new" })}><Icon name="plus" size={30} /><b>{t("New robot")}</b></button>
        <button className="fresh" onClick={() => void example()}><Icon name="car" size={30} /><b>{t("Sample robot")}</b></button>
        <button className="fresh" onClick={() => void example("kitbot")}><Icon name="gear" size={30} /><b>{t("KitBot 2026")}</b></button>
        {found.map((p) => (
          <div key={p.path} className={`book${p.there ? "" : " faint"}`} data-name={p.name}>
            <button className="cover" aria-label={t("Open {0}", p.name)} title={p.path} disabled={!p.there} onClick={() => start(p)}>
              {p.picture ? <img alt="" src={`data:image/png;base64,${p.picture}`} /> : <Icon name="cube" size={34} />}
            </button>
            {names === p.path ? (
              <Text label={t("New name")} value={p.name} focus onChange={(name) => void act("project_rename", { path: p.path, name })} onDone={() => setNames(null)} />
            ) : <b className="cut" title={p.name}>{p.name}</b>}
            <small className="muted cut" title={p.path}>{!p.there ? t("not at its place any more") : p.open ? t("open now") : `${ago(sort === "changed" ? p.changed : p.used)} · ${t("{0} own parts", number(p.parts, 0))}`}</small>
            <span className="acts">
              {p.there ? (
                <>
                  <button className="icon" title={t("Rename")} aria-label={t("Rename {0}", p.name)} onClick={() => setNames(p.path)}><Icon name="sketch" size={14} /></button>
                  <button className="icon" title={t("Copy")} aria-label={t("Copy {0}", p.name)} onClick={() => act("project_copy", { path: p.path, word: t("copy") })}><Icon name="copy" size={14} /></button>
                  <button className="icon" title={t("To the trash")} aria-label={t("Put {0} in the trash", p.name)} disabled={p.open} onClick={() => act("project_trash", { path: p.path })}><Icon name="trash" size={14} /></button>
                </>
              ) : <button className="icon" title={t("Take out of the list")} aria-label={t("Take {0} out of the list", p.name)} onClick={() => act("project_forget", { path: p.path })}><Icon name="x" size={14} /></button>}
            </span>
          </div>
        ))}
      </div>
      {list && !found.length && words && <p className="muted">{t("Nothing has this name.")}</p>}
      {!!list?.trash.length && <button className="link bin" onClick={() => setTrash(true)}>{t("Trash ({0})", list.trash.length)}</button>}
    </>
  );
}

async function example(which?: string) {
  if ((await mayLeave()) && (await change("example", { which }))) set({ home: null });
}

function NewRobot() {
  const [seasons, setSeasons] = useState<Season[]>([]);
  const [name, setName] = useState(t("Robot"));
  const [year, setYear] = useState("");
  useEffect(() => void call<Season[]>("seasons").then((all) => (setSeasons(all), setYear(String(all.find((x) => x.final)?.year ?? "")))), []);
  const make = async (dialog: "robot" | "template" | null) => {
    if (!(await mayLeave())) return;
    if (await change("new", { name, season: year ? +year : null })) set({ dialog, home: null });
  };
  const ways: [string, string, string, () => void][] = [
    ["wand", t("Robot wizard"), t("Choose the size and the mechanisms, and get a whole robot"), () => make("robot")],
    ["group", t("Start from a template"), t("A chassis, an arm, an elevator or an intake"), () => make("template")],
    ["car", t("Sample robot"), t("A complete robot for the game of 2026, ready to drive and shoot"), () => void example()],
    ["gear", t("KitBot 2026"), t("The robot of the kit of parts of FIRST, complete with intake, launcher and electronics"), () => void example("kitbot")],
    ["cube", t("Empty project"), t("Build it yourself from the library"), () => make(null)],
  ];
  return (
    <>
      <header><h2>{t("New robot")}</h2></header>
      <div className="fields">
        <Row name={t("Name")}><input value={name} onChange={(e) => setName(e.target.value)} /></Row>
        <Row name={t("Season")}><Pick value={year} onChange={setYear} options={[["", t("none")], ...seasons.map((x) => [String(x.year), `${x.year} ${x.game}`] as const)]} /></Row>
        <SeasonNotes season={seasons.find((x) => String(x.year) === year)} />
      </div>
      <Ways ways={ways} />
    </>
  );
}

const Ways = ({ ways }: { ways: [string, string, string, () => void][] }) => (
  <div className="ways">
    {ways.map(([sign, name, what, go]) => <button key={name} aria-label={name} onClick={go}><i><Icon name={sign} size={20} /></i><b>{name}</b><small>{what}</small></button>)}
  </div>
);

function Learn() {
  return (
    <>
      <header><h2>{t("Learn")}</h2></header>
      <Ways ways={[
        ["cube", t("Build a robot, item by item"), t("A guide for the first time"), () => startBuilding()],
        ["bulb", t("First robot, step by step"), t("The buttons of the program"), () => set({ home: null, lesson: true })],
      ]} />
      <h3>{t("Exercises")}</h3>
      <ExerciseList />
    </>
  );
}

function Profile() {
  const settings = useStore((x) => x.settings!);
  const put = (x: Partial<Settings>) => saveSettings({ ...s.settings!, ...x });
  return (
    <>
      <header><h2>{t("Profile")}</h2></header>
      <div className="fields">
        <Row name={t("Name")}><Text label={t("Name")} value={settings.person} onChange={(person) => put({ person })} /></Row>
        <Row name={t("Team number")}><Text label={t("Team number")} value={String(settings.team_number || "")} onChange={(n) => put({ team_number: Math.min(99999, parseInt(n) || 0) })} /></Row>
      </div>
      <h3>{t("Tools")}</h3>
      <Mode />
      <h3>{t("Team account")}</h3>
      <div className="fields"><TeamSettings /></div>
    </>
  );
}

/** Basic or all tools */
export function Mode() {
  const full = useStore((x) => x.settings!.full);
  const ways: [boolean, string, string][] = [[false, t("Basic"), t("Only what you need to draw a robot")], [true, t("Full"), t("All tools and numbers")]];
  return (
    <div className="modes" role="radiogroup" aria-label={t("Tools")}>
      {ways.map(([value, name, what]) => <button key={name} role="radio" aria-checked={full === value} onClick={() => (set({ panel: value }), saveSettings({ ...s.settings!, full: value }))}><b>{name}</b><small>{what}</small></button>)}
    </div>
  );
}

/** What the window shows at its start. A project from the command line is there already and wins. */
export async function firstPage() {
  const { state, settings } = s;
  if (state?.path || state?.dirty || !settings) return;
  if (settings.start === "last" && settings.recent[0]) return void (await open(settings.recent[0]), await showImported());
  if (settings.start !== "new") set({ home: "projects" });
}

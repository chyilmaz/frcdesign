/** The projects of this computer: pictures, search, names, copies and the trash */
import { useEffect, useState } from "react";
import { call, confirm } from "./api";
import { open } from "./commands";
import { number, t } from "./i18n";
import { Dialog, Icon, Pick, Text } from "./parts";
import { projectPicture } from "./pictures";
import { attempt, loadSettings, s, set, take } from "./store";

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

export function Projects() {
  const [list, setList] = useState<List | null>(null);
  const [text, setText] = useState("");
  const [sort, setSort] = useState<"used" | "changed" | "name">("used");
  const [trash, setTrash] = useState(false);
  const [names, setNames] = useState<string | null>(null);
  useEffect(() => void attempt(async () => (await keepPicture(), setList(await call("projects")))), []);
  const close = () => set({ dialog: null });
  /** The answer of every change is the new list */
  const act = (name: string, args: object) => attempt(async () => {
    setList(await call(name, args));
    await loadSettings();
    if (name === "project_rename") await take(await call("state"));
  });
  const words = text.toLocaleLowerCase();
  const found = (list?.projects ?? []).filter((p) => `${p.name} ${p.path}`.toLocaleLowerCase().includes(words))
    .sort((a, b) => (sort === "name" ? a.name.localeCompare(b.name, undefined, { numeric: true }) : b[sort] - a[sort]));
  const start = async (p: Project) => {
    if (p.open) return close();
    if (!p.there) return;
    close();
    await open(p.path);
  };
  return (
    <Dialog big title={trash ? t("Trash") : t("Projects")} onClose={close} actions={
      <>
        <button className="soft" onClick={() => setTrash(!trash)}><Icon name={trash ? "right" : "trash"} />{trash ? t("Projects") : t("Trash ({0})", list?.trash.length ?? 0)}</button>
        <span className="grow" />
        <button className="soft" onClick={() => (close(), void open())}>{t("Open another one…")}</button>
        <button className="main" onClick={() => set({ dialog: "new" })}><Icon name="plus" />{t("New project")}</button>
      </>
    }>
      {trash ? (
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
      ) : (
        <>
          <div className="line shelfbar">
            <div className="search grow"><Icon name="search" /><input autoFocus value={text} placeholder={t("Search for a project")} aria-label={t("Search for a project")} onChange={(e) => setText(e.target.value)} onKeyDown={(e) => { e.stopPropagation(); if (e.key === "Enter" && found[0]) void start(found[0]); if (e.key === "Escape") text ? (e.preventDefault(), setText("")) : close(); }} /></div>
            <Pick label={t("Order")} value={sort} onChange={setSort} options={[["used", t("Last used")], ["changed", t("Last changed")], ["name", t("Name")]]} />
          </div>
          <div className="shelf">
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
          {list && !found.length && <p className="muted">{list.projects.length ? t("Nothing has this name.") : s.settings?.remember ? t("Projects that you save or open are here.") : t("The settings do not keep a list of projects.")}</p>}
        </>
      )}
    </Dialog>
  );
}

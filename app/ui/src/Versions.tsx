/** Versions on this computer, their differences, and the merge of two versions */
import { type ReactNode, useEffect, useState } from "react";
import { call, chooseFile } from "./api";
import { type Change, COLOR, type Comparison, KIND, look, sentence, WHAT } from "./changes";
import { error, t } from "./i18n";
import { Dialog, Icon, Pick } from "./parts";
import { attempt, change, redraw, say, set, showProposal, type Store, useStore } from "./store";

type Version = { id: string; at: number; note: string; auto: boolean; parent: string | null; items: number };
type List = { saved: boolean; current: string | null; list: Version[] };

export const when = (at: number) => new Date(at * 1000).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
const title = (v: Version) => v.note || t("Saved");

/** The view with a comparison, and the lines above it */
export async function show3d(a: unknown, b: unknown, name: string, back: Store["dialog"]) {
  await attempt(async () => {
    look(await call<Comparison>("compare", { a, b }), name, back);
    await redraw();
  });
}

export function Legend() {
  const look = useStore((x) => x.preview?.look);
  if (!look) return null;
  const close = async (dialog: Store["dialog"]) => (await showProposal(false), set({ dialog }));
  return (
    <div className="float legend">
      <b className="cut">{look.title}</b>
      {(["added", "changed", "removed"] as const).map((w) => <span key={w}><i className="swatch" style={{ background: COLOR[w] }} />{t(WHAT[w])}</span>)}
      {look.back && <button className="soft" onClick={() => close(look.back)}>{t("Back to the list")}</button>}
      <button className="soft" onClick={() => close(null)}>{t("Show project")}</button>
    </div>
  );
}

export function Changes({ list, more }: { list: Change[]; more?: (c: Change) => ReactNode }) {
  if (!list.length) return <p className="muted">{t("There is no difference.")}</p>;
  return (
    <ul className="changes">
      {list.slice(0, 300).map((c, i) => (
        <li key={`${c.kind}${c.id}${i}`}>
          <i className="swatch" style={{ background: COLOR[c.what] }} />
          <div>
            <b>{c.name || t(KIND[c.kind])}</b> <small className="muted">{t(KIND[c.kind])} · {t(WHAT[c.what])}</small>
            {c.details.slice(0, 12).map((d, k) => <p key={k} className="small">{sentence(d)}</p>)}
            {c.details.length > 12 && <p className="small muted">{t("and {0} more", c.details.length - 12)}</p>}
            {more?.(c)}
          </div>
        </li>
      ))}
      {list.length > 300 && <li className="muted">{t("and {0} more", list.length - 300)}</li>}
    </ul>
  );
}

/** What the person had open, for the way back from the view */
let last: { id: string | null; other: string } = { id: null, other: "now" };

export function Versions() {
  const [all, setAll] = useState<List | null>(null);
  const [note, setNote] = useState("");
  const [id, setId] = useState(last.id);
  const [other, setOther] = useState(last.other);
  const [changes, setChanges] = useState<Change[] | null>(null);
  const [problem, setProblem] = useState("");
  const list = all?.list ?? [];
  const at = list.find((v) => v.id === id) ?? null;
  useEffect(() => void attempt(async () => setAll(await call("versions"))), []);
  last = { id, other };
  const second = other === "now" || !list.some((v) => v.id === other) ? "now" : { version: other };
  useEffect(() => {
    if (!at) return;
    let live = true;
    setChanges(null);
    setProblem("");
    call<Comparison>("compare", { a: { version: at.id }, b: second }).then((c) => live && setChanges(c.changes), (e) => live && setProblem(error(String(e))));
    return () => void (live = false);
  }, [at?.id, other, all]);
  const keep = () => attempt(async () => (setAll(await call("version_keep", { note })), setNote("")));
  const close = () => ((last = { id: null, other: "now" }), set({ dialog: null }));
  const join = (args: object) => attempt(async () => (startMerge(await call("merge_start", args), "versions")));
  const restore = async () => {
    if (await change("version_restore", { id })) (close(), say(t("The version is back. Undo brings the newer state back.")));
  };
  return (
    <Dialog big title={t("Versions")} onClose={close}>
      {all && !all.saved ? <p>{t("Save the project first. After that each save keeps a version on this computer.")}</p> : (
        <>
          <form className="line tight" onSubmit={(e) => (e.preventDefault(), void keep())}>
            <input value={note} aria-label={t("Note for this version")} placeholder={t("Note for this version, for example: Week 2, before the new arm")} onChange={(e) => setNote(e.target.value)} />
            <button className="main" disabled={!note.trim()}>{t("Keep this version")}</button>
          </form>
          <div className="split">
            <div className="list" role="listbox" aria-label={t("Versions")}>
              {list.map((v) => (
                <button key={v.id} role="option" aria-selected={v.id === id} onClick={() => setId(v.id)}>
                  <span className={v.auto ? "muted cut" : "cut"}>{title(v)}</span><small className="muted">{when(v.at)} · {t("{0} items", v.items)}</small>
                </button>
              ))}
              <button className="soft" title={t("Two people worked on two copies of the project folder, for example from a memory stick")} onClick={async () => {
                const path = await chooseFile("open", t("Another copy of this project"), [{ name: "FRCDesign", extensions: ["frcdesign"] }]);
                if (path) await join({ path });
              }}>{t("Merge another copy")}</button>
            </div>
            {!at ? <p className="hint">{t("Choose a version to see what changed since then.")}</p> : (
              <div className="about">
                <div className="line tight">
                  <span className="muted">{t("Changes up to")}</span>
                  <span className="grow"><Pick label={t("Changes up to")} value={typeof second === "string" ? "now" : other} onChange={setOther} options={[["now", t("Now")], ...list.filter((v) => v.id !== id).map((v) => [v.id, `${when(v.at)} ${v.note}`] as const)]} /></span>
                </div>
                <div className="scroll">
                  {problem ? <p className="err">{problem}</p> : changes ? <Changes list={changes} /> : <i className="busy" />}
                </div>
                <div className="line">
                  <button className="soft" disabled={!changes?.length} onClick={() => show3d({ version: at.id }, second, `${title(at)}, ${when(at.at)}`, "versions")}><Icon name="cube" />{t("Show in 3D")}</button>
                  <span className="grow" />
                  <button className="soft" title={t("Takes the work of this version into the project and keeps the present work")} onClick={() => join({ version: at.id })}>{t("Merge into the project")}</button>
                  <button className="main" onClick={restore}>{t("Restore")}</button>
                </div>
              </div>
            )}
          </div>
        </>
      )}
    </Dialog>
  );
}

// ---- merge -----------------------------------------------------------------------------------------------------------

type Side = "ours" | "theirs";
type Conflict = { key: string; reason: "both" | "circle"; ours: Change[]; theirs: Change[]; chosen: Side | null };
type Report = {
  label: string; common: boolean; conflicts: Conflict[]; theirs: Change[]; notices: { kind: Change["kind"]; name: string; notice: "kept" | "joint_gone" | "left_out" }[];
};
const NOTICE = {
  kept: "stays, because something that is kept uses it", joint_gone: "lost its link to a joint that is deleted", left_out: "is left out, because its items are not in one assembly any more",
} as const;

let open: { report: Report; choices: Record<string, Side>; back: Store["dialog"] } | null = null;

/** Opens the window for a merge that the core prepared */
export function startMerge(report: Report, back: Store["dialog"] = null) {
  open = { report, choices: {}, back };
  set({ dialog: "merge" });
}

export function Merge() {
  const [{ report, choices, back }, setNow] = useState(open!);
  useEffect(() => void (open = { report, choices, back }), [report, choices]);
  const left = report.conflicts.filter((c) => !c.chosen).length;
  const other = report.label || t("the other version");
  const choose = (more: Record<string, Side>) => attempt(async () => {
    const next = { ...choices, ...more };
    setNow({ report: await call<Report>("merge_report", { choices: next }), choices: next, back });
  });
  const all = (side: Side) => choose(Object.fromEntries(report.conflicts.map((c) => [c.key, side])));
  const close = () => (void call("merge_cancel"), set({ dialog: back }));
  const apply = async () => {
    const r = await change("merge_apply", { choices });
    if (r) (set({ dialog: null }), say(t("Merged. Undo takes it back.")));
  };
  const nothing = !report.conflicts.length && !report.theirs.length;
  return (
    <Dialog big title={t("Merge with {0}", other)} onClose={close} actions={
      <>
        <button className="soft" disabled={nothing} onClick={() => show3d("now", { merge: choices }, t("Result of the merge"), "merge")}><Icon name="cube" />{t("Show in 3D")}</button>
        <span className="grow small muted">{left > 0 && t("Open questions: {0}", left)}</span>
        <button className="soft" onClick={close}>{t("Cancel")}</button>
        <button className="main" disabled={left > 0 || nothing} onClick={apply}>{t("Merge")}</button>
      </>
    }>
      {nothing && <p>{t("The project has everything of this version already.")}</p>}
      {!report.common && <p className="warn">{t("There is no version that both have, so the program cannot know what was deleted. Everything that is different is a question.")}</p>}
      {report.conflicts.length > 0 && (
        <>
          <div className="line tight">
            <h3 className="grow">{t("Changed on both sides")}</h3>
            <button className="soft" onClick={() => all("ours")}>{t("All mine")}</button><button className="soft" onClick={() => all("theirs")}>{t("All theirs")}</button>
          </div>
          {report.conflicts.map((c) => <Question key={c.key} c={c} choose={(side) => choose({ [c.key]: side })} />)}
        </>
      )}
      {report.theirs.length > 0 && <><h3>{t("Comes in without a question")}</h3><Changes list={report.theirs} /></>}
      {report.notices.length > 0 && (
        <><h3>{t("Look at these items")}</h3><ul className="small">{report.notices.map((n, i) => <li key={i}><b>{n.name || t(KIND[n.kind])}</b> {t(NOTICE[n.notice])}</li>)}</ul></>
      )}
    </Dialog>
  );
}

function Question({ c, choose }: { c: Conflict; choose: (side: Side) => void }) {
  const first = c.ours[0] ?? c.theirs[0];
  const side = (which: Side, name: string) => (
    <button role="radio" aria-checked={c.chosen === which} onClick={() => choose(which)}>
      <b>{name}</b>
      {c[which].map((x, i) => (
        <span key={i}>
          {c.reason === "circle" && <span>{x.name}: </span>}
          {x.what !== "changed" && <span>{t(WHAT[x.what])}</span>}
          {x.details.slice(0, 8).map((d, k) => <span key={k} className="one">{sentence(d)}</span>)}
        </span>
      ))}
      {!c[which].length && <span className="muted">{t("no change")}</span>}
    </button>
  );
  return (
    <div className="question" role="radiogroup" aria-label={first?.name}>
      <p>{c.reason === "circle" ? t("These changes make a circle together, so only one side can be used.") : <><b>{first?.name || t(KIND[first!.kind])}</b> <small className="muted">{t(KIND[first!.kind])}</small></>}</p>
      <div className="sides">{side("ours", t("Mine"))}{side("theirs", t("Theirs"))}</div>
    </div>
  );
}

/** Patterns, mirror, align and other ways to arrange the selection. The view shows the result before it is made. */
import { useEffect, useRef, useState } from "react";
import { call } from "./api";
import { ghosts } from "./ghosts";
import { error, number, t } from "./i18n";
import { Check, Icon, Num, Row } from "./parts";
import { bodyOf, change, instanceAt, mark, s, say, selection, set, useStore, viewport } from "./store";
import type { V3 } from "./types";

export type ArrangeTool = "linear" | "circular" | "mirror" | "align" | "distribute" | "between" | "center" | "turn";
export type Note = { text: string; values: (string | number)[] };
type Answer = { ghosts: { leaf: number; matrix: number[] }[]; notes: Note[]; facts: { gap?: number; hinge?: boolean; center?: V3 } | null };

export const TOOLS: [ArrangeTool, string, string][] = [
  ["linear", "linear_pattern", "Row of copies"], ["circular", "circular_pattern", "Circle of copies"], ["mirror", "mirror", "Mirror"], ["align", "align", "Align"],
  ["distribute", "distribute", "Equal distances"], ["between", "between", "Between two items"], ["center", "center", "To the middle of the robot"], ["turn", "rotate", "Turn by an angle"],
];
const HELP: Partial<Record<ArrangeTool, string>> = {
  align: "The first chosen item stays; the others go to it.", distribute: "The first and the last item stay.",
  between: "Choose the two outer items first, then the one that goes between them. Or measure two faces and choose the item in the tree.",
};
const NAMES = ["X", "Y", "Z"] as const;
const unit = (axis: number, sign = 1) => [0, 1, 2].map((i) => (i === axis ? sign : 0)) as V3;

export const notesOf = (notes: Note[] | undefined) => (notes ?? []).map((n) => t(n.text, ...n.values));

/** Does it without a panel, for commands that have no numbers */
export async function arrange(args: object) {
  const r = await change("arrange", { paths: selection(), values: s.values, ...args });
  if (r?.notes.length) say(notesOf(r.notes).join(". "));
  return r;
}

const Axes = ({ value, onChange, name }: { value: number; onChange: (v: 0 | 1 | 2) => void; name: string }) => (
  <Row name={name}><span className="choice">{NAMES.map((n, i) => <button key={n} type="button" aria-label={`${name} ${n}`} aria-pressed={value === i} onClick={() => onChange(i as 0 | 1 | 2)}>{n}</button>)}</span></Row>
);

/** The faces that the person measured, for “between” */
let measuredFaces: [[V3, V3], [V3, V3]] | null = null;
export const keepFaces = (faces: typeof measuredFaces) => (measuredFaces = faces);

export function ArrangePanel() {
  const tool = useStore((x) => x.arrange);
  return tool ? <Panel tool={tool} /> : null;
}

function Panel({ tool }: { tool: ArrangeTool }) {
  const selected = useStore((x) => x.selected);
  const also = useStore((x) => x.also);
  const revision = useStore((x) => x.state?.revision);
  const values = useStore((x) => x.values);
  const [axis, setAxis] = useState<0 | 1 | 2>(tool === "circular" || tool === "turn" ? 2 : tool === "linear" ? 0 : 1);
  const [count, setCount] = useState(2);
  const [gap, setGap] = useState<number | null>(null);
  const [angle, setAngle] = useState(360);
  const [turn, setTurn] = useState(45);
  const [center, setCenter] = useState<V3>([0, 0, 0]);
  const [at, setAt] = useState(0);
  const [side, setSide] = useState<"low" | "middle" | "high">("middle");
  const [answer, setAnswer] = useState<Answer | null>(null);
  const [wrong, setWrong] = useState<string | null>(null);
  const [faces, setFaces] = useState(!!measuredFaces);
  const turnOf = useRef(0);
  const args = {
    linear: { axis: unit(axis), count, gap }, circular: { axis: unit(axis), center, count, angle }, mirror: { normal: unit(axis), at }, align: { axis, side }, distribute: { axis },
    between: faces && measuredFaces ? { faces: measuredFaces } : {}, center: { axis }, turn: { axis: unit(axis), degrees: turn },
  }[tool];
  const key = JSON.stringify([tool, args, selected, also, revision]);
  useEffect(() => {
    setAxis(tool === "circular" || tool === "turn" ? 2 : tool === "linear" ? 0 : 1);
  }, [tool]);
  useEffect(() => {
    const mine = ++turnOf.current;
    if (!selected) return (setAnswer(null), setWrong(null), ghosts(viewport.view!, [], bodyOf));
    const wait = setTimeout(async () => {
      let [found, bad] = [null as Answer | null, null as string | null];
      try {
        found = await call<Answer>("arrange", { paths: selection(), values, tool, ...args, preview: true });
      } catch (e) {
        bad = error(String(e instanceof Error ? e.message : e));
      }
      if (mine !== turnOf.current) return;
      setAnswer(found);
      setWrong(bad);
      ghosts(viewport.view!, found?.ghosts ?? [], bodyOf);
    }, 60);
    return () => clearTimeout(wait);
  }, [key, values]);
  useEffect(() => () => {
    turnOf.current = -1;
    if (viewport.view) ghosts(viewport.view, [], bodyOf);
  }, []);
  const go = async () => {
    const r = await arrange({ tool, ...args });
    if (!r) return;
    measuredFaces = null;
    set({ arrange: null });
    if (r.paths?.length) (set({ selected: r.paths[0], also: r.paths.slice(1) }), mark());
  };
  const name = t(TOOLS.find(([id]) => id === tool)![2]);
  return (
    <form className="arrange" aria-label={t("Arrange")} onSubmit={(e) => (e.preventDefault(), void go())}>
      <div className="line"><span className="tools flat">{TOOLS.map(([id, icon, text]) => <button key={id} type="button" title={t(text)} aria-label={t(text)} aria-pressed={id === tool} onClick={() => set({ arrange: id })}><Icon name={icon} size={18} /></button>)}</span>
        <span className="grow" /><button type="button" className="icon" aria-label={t("Close")} onClick={() => set({ arrange: null })}><Icon name="x" /></button></div>
      <h3>{name}</h3>
      {HELP[tool] && <p className="small muted">{t(HELP[tool]!)}</p>}
      {tool !== "between" && <Axes value={axis} onChange={setAxis} name={tool === "mirror" ? t("Across") : tool === "circular" || tool === "turn" ? t("Axis") : t("Direction")} />}
      {(tool === "linear" || tool === "circular") && <Row name={t("Number, with this one")}><Num label={t("Number, with this one")} value={count} whole min={2} max={200} onChange={(v) => v && setCount(v)} /></Row>}
      {tool === "linear" && <Row name={t("Distance")}><Num label={t("Distance")} value={gap ?? answer?.facts?.gap ?? null} unit="mm" empty onChange={setGap} /></Row>}
      {tool === "circular" && <>
        <Row name={t("Angle")}><Num label={t("Angle")} value={angle} unit="°" min={-360} max={360} onChange={(v) => v && setAngle(v)} /></Row>
        {NAMES.map((n, i) => i !== axis && <Row key={n} name={t("Centre {0}", n)}><Num label={t("Centre {0}", n)} value={center[i]} unit="mm" onChange={(v) => setCenter(center.map((c, k) => (k === i ? (v ?? 0) : c)) as V3)} /></Row>)}
      </>}
      {tool === "mirror" && <Row name={t("Plane at")}><Num label={t("Plane at")} value={at} unit="mm" onChange={(v) => setAt(v ?? 0)} /></Row>}
      {tool === "align" && <Row name={t("Side")}><span className="choice">{([["low", "Low"], ["middle", "Middle"], ["high", "High"]] as const).map(([id, text]) => <button key={id} type="button" aria-pressed={side === id} onClick={() => setSide(id)}>{t(text)}</button>)}</span></Row>}
      {tool === "turn" && <>
        <Row name={t("Angle")}><Num label={t("Angle")} value={turn} unit="°" min={-360} max={360} onChange={(v) => setTurn(v ?? 0)} /></Row>
        <span className="choice">{[1, 5, 15, 30, 45, 90].map((v) => <button key={v} type="button" aria-pressed={turn === v} onClick={() => setTurn(v)}>{v}°</button>)}</span>
        {answer?.facts?.hinge && <p className="small muted">{t("It turns about its only screw.")}</p>}
      </>}
      {tool === "between" && measuredFaces && <Check value={faces} onChange={setFaces}>{t("Between the two measured faces")}</Check>}
      {tool === "distribute" && answer?.facts?.gap !== undefined && <p className="small muted">{t("{0} mm from middle to middle", number(Math.abs(answer.facts.gap), 2))}</p>}
      {!selected && <p className="hint">{t("Select items in the view or in the tree.")}</p>}
      {wrong && <p className="small warn">{wrong}</p>}
      {notesOf(answer?.notes).map((n) => <p key={n} className="small muted">{n}</p>)}
      <button className="main" disabled={!answer || !!wrong}>{t("Apply")}</button>
    </form>
  );
}

/** Exact place of more than one item: the middle of all of them */
export function Middle() {
  const key = useStore((x) => JSON.stringify([x.selected, x.also, x.state?.revision, x.values]));
  const [center, setCenter] = useState<V3 | null>(null);
  useEffect(() => {
    let live = true;
    call<Answer>("arrange", { paths: selection(), values: s.values, tool: "place", to: [null, null, null], preview: true }).then((r) => live && setCenter(r.facts?.center ?? null), () => live && setCenter(null));
    return () => void (live = false);
  }, [key]);
  return (
    <>
      <p className="small muted">{t("Middle of the selection")}</p>
      <div className="three">
        {NAMES.map((n, i) => <label key={n}><span>{n}</span><Num label={n} value={center?.[i]} unit="mm" onChange={(v) => v !== null && void arrange({ tool: "place", to: NAMES.map((_, k) => (k === i ? v : null)) })} /></label>)}
      </div>
    </>
  );
}

/** True if one of these items, or a group around it, is locked */
export const isLocked = (path: string[]) => path.some((_, i) => instanceAt(path.slice(0, i + 1))?.instance.locked);

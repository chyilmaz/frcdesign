/** Replaces the selection with another part or component, and a box that keeps a place free */
import { useMemo, useState } from "react";
import { type Note, notesOf } from "./Arrange";
import { BASE, newId } from "./features";
import { t } from "./i18n";
import { CATEGORIES } from "./Left";
import { Check, Dialog, Num, Row } from "./parts";
import { change, doc, instanceAt, run, s, select, selection, set, useStore } from "./store";
import type { Source } from "./types";

const close = () => set({ dialog: null });
const MOST = 80;

export function ReplaceDialog() {
  const library = useStore((x) => x.library);
  const d = useStore((x) => x.state!.document);
  const [paths] = useState(selection);
  const old = useState(() => instanceAt(paths[0] ?? [])?.instance)[0];
  const [text, setText] = useState("");
  const [all, setAll] = useState(false);
  const [chosen, setChosen] = useState<string | null>(null);
  const [result, setResult] = useState<{ notes: Note[]; holes: [number, number]; name: string; count: number } | null>(null);
  const same = JSON.stringify(old?.source);
  const uses = d.assemblies.flatMap((a) => a.instances).filter((i) => JSON.stringify(i.source) === same).length;
  const kind = old?.source.type === "component" ? library.get(old.source.key)?.category : undefined;
  const options = useMemo(() => {
    const words = text.toLocaleLowerCase().split(/\s+/).filter(Boolean);
    const list = [
      ...d.parts.map((p) => ({ id: `part ${p.id}`, name: p.name, more: t("Own part"), near: old?.source.type === "part", source: { type: "part", id: p.id } as Source })),
      ...[...library.values()].filter((c) => c.shape || c.envelopeMm).map((c) => {
        const cut = c.shape?.kind === "tube" || c.shape?.kind === "hex_shaft";
        const length = old?.source.type === "component" && old.source.length ? old.source.length : 300;
        return { id: `component ${c.id}`, name: c.name, more: [c.manufacturer, t(CATEGORIES[c.category] ?? c.category)].join(" · "), near: c.category === kind, source: { type: "component", key: c.id, ...(cut && { length }) } as Source };
      }),
    ];
    // Things of the same kind come first
    return list.filter((x) => JSON.stringify(x.source) !== same && words.every((w) => `${x.name} ${x.more}`.toLocaleLowerCase().includes(w))).sort((a, b) => +b.near - +a.near);
  }, [text, library, d]);
  const next = options.find((x) => x.id === chosen);
  const go = async () => {
    if (!next) return;
    const r = await change("replace", { paths, source: next.source, all });
    if (r) (select(paths[0]!), setResult({ notes: r.notes, holes: r.holes, name: next.name, count: r.replaced }));
  };
  if (!old) return null;
  if (result) return (
    <Dialog title={t("Replaced")} onClose={close} actions={<button className="main" autoFocus onClick={close}>{t("Close")}</button>}>
      <p>{result.count > 1 ? t("{0} items are now {1}.", result.count, result.name) : t("It is now {0}.", result.name)}</p>
      {result.holes[1] > 0 && <p>{t("{0} of {1} holes that hold something meet again.", ...result.holes)}</p>}
      {result.notes.length ? <><h4>{t("What could not stay")}</h4><ul className="notes">{notesOf(result.notes).map((n) => <li key={n}>{n}</li>)}</ul></> : <p className="muted">{t("Its place, joints, wires and screws stay.")}</p>}
      <p className="small muted">{t("“Undo” brings everything back.")}</p>
    </Dialog>
  );
  return (
    <Dialog title={t("Replace {0}", old.name)} onClose={close} actions={<button className="main" disabled={!next} onClick={go}>{t("Replace")}</button>}>
      <input autoFocus value={text} placeholder={t("Search")} aria-label={t("Search")} onChange={(e) => (setText(e.target.value), setChosen(null))} onKeyDown={(e) => e.key === "Enter" && void go()} />
      <div className="palette replace">
        {options.slice(0, MOST).map((x) => <button key={x.id} aria-current={x.id === chosen || undefined} onClick={() => setChosen(x.id)} onDoubleClick={() => void go()}><span className="grow cut">{x.name}</span><small className="muted">{x.more}</small></button>)}
        {options.length > MOST && <p className="small muted">{t("{0} more; write a part of the name.", options.length - MOST)}</p>}
        {!options.length && <p className="hint">{t("Nothing found.")}</p>}
      </div>
      {uses > paths.length && <Check value={all} onChange={setAll}>{t("All {0} items of this kind", uses)}</Check>}
    </Dialog>
  );
}

export function BoxDialog() {
  const [size, setSize] = useState<[number, number, number]>([100, 100, 100]);
  const [name, setName] = useState(t("Free space"));
  const [mass, setMass] = useState(0);
  const go = async () => {
    const feature = { id: newId(), name: "Box", type: "box", size, mode: "add", frame: BASE };
    const part = { name: name.trim() || t("Free space"), material: s.state!.document.parts[0]?.material ?? "aluminium_6061", color: "#8fa6bd", mass_kg: mass, features: [feature] };
    const r = await run({ do: "put_part", part, place: { assembly: doc().root } });
    if (r?.[1]) (select([r[1]]), close());
  };
  return (
    <Dialog title={t("Box that keeps a place free")} onClose={close} actions={<button className="main" onClick={go}>{t("Add to robot")}</button>}>
      <p className="muted">{t("For something that is not designed yet. Replace it later with the real part.")}</p>
      <Row name={t("Name")}><input value={name} onChange={(e) => setName(e.target.value)} /></Row>
      {(["Length X", "Width Y", "Height Z"] as const).map((n, i) => <Row key={n} name={t(n)}><Num label={t(n)} value={size[i]} unit="mm" min={0.1} onChange={(v) => v && setSize(size.map((x, k) => (k === i ? v : x)) as typeof size)} /></Row>)}
      <Row name={t("Weighed mass")}><Num label={t("Weighed mass")} value={mass} unit="kg" min={0} onChange={(v) => setMass(v ?? 0)} /></Row>
      {!mass && <p className="small muted">{t("It weighs nothing until you write its mass.")}</p>}
    </Dialog>
  );
}

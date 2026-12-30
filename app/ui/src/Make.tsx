/** Parts, templates and whole robots from a few numbers, and the calculators. The forms come from the core, see `make` there. */
import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { call, chooseFile } from "./api";
import { error, label, number, t } from "./i18n";
import { Check, Dialog, Icon, Num, Pick, Row, Text } from "./parts";
import { effective } from "./power";
import { attempt, change, s, say, select, set, shapes, useStore, viewport } from "./store";
import type { BomLine, Body, Made, SceneData } from "./types";
import { View } from "./view";

/** Fields whose choices are names of products */
const PRODUCTS = ["module", "motor", "drive", "other"];

type Value = number | string | boolean;
type Values = Record<string, Value>;
type Field = { key: string; name: string; help: string; when?: [string, Value[]] } & (
  | { kind: "number"; unit: string; low: number; high: number; start: number; whole: boolean }
  | { kind: "choice"; options: { key: string; name: string }[]; start: string }
  | { kind: "text"; start: string; longest: number }
  | { kind: "flag"; start: boolean });
type Def = { id: string; class: "part" | "template" | "robot" | "calc"; group: string; name: string; about: string; fields: Field[]; presets?: { name: string; about: string; values: Values }[] };
type Info = { name: string; value: number; unit: string };
type Preview = { scene?: SceneData; info: Info[]; notes: string[]; moves?: boolean };
type Facts = { mass_kg: number; unknown: number; failed: string[]; bom: BomLine[] };

const close = () => set({ dialog: null, making: null });
/** These stand around the robot and not beside it */
const AROUND = ["bumper"];
const RELIEF = "relief";

const used = (d: Def, v: Values, f: Field): boolean => {
  if (!f.when) return true;
  const [key, list] = f.when;
  const other = d.fields.find((o) => o.key === key);
  return !other || (list.includes(v[key] ?? other.start) && used(d, v, other));
};

/** The field that an error of the core names */
const blamed = (d: Def, text: string) => d.fields.filter((f) => text.startsWith(`${f.name}: `)).sort((a, b) => b.name.length - a.name.length)[0]?.key;

/** Runs the newest request and drops the ones before it */
function useNewest<T>(name: string | null, args: object, wait = 0): { data: T | null; bad: string | null; busy: boolean } {
  const [found, setFound] = useState<{ asked: string; data: T | null; bad: string | null }>({ asked: "", data: null, bad: null });
  const asked = JSON.stringify([name, args]);
  const newest = useRef(asked);
  const running = useRef(false);
  newest.current = asked;
  useEffect(() => {
    if (!name) return;
    const go = async () => {
      if (running.current) return;
      running.current = true;
      for (let mine = ""; mine !== newest.current; ) {
        mine = newest.current;
        const [what, with_] = JSON.parse(mine);
        if (!what) break;
        const r = await call<T>(what, with_).then((data) => ({ asked: mine, data, bad: null }), (e) => ({ asked: mine, data: null, bad: String(e?.message ?? e) }));
        if (mine === newest.current) setFound(r);
      }
      running.current = false;
    };
    const later = setTimeout(go, wait);
    return () => clearTimeout(later);
  }, [asked]);
  return { ...found, busy: !!name && found.asked !== asked };
}

/** A picture of the result that can be turned. It stays while the next one is on its way. */
function Picture({ scene, fresh, onBox }: { scene: SceneData; /** Another item, so the camera looks at all of it */ fresh: string; onBox: (low: number[], high: number[]) => void }) {
  const place = useRef<HTMLDivElement>(null);
  const view = useRef<View | null>(null);
  const known = useRef(new Map<string, Body>());
  const shown = useRef({ fresh: "", size: 0 });
  useEffect(() => {
    const v = (view.current = new View(place.current!));
    const x = s.settings && effective(s.settings);
    if (x) v.apply({ ...x.look, mode: "edges", flat: false }, true, x.turn_speed, x.zoom_to_pointer, x.mouse);
    Object.assign(window, { makeView: v });
    return () => (v.dispose(), void (view.current = null));
  }, []);
  useEffect(() => {
    let live = true;
    attempt(async () => {
      const bodies = await shapes(scene, known.current);
      if (!live || !view.current) return;
      known.current = bodies;
      view.current.load(scene, bodies);
      const box = view.current.bounds();
      if (box.isEmpty()) return;
      // A joint that opens needs more place
      const size = box.max.distanceTo(box.min);
      if (shown.current.fresh !== fresh || size > shown.current.size * 1.03) {
        view.current.fit(shown.current.fresh ? undefined : [-1, -1.3, 0.8]);
        shown.current = { fresh, size };
      }
      onBox(box.min.toArray(), box.max.toArray());
    });
    return () => void (live = false);
  }, [scene]);
  return <div className="picture" ref={place} />;
}

function Inputs({ d, fields, values, put, bad, brief }: { d: Def; fields: Field[]; values: Values; put: (v: Values) => void; bad: string | null; /** Help only where the pointer is */ brief?: boolean }) {
  const wrong = bad ? blamed(d, bad) : undefined;
  return (
    <>
      {fields.filter((f) => used(d, values, f)).map((f) => {
        const v = values[f.key] ?? f.start;
        const name = t(f.name);
        const set1 = (x: Value) => put({ ...values, [f.key]: x });
        const range = f.kind === "number" && Math.abs(f.low) < 1e6 ? ` ${t("{0} to {1}", number(f.low, 2), number(f.high, 2))}${f.unit ? ` ${f.unit}` : ""}.` : "";
        const help = !(brief && wrong !== f.key) && <p id={`help-${f.key}`} className={`help ${wrong === f.key ? "err" : "muted"}`}>{wrong === f.key ? error(bad!) : `${t(f.help)}${range}`}</p>;
        if (f.kind === "flag") return <div key={f.key} className="input"><Check value={v as boolean} onChange={set1}>{name}</Check>{help}</div>;
        return (
          <div key={f.key} className={`input${wrong === f.key ? " wrong" : ""}`} data-field={f.key} title={brief ? `${t(f.help)}${range}` : undefined}>
            <Row name={name}>
              {f.kind === "number" ? <Num label={name} value={v as number} unit={f.unit || undefined} onChange={(x) => x !== null && set1(x)} />
                : f.kind === "choice" ? <Pick label={name} value={v as string} onChange={set1} options={f.options.map((o) => [o.key, PRODUCTS.includes(f.key) ? o.name : label(o.name)] as const)} />
                  : <Text label={name} value={v as string} onChange={set1} />}
            </Row>
            {help}
          </div>
        );
      })}
    </>
  );
}

const Results = ({ info, notes, more }: { info: Info[]; notes: string[]; more?: ReactNode }) => (
  <>
    <dl className="results">
      {info.map((i, k) => <div key={k}><dt>{t(i.name)}</dt><dd>{number(i.value, Math.abs(i.value) < 10 ? 3 : 2)}{i.unit && ` ${label(i.unit)}`}</dd></div>)}
      {more}
    </dl>
    {notes.map((n) => <p key={n} className="small muted">{t(n)}</p>)}
  </>
);

const Bom = ({ bom }: { bom: BomLine[] }) => (
  <div className="parts-list">
    <table>
      <thead><tr><th>{t("Name")}</th><th>{t("Count")}</th><th>{t("Mass")}</th></tr></thead>
      <tbody>{bom.map((l, i) => <tr key={i}><td>{l.name}{l.part_number && <small className="muted"> {l.manufacturer} {l.part_number}</small>}</td><td className="num">{l.count}</td><td className="num">{l.mass_kg === null ? "?" : `${number(l.mass_kg * l.count, 2)} kg`}</td></tr>)}</tbody>
    </table>
  </div>
);

/** Questions of the wizard in their order: name, and the fields that it asks for. The last ones come from the list of the core. */
const STEPS: [string, string[]][] = [
  ["Size and drive base", ["length", "width", "base", "module", "wheel"]],
  ["Motors", ["drive", "motor"]],
  ["Electronics", ["control", "electronics"]],
  ["Bumpers", ["team", "color"]],
];

const TITLES = { part: "Make a part", template: "Add from a template", robot: "Robot wizard", calc: "Calculators" };

let makers: Def[] = [];
const loadMakers = async () => (makers = makers.length ? makers : await call<Def[]>("makers"));

export function MakeDialog({ kind }: { kind: Def["class"] }) {
  const making = useStore((x) => x.making);
  const [defs, setDefs] = useState<Def[]>(makers);
  const [foot, setFoot] = useState<HTMLElement | null>(null);
  const [id, setId] = useState(making?.id ?? "");
  const [all, setAll] = useState<Record<string, Values>>(making ? { [making.id]: making.values } : {});
  useEffect(() => void attempt(async () => {
    const found = await loadMakers();
    setDefs(found);
    if (!making) setId(found.find((d) => d.class === kind)!.id);
  }), []);
  const def = defs.find((d) => d.id === id);
  const title = making ? t("Change {0}", making.name) : t(TITLES[kind]);
  const list = !making && kind !== "robot" && <List defs={defs.filter((d) => d.class === kind)} id={id} onPick={setId} relief={kind === "part"} />;
  // The window stays the same for every choice, so nothing behind it comes and goes
  return (
    <Dialog title={title} onClose={close} wide="make" actions={<div className="feet" ref={setFoot} />}>
      {id === RELIEF ? <Relief list={list} foot={foot} />
        : def && <Form foot={foot} def={def} defs={defs} onDef={setId} list={list} old={making?.old} values={all[id] ?? {}} put={(v, of = id) => setAll({ ...all, [of]: v })} />}
    </Dialog>
  );
}

function List({ defs, id, onPick, relief }: { defs: Def[]; id: string; onPick: (id: string) => void; relief: boolean }) {
  const [text, setText] = useState("");
  const has = (x: string) => x.toLocaleLowerCase().includes(text.trim().toLocaleLowerCase());
  const all = [...defs.map((d) => ({ id: d.id, group: d.group, name: t(d.name), about: t(d.about) })), ...(relief ? [{ id: RELIEF, group: "Text and signs", name: t("Relief from a picture"), about: t("A picture becomes a mesh with heights, for a 3D print.") }] : [])];
  const found = all.filter((d) => has(d.name) || has(d.about) || has(t(d.group)));
  return (
    <nav className="kinds">
      <div className="search"><Icon name="search" /><input aria-label={t("Search")} value={text} placeholder={t("Search")} onChange={(e) => setText(e.target.value)} /></div>
      <div className="scroll">
        {[...new Set(all.map((d) => d.group))].map((g) => {
          const here = found.filter((d) => d.group === g);
          return here.length > 0 && <section key={g}><h4>{t(g)}</h4>{here.map((d) => <button key={d.id} title={d.about} aria-pressed={d.id === id} onClick={() => onPick(d.id)}>{d.name}</button>)}</section>;
        })}
        {!found.length && <p className="muted pad">{t("Nothing found.")}</p>}
      </div>
    </nav>
  );
}

function Form({ foot, def, defs, onDef, list, old, values, put }: {
  foot: HTMLElement | null; def: Def; defs: Def[]; onDef: (id: string) => void; list: ReactNode; old?: string; values: Values; put: (v: Values, of?: string) => void;
}) {
  const calc = def.class === "calc";
  const wizard = def.class === "robot";
  const [open, setOpen] = useState<number | null>(null);
  const [step, setStep] = useState(0);
  const [busy, setBusy] = useState(false);
  useEffect(() => setOpen(null), [def.id]);
  const box = useRef<[number[], number[]]>([[0, 0, 0], [0, 0, 0]]);
  // Values of fields that are not used can be of another choice, so they stay out
  const fields = useMemo(() => Object.fromEntries(def.fields.filter((f) => used(def, values, f) && values[f.key] !== undefined).map((f) => [f.key, values[f.key]])), [def, values]);
  const args = { id: def.id, fields };
  const now = useNewest<Preview>(calc ? "calculate" : "make_preview", calc ? args : { ...args, open });
  const facts = useNewest<Facts>(calc || now.bad ? null : "make_facts", args, 500);
  const last = useRef<Preview | null>(null);
  if (now.data) last.current = now.data;
  const { scene, info, notes, moves } = last.current ?? { info: [], notes: [], scene: undefined, moves: false };

  const add = async () => {
    setBusy(true);
    const beside = def.class === "part" && !old && !AROUND.includes(def.id) && s.analysis?.parts ? s.analysis.extent.low[1] - 60 - box.current[1][1]! : 0;
    const r = await change("make", { ...args, ...(old ? { old } : { at: { at: [0, beside, 0], rotation: [0, 0, 0, 1] } }) });
    setBusy(false);
    if (!r) return;
    close();
    if (old) return;
    const root = s.state!.document.assemblies.find((a) => a.id === s.state!.document.root)!;
    const placed = root.instances.filter((i) => r.touched.includes(i.id)).at(-1);
    if (placed) select([placed.id]);
    viewport.view?.fit();
  };

  const asked = STEPS.flatMap(([, keys]) => keys);
  const steps: [string, Field[]][] = wizard ? [
    ...(old ? [] : [["Example", []] as [string, Field[]]]),
    ...STEPS.slice(0, 1).map(([n, keys]) => [n, def.fields.filter((f) => keys.includes(f.key))] as [string, Field[]]),
    ["Mechanisms", def.fields.filter((f) => !asked.includes(f.key))],
    ...STEPS.slice(1).map(([n, keys]) => [n, def.fields.filter((f) => keys.includes(f.key))] as [string, Field[]]),
    ["Parts list", []],
  ].filter(([n, fields]) => fields!.length || n === "Example" || n === "Parts list") as [string, Field[]][] : [["", def.fields]];
  const at = Math.min(step, steps.length - 1);
  const [name, shown] = steps[at]!;
  const wrong = now.bad ? blamed(def, now.bad) : undefined;
  const elsewhere = now.bad && !shown.some((f) => f.key === wrong);

  const button = old ? t("Change") : wizard ? t("Build the robot") : t("Add to robot");
  return (
    <>
      {foot && !calc && createPortal(<>
        {!!Object.keys(values).length && <button className="soft" onClick={() => put({})}>{t("Default values")}</button>}
        <span className="grow" />
        {wizard && <button className="soft" disabled={!at} onClick={() => setStep(at - 1)}>{t("Previous")}</button>}
        {wizard && at < steps.length - 1 && <button className={old ? "soft" : "main"} onClick={() => setStep(at + 1)}>{t("Next")}</button>}
        {(!wizard || old || at === steps.length - 1) && <button className="main" disabled={!!now.bad || now.busy || busy} onClick={add}>{button}</button>}
      </>, foot)}
      <div className={`maker${calc ? " calc" : ""}`}>
        {wizard ? (
          <nav className="kinds"><ol className="scroll">{steps.map(([n], i) => <li key={n}><button aria-current={i === at ? "step" : undefined} onClick={() => setStep(i)}>{t(n)}</button></li>)}</ol></nav>
        ) : list}
        <div className="middle">
          {calc ? <Results info={info} notes={notes} /> : (
            <>
              <div className="stage" aria-busy={now.busy}>
                {scene && <Picture scene={scene} fresh={def.id} onBox={(low, high) => (box.current = [low, high])} />}
                {(now.busy || !scene) && !now.bad && <i className="busy" />}
              </div>
              {moves && <label className="open"><span>{t("Move the joints")}</span><input type="range" aria-label={t("Move the joints")} min={0} max={1} step={0.02} value={open ?? 0} onChange={(e) => setOpen(+e.target.value)} /></label>}
              <Results info={info} notes={notes} more={
                <div><dt>{t("Mass")}</dt><dd data-mass={facts.busy ? undefined : facts.data?.mass_kg}>{facts.data && !facts.busy ? `${number(facts.data.mass_kg, 3)} kg` : "…"}</dd></div>
              } />
              {!!facts.data?.unknown && !facts.busy && <p className="small muted">{t("{0} items have no known mass.", facts.data.unknown)}</p>}
              {!!facts.data?.failed.length && !facts.busy && <p className="small err">{t("These shapes cannot be made: {0}", facts.data.failed.join(", "))}</p>}
            </>
          )}
        </div>
        <div className="inputs scroll" key={`${def.id} ${at}`}>
          {elsewhere && <p className="err wrong" role="alert">{error(now.bad!)}</p>}
          {wizard ? <h3>{t(name)}</h3> : <><h3>{t(def.name)}</h3><p className="muted">{t(def.about)}</p></>}
          {name === "Example" && defs.filter((d) => d.class === "robot").map((d) => (
            <section key={d.id} className="examples">
              <h4>{t(d.name)}</h4>
              {d.presets!.map((p) => (
                <button key={p.name} aria-pressed={d.id === def.id && Object.entries(p.values).every(([k, v]) => (values[k] ?? d.fields.find((f) => f.key === k)?.start) === v)} onClick={() => (onDef(d.id), put(p.values, d.id))}><b>{t(p.name)}</b><span>{t(p.about)}</span></button>
              ))}
            </section>
          ))}
          <Inputs d={def} fields={shown} values={values} put={put} bad={now.bad} />
          {name === "Parts list" && (facts.data && !facts.busy ? <Bom bom={facts.data.bom} /> : !now.bad && <i className="busy" />)}
          {!calc && !wizard && facts.data && !facts.busy && facts.data.bom.length > 1 && <details><summary>{t("Parts list")}</summary><Bom bom={facts.data.bom} /></details>}
        </div>
      </div>
    </>
  );
}

/** The longest side of the picture in points. More is finer than a nozzle of 0.4 mm on a sign of 100 mm. */
const POINTS = 256;

function Relief({ list, foot }: { list: ReactNode; foot: HTMLElement | null }) {
  const [size, setSize] = useState({ width_mm: 80, base_mm: 1.2, height_mm: 2 });
  const [dark, setDark] = useState(true);
  const [picture, setPicture] = useState<{ columns: number; grey: number[]; name: string } | null>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const read = (file: File) => attempt(async () => {
    const image = await createImageBitmap(file).catch(() => { throw t("This picture cannot be read."); });
    const by = Math.min(1, POINTS / Math.max(image.width, image.height));
    const [w, h] = [image.width, image.height].map((v) => Math.max(2, Math.round(v * by))) as [number, number];
    const c = canvas.current!;
    [c.width, c.height] = [w, h];
    const g = c.getContext("2d", { willReadFrequently: true })!;
    // A clear background is white
    g.fillStyle = "#fff";
    g.fillRect(0, 0, w, h);
    g.drawImage(image, 0, 0, w, h);
    const data = g.getImageData(0, 0, w, h);
    const grey = Array.from({ length: w * h }, (_, i) => Math.round(0.2126 * data.data[4 * i]! + 0.7152 * data.data[4 * i + 1]! + 0.0722 * data.data[4 * i + 2]!));
    grey.forEach((v, i) => data.data.fill(v, 4 * i, 4 * i + 3));
    g.putImageData(data, 0, 0);
    setPicture({ columns: w, grey, name: file.name.replace(/\.\w+$/, "") });
  });
  const save = () => attempt(async () => {
    const path = await chooseFile("save", t("Relief from a picture"), [{ name: "STL", extensions: ["stl"] }], `${picture!.name}.stl`);
    if (!path) return;
    await call("relief", { path, picture: { columns: picture!.columns, grey: picture!.grey, dark_is_high: dark, ...size } });
    say(t("Written: {0}", path));
    close();
  });
  const row = (key: keyof typeof size, name: string, max: number) => <Row name={name}><Num label={name} value={size[key]} unit="mm" min={0.2} max={max} onChange={(v) => v && setSize({ ...size, [key]: v })} /></Row>;
  return (
    <>
      {foot && createPortal(<button className="main" disabled={!picture} onClick={save}>{t("Write an STL file")}</button>, foot)}
      <div className="maker">
        {list}
        <div className="middle"><div className="stage relief"><canvas ref={canvas} hidden={!picture} width={2} height={2} />{!picture && <p className="muted">{t("Choose a picture on the right side.")}</p>}</div></div>
        <div className="inputs scroll">
          <h3>{t("Relief from a picture")}</h3>
          <p className="muted">{t("A picture becomes a mesh with heights, for a 3D print.")}</p>
          <input type="file" accept="image/*" aria-label={t("Picture")} onChange={(e) => e.target.files?.[0] && read(e.target.files[0])} />
          {row("width_mm", t("Width"), 500)}{row("base_mm", t("Thickness of the plate"), 50)}{row("height_mm", t("Height of the relief"), 50)}
          <Check value={dark} onChange={setDark}>{t("Dark places are high")}</Check>
          <p className="small muted">{t("The result is an STL file and not a part of the robot, because a picture has no exact surfaces. The picture stays on this computer.")}</p>
        </div>
      </div>
    </>
  );
}

/** Opens the numbers from which something was made */
export const changeNumbers = (name: string, old: string, made: Made) => set({ dialog: "make", making: { id: made.id, values: made.values as Values, old, name } });

// ---- in the right column ----------------------------------------------------------------------------------------------

/** Plates of the maker, with only the values that everybody needs */
const PLATES: [string, string, string[]][] = [
  ["plate", "Plate", ["w", "d", "t", "pattern", "middle", "mw", "mh"]], ["gusset", "Gusset", []], ["hub_plate", "Round", []], ["gearbox_plate", "Gearbox plate", []],
];

export function PlatePanel() {
  const [defs, setDefs] = useState<Def[]>(makers);
  const [id, setId] = useState("plate");
  const [all, setAll] = useState<Record<string, Values>>({});
  const [busy, setBusy] = useState(false);
  useEffect(() => void attempt(async () => setDefs(await loadMakers())), []);
  const def = defs.find((d) => d.id === id);
  const values = all[id] ?? {};
  const fields = def ? Object.fromEntries(def.fields.filter((f) => used(def, values, f) && values[f.key] !== undefined).map((f) => [f.key, values[f.key]])) : {};
  const now = useNewest<Preview>(def ? "make_preview" : null, { id, fields, open: null }, 60);
  const facts = useNewest<Facts>(def && !now.bad ? "make_facts" : null, { id, fields }, 400);
  const last = useRef<Preview | null>(null);
  if (now.data) last.current = now.data;
  const low = useRef<number[][]>([[0, 0, 0], [0, 0, 0]]);
  if (!def) return null;
  const main = PLATES.find(([k]) => k === id)![2];
  const first = main.length ? def.fields.filter((f) => main.includes(f.key)) : def.fields.slice(0, 4);
  const more = def.fields.filter((f) => !first.includes(f));
  const put = (v: Values) => setAll({ ...all, [id]: v });
  const add = async () => {
    setBusy(true);
    const beside = s.analysis?.parts ? s.analysis.extent.low[1] - 60 - low.current[1]![1]! : 0;
    const r = await change("make", { id, fields, at: { at: [0, beside, 0], rotation: [0, 0, 0, 1] } });
    setBusy(false);
    const placed = r && s.state!.document.assemblies.find((a) => a.id === s.state!.document.root)!.instances.filter((i) => r.touched.includes(i.id)).at(-1);
    if (!placed) return;
    select([placed.id]);
    set({ side: null });
    viewport.view?.fit();
  };
  return (
    <section className="plates">
      <div className="segments">{PLATES.map(([k, name]) => <button key={k} aria-pressed={k === id} onClick={() => setId(k)}>{t(name)}</button>)}</div>
      <div className="stage">{last.current?.scene && <Picture scene={last.current.scene} fresh={id} onBox={(a, b) => (low.current = [a, b])} />}</div>
      <Inputs d={def} fields={first} values={values} put={put} bad={now.bad} brief />
      {more.length > 0 && <details className="inner"><summary>{t("Fine settings")}</summary><Inputs d={def} fields={more} values={values} put={put} bad={now.bad} brief /></details>}
      {now.bad && <p className="err small" role="alert">{error(now.bad)}</p>}
      <div className="result"><span className="muted">{t("Mass")}</span><b className="num">{facts.data && !facts.busy ? `${number(facts.data.mass_kg, 3)} kg` : "…"}</b></div>
      <div className="foot"><button className="main grow" disabled={!!now.bad || now.busy || busy} onClick={add}>{t("Add to robot")}</button></div>
    </section>
  );
}

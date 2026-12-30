/** Pockets that make a plate or a tube lighter. They can be changed later and made again after a change of the part. */
import { useEffect, useRef, useState } from "react";
import { call } from "./api";
import { number, t } from "./i18n";
import { Icon, Num, Row } from "./parts";
import { change, faceOf, instanceAt, leavesUnder, run, set, useStore } from "./store";
import type { Part, V3 } from "./types";

type Shape = "holes" | "even" | "honeycomb" | "round";
type Pattern = { ribs: Shape; side: number; rib: number; margin: number; pad?: number; radius: number };
type Made = { feature: string; pattern: Pattern; at: V3; normal: V3; old: boolean; saved: number | null };

const FIRST: Pattern = { ribs: "holes", side: 60, rib: 6, margin: 8, pad: 6, radius: 3.2 };
/** One value from strong to light. These are first values and not results of a calculation. */
const lightness = (p: Pattern) => Math.max(0, Math.min(1, (8 - p.rib) / 4));
const round = (v: number) => Math.round(v * 10) / 10;
const lighter = (k: number): Partial<Pattern> => ({ side: round(45 + 35 * k), rib: round(8 - 4 * k), pad: round(8 - 3 * k) });

const hex = (x: number, y: number, r: number) => `M${[0, 1, 2, 3, 4, 5].map((i) => `${(x + r * Math.sin((i * Math.PI) / 3)).toFixed(1)} ${(y - r * Math.cos((i * Math.PI) / 3)).toFixed(1)}`).join("L")}z`;
const CELLS = [[11, 11], [22, 11], [33, 11], [44, 11], [55, 11], [16.5, 21], [27.500, 21], [38.500, 21], [49.500, 21]] as const;
const DRAWN: Record<Shape, string> = {
  holes: "M5 10 21 5l-3 9-13 3zM5 22l12-2 8 9H8zM27 5h20l-8 8-14 2zM24 20l13-1-8 10zM44 16l14-9v15zM41 20l15 8H36z",
  even: "M6 28 14 13l8 15zM18 7h16l-8 15zM30 28l8-15 8 15zM42 7h16l-8 15z",
  honeycomb: CELLS.map(([x, y]) => hex(x, y, 5)).join(""),
  round: CELLS.map(([x, y]) => `M${x - 4} ${y}a4 4 0 108 0 4 4 0 10-8 0z`).join(""),
};
const NAMES: [Shape, string][] = [["holes", "Triangles between the holes"], ["even", "Even triangles"], ["honeycomb", "Honeycomb"], ["round", "Round holes"]];

const Drawing = ({ shape }: { shape: Shape }) => (
  <svg viewBox="0 0 64 34" aria-hidden="true">
    <rect x="1" y="1" width="62" height="32" rx="3" /><path d={DRAWN[shape]} />
    {shape === "holes" && <><circle cx="21" cy="17" r="2.5" /><circle cx="41" cy="16.5" r="2.5" /></>}
  </svg>
);

export function LightenPanel() {
  const selected = useStore((x) => x.selected);
  const d = useStore((x) => x.state!.document);
  const scene = useStore((x) => x.scene);
  const at = selected && instanceAt(selected, d);
  const source = at?.instance.source;
  const part = source?.type === "part" ? d.parts.find((p) => p.id === source.id) : undefined;
  if (!part) return <section><p className="empty"><Icon name="select" size={26} />{at ? t("This is not a part of your own. Click a plate or a tube.") : t("Click a plate or a tube in the picture.")}</p></section>;
  return <Lighten key={part.id} part={part} leaf={scene.leaves.length ? leavesUnder(selected!)[0] ?? -1 : -1} />;
}

function Lighten({ part, leaf }: { part: Part; leaf: number }) {
  const [list, setList] = useState<Made[]>([]);
  const [p, setP] = useState(FIRST);
  const [busy, setBusy] = useState(false);
  const wanted = useRef<Pattern | null>(null);
  const running = useRef(false);
  const picks = useStore((x) => x.picks);
  const mass = useStore((x) => x.analysis?.bom.find((l) => l.made && l.name === part.name)?.mass_kg);
  useEffect(() => {
    let live = true;
    if (part.pockets) call<Made[]>("pockets", { part: part.id }).then((r) => live && setList(r), () => {});
    else setList([]);
    return () => void (live = false);
  }, [part]);
  // The pockets in the clicked face; without a click the newest ones
  const pick = picks.find((x) => x.leaf === leaf);
  const face = pick && faceOf(pick);
  const flat = face?.surface === "plane" ? face : null;
  const same = (m: Made) => !flat || Math.abs(flat.normal[0] * m.normal[0] + flat.normal[1] * m.normal[1] + flat.normal[2] * m.normal[2]) > 0.999;
  const now = list.filter(same).at(-1);
  const shown = now?.pattern ?? p;

  const make = async (pattern: Pattern) => {
    setP(pattern);
    // While one calculation runs, only the newest values wait
    if (running.current) return void (wanted.current = pattern);
    running.current = true;
    setBusy(true);
    let feature = now?.feature;
    for (let next: Pattern | null = pattern; next; next = wanted.current) {
      wanted.current = null;
      const args: object = feature ? { feature, pattern: next } : { face: pick?.face ?? null, pattern: next, name: t("Pockets") };
      const r = await change("lighten", { part: part.id, ...args });
      if (r) feature = r.feature;
    }
    running.current = false;
    setBusy(false);
  };
  const put = (x: Partial<Pattern>) => void make({ ...shown, ...x });
  const row = (key: "side" | "rib" | "margin" | "pad" | "radius", name: string) => <Row name={name}><Num label={name} value={shown[key] ?? shown.margin} unit="mm" min={0.1} onChange={(v) => v && put({ [key]: v })} /></Row>;
  const remove = async () => {
    set({ feature: null });
    await run({ do: "delete_feature", part: part.id, feature: now!.feature });
  };
  const kg = (v: number) => (v < 1 ? `${number(v * 1000, 0)} g` : `${number(v, 2)} kg`);
  const saved = now?.saved ?? 0;
  return (
    <section className="lighten">
      <p className="muted">{part.name}</p>
      <div className="cards two">
        {NAMES.map(([id, name]) => <button key={id} aria-pressed={shown.ribs === id} onClick={() => put({ ribs: id })}><Drawing shape={id} /><small>{t(name)}</small></button>)}
      </div>
      <Slider name={t("Lightness")} low={t("strong")} high={t("light")} value={lightness(shown)} min={0} max={1} step={0.05} onChange={(k) => (now ? put(lighter(k)) : setP({ ...p, ...lighter(k) }))} />
      <Slider name={t("Border")} text={`${number(shown.margin, 1)} mm`} value={shown.margin} min={3} max={25} step={0.5} onChange={(margin) => (now ? put({ margin }) : setP({ ...p, margin }))} />
      <div className={`result${busy ? " wait" : ""}`} aria-live="polite">
        {now ? (
          <><span>{mass && saved < 1 ? <>{kg(mass / (1 - saved))} → <b>{kg(mass)}</b></> : t("Pockets are cut")}</span><b className="ok num saved">−{number(saved * 100, 0)} %</b></>
        ) : <span className="muted">{mass ? kg(mass) : t("Choose a picture")}</span>}
        {busy && <i className="busy" />}
      </div>
      {now?.old && <p className="note small">{t("The part changed after the pockets were made.")} <button className="link" onClick={() => make(shown)}>{t("Make them again")}</button></p>}
      <details className="inner">
        <summary>{t("Fine settings")}</summary>
        {row("side", t("Pockets"))}{row("rib", t("Rib"))}{shown.ribs === "holes" && row("pad", t("Around holes"))}{row("radius", t("Corner radius"))}
        <p className="small muted">{t("Through the part, on the chosen face or the largest one. A lighter part is weaker, and the numbers are first values and not a calculation.")}</p>
      </details>
      <div className="foot">
        {now ? <><button className="soft danger" disabled={busy} onClick={remove}><Icon name="trash" size={14} />{t("Remove pockets")}</button><button className="main grow" disabled={busy} onClick={() => set({ side: null })}>{t("Done")}</button></>
          : <button className="main grow" disabled={busy} onClick={() => make(p)}>{t("Cut pockets")}</button>}
      </div>
    </section>
  );
}

/** A slider that acts when it is released */
export function Slider({ name, low, high, text, value, min, max, step, onChange }: { name: string; low?: string; high?: string; text?: string; value: number; min: number; max: number; step: number; onChange: (v: number) => void }) {
  const [now, setNow] = useState(value);
  useEffect(() => setNow(value), [value]);
  const done = () => Math.abs(now - value) > 1e-6 && onChange(now);
  return (
    <label className="slider">
      <span><b>{name}</b>{text && <i className="num">{text}</i>}</span>
      <input type="range" aria-label={name} {...{ min, max, step }} value={now} onChange={(e) => setNow(+e.target.value)} onPointerUp={done} onKeyUp={done} onBlur={done} />
      {low && <span className="small muted">{low}<i>{high}</i></span>}
    </label>
  );
}

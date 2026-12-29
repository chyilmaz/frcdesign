/** Pockets that make a plate or a tube lighter. They can be changed later and made again after a change of the part. */
import { useEffect, useRef, useState } from "react";
import { call } from "./api";
import { number, t } from "./i18n";
import { Icon, Num, Row } from "./parts";
import { change, faceOf, run, say, set, useStore } from "./store";
import type { Part, V3 } from "./types";

type Pattern = { ribs: "even" | "holes"; side: number; rib: number; margin: number; pad?: number; radius: number };
type Made = { feature: string; pattern: Pattern; at: V3; normal: V3; old: boolean; saved: number | null };

/** First values and not results of a calculation */
const SETS: [string, string, Partial<Pattern>][] = [
  ["Strong", "Wide ribs and small pockets", { side: 45, rib: 8, margin: 10, pad: 8 }],
  ["Balanced", "A good start for most plates", { side: 60, rib: 6, margin: 8, pad: 6 }],
  ["Lightest", "Thin ribs, for a plate that carries nothing heavy", { side: 80, rib: 4, margin: 6, pad: 5 }],
];
const FIRST: Pattern = { ribs: "holes", side: 60, rib: 6, margin: 8, pad: 6, radius: 3.2 };

const Drawing = ({ ribs }: { ribs: Pattern["ribs"] }) => (
  <svg viewBox="0 0 64 34" aria-hidden="true">
    <rect x="1" y="1" width="62" height="32" rx="3" />
    {ribs === "even"
      ? <path d="M6 28 14 13l8 15zM18 7h16l-8 15zM30 28l8-15 8 15zM42 7h16l-8 15z" />
      : <><path d="M5 10 21 5l-3 9-13 3zM5 22l12-2 8 9H8zM27 5h20l-8 8-14 2zM24 20l13-1-8 10zM44 16l14-9v15zM41 20l15 8H36z" /><circle cx="21" cy="17" r="2.5" /><circle cx="41" cy="16.5" r="2.5" /></>}
  </svg>
);

export function Lighten({ part, leaf }: { part: Part; leaf: number }) {
  const [list, setList] = useState<Made[]>([]);
  const [p, setP] = useState(FIRST);
  const [busy, setBusy] = useState(false);
  const wanted = useRef<Pattern | null>(null);
  const picks = useStore((x) => x.picks);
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
    if (busy) return void (wanted.current = pattern);
    setBusy(true);
    let feature = now?.feature;
    for (let next: Pattern | null = pattern; next; next = wanted.current) {
      wanted.current = null;
      const args: object = feature ? { feature, pattern: next } : { face: pick?.face ?? null, pattern: next, name: t("Pockets") };
      const r = await change("lighten", { part: part.id, ...args });
      if (r) (feature = r.feature, say(t("{0} pockets, {1} % lighter", r.count, number((1 - r.volume[1] / r.volume[0]) * 100, 0))));
    }
    setBusy(false);
  };
  // Existing pockets follow each value at once
  const put = (x: Partial<Pattern>) => (now ? void make({ ...shown, ...x }) : setP({ ...p, ...x }));
  const row = (key: "side" | "rib" | "margin" | "pad" | "radius", name: string) => <Row name={name}><Num label={name} value={shown[key] ?? shown.margin} unit="mm" min={0.1} onChange={(v) => v && put({ [key]: v })} /></Row>;
  const remove = async () => {
    set({ feature: null });
    await run({ do: "delete_feature", part: part.id, feature: now!.feature });
  };
  return (
    <details className="lighten">
      <summary>{t("Make lighter")}{now?.saved ? <b className="ok num"> −{number(now.saved * 100, 0)} %</b> : null}</summary>
      <div className="cards two">
        {([["holes", t("Ribs between holes")], ["even", t("Even triangles")]] as const).map(([id, name]) => <button key={id} aria-pressed={shown.ribs === id} onClick={() => put({ ribs: id })}><Drawing ribs={id} /><small>{name}</small></button>)}
      </div>
      <div className="segments">
        {SETS.map(([name, about, values]) => <button key={name} title={t(about)} aria-pressed={Object.entries(values).every(([k, v]) => shown[k as "rib"] === v)} onClick={() => put(values)}>{t(name)}</button>)}
      </div>
      <details className="inner">
        <summary>{t("Sizes")}</summary>
        {row("side", t("Pockets"))}{row("rib", t("Rib"))}{row("margin", t("Border"))}{shown.ribs === "holes" && row("pad", t("Around holes"))}{row("radius", t("Corner radius"))}
      </details>
      {now?.old && <p className="note small">{t("The part changed after the pockets were made.")} <button className="link" onClick={() => make(shown)}>{t("Make them again")}</button></p>}
      <div className="line">
        {now ? <button className="soft danger" disabled={busy} onClick={remove}><Icon name="trash" size={14} /> {t("Remove pockets")}</button> : <button className="main" disabled={busy} onClick={() => make(p)}>{t("Cut pockets")}</button>}
        {busy && <i className="busy" />}
      </div>
      <p className="small muted">{t("Through the part, on the chosen face or the largest one. A lighter part is weaker, and the numbers are first values and not a calculation.")}</p>
    </details>
  );
}

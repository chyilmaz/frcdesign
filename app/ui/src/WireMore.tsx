/** More about the chosen wire, and the holes for cables */
import { useState } from "react";
import { call } from "./api";
import { number, t } from "./i18n";
import { Dialog, Icon, Num, Pick } from "./parts";
import { attempt, run, select, pathOf, useStore } from "./store";
import type { CableHoles, Doc, LostWire, Wire } from "./types";

/** Percent that the program adds to a way, `SLACK` in `wires.rs` */
const SLACK = 5;

const items = (d: Doc) => new Map(d.assemblies.flatMap((a) => a.instances).map((i) => [i.id, i.name]));

/** Why a wire has no way, `Why` in `routes.rs` */
function reason(why: LostWire, d: Doc) {
  if (why === "no_way") return t("No free space leads from one end to the other.");
  if ("closed" in why) return t("Other parts close the terminal of {0}.", items(d).get(why.closed) ?? "?");
  return t("It would go over the joint {0}, which turns without an end and would wind it up. Put both ends on one side, or use a slip ring.", d.assemblies.flatMap((a) => a.joints).find((j) => j.id === why.endless)?.name ?? "?");
}

export function WireMore({ w, d, put }: { w: Wire; d: Doc; put: (w: Partial<Wire>) => void }) {
  const why = useStore((x) => x.lost[w.id]);
  const names = items(d);
  const via = w.via ?? [];
  const ends = [w.from.instance, w.to.instance, ...via.map((v) => v.instance)];
  const options = [["", t("Add a part")] as const, ...[...names].filter(([id]) => !ends.includes(id)).sort((a, b) => a[1].localeCompare(b[1]))];
  const without = (i: number) => via.filter((_, n) => n !== i);
  return (
    <>
      {why && <p className="warn small">{reason(why, d)}</p>}
      <div className="line small">
        <span>{t("Goes along")}</span>
        {via.map((v, i) => (
          <span key={i} className="line via">
            <button className="link" onClick={() => select(pathOf(v.instance))}>{names.get(v.instance) ?? "?"}</button>
            <button className="icon" aria-label={t("Do not go along {0}", names.get(v.instance) ?? "?")} onClick={() => put({ via: without(i) })}><Icon name="x" size={12} /></button>
          </span>
        ))}
        <span><Pick label={t("Add a part")} value="" options={options} onChange={(id) => id && put({ via: [...via, { instance: id, port: "" }] })} /></span>
        <span>{t("Slack")}</span>
        <span className="narrow"><Num label={t("Slack")} value={w.slack_percent ?? SLACK} unit="%" min={0} max={200} onChange={(v) => put({ slack_percent: v })} /></span>
      </div>
    </>
  );
}

/** Finds plates where a hole makes the wires shorter, and cuts all the holes as one step */
export function HolesDialog({ onClose }: { onClose: () => void }) {
  const d = useStore((x) => x.state!.document);
  const [wall, setWall] = useState(1.5);
  const [answer, setAnswer] = useState<CableHoles | null>(null);
  const find = () => attempt(async () => setAnswer(await call<CableHoles>("wire_holes", { wall })));
  const cut = async () => (onClose(), void (await run(answer!.command!)));
  const holes = answer?.found.holes ?? [];
  const part = (id: string) => d.parts.find((p) => p.id === id)?.name ?? "?";
  return (
    <Dialog title={t("Holes for cables")} onClose={onClose} actions={
      answer?.command ? <button className="main" onClick={cut}>{holes.length > 1 ? t("Cut {0} holes", holes.length) : t("Cut the hole")}</button> : <button className="main" onClick={find}>{t("Find places")}</button>
    }>
      <p>{t("The program looks for plates of your own where a hole makes the wires shorter.")}</p>
      <div className="line"><span>{t("Wall of the grommet")}</span><span className="narrow"><Num label={t("Wall of the grommet")} value={wall} unit="mm" min={0} max={10} onChange={(v) => (setWall(v ?? 0), setAnswer(null))} /></span></div>
      {answer && !holes.length && <p>{t("No hole would help. The wires have short ways already, or there is no free place in a plate.")}</p>}
      {holes.length > 0 && (
        <table className="small">
          <thead><tr><th>{t("Part")}</th><th className="num">{t("Hole")}</th><th className="num">{t("Inside the grommet")}</th><th className="num">{t("Wires")}</th></tr></thead>
          <tbody>{holes.map((h, i) => (
            <tr key={i}><td>{part(h.part)}{h.uses > 1 && <span className="muted"> × {h.uses}</span>}</td><td className="num">Ø {number(h.diameter, 1)} mm</td><td className="num">Ø {number(h.inner, 1)} mm</td><td className="num">{h.wires.length}</td></tr>
          ))}</tbody>
        </table>
      )}
      {holes.length > 0 && <p className="small muted">{t("All wires together get about {0} m shorter. Check the strength of a part that carries much load.", number(answer!.found.saved_mm / 1000, 1))}</p>}
      {!!answer?.found.skipped && <p className="small muted">{t("{0} bundles are too thick for the free place in the plate.", answer.found.skipped)}</p>}
    </Dialog>
  );
}

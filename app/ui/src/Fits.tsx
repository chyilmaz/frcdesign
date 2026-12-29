/** What fits on the selected part: the list, the picture at its place, and one click to put it there */
import { useEffect, useState } from "react";
import { Matrix4 } from "three";
import { call, raw } from "./api";
import { number, t } from "./i18n";
import { attempt, change, faceOf, s, say, select, set, unpack, useStore, viewport } from "./store";
import { ghost } from "./snapping";
import type { Transform } from "./types";

type Fit = {
  source: object; name: string; maker: string; category: string; to_path: string[]; to_name: string; place: Transform; matrix: number[]; key: string; how: "holes" | "on_shaft" | "in_bore";
  holes: [number, number]; size: number; clearance: number; length: number | null; joint: { kind: "fixed" | "revolute" }; hits: string[];
};
type Answer = { fits: Fit[]; picked: { kind: "hole" | "shaft"; hex: boolean; size: number } | null; items: number; ms: number };

/** Names of the library categories in the singular */
const KINDS: Record<string, string> = {
  part: "Own part", motor: "Motor", bearing: "Bearing", shaft: "Shaft", wheel: "Wheel", gearbox: "Gearbox", power_transmission: "Power transmission", swerve_module: "Swerve module",
  structure: "Structure", sensor: "Sensor", motor_controller: "Motor controller", electronics: "Electronics", power: "Power", pneumatics: "Pneumatics",
};

const how = (f: Fit) =>
  f.how === "holes" ? t("{0} of {1} holes meet", f.holes[0], f.holes[1])
    : f.how === "on_shaft" ? t("on the shaft of {0} mm", number(f.size, 3)) : t("in the hole of {0} mm", number(f.size, 3));

async function show(f: Fit | null) {
  const view = viewport.view!;
  if (!f) return ghost(view, null);
  const body = unpack(await raw("body", { key: f.key }));
  if (body.solid) ghost(view, body, new Matrix4().fromArray(f.matrix), f.name, f.hits.length > 0);
}

export function Fits() {
  const selected = useStore((x) => x.selected);
  const picks = useStore((x) => x.picks);
  const revision = useStore((x) => x.state?.revision);
  const [answer, setAnswer] = useState<Answer | null>(null);
  const [open, setOpen] = useState<Fit | null>(null);
  const [busy, setBusy] = useState(false);
  const pick = picks[0];
  const round = pick && faceOf(pick)?.surface === "cylinder" ? pick : undefined;
  const look = (f: Fit | null) => (setOpen(f), void attempt(() => show(f)));
  const search = async () => {
    setBusy(true);
    const found = await attempt(() => call<Answer>("fits", { path: selected, values: s.values, ...(round && { point: round.point, eye: round.eye }) }));
    setBusy(false);
    setAnswer(found ?? null);
    look(found?.fits[0] ?? null);
  };
  const point = round?.point.join();
  useEffect(() => {
    setAnswer(null);
    look(null);
    if (selected && s.settings) void search();
  }, [selected?.join(), point, revision]);
  useEffect(() => () => ghost(viewport.view!, null), []);
  const add = async (f: Fit) => {
    ghost(viewport.view!, null);
    const r = await change("place_fit", { source: f.source, length: f.length, to_path: f.to_path, place: f.place, joint: f.joint, values: s.values });
    if (!r) return;
    say(t(f.joint.kind === "revolute" ? "{0} added; it turns in its bearing." : "{0} added and joined.", f.name));
    select(r.path);
  };
  if (!selected) return <p className="hint">{t("Select a part, or click a hole or a shaft of it. The list shows what fits there.")}</p>;
  return (
    <>
      <div className="actions">
        {busy && <span className="busy" />}
        <span>{round ? t("Only the chosen hole or shaft") : t("All holes and shafts of the selection")}</span>
        {answer && <span className="muted">{answer.fits.length ? t("{0} items fit", answer.fits.length) : t("Nothing of the library or the project fits.")}</span>}
        {round && <button className="link" onClick={() => set({ picks: [] })}>{t("Search the whole part")}</button>}
      </div>
      {!!answer?.fits.length && (
        <table className="fits">
          <tbody>
            {answer.fits.map((f, i) => (
              <tr key={i} className="link" aria-current={open === f || undefined} onClick={() => look(f)}>
                <td><b>{f.name}</b> <span className="muted">{f.maker}</span></td><td className="muted">{t(KINDS[f.category] ?? f.category)}</td>
                <td>{how(f)}{f.length !== null && `, ${t("length {0} mm", number(f.length, 0))}`}</td>
                <td className="muted">{f.to_name}</td>
                <td>{f.hits.length ? <span className="warn">{t("in the way: {0}", f.hits.slice(0, 3).join(", "))}</span> : f.how !== "holes" && <span className="muted">{t("{0} mm room", number(f.clearance, 3))}</span>}</td>
                <td><button className="soft" onClick={(e) => (e.stopPropagation(), void add(f))}>{t("Put it there")}</button></td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </>
  );
}

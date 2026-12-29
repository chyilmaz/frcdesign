/** Strength of the frame: tubes and shafts as beams with held parts and forces, the screws, and one shaft with its gears */
import { useEffect, useRef, useState } from "react";
import { call } from "./api";
import { error, number, t } from "./i18n";
import { Icon, Num, Pick } from "./parts";
import { grade } from "./PlateStrength";
import { instanceAt, leavesUnder, run, s, select, useStore, viewport } from "./store";

type Force = { path: string[]; force: [number, number, number] };
type Loads = { held: string[][]; forces: Force[] };
type Member = { path: string[]; name: string; stress_mpa: number; safety: number; bending_nm: number; torque_nm: number; along_n: number; moved_mm: number };
type Screw = { path: string[]; name: string; between: [string, string]; shear_n: number; tension_n: number; stress_mpa: number; bearing_mpa: number; safety: number | null };
type Report = { members: Member[]; screws: Screw[]; deflection_mm: number; lowest_safety: number | null; stiff: number; unknown: string[]; ms: number };
type Shaft = { stress_mpa: number; safety: number; deflection_mm: number; twist_deg: number; bearings: number[]; wheels: { name: string; at: number; radius: number; force_n: [number, number] }[]; material: string };

const METALS: [string, string][] = [["aluminium_7075", "7075"], ["aluminium_6061", "6061"], ["steel", "Steel"], ["titanium", "Titanium"]];
const PAINT = { err: "#d92b2b", warn: "#ee8f2e", ok: "#4cb86a" };
const same = (a: string[], b: string[]) => a.join() === b.join();
const nameOf = (path: string[]) => instanceAt(path)?.instance.name ?? "?";
const times = (v: number) => (v > 99 ? "> 99×" : `${number(v)}×`);

export function FrameStrength() {
  const revision = useStore((x) => x.state?.revision);
  const loads = (useStore((x) => x.state?.document.extra.loads) ?? { held: [], forces: [] }) as Loads;
  const selected = useStore((x) => x.selected);
  const scene = useStore((x) => x.scene);
  const [report, setReport] = useState<Report | null>(null);
  const [fault, setFault] = useState("");
  const mine = useRef(false);
  const ready = loads.held.length > 0 && loads.forces.length > 0;
  useEffect(() => {
    let live = true;
    setReport(null);
    if (ready) call<Report>("frame_strength").then((r) => live && (setReport(r), setFault("")), (e) => live && setFault(error(String(e.message ?? e))));
    else setFault("");
    return () => void (live = false);
  }, [revision]);
  useEffect(() => {
    if (!report) return;
    mine.current = true;
    viewport.view?.colour(new Map(report.members.flatMap((m) => leavesUnder(m.path).map((l) => [l, PAINT[grade(m.safety)]] as const))));
  }, [report, scene]);
  useEffect(() => () => void (mine.current && viewport.view?.untint()), []);
  const save = (by: Partial<Loads>) => {
    const next = { ...loads, ...by };
    return run({ do: "set_data", key: "loads", value: next.held.length || next.forces.length ? next : null });
  };
  const hold = async () => (await save({ held: [...loads.held, s.selected!] }), select(null));
  const push = async () => (await save({ forces: [...loads.forces, { path: s.selected!, force: [0, 0, -200] }] }), select(null));
  const free = selected && instanceAt(selected) && !loads.held.some((p) => same(p, selected)) && !loads.forces.some((f) => same(f.path, selected));
  const hint = selected ? "" : t("Select a part first");
  const axis = (f: Force, i: number, v: number | null) => save({ forces: loads.forces.map((o) => (o === f ? { ...f, force: f.force.map((x, k) => (k === i ? (v ?? 0) : x)) as Force["force"] } : o)) });
  return (
    <div className="frames">
      <div className="actions">
        <button className="soft" disabled={!free} title={hint} onClick={() => void hold()}>{t("Hold the selected part")}</button>
        <button className="soft" disabled={!free} title={hint} onClick={() => void push()}>{t("Force on the selected part")}</button>
        {!ready && <span className="muted">{t("Choose what is held, for example the frame, and what gets a force.")}</span>}
        {report && report.lowest_safety !== null && <b className={grade(report.lowest_safety)}>{t("Lowest safety {0}×", number(Math.min(report.lowest_safety, 99)))}</b>}
        {report && <span className="muted">{t("moves {0} mm", number(report.deflection_mm, 2))}</span>}
      </div>
      <ul className="loads">
        {loads.held.map((p) => <li key={p.join()}><button className="link" onClick={() => select(p)}>{nameOf(p)}</button><span className="muted">{t("held")}</span><button className="icon" aria-label={t("Delete")} title={t("Delete")} onClick={() => void save({ held: loads.held.filter((o) => o !== p) })}><Icon name="trash" /></button></li>)}
        {loads.forces.map((f) => (
          <li key={f.path.join()}><button className="link" onClick={() => select(f.path)}>{nameOf(f.path)}</button>
            {["X", "Y", "Z"].map((a, i) => <label key={a}>{a} <Num value={f.force[i]} unit="N" label={t("Force along {0}", a)} onChange={(v) => void axis(f, i, v)} /></label>)}
            <button className="icon" aria-label={t("Delete")} title={t("Delete")} onClick={() => void save({ forces: loads.forces.filter((o) => o !== f) })}><Icon name="trash" /></button></li>
        ))}
      </ul>
      {fault && <p className="warn pad">{fault}</p>}
      {report && (
        <table>
          <thead><tr><th>{t("Tube, bar or shaft")}</th><th>{t("Safety")}</th><th>{t("Stress")}</th><th>{t("Bending")}</th><th>{t("Torque")}</th><th>{t("Force along it")}</th><th>{t("Moves")}</th></tr></thead>
          <tbody>
            {report.members.map((m) => (
              <tr key={m.path.join()} className="link" onClick={() => select(m.path)}>
                <td>{m.name}</td><td className={`num ${grade(m.safety)}`}>{times(m.safety)}</td><td className="num">{number(m.stress_mpa)} MPa</td><td className="num">{number(m.bending_nm)} Nm</td><td className="num">{number(m.torque_nm)} Nm</td>
                <td className="num">{number(m.along_n, 0)} N</td><td className="num">{number(m.moved_mm, 2)} mm</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {!!report?.screws.length && (
        <table>
          <thead><tr><th>{t("Screw")}</th><th>{t("Between")}</th><th>{t("Shear")}</th><th>{t("Pull")}</th><th>{t("Stress in the thread")}</th><th>{t("Pressure on the hole")}</th><th>{t("Safety of the hole")}</th></tr></thead>
          <tbody>
            {report.screws.map((x, i) => (
              <tr key={i} className="link" onClick={() => select(x.path)}>
                <td>{x.name}</td><td>{x.between.join(" + ")}</td><td className="num">{number(x.shear_n, 0)} N</td><td className="num">{number(x.tension_n, 0)} N</td><td className="num">{number(x.stress_mpa, 0)} MPa</td><td className="num">{number(x.bearing_mpa, 0)} MPa</td>
                <td className={`num ${x.safety === null ? "" : grade(x.safety)}`}>{x.safety === null ? t("unknown") : times(x.safety)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {!!report?.screws.length && <p className="small muted pad">{t("The library does not know how strong a screw is. Compare the stress in the thread with the data of its maker.")}</p>}
      {!!report?.unknown.length && <p className="warn small pad">{t("Counted as stiff, because their material has no known strength: {0}", report.unknown.join(", "))}</p>}
      {report && <p className="small muted pad">{t("This is an estimate. Parts that touch or have a joint count as one, plates and gearboxes as stiff ({0} parts), and holes, impacts and buckling are not in it.", report.stiff)}</p>}
      <ShaftStrength path={selected} revision={revision} />
    </div>
  );
}

function ShaftStrength({ path, revision }: { path: string[] | null; revision?: number }) {
  const [torque, setTorque] = useState(10);
  const [material, setMaterial] = useState(METALS[0]![0]);
  const [found, setFound] = useState<Shaft | string>("");
  useEffect(() => setFound(""), [path, revision, torque, material]);
  const look = () => call<Shaft>("shaft_strength", { path, torque_nm: torque, material }).then(setFound, (e) => setFound(error(String(e.message ?? e))));
  return (
    <div className="shaft">
      <div className="actions">
        <b>{t("One shaft")}</b>
        <Num value={torque} unit="Nm" min={0.01} label={t("Torque")} onChange={(v) => v && setTorque(v)} />
        <Pick value={material} label={t("Material")} options={METALS.map(([k, n]) => [k, t(n)] as const)} onChange={setMaterial} />
        <button className="soft" disabled={!path} title={path ? "" : t("Select a part first")} onClick={() => void look()}>{t("Is the selected shaft strong enough?")}</button>
      </div>
      {typeof found === "string" ? found && <p className="warn pad">{found}</p> : (
        <div className="pad">
          <p><b className={grade(found.safety)}>{t("Safety {0}×", number(found.safety))}</b> · {t("{0} MPa from bending and torsion", number(found.stress_mpa))} · {t("bends {0} mm", number(found.deflection_mm, 3))} · {t("twists {0}°", number(found.twist_deg, 2))}</p>
          <p className="small muted">{found.wheels.map((w) => `${w.name}: ${number(Math.hypot(...w.force_n), 0)} N`).join(" · ")}. {t("The smallest wheel drives and the others share the torque. All forces point in the worst direction, and slots and grooves are not in it.")}</p>
        </div>
      )}
    </div>
  );
}

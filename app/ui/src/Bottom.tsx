/** Lower side: checks, list of parts, simulation, wiring, history and log */
import { useEffect, useState } from "react";
import { call, raw } from "./api";
import { Chart } from "./Chart";
import { Fits } from "./Fits";
import { error, number, t } from "./i18n";
import { FrameStrength } from "./FrameStrength";
import { Motion } from "./Motion";
import { Icon, Num, Pick, Row, Text } from "./parts";
import { openSimulation } from "./Sim";
import { analyse, change, leavesUnder, overlaps, pathOf, redraw, run, s, select, set, type Tab, useStore, viewport } from "./store";
import type { Component, Finding, Mechanism } from "./types";
import { showWires, WIRE_FINDINGS, Wiring } from "./Wiring";
import { Works } from "./Works";

const TABS: [Tab, string][] = [["checks", "Checks"], ["fits", "What fits"], ["motion", "Move joints"], ["strength", "Strength"], ["bom", "Parts list"], ["simulate", "Mechanisms"], ["wiring", "Wiring"], ["history", "History"], ["log", "Log"]];

/** What a person who starts needs */
const SIMPLE: Tab[] = ["checks", "motion", "bom", "wiring"];

export function Bottom() {
  const tab = useStore((x) => x.tab);
  const analysis = useStore((x) => x.analysis);
  const full = useStore((x) => !!x.settings?.full);
  const analysing = useStore((x) => x.analysing);
  const panel = useStore((x) => x.panel);
  if (!panel) return null;
  const bad = analysis?.findings.filter((f) => f.level === "error").length ?? 0;
  return (
    <section className="bottom">
      <nav className="tabs">
        {TABS.filter(([id]) => full || SIMPLE.includes(id) || id === tab).map(([id, name]) => (
          <button key={id} aria-label={t(name)} aria-current={tab === id || undefined} onClick={() => set({ tab: id })}>{t(name)}{id === "checks" && bad > 0 && <b className="count">{bad}</b>}</button>
        ))}
        <span className="grow" />
        {analysing && <span className="small muted">{t("Calculating…")}</span>}
        <button className="icon" title={t("Close")} aria-label={t("Close the lower side")} onClick={() => set({ panel: false })}><Icon name="x" /></button>
      </nav>
      <div className="scroll">
        {tab === "checks" && <Checks />}
        {tab === "fits" && <Fits />}
        {tab === "motion" && <Motion />}
        {tab === "strength" && <FrameStrength />}
        {tab === "bom" && <Bom />}
        {tab === "simulate" && <Simulate />}
        {tab === "wiring" && <Wiring />}
        {tab === "history" && <History />}
        {tab === "log" && <Log />}
      </div>
    </section>
  );
}

// ---- checks ----------------------------------------------------------------------------------------------------------

const FINDINGS: Record<string, string> = {
  ...WIRE_FINDINGS,
  weight: "Weight without bumpers and battery", weight_incomplete: "Weight: {0} items have no known mass, so the robot is heavier",
  weight_not_published: "This season has no published weight limit here", start_height: "Height at the start, if this is the starting position",
  height: "Height as drawn", perimeter: "Frame perimeter", extension: "Parts outside the frame, as drawn", drive_motors: "Drive motors",
  reach_height: "Greatest height with every joint position", reach_extension: "Farthest outside the frame with every joint position",
  no_frame: "Nothing is in the bumper zone, so there is no frame perimeter", no_season: "Choose a season to check its rules",
  no_geometry: "Items without a shape", not_in_library: "Not in the library of this computer", can_duplicate: "CAN ID used twice",
  can_missing: "CAN devices without an ID", can_ok: "Every CAN device has its own ID", channel_shared: "Power channel used twice",
  breaker_too_large: "Breaker is too large", wire_too_thin: "Wire is too thin for its breaker", wire_unknown: "Wire size is missing",
  wires_ok: "Wires fit their breakers", team_rule: "Rule of the team:", current_budget: "Sum of all current limits; the main breaker has 120 A and allows more for some seconds",
};
const LEVEL = { error: "Fails", warning: "Attention", unknown: "Cannot be decided", pass: "Passes" } as const;

function Checks() {
  const a = useStore((x) => x.analysis);
  const inches = useStore((x) => x.settings?.inches);
  const auto = useStore((x) => x.analysing || (x.settings?.check_auto ?? true));
  if (!a && !auto) return <div className="hint"><button className="soft" onClick={() => analyse(true)}>{t("Check now")}</button>{t("The checks do not run by themselves. The settings can change this.")}</div>;
  if (!a) return <p className="hint">{t("Calculating…")}</p>;
  const amount = (f: Finding, v: number | null) =>
    v === null ? "" : f.unit === "mm" ? (inches ? `${number(v / 25.4, 2)} in` : `${number(v, 0)} mm`) : f.unit === "kg" ? (inches ? `${number(v / 0.45359237, 2)} lb` : `${number(v, 2)} kg`) : `${number(v)} ${f.unit}`;
  return (
    <>
      <Works />
      <table>
        <thead><tr><th>{t("Result")}</th><th>{t("Check")}</th><th>{t("Value")}</th><th>{t("Limit")}</th><th>{t("Rule")}</th></tr></thead>
        <tbody>
          {a.findings.map((f, i) => (
            <tr key={i} className={f.items.length ? "link" : ""} onClick={() => {
              const path = f.items[0] && pathOf(f.items[0]);
              if (path) select(path);
            }}>
              <td className={{ error: "err", warning: "warn", unknown: "info", pass: "ok" }[f.level]}>{t(LEVEL[f.level])}</td>
              <td>{t(FINDINGS[f.code] ?? f.code, f.items.length)}{f.detail && <span className="muted"> {f.detail}</span>}</td>
              <td className="num">{amount(f, f.value)}</td><td className="num">{amount(f, f.limit)}</td><td>{f.rule}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <Overlapping />
      <p className="hint small">{t("The checks compare numbers of this drawing. The game manual decides.")}</p>
    </>
  );
}

const TONE = { error: "err", warning: "warn", unknown: "info", pass: "ok" } as const;

/** The checks for the right column: what needs work first, the rest closed */
export function CheckPanel() {
  const a = useStore((x) => x.analysis);
  const analysing = useStore((x) => x.analysing);
  const inches = useStore((x) => x.settings?.inches);
  useEffect(() => void (a || analyse(true)), [a]);
  if (!a) return <section><p className="muted">{t("Calculating…")}</p></section>;
  const amount = (f: Finding, v: number | null) =>
    v === null ? "" : f.unit === "mm" ? (inches ? `${number(v / 25.4, 2)} in` : `${number(v, 0)} mm`) : f.unit === "kg" ? (inches ? `${number(v / 0.45359237, 2)} lb` : `${number(v, 2)} kg`) : `${number(v)} ${f.unit}`;
  const of = (...levels: Finding["level"][]) => a.findings.filter((f) => levels.includes(f.level));
  const card = (f: Finding, i: number) => {
    const path = f.items[0] ? pathOf(f.items[0]) : null;
    const value = amount(f, f.value);
    return (
      <button key={i} className={`finding ${TONE[f.level]}`} disabled={!path} onClick={() => path && (select(path), viewport.view?.see(leavesUnder(path)))}>
        <b>{t(FINDINGS[f.code] ?? f.code, f.items.length)}</b>
        {(value || f.detail) && <span className="muted">{[value && (f.limit !== null ? t("{0}, limit {1}", value, amount(f, f.limit)) : value), f.detail].filter(Boolean).join(" · ")}</span>}
      </button>
    );
  };
  const [bad, attention, rest, good] = [of("error"), of("warning"), of("unknown"), of("pass")];
  return (
    <section className="checks">
      <div className={`result ${bad.length ? "err" : "ok"}`}><Icon name={bad.length ? "x" : "check"} size={18} /><b className="grow">{bad.length ? t("{0} errors", bad.length) : t("No errors")}</b>{analysing && <i className="busy" />}</div>
      {bad.map(card)}{attention.map(card)}
      {rest.length > 0 && <details><summary>{t("Cannot be decided")} ({rest.length})</summary>{rest.map(card)}</details>}
      {good.length > 0 && <details><summary>{t("Passes")} ({good.length})</summary>{good.map(card)}</details>}
      <h4>{t("Same place")}</h4>
      <Overlapping short />
      <div className="foot"><button className="soft grow" onClick={() => set({ tab: "checks" })}>{t("All values as a table")}</button></div>
    </section>
  );
}

function Overlapping({ short }: { short?: boolean }) {
  const found = useStore((x) => x.overlaps);
  const done = found !== null && found !== "busy";
  return (
    <>
      <div className="actions">
        <button className="soft" disabled={found === "busy"} onClick={() => void overlaps()}>{t(found === "busy" ? "Calculating…" : "Find items in the same place")}</button>
        {done && <span className={found.pairs.length ? "warn" : "ok"}>{found.pairs.length ? t("{0} pairs", found.pairs.length) : t("No items are in the same place.")}</span>}
        {done && found.undecided > 0 && <span className="muted">{t("{0} pairs without a result", found.undecided)}</span>}
        {done && found.no_shape > 0 && <span className="muted">{t("{0} items without a shape", found.no_shape)}</span>}
      </div>
      {done && short && found.pairs.slice(0, 12).map((p) => (
        <button key={p.paths.join()} className="finding warn" onClick={() => (select(p.paths[0]!), viewport.view?.select(p.paths.flatMap(leavesUnder)), viewport.view?.see(p.paths.flatMap(leavesUnder)))}><b>{p.names.join(" · ")}</b><span className="muted">{number(p.volume_mm3 / 1000, 2)} cm³</span></button>
      ))}
      {done && !short && found.pairs.length > 0 && (
        <table>
          <thead><tr><th>{t("First")}</th><th>{t("Second")}</th><th>{t("Shared volume")}</th><th /></tr></thead>
          <tbody>
            {found.pairs.slice(0, 200).map((p) => (
              <tr key={p.paths.join()} className="link" onClick={() => viewport.view?.select(p.paths.flatMap(leavesUnder))}>
                {p.names.map((name, i) => <td key={i}><button className="link" onClick={(e) => (e.stopPropagation(), select(p.paths[i]!))}>{name}</button></td>)}
                <td className="num">{number(p.volume_mm3 / 1000, 2)} cm³</td>
                <td className="muted">{p.envelope && t("simple shape; look at it")}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </>
  );
}

function Bom() {
  const a = useStore((x) => x.analysis);
  if (!a?.bom.length) return <p className="hint">{t("Nothing is placed yet.")}</p>;
  return (
    <table>
      <thead><tr><th>{t("Count")}</th><th>{t("Name")}</th><th>{t("Maker")}</th><th>{t("Number")}</th><th>{t("Material")}</th><th>{t("Size")}</th><th>{t("Each")}</th><th>{t("Together")}</th></tr></thead>
      <tbody>
        {a.bom.map((l, i) => (
          <tr key={i}>
            <td className="num">{l.count}</td><td>{l.url ? <a href={l.url} target="_blank" rel="noreferrer">{l.name}</a> : l.name}</td>
            <td>{l.made ? t("own part") : l.manufacturer}</td><td>{l.part_number}</td><td>{l.material}</td>
            <td className="num">{l.size_mm?.map((v) => number(v)).join(" × ")}</td>
            <td className="num">{l.mass_kg === null ? "?" : `${number(l.mass_kg, 3)} kg`}</td><td className="num">{l.mass_kg === null ? "?" : `${number(l.mass_kg * l.count, 3)} kg`}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

// ---- simulation ------------------------------------------------------------------------------------------------------

type M = [key: string, name: string, unit: string | undefined, start: number];
const FIELDS: Record<string, M[]> = {
  drivetrain: [["wheel_diameter_mm", "Wheel diameter", "mm", 101.6], ["robot_mass_kg", "Mass of the robot", "kg", 60], ["friction", "Friction of the wheels", undefined, 1], ["wheel_base_mm", "Wheel base", "mm", 550], ["track_width_mm", "Track width", "mm", 550], ["cg_height_mm", "Height of the centre of mass", "mm", 200]],
  elevator: [["spool_diameter_mm", "Spool diameter", "mm", 40], ["load_kg", "Load", "kg", 8], ["travel_mm", "Travel", "mm", 600], ["stages", "Moving stages", undefined, 1]],
  arm: [["cg_distance_mm", "Centre of mass from the axis", "mm", 350], ["load_kg", "Load", "kg", 5], ["from_deg", "From", "deg", -30], ["to_deg", "To", "deg", 90]],
  flywheel: [["inertia_kg_m2", "Inertia", "kg m²", 0.004], ["target_rpm", "Target speed", "rpm", 4000]],
};
const TYPES = [["drivetrain", "Drivetrain"], ["elevator", "Elevator"], ["arm", "Arm"], ["flywheel", "Flywheel"]] as const;

type Sample = { t: number; position: number; speed: number; stator_a: number; supply_a: number; battery_v: number };
type Result = {
  run: { samples: Sample[]; reached: boolean; time_s: number; max_speed: number; peak_stator_a: number; peak_supply_a: number; lowest_battery_v: number; hold_a: number; margin: number | null; slips: boolean; unit: string; speed_unit: string };
  ratios: { ratio: number; time_s: number | null; hold_a: number; margin: number | null }[];
};

export const motorsOf = (library: Map<string, Component>) =>
  [...library.values()].filter((c) => c.category === "motor" && c.specs.stallTorqueNm && c.specs.freeSpeedRpm && c.specs.stallCurrentA).map((c) => [c.id, c.name] as const);

function Simulate() {
  const d = useStore((x) => x.state!.document);
  const library = useStore((x) => x.library);
  const [chosen, setChosen] = useState<string | null>(null);
  const [result, setResult] = useState<Result | null>(null);
  const m = d.mechanisms.find((x) => x.id === chosen) ?? d.mechanisms[0];
  const key = JSON.stringify(m);
  useEffect(() => {
    setResult(null);
    if (!m) return;
    let live = true;
    call<Result>("mechanism_run", { mechanism: m }).then((r) => live && setResult(r), (e) => live && set({ message: { text: error(String(e)), kind: "error" } }));
    return () => void (live = false);
  }, [key]);
  const put = (x: Partial<Mechanism>) => run({ do: "put_mechanism", mechanism: { ...m, ...x } });
  const add = async (type: string) => {
    const fields = Object.fromEntries(FIELDS[type]!.map(([k, , , v]) => [k, v]));
    const r = await run({ do: "put_mechanism", mechanism: { name: t(TYPES.find(([k]) => k === type)![1]), type, motor: "wcp-kraken-x60", motors: type === "drivetrain" ? 4 : 1, ratio: { drivetrain: 6.75, elevator: 10, arm: 60, flywheel: 1 }[type], ...fields } });
    if (r?.[0]) setChosen(r[0]);
  };
  const joints = d.assemblies.flatMap((a) => a.joints.filter((j) => j.kind !== "fixed"));
  const joint = joints.find((j) => j.id === m?.joint);
  return (
    <div className="simulate">
      <div className="list">
        {d.mechanisms.map((x) => <button key={x.id} className="leaf" aria-current={x === m || undefined} onClick={() => setChosen(x.id)}><Icon name="gear" /><span className="cut">{x.name}</span></button>)}
        <Pick label={t("New mechanism")} value="" onChange={(v) => v && add(v)} options={[["", t("New mechanism")], ...TYPES.map(([k, n]) => [k, t(n)] as const)]} />
      </div>
      {m ? (
        <>
          <div className="form">
            <Row name={t("Name")}><Text value={m.name} onChange={(name) => put({ name })} /></Row>
            <Row name={t("Motor")}><Pick value={m.motor} onChange={(motor) => put({ motor })} options={motorsOf(library)} /></Row>
            <Row name={t("Motors")}><Num value={m.motors} whole min={1} max={20} onChange={(v) => put({ motors: v! })} /></Row>
            <Row name={t("Gear ratio")}><Num value={m.ratio} min={0.01} max={10000} onChange={(v) => put({ ratio: v! })} /></Row>
            <Row name={t("Current limit")}><Num value={m.current_limit_a} unit="A" min={1} max={500} onChange={(v) => put({ current_limit_a: v! })} /></Row>
            <Row name={t("Efficiency")}><Num value={m.efficiency} min={0.05} max={1} onChange={(v) => put({ efficiency: v! })} /></Row>
            {FIELDS[m.type]?.map(([k, name, unit]) => <Row key={k} name={t(name)}><Num value={m[k]} unit={unit} onChange={(v) => v !== null && put({ [k]: v })} /></Row>)}
            {(m.type === "arm" || m.type === "elevator") && joints.length > 0 && (
              <Row name={t("Moves the joint")}><Pick value={m.joint ?? ""} onChange={(v) => put({ joint: v || undefined })} options={[["", t("none")], ...joints.map((j) => [j.id, j.name] as const)]} /></Row>
            )}
            <button className="soft danger" onClick={() => run({ do: "delete", ids: [m.id] })}>{t("Delete")}</button>
          </div>
          <div className="results">
            {result && <Results m={m} r={result} onRatio={(ratio) => put({ ratio })} />}
            <div className="line">
              {result && joint && <button className="main" onClick={() => play(result.run.samples, joint.id, joint.kind === "slider" ? 1000 : 1)}><Icon name="play" />{t("Play in the drawing")}</button>}
              {m.type === "drivetrain" && <button className="main" onClick={() => openSimulation(true)}><Icon name="car" />{t("Drive")}</button>}
            </div>
            <p className="small muted">{t("DC motor model with a 12 V battery of 0.02 Ω. Motor inertia, bending and heat are not included.")}</p>
          </div>
        </>
      ) : <p className="hint">{t("Add a mechanism to calculate speed, current and load.")}</p>}
    </div>
  );
}

function Results({ m, r: { run: r, ratios }, onRatio }: { m: Mechanism; r: Result; onRatio: (v: number) => void }) {
  const facts: [string, string, boolean?][] = [
    [m.type === "drivetrain" ? t("Time for 5 m") : t("Time to the end"), r.reached ? `${number(r.time_s, 2)} s` : t("does not get there"), !r.reached],
    [t("Highest speed"), `${number(r.max_speed, 2)} ${r.speed_unit}`],
    [t("Battery current, highest"), `${number(r.peak_supply_a, 0)} A`],
    [t("Battery voltage, lowest"), `${number(r.lowest_battery_v, 1)} V`, r.lowest_battery_v < 7],
    ...(m.type === "arm" || m.type === "elevator" ? [[t("Current to hold"), `${number(r.hold_a, 1)} A`] as [string, string]] : []),
    ...(r.margin !== null ? [[t("Load margin"), `${number(r.margin, 1)} ×`, r.margin < 1.5] as [string, string, boolean]] : []),
    ...(m.type === "drivetrain" ? [[t("Wheels at the start"), r.slips ? t("can slip") : t("have grip")] as [string, string]] : []),
  ];
  const line = (key: keyof Sample) => r.samples.map((x) => [x.t, x[key]] as [number, number]);
  return (
    <>
      <div className="facts">{facts.map(([name, value, bad]) => <div key={name}><small>{name}</small><b className={bad ? "err" : ""}>{value}</b></div>)}</div>
      <div className="charts">
        <Chart title={`${t("Position")} (${r.unit})`} x="s" lines={[line("position")]} />
        <Chart title={`${t("Speed")} (${r.speed_unit})`} x="s" lines={[line("speed")]} />
        <Chart title={`${t("Current")} (A)`} x="s" lines={[line("stator_a"), line("supply_a")]} names={[t("one motor"), t("battery")]} />
        <Chart title={t("Time by gear ratio (s)")} x="" log lines={[ratios.flatMap((q) => (q.time_s === null ? [] : [[q.ratio, q.time_s] as [number, number]]))]} at={m.ratio} onPick={(v) => onRatio(Math.round(v * 100) / 100)} />
      </div>
    </>
  );
}

let playing = 0;
/** Moves a joint like the samples, in real time */
function play(samples: Sample[], joint: string, scale: number) {
  const mine = ++playing;
  const start = performance.now();
  const step = async () => {
    if (mine !== playing) return;
    const now = (performance.now() - start) / 1000;
    const next = samples.findIndex((x) => x.t >= now);
    const at = samples[next < 0 ? samples.length - 1 : next]!;
    set({ values: { ...s.values, [joint]: at.position * scale } });
    viewport.view?.place(new Float32Array(await raw("poses", { values: s.values })));
    void showWires();
    if (next >= 0) return void requestAnimationFrame(step);
    await new Promise((r) => setTimeout(r, 900));
    if (mine !== playing) return;
    const { [joint]: _, ...rest } = s.values;
    set({ values: rest });
    redraw();
  };
  step();
}

// ---- history and log -------------------------------------------------------------------------------------------------

function History() {
  const state = useStore((x) => x.state!);
  const go = async (name: "undo" | "redo", times: number) => {
    for (let i = 0; i < times; i++) if (!(await change(name))) break;
  };
  return (
    <div className="history">
      {[...state.redo].reverse().map((l, i, all) => <button key={`r${i}`} className="faint" onClick={() => go("redo", all.length - i)}>{l}</button>)}
      <p className="now">{t("Now")}</p>
      {state.undo.map((l, i) => <button key={`u${i}`} onClick={() => go("undo", i + 1)} title={t("Go back to before this step")}>{l}</button>)}
      {!state.undo.length && !state.redo.length && <p className="hint">{t("No changes yet.")}</p>}
    </div>
  );
}

function Log() {
  const [lines, setLines] = useState<{ at: number; level: string; text: string }[]>([]);
  const revision = useStore((x) => `${x.state?.revision} ${x.message?.text} ${x.mcp?.seq}`);
  useEffect(() => void call("log").then(setLines), [revision]);
  return (
    <div className="log">
      {[...lines].reverse().map((l, i) => <p key={i} className={{ error: "err", warning: "warn" }[l.level]}><time>{new Date(l.at * 1000).toLocaleTimeString()}</time> {l.text}</p>)}
      {!lines.length && <p className="hint">{t("Nothing to report.")}</p>}
    </div>
  );
}


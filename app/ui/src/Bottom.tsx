/** Lower side: checks, list of parts, simulation, wiring, history and log */
import { useEffect, useState } from "react";
import { call, raw } from "./api";
import { Chart } from "./Chart";
import { Fits } from "./Fits";
import { error, number, t } from "./i18n";
import { FrameStrength } from "./FrameStrength";
import { Motion } from "./Motion";
import { Icon, Num, Pick, Row, Text } from "./parts";
import { attempt, change, leavesUnder, overlaps, pathOf, redraw, run, s, select, set, type Tab, useStore, viewport } from "./store";
import { Works } from "./Works";
import type { Component, Finding, Mechanism, Wire } from "./types";

const TABS: [Tab, string][] = [["checks", "Checks"], ["fits", "What fits"], ["motion", "Motion"], ["strength", "Strength"], ["bom", "Parts list"], ["simulate", "Simulation"], ["wiring", "Wiring"], ["history", "History"], ["log", "Log"]];

/** What a person who starts needs */
const SIMPLE: Tab[] = ["checks", "bom", "simulate"];

export function Bottom() {
  const tab = useStore((x) => x.tab);
  const analysis = useStore((x) => x.analysis);
  const simple = useStore((x) => !!x.settings?.simple);
  const analysing = useStore((x) => x.analysing);
  const bad = analysis?.findings.filter((f) => f.level === "error").length ?? 0;
  return (
    <section className="bottom">
      <nav className="tabs">
        {TABS.filter(([id]) => !simple || SIMPLE.includes(id) || id === tab).map(([id, name]) => (
          <button key={id} aria-current={tab === id || undefined} onClick={() => set({ tab: id })}>{t(name)}{id === "checks" && bad > 0 && <b className="count">{bad}</b>}</button>
        ))}
        <span className="grow" />
        {analysing && <span className="small muted">{t("Calculating…")}</span>}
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

function Overlapping() {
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
      {done && found.pairs.length > 0 && (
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
  const driving = useStore((x) => x.driving);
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
              {m.type === "drivetrain" && <button className="main" onClick={() => drive(!driving, m.id)}><Icon name="car" />{driving ? t("Stop driving") : t("Drive")}</button>}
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
    if (next >= 0) return void requestAnimationFrame(step);
    await new Promise((r) => setTimeout(r, 900));
    if (mine !== playing) return;
    const { [joint]: _, ...rest } = s.values;
    set({ values: rest });
    redraw();
  };
  step();
}

/** The drivetrain in the simulation */
export let driven: string | undefined;

export async function drive(on: boolean, mechanism?: string, options: object = {}) {
  await attempt(async () => {
    if (on) {
      const start = await call("drive_start", { mechanism, ...options });
      driven = mechanism;
      if (!s.driving) select(null);
      set({ driving: true });
      viewport.view?.drive(start);
    } else {
      set({ driving: false });
      viewport.view?.drive(null);
      await call("drive_stop");
      viewport.view?.fit([-1, -1.3, 0.9]);
    }
  });
}

// ---- wiring ----------------------------------------------------------------------------------------------------------

function Wiring() {
  const d = useStore((x) => x.state!.document);
  const library = useStore((x) => x.library);
  const all = d.assemblies.flatMap((a) => a.instances.filter((i) => i.source.type === "component").map((i) => ({ a, i, c: library.get((i.source as { key: string }).key) })));
  const devices = all.filter(({ c }) => c?.specs.canDevice === true);
  const electric = all.filter(({ c }) => c && ["motor", "motor_controller", "sensor", "electronics", "power", "pneumatics", "swerve_module"].includes(c.category));
  const put = (w: Partial<Wire>, old?: Wire) => run({ do: "put_wire", wire: { ...old, ...w } });
  const number_ = () => {
    // Free numbers in the order of the tree; numbers that exist stay
    const used = new Set(devices.map(({ i }) => i.electrical?.can_id));
    let n = 1;
    const commands = devices.filter(({ i }) => i.electrical?.can_id === undefined).map(({ a, i }) => {
      while (used.has(n)) n++;
      used.add(n);
      return { do: "put_instance", assembly: a.id, instance: { ...i, electrical: { ...i.electrical, can_id: n } } };
    });
    if (commands.length) run({ do: "batch", label: t("Give CAN IDs"), commands });
  };
  const lengths = useStore((x) => x.analysis?.wires);
  const total = new Map<number, number>();
  for (const w of d.wires) {
    const found = lengths?.find((l) => l.wire === w.id);
    if (w.awg && found) total.set(w.awg, (total.get(w.awg) ?? 0) + found.length_mm / 1000);
  }
  const names = electric.map(({ i }) => [i.id, i.name] as const);
  return (
    <div className="columns">
      <div>
        <div className="line"><h4 className="grow">{t("CAN devices")}</h4><button className="soft" disabled={!devices.some(({ i }) => i.electrical?.can_id === undefined)} onClick={number_}>{t("Give missing IDs")}</button></div>
        <table>
          <tbody>
            {devices.map(({ a, i, c }) => (
              <tr key={i.id}>
                <td><button className="link" onClick={() => select(pathOf(i.id))}>{i.name}</button></td><td className="muted">{c!.name}</td>
                <td><Num label="CAN ID" value={i.electrical?.can_id} whole empty min={0} max={62} onChange={(v) => run({ do: "put_instance", assembly: a.id, instance: { ...i, electrical: { ...i.electrical, can_id: v ?? undefined } } })} /></td>
              </tr>
            ))}
          </tbody>
        </table>
        {!devices.length && <p className="hint">{t("Place motor controllers or sensors from the library.")}</p>}
      </div>
      <div>
        <div className="line"><h4 className="grow">{t("Power wires")}</h4>
          <button className="soft" disabled={names.length < 2} onClick={() => put({ name: t("Wire {0}", d.wires.length + 1), from: { instance: names[0]![0], port: "" }, to: { instance: names[1]![0], port: "" }, breaker_a: 40, awg: 12 })}>{t("Add a wire")}</button></div>
        <table>
          {d.wires.length > 0 && <thead><tr><th>{t("Name")}</th><th>{t("From")}</th><th>{t("To")}</th><th>{t("Breaker")}</th><th>AWG</th><th>{t("Length")}</th><th>{t("Loss")}</th><th /></tr></thead>}
          <tbody>
            {d.wires.map((w) => {
              const l = lengths?.find((x) => x.wire === w.id);
              return (
              <tr key={w.id}>
                <td><Text value={w.name} onChange={(name) => put({ name }, w)} /></td>
                <td><Pick label={t("From")} value={w.from.instance} onChange={(instance) => put({ from: { ...w.from, instance } }, w)} options={names} /></td>
                <td><Pick label={t("To")} value={w.to.instance} onChange={(instance) => put({ to: { ...w.to, instance } }, w)} options={names} /></td>
                <td><Num label={t("Breaker")} value={w.breaker_a} unit="A" empty min={1} max={200} onChange={(v) => put({ breaker_a: v ?? undefined }, w)} /></td>
                <td><Num label="AWG" value={w.awg} whole empty min={1} max={30} onChange={(v) => put({ awg: v ?? undefined }, w)} /></td>
                <td title={l?.given ? undefined : t("Estimated along the frame, for the longest position. Write the measured length here.")}>
                  <Num label={t("Length")} value={l && Math.round(l.length_mm)} unit={l && !l.given ? "≈ mm" : "mm"} empty min={1} onChange={(v) => put({ length_mm: v ?? undefined }, w)} />{l?.moves && <span className="warn"> {t("moves")}</span>}
                </td>
                <td className="num">{l && l.loss_v !== null && `${number(l.loss_v, 2)} V`}</td>
                <td><button className="icon" aria-label={t("Delete")} onClick={() => run({ do: "delete", ids: [w.id] })}><Icon name="trash" size={14} /></button></td>
              </tr>
              );
            })}
          </tbody>
        </table>
        {total.size > 0 && <p className="small muted">{t("To buy, of each colour:")} {[...total].sort(([a], [b]) => a - b).map(([awg, m]) => `AWG ${awg}: ${number(m, 1)} m`).join(" · ")}. {t("Loss is at the current of the breaker, in both wires.")}</p>}
      </div>
    </div>
  );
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


/** "Will it work": what a team forgets, in simple sentences, with a reason and often a repair */
import { useEffect, useState } from "react";
import { call } from "./api";
import { number, t } from "./i18n";
import { Num } from "./parts";
import { attempt, leavesUnder, run, select, set, useStore, viewport } from "./store";

type Issue = {
  code: string; level: "error" | "warning" | "unknown" | "pass"; items: string[][]; args: (string | number | null)[]; limit: string | null; rule: string | null; mechanism: string | null;
  fix: { label: string; command: object } | null;
};
type Limit = { key: string; name: string; value: number; standard: number; unit: string; basis: string; url: string };
type Report = { issues: Issue[]; checked: [string, number][]; limits: Limit[]; ms: number };

/** What is wrong, and why it matters */
const TEXTS: Record<string, [string, string]> = {
  floating: ["{0} items are not joined to {2}", "A part without a joint stays behind when the robot or its mechanism moves."],
  motor_free: ["Nothing is on the shaft of {0}", "A motor needs a gear, a gearbox, a wheel or a shaft in line with it, or its torque goes nowhere."],
  shaft_bearings: ["{0} has {1} bearings", "A shaft on fewer than two bearings can tilt, so gears jump and the shaft bends."],
  gear_far: ["{0} and {1} are {2} mm apart, and their teeth need {3} mm", "Teeth that are too far apart touch only at their tips. They jump and wear."],
  gear_near: ["{0} and {1} are {2} mm apart, and their teeth need {3} mm", "Teeth that are too near press on each other. The gears get hot and stop."],
  gear_module: ["{0} has module {2}, and {1} has module {3}", "Teeth of different sizes do not go into each other."],
  gear_plane: ["{0} and {1} are {2} mm out of line", "Only the width that both gears share carries the force."],
  gear_alone: ["{0} meets no other gear", "This gear moves nothing. Perhaps the other one is missing or is too far away."],
  gear_loose: ["{0} and {1} mesh, but the drawing does not turn them together", "With a link between the joints one gear turns the other one with the ratio {2}."],
  gear_ratio: ["{0} and {1} turn with the ratio {3}, and their teeth give {2}", "The ratio comes from the numbers of teeth. Outside teeth turn the other way."],
  chain_length: ["The chain from {0} to {1} has {5} links with {2} mm. Use {3} or {4} mm, or a tensioner", "A chain without a half link has an even number of links, so only some distances give a tight chain."],
  chain_plane: ["{0} and {1} are {2} mm out of line", "A chain that runs at an angle jumps off its sprocket."],
  sprocket_alone: ["{0} has no other sprocket for its chain", "A chain needs two sprockets of the same pitch in one plane."],
  slider_limits: ["{0} slides without limits", "Without limits the program cannot find collisions or heights, and the real carriage leaves its rail."],
  turn_limits: ["{0} turns without limits", "Something beside the axis turns with it. Without limits the program cannot find where it hits."],
  motor_data: ["{0}: the library has no complete data for {1}", "Without speed, torque and current of the motor nothing can be calculated."],
  motor_stalls: ["{0}: the motors have {1} times the torque that they need, so they do not lift the load", "A motor that stands still under current gets hot in seconds."],
  motor_weak: ["{0}: the motors have only {1} times the torque that they need; {2} is better", "Friction, a low battery and a heavier robot take the rest."],
  never_there: ["{0} does not get to its end", "The motors stop before the end of the way."],
  ratio_low: ["{0} needs {1} s. The ratio {2} needs {3} s", "The motors work far below their best speed."],
  ratio_high: ["{0} needs {1} s. The ratio {2} needs {3} s", "The ratio is slower than the load needs."],
  drive_fast: ["{0} runs {1} m/s without load; more than {2} m/s is hard to use", "A high speed costs acceleration and current, and the field is short."],
  drive_slow: ["{0} runs {1} m/s without load; less than {2} m/s is slow", "The way over the field takes a large part of a match."],
  wheel_high: ["{0} is {1} mm above the floor", "A wheel in the air does not drive and does not steer."],
  below_wheels: ["{0} and {1} other items go {2} mm below the wheels", "The robot stands on this part and not on its wheels."],
  swerve_tilted: ["{0} is tilted by {1}°", "The wheel must stand on the floor with its steering axis up."],
  swerve_turned: ["{0} is for another corner; turn it by {1}°", "The holes of a module meet the frame only in its own corner."],
  no_battery: ["The robot has no battery", "Weight and centre of mass need it, and it takes much room."],
  no_breaker: ["The robot has no main breaker of 120 A", "It must be easy to reach from outside, so it needs a place early."],
  no_distribution: ["The robot has no power distribution", "Every motor gets its own breaker there."],
  no_controller: ["The robot has no robot controller", "Without it nothing moves."],
  no_radio: ["The robot has no radio", "It needs a place away from metal and motors."],
  no_light: ["The robot has no robot signal light", "People must see it from the side of the field."],
  few_controllers: ["{0} motors need a motor controller, and the robot has {1}", "These motors have no controller inside."],
  screw_short: ["{0} is {1} mm long and needs {2} mm", "One turn of the thread must stand out of the nut, or the lock ring does not hold."],
  screw_long: ["{0} stands {1} mm out of its nut", "The end can hit something, and it is weight for nothing."],
  screw_alone: ["{0} is not in a hole", "A screw must start at the outer face of the holes that it holds together."],
  no_nut: ["{0} has no nut and no thread to go into", "It falls out."],
  thread_short: ["{0} holds with {1} turns of its thread; {2} are better", "Few turns pull out of soft metal."],
  no_wrench: ["No room for a tool at {0}", "On both sides something is nearer than {1} mm in line with the screw."],
  hole_edge: ["{1} holes of {0} are too near the edge: {3} mm for a hole of {2} mm, and {4} mm is the limit", "The material between hole and edge tears out."],
  print_large: ["{0} is {1} mm long, and the printer has {2} mm", "Divide it, or lay it across the bed."],
  print_overhang: ["{0} has {1} cm² that hang free on its best side", "A surface that leans out more than {2}° needs support, or it falls while it prints."],
};
const CHECKS: Record<string, string> = {
  floating: "Everything is joined", motor_free: "Motors turn something", shaft_bearings: "Shafts have two bearings", gear_distance: "Gears mesh", chain_length: "Chains fit", limits: "Joints have limits",
  motor_margin: "Motors are strong and fast enough", floor: "Wheels are on the floor", swerve: "Swerve modules stand right", devices: "Battery, breaker, controller, radio", screws: "Screws fit",
  hole_edge: "Holes are away from the edge", print: "3D prints are possible",
};
const LEVEL = { error: ["err", "Fails"], warning: ["warn", "Attention"], unknown: ["info", "Cannot be decided"], pass: ["ok", "Passes"] } as const;

/** Which check made an issue */
const GROUP: Record<string, string> = {
  gear_far: "gear_distance", gear_near: "gear_distance", gear_module: "gear_distance", gear_plane: "gear_distance", gear_alone: "gear_distance", gear_loose: "gear_distance", gear_ratio: "gear_distance",
  chain_plane: "chain_length", sprocket_alone: "chain_length", slider_limits: "limits", turn_limits: "limits", motor_data: "motor_margin", motor_stalls: "motor_margin", motor_weak: "motor_margin",
  never_there: "motor_margin", ratio_low: "motor_margin", ratio_high: "motor_margin", drive_fast: "motor_margin", drive_slow: "motor_margin", wheel_high: "floor", below_wheels: "floor", swerve_tilted: "swerve",
  swerve_turned: "swerve", no_battery: "devices", no_breaker: "devices", no_distribution: "devices", no_controller: "devices", no_radio: "devices", no_light: "devices", few_controllers: "devices",
  screw_short: "screws", screw_long: "screws", screw_alone: "screws", no_nut: "screws", thread_short: "screws", no_wrench: "screws", print_large: "print", print_overhang: "print",
};

const words = (i: Issue) => i.args.map((a) => (typeof a === "number" ? number(a, 3) : a === null ? "?" : a));
const sentence = (i: Issue) => {
  const w = words(i);
  if (i.code === "below_wheels" && !i.args[1]) return t("{0} goes {2} mm below the wheels", ...w);
  return t(TEXTS[i.code]?.[0] ?? i.code, ...w);
};

/** The last report stays when the person looks at another tab */
let last: Report | null = null;

export function Works() {
  const revision = useStore((x) => x.state?.revision);
  const root = useStore((x) => x.state?.document.root);
  const [report, setReport] = useState(last);
  const [open, setOpen] = useState<number | null>(null);
  const [numbers, setNumbers] = useState(false);
  const [busy, setBusy] = useState(false);
  const show = (r: Report | null) => (setReport((last = r)), setOpen(null));
  const look = async () => {
    setBusy(true);
    const r = await attempt(() => call<Report>("works"));
    setBusy(false);
    show(r ?? null);
  };
  useEffect(() => { if (last) void look(); }, [revision, root]);
  const mark = (i: Issue) => {
    const first = i.items[0];
    if (!first) return;
    select(first);
    viewport.view?.select(i.items.flatMap(leavesUnder));
  };
  const fit = (i: Issue) => (select(i.items[0]!), set({ tab: "fits" }));
  const put = (l: Limit, v: number) => {
    const own = Object.fromEntries((report?.limits ?? []).filter((x) => x.value !== x.standard && x.key !== l.key).map((x) => [x.key, x.value]));
    if (v !== l.standard) own[l.key] = v;
    void run({ do: "set_data", key: "check_limits", value: Object.keys(own).length ? own : null });
  };
  const passed = report?.checked.filter(([code, n]) => n > 0 && !report.issues.some((i) => (GROUP[i.code] ?? i.code) === code)) ?? [];
  return (
    <div className="works">
      <div className="actions">
        <button className="main" disabled={busy} onClick={() => void look()}>{t(busy ? "Calculating…" : "Will it work?")}</button>
        {!report && <span className="muted">{t("Looks for things that a team forgets, and repairs many of them.")}</span>}
        {report && <span className={report.issues.length ? "warn" : "ok"}>{report.issues.length ? t("{0} things to look at", report.issues.length) : t("Nothing found.")}</span>}
        {report && <button className="link" onClick={() => setNumbers(!numbers)}>{t(numbers ? "Hide the numbers" : "Change the numbers")}</button>}
      </div>
      {report && report.issues.length > 0 && (
        <table className="issues">
          <tbody>
            {report.issues.map((i, n) => (
              <tr key={n} className="link" aria-current={open === n || undefined} onClick={() => (setOpen(open === n ? null : n), mark(i))}>
                <td className={LEVEL[i.level][0]}>{t(LEVEL[i.level][1])}</td>
                <td>{sentence(i)}{open === n && <p className="small muted">{t(TEXTS[i.code]?.[1] ?? "", ...words(i))}</p>}</td>
                <td>{i.rule}</td>
                <td className="fix" onClick={(e) => e.stopPropagation()}>
                  {i.fix && <button className="soft" onClick={() => void run(i.fix!.command)}>{t(i.fix.label)}</button>}
                  {(i.code === "motor_free" || i.code === "shaft_bearings") && <button className="soft" onClick={() => fit(i)}>{t("What fits here")}</button>}
                  {i.mechanism && !i.fix && <button className="soft" onClick={() => set({ tab: "simulate" })}>{t("Open the simulation")}</button>}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {passed.length > 0 && <p className="small ok">{passed.map(([code]) => t(CHECKS[code] ?? code)).join(" · ")}</p>}
      {report && numbers && (
        <table className="limits">
          <tbody>
            {report.limits.map((l) => (
              <tr key={l.key}>
                <td>{t(l.name)}{l.unit && <span className="muted"> ({l.unit})</span>}</td>
                <td><Num value={l.value} onChange={(v) => v !== null && put(l, v)} label={t(l.name)} /></td>
                <td className="small muted">{t(l.basis)}{l.url && <> · <a href={l.url} target="_blank" rel="noreferrer">{t("Source")}</a></>}</td>
                <td>{l.value !== l.standard && <button className="link" onClick={() => put(l, l.standard)}>{t("Back to {0}", number(l.standard, 3))}</button>}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}

/** The season, facts that the drawing does not show, and the texts of the rules */
import { useEffect, useState } from "react";
import { call } from "./api";
import { t } from "./i18n";
import { Check, Num, Pick, Row } from "./parts";
import { change, run, s, useStore } from "./store";
import type { Season } from "./types";

const TEXTS: Record<string, string> = {
  start_height: "Height at the start, if this is the starting position", start_height_pose: "Height in the start pose", height: "Height, in the drawing and in every saved pose",
  start_overhang: "Parts outside the frame, if this is the starting position", start_overhang_pose: "Parts outside the frame in the start pose", extension: "Parts outside the frame, in the drawing and in every saved pose",
  directions: "Sides of the frame with something over them at the same time", directions_possible: "These mechanisms can be over different sides at the same time:", beside_side: "Something is beside the side of the frame that it goes over",
  start_box: "Box for the start, if this is the starting position: the largest size", start_box_pose: "Box for the start pose: the largest size", match_box: "Box for the match, in the drawing and in every saved pose: the largest size",
  match_box_reach: "Box for the match with every joint position: the largest size", no_weight_limit: "This season has no weight limit", weight_bumpers: "Weight with bumpers, without battery",
  weight_bumpers_incomplete: "Weight with bumpers: some items have no known mass, so the robot is heavier", bumper_weight_unknown: "Weight with bumpers: weigh them and type their mass", no_bumpers: "The robot has no bumpers",
  bumper_out: "Bumpers: farthest place from the frame", bumper_side_missing: "Bumpers: sides of the frame without one", bumper_height: "Bumpers: height of the padding and the backing", bumper_depth: "Bumpers: thickness of the padding",
  bumper_layers: "Bumpers: one body for padding and backing, so the thickness of the padding is not known", bumper_low: "Bumpers: lower edge above the floor", bumper_high: "Bumpers: upper edge above the floor",
  bumper_no_number: "Bumpers: the drawing has no team number", bumper_number: "Bumpers: height of the team number", bumper_few_numbers: "Bumpers: sides with the team number", drive_motors_unknown: "Nothing says how many motors drive the wheels; type it below",
  motors_most: "Motors", servos_most: "Servos", motors_listed: "Every motor is in the list of the season:", motor_not_listed: "Not in the list. A brushed motor for 12 V is legal behind a breaker of 20 A or less:", motor_illegal: "This motor is not allowed:",
};
/** Limits that can be typed; in mm if nothing else is said */
const NAMES: Record<string, string> = {
  weight: "Weight without bumpers and battery", weight_with_bumpers: "Weight with bumpers", perimeter: "Frame perimeter", start_height: "Height at the start", start_overhang: "Outside the frame at the start",
  height: "Height in the match", extension: "Outside the frame in the match", zone_low: "Bumper zone, lower edge", zone_high: "Bumper zone, upper edge", bumper_out: "Bumpers, farthest from the frame", drive_motors: "Drive motors",
};
const UNITS: Record<string, string | undefined> = { weight: "kg", weight_with_bumpers: "kg", drive_motors: undefined };
export { TEXTS as RULE_TEXTS };
/** Findings that new bumpers repair */
export const BUMPERS = ["no_bumpers", "bumper_out", "bumper_side_missing", "bumper_height", "bumper_low", "bumper_high"];

export const seasonKey = (x: { program: string; year: number }) => (x.program === "ftc" ? `ftc-${x.year}` : String(x.year));
export const seasonOptions = (all: Season[], none: string) =>
  [["", none] as const, ...all.map((s) => [seasonKey(s), s.program === "ftc" ? `FTC ${s.year}\u2013${(s.year + 1) % 100} ${s.game}` : `FRC ${s.year} ${s.game}`] as const)];

let known: Promise<Season[]> | null = null;
export function useSeasons() {
  const [all, setAll] = useState<Season[]>([]);
  useEffect(() => void (known ??= call<Season[]>("seasons")).then(setAll), []);
  return all;
}
export function useSeason() {
  const d = useStore((x) => x.state!.document);
  return useSeasons().find((s) => s.year === d.season && s.program === (d.extra.program ?? "frc"));
}

export function SeasonPick() {
  const d = useStore((x) => x.state!.document);
  const choose = (key: string) => {
    const ftc = key.startsWith("ftc-");
    const season = key ? +key.replace("ftc-", "") : null;
    const program = ftc ? "ftc" : null;
    const one = { do: "set_project", season };
    return run((d.extra.program ?? null) === program ? one : { do: "batch", label: "Change season", commands: [one, { do: "set_data", key: "program", value: program }] });
  };
  return <Pick label={t("Season")} value={d.season ? seasonKey({ program: (d.extra.program as string) ?? "frc", year: d.season }) : ""} onChange={choose} options={seasonOptions(useSeasons(), t("No season"))} />;
}

/** Numbers of one object in the additional data of the project */
function useNumbers(key: string) {
  const own = useStore((x) => x.state!.document.extra[key]) as Record<string, number | boolean> | undefined;
  const put = (name: string, v: number | boolean | null) => {
    const { [name]: _, ...rest } = (s.state!.document.extra[key] ?? {}) as Record<string, number | boolean>;
    const next = v === null || v === false ? rest : { ...rest, [name]: v };
    return run({ do: "set_data", key, value: Object.keys(next).length ? next : null });
  };
  return [own ?? {}, put] as const;
}

export function RuleFacts() {
  const season = useSeason();
  const [open, setOpen] = useState(false);
  const [facts, putFact] = useNumbers("facts");
  const [limits, putLimit] = useNumbers("season_limits");
  const fact = (key: string, name: string, unit?: string) => <Row name={name}><Num value={facts[key] as number | undefined} unit={unit} whole={!unit} min={0} max={500} empty label={name} onChange={(v) => putFact(key, v)} /></Row>;
  if (!season) return null;
  return (
    <div className="rules">
      <div className="actions">
        {season.program !== "ftc" && <button className="soft" onClick={() => void change("fit_bumpers", {})}>{t("Fit bumpers to the frame")}</button>}
        <button className="link" aria-expanded={open} onClick={() => setOpen(!open)}>{t(open ? "Hide the facts of the robot" : season.final ? "Facts of the robot" : "Facts and own limits")}</button>
      </div>
      {open && (
        <div className="facts-form">
          <div>
            <p className="small muted">{t("Numbers that the drawing does not show. An empty field uses the drawing.")}</p>
            {season.program === "ftc" ? <>{fact("motors", t("Motors"))}{fact("servos", t("Servos"))}</> : <>{fact("bumper_kg", t("Mass of the bumpers"), "kg")}{fact("drive_motors", t("Drive motors"))}</>}
          </div>
          {!season.final && (
            <div className="wide">
              <p className="small muted">{t("The manual is not published. Type limits that you want to keep until then.")}</p>
              {Object.entries(NAMES).map(([key, name]) => <Row key={key} name={t(name)}><Num value={limits[key] as number | undefined} unit={key in UNITS ? UNITS[key] : "mm"} min={0} max={20000} empty label={t(name)} onChange={(v) => putLimit(key, v)} /></Row>)}
              <Check value={limits.one_direction === true} onChange={(v) => void putLimit("one_direction", v)}>{t("Only one side of the frame at a time")}</Check>
            </div>
          )}
        </div>
      )}
    </div>
  );
}

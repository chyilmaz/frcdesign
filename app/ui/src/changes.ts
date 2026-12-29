/** Changes between two versions, in words */
import { number, t } from "./i18n";
import { set, type Store } from "./store";
import type { Doc, SceneData } from "./types";

type Value = string | number | boolean | null;
export type Detail = { field: string; step?: string; from: Value; to: Value; unit: "" | "mm" | "deg" };
export type Change = {
  kind: "project" | "part" | "assembly" | "instance" | "joint" | "mechanism" | "wire" | "note"; id: string | null; name: string;
  what: "added" | "removed" | "changed"; details: Detail[];
};
type Mark = "added" | "changed" | "removed" | null;
export type Comparison = { changes: Change[]; scene: SceneData; marks: Mark[]; document: Doc };

export const KIND: Record<Change["kind"], string> = {
  project: "Project", part: "Part", assembly: "Assembly", instance: "Item", joint: "Joint", mechanism: "Mechanism", wire: "Wire", note: "Note",
};
export const WHAT = { added: "new", removed: "removed", changed: "changed" } as const;

/** Colours of the view; items that did not change are grey */
export const COLOR = { added: "#30a46c", changed: "#f5a524", removed: "#e5484d" } as const;
const SAME = "#a4a9b3";

const FIELD: Record<string, string> = {
  name: "Name", season: "Season", material: "Material", color: "Colour", mass_kg: "Weighed mass", shows: "Shape", length: "Length", assembly: "Assembly", hidden: "Hidden",
  can_id: "CAN ID", can_bus: "CAN bus", channel: "Power channel", breaker_a: "Breaker", wire_awg: "Wire size", awg: "Wire size", length_mm: "Length", via: "Goes along", slack_percent: "Slack", joined_to: "Joined to", kind: "Kind",
  position: "Position", lowest: "Lower limit", highest: "Upper limit", follows: "Moves with", ratio: "Ratio", axis: "Axis", from: "From", to: "To", joint: "Joint", motor: "Motor",
  motors: "Motors", efficiency: "Efficiency", current_limit_a: "Current limit", text: "Text", source: "Source", place: "Place", direction: "Direction", sketch: "Sketch",
  dimension: "Dimension in the sketch", enabled: "On", points: "Holes", repeats: "Repeated step", width: "Width", height: "Height", wall: "Wall", diameter: "Diameter", depth: "Depth",
  radius: "Radius", distance: "Distance", spacing: "Spacing", count: "Count", size: "Size", teeth: "Teeth", module_mm: "Module", pitch: "Chain pitch", roller: "Roller", bore: "Bore",
  angle: "Angle", pressure_angle: "Pressure angle", across_flats: "Across flats", mode: "Operation", symmetric: "Both sides", edges: "Edges", wheel_diameter_mm: "Wheel diameter",
  robot_mass_kg: "Robot mass", friction: "Friction", wheel_base_mm: "Wheel base", track_width_mm: "Track width", cg_height_mm: "Height of the centre of mass",
  spool_diameter_mm: "Spool diameter", load_kg: "Load", travel_mm: "Travel", stages: "Stages", cg_distance_mm: "Distance to the centre of mass", from_deg: "From", to_deg: "To",
  inertia_kg_m2: "Inertia", target_rpm: "Target speed", type: "Kind",
};
const WORD: Record<string, string> = {
  fixed: "Fixed", revolute: "Turning", slider: "Slider", add: "Add", cut: "Cut", intersect: "Intersect", elevator: "Elevator", arm: "Arm", drivetrain: "Drivetrain", flywheel: "Flywheel",
};

function shown(v: Value, d: Detail): string {
  if (v === null) return t("none");
  if (typeof v === "boolean") return v ? t("yes") : t("no");
  const end = d.unit === "mm" ? " mm" : d.unit === "deg" ? "°" : d.field.endsWith("_kg") ? " kg" : d.field.endsWith("_a") ? " A" : "";
  if (typeof v === "number") return `${d.field === "season" ? v : number(v, Math.abs(v) < 1 ? 3 : 2)}${end}`;
  const text = v.length > 90 ? `${v.slice(0, 90)}…` : v;
  return ["kind", "mode", "type"].includes(d.field) ? t(WORD[v] ?? v) : text + (d.unit && end);
}

export function sentence(d: Detail): string {
  const before = d.step ? `${d.step}: ` : "";
  if (d.field === "moved") return t("moved by {0}", shown(d.to, d));
  if (d.field === "turned") return t("turned by {0}", shown(d.to, d));
  if (d.field === "step_added") return t("new step: {0}", String(d.to));
  if (d.field === "step_removed") return t("step removed: {0}", String(d.from));
  if (d.field === "step_order") return t("other order of the steps");
  const name = FIELD[d.field] ? t(FIELD[d.field]!) : d.field.replaceAll("_", " ");
  if (d.from === null && d.to === null) return `${before}${t("{0} changed", name)}`;
  return `${before}${name}: ${shown(d.from, d)} → ${shown(d.to, d)}`;
}

/** Shows a comparison in the view. `back` opens the window again from which it came. */
export function look(c: Comparison, title: string, back: Store["dialog"]) {
  set({ dialog: null, preview: { document: c.document, scene: c.scene, look: { title, back, tint: c.marks.map((m) => (m ? COLOR[m] : SAME)) } } });
}

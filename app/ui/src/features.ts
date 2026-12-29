/** What the window knows about each kind of step: its name, its fields and a new one */
import type { Face, Feature, Frame, Part, Solid, V3 } from "./types";

export type FieldSpec =
  | { kind: "mm" | "deg" | "count" | "plain"; at: string; name: string; min?: number; max?: number; empty?: boolean }
  | { kind: "choice"; at: string; name: string; options: [string, string][] }
  | { kind: "text"; at: string; name: string }
  | { kind: "frame" | "mode" | "bore" | "axis" | "step" | "edges" | "point" | "flag" | "holes" | "sketch"; at: string; name: string };

const mm = (at: string, name: string, min = 0.001): FieldSpec => ({ kind: "mm", at, name, min });
const frame: FieldSpec = { kind: "frame", at: "frame", name: "Position" };
const mode: FieldSpec = { kind: "mode", at: "mode", name: "Operation" };
const bore: FieldSpec = { kind: "bore", at: "bore", name: "Bore" };
const step: FieldSpec = { kind: "step", at: "feature", name: "Step" };

export const KINDS: Record<string, { name: string; fields: FieldSpec[] }> = {
  box: { name: "Box", fields: [mm("size.0", "Length X"), mm("size.1", "Width Y"), mm("size.2", "Height Z"), mode, frame] },
  tube: { name: "Tube", fields: [mm("width", "Width"), mm("height", "Height"), mm("wall", "Wall"), mm("length", "Length"), frame] },
  cylinder: { name: "Cylinder", fields: [mm("diameter", "Diameter"), mm("length", "Length"), bore, mode, frame] },
  hex_shaft: { name: "Hex shaft", fields: [mm("across_flats", "Across flats"), mm("length", "Length"), bore, frame] },
  extrude: { name: "Extrude", fields: [{ kind: "sketch", at: "sketch", name: "Sketch" }, mm("depth", "Depth"), { kind: "flag", at: "symmetric", name: "Both sides" }, mode, frame] },
  revolve: { name: "Revolve", fields: [{ kind: "sketch", at: "sketch", name: "Sketch" }, { kind: "deg", at: "angle", name: "Angle", min: 0.1, max: 360 }, mode, frame] },
  hole: { name: "Hole", fields: [mm("diameter", "Diameter"), { kind: "mm", at: "depth", name: "Depth", min: 0.001, empty: true }, { kind: "holes", at: "points", name: "Centres" }, frame] },
  fillet: { name: "Fillet", fields: [mm("radius", "Radius"), { kind: "edges", at: "edges", name: "Edges" }] },
  chamfer: { name: "Chamfer", fields: [mm("distance", "Distance"), { kind: "edges", at: "edges", name: "Edges" }] },
  linear_pattern: { name: "Linear pattern", fields: [step, { kind: "axis", at: "direction", name: "Direction" }, mm("spacing", "Spacing"), { kind: "count", at: "count", name: "Count", min: 2, max: 500 }] },
  circular_pattern: { name: "Circular pattern", fields: [step, { kind: "axis", at: "axis", name: "Axis" }, { kind: "point", at: "center", name: "Centre" }, { kind: "count", at: "count", name: "Count", min: 2, max: 500 }, { kind: "deg", at: "angle", name: "Angle", min: 0.1, max: 360 }] },
  mirror: { name: "Mirror", fields: [step, { kind: "axis", at: "normal", name: "Normal" }, { kind: "point", at: "center", name: "Centre" }] },
  gear: { name: "Gear", fields: [{ kind: "count", at: "teeth", name: "Teeth", min: 6, max: 400 }, { kind: "plain", at: "module_mm", name: "Module", min: 0.1 }, mm("width", "Width"), { kind: "deg", at: "pressure_angle", name: "Pressure angle", min: 10, max: 30 }, { kind: "mm", at: "backlash", name: "Play between the teeth", min: 0 }, bore, frame] },
  pulley: { name: "Belt pulley", fields: [
    { kind: "count", at: "teeth", name: "Teeth", min: 10, max: 400 }, { kind: "choice", at: "profile", name: "Belt", options: [["htd5m", "HTD 5 mm"], ["htd3m", "HTD 3 mm"], ["gt2_3m", "GT2, 3 mm"], ["gt2_2m", "GT2, 2 mm"]] },
    mm("width", "Width"), { kind: "mm", at: "clearance", name: "Extra width of the grooves", min: 0 }, bore, frame,
  ] },
  text: { name: "Text", fields: [{ kind: "text", at: "text", name: "Text" }, mm("height", "Height of the letters"), mm("depth", "Depth"), mode, frame] },
  sprocket: { name: "Sprocket", fields: [{ kind: "count", at: "teeth", name: "Teeth", min: 7, max: 200 }, mm("pitch", "Chain pitch"), mm("roller", "Roller"), mm("width", "Width"), bore, frame] },
  step: { name: "STEP file", fields: [] },
};

export const read = (o: any, path: string) => path.split(".").reduce((x, k) => x?.[k], o);

/** A copy with one other value */
export function write<T>(o: T, path: string, value: unknown): T {
  const copy = structuredClone(o) as any;
  const keys = path.split(".");
  const last = keys.pop()!;
  keys.reduce((x, k) => x[k], copy)[last] = value;
  return copy;
}

export const BASE: Frame = { origin: [0, 0, 0], z: [0, 0, 1], x: [1, 0, 0] };
export const onFace = (f: Face): Frame => ({ origin: f.center, z: f.surface === "plane" ? f.normal : f.axis, x: f.x });
/** The same form as in the core: 48 bits of time and 80 random bits in base 32 */
export function newId() {
  let n = BigInt(Date.now());
  for (const b of crypto.getRandomValues(new Uint8Array(10))) n = (n << 8n) | BigInt(b);
  return Array.from({ length: 26 }, (_, i) => "0123456789ABCDEFGHJKMNPQRSTVWXYZ"[Number((n >> BigInt(125 - 5 * i)) & 31n)]).join("");
}

/** The top of a part, for a step without a chosen face */
const top = (solid?: Solid): Frame =>
  solid ? { ...BASE, origin: [(solid.low[0] + solid.high[0]) / 2, (solid.low[1] + solid.high[1]) / 2, solid.high[2]] } : BASE;

export function rectangle(w: number, h: number) {
  const point = (id: number, x: number, y: number) => ({ id, x, y });
  const line = (id: number, a: number, b: number) => ({ id, type: "line", a, b });
  return {
    points: [point(1, -w / 2, -h / 2), point(2, w / 2, -h / 2), point(3, w / 2, h / 2), point(4, -w / 2, h / 2)],
    curves: [line(5, 1, 2), line(6, 2, 3), line(7, 3, 4), line(8, 4, 1)],
    constraints: [
      { id: 9, type: "horizontal", line: 5 }, { id: 10, type: "vertical", line: 6 }, { id: 11, type: "horizontal", line: 7 },
      { id: 12, type: "vertical", line: 8 }, { id: 13, type: "length", line: 5, value: w }, { id: 14, type: "length", line: 6, value: h },
      { id: 15, type: "fixed", a: 1, x: -w / 2, y: -h / 2 },
    ],
  };
}

/** A new step with usual sizes. A chosen flat face gives its place. */
export function make(type: string, part?: Part, solid?: Solid, face?: Face, edges?: V3[]): Feature {
  const first = !part?.features.length;
  const frame = face && face.surface !== "other" ? onFace(face) : first ? BASE : top(solid);
  // On a face a new solid goes out of the part
  const base = { id: newId(), name: KINDS[type]!.name, type };
  const last = part?.features.filter((f) => !["fillet", "chamfer", "linear_pattern", "circular_pattern", "mirror", "step"].includes(f.type)).at(-1)?.id;
  const chosen = edges?.length ? { type: "near", points: edges } : { type: "parallel", direction: [0, 0, 1] };
  const none = { shape: "none" };
  switch (type) {
    case "box": return { ...base, frame, size: [50, 30, 10], mode: "add" };
    case "tube": return { ...base, frame, width: 25.4, height: 50.8, wall: 1.5875, length: 300 };
    case "cylinder": return { ...base, frame, diameter: 20, length: 30, bore: none, mode: "add" };
    case "hex_shaft": return { ...base, frame, across_flats: 12.7, length: 200, bore: none };
    case "extrude": return { ...base, frame, sketch: rectangle(60, 40), depth: 6.35, symmetric: false, mode: "add" };
    case "revolve": {
      const sketch = rectangle(20, 40);
      // Beside the axis
      sketch.points.forEach((p) => (p.x += 20));
      Object.assign(sketch.constraints[6]!, { x: 10 });
      return { ...base, frame, sketch, angle: 360, mode: "add" };
    }
    case "hole": return { ...base, frame, points: [[0, 0]], diameter: 5.1, depth: null };
    case "fillet": return { ...base, edges: chosen, radius: 3 };
    case "chamfer": return { ...base, edges: chosen, distance: 1 };
    case "linear_pattern": return { ...base, feature: last, direction: [1, 0, 0], spacing: 12.7, count: 3 };
    case "circular_pattern": return { ...base, feature: last, center: solid?.center ?? [0, 0, 0], axis: [0, 0, 1], count: 6, angle: 360 };
    case "mirror": return { ...base, feature: last, center: solid?.center ?? [0, 0, 0], normal: [1, 0, 0] };
    case "gear": return { ...base, frame, teeth: 24, module_mm: 1.27, width: 12.7, pressure_angle: 20, bore: { shape: "hex", across_flats: 12.7 } };
    case "pulley": return { ...base, frame, teeth: 24, profile: "htd5m", width: 16, bore: { shape: "hex", across_flats: 12.7 } };
    case "text": return { ...base, frame, text: "FRC", height: 20, depth: 2, mode: "add" };
    default: return { ...base, frame, teeth: 16, pitch: 6.35, roller: 3.302, width: 2.8, bore: { shape: "hex", across_flats: 12.7 } };
  }
}

/** Names and units of the numbers of a component */
import { number, t } from "./i18n";

const UNITS: [string, string][] = [
  ["DegPerMinMoving", "°/min"], ["KgPerM", "kg/m"], ["DegPerS", "°/s"], ["MOhm", "mΩ"], ["PercentAt100Psi", "%"], ["CfmAt0Psi", "cfm"],
  ["Mm", "mm"], ["Nm", "N·m"], ["Rpm", "rpm"], ["Deg", "°"], ["Psi", "psi"], ["Kg", "kg"], ["Ah", "Ah"], ["A", "A"], ["V", "V"], ["W", "W"], ["M", "m"], ["S", "s"],
];

/** "freeCurrentA" and "free_current_a" are both "Free current" in A */
export function specName(key: string): [string, string] {
  const k = key.replace(/_([a-z0-9])/g, (_, c: string) => c.toUpperCase());
  const unit = UNITS.find(([end]) => k.endsWith(end) && !k.endsWith("ShoreA") && /[a-z0-9]$/.test(k.slice(0, -end.length)));
  const plain = (unit ? k.slice(0, -unit[0].length) : k).replace(/([a-z0-9])([A-Z])/g, "$1 $2").replace(/([a-z])(\d)/g, "$1 $2").toLowerCase();
  const name = plain.replace(/durometer shore a$/, "hardness (Shore A)").replace(/ (\d) stage$/, ", stage $1").replace("x60 x44", "X60 and X44").replace("falcon", "Falcon").replace("fov", "field of view").replace(/\b(can|dio|io|neo)\b/g, (x) => x.toUpperCase()).replace(/\bi 2 ?c\b/i, "I2C");
  return [t(name[0]!.toUpperCase() + name.slice(1)), unit?.[1] ?? ""];
}

const word = (v: unknown): string => (typeof v === "number" ? number(v, 4) : typeof v === "boolean" ? (v ? t("yes") : t("no")) : /\d/.test(String(v)) ? String(v) : t(String(v).replaceAll("_", " ")));

type Circle = { circleMm: number; anglesDeg: number[]; thread?: string; threadDiameterMm: number; depthMm?: number };
/** Holes on a circle as a drawing says it: 4 × M4x0.7 ↧ 8 mm, Ø 22.627 mm */
const circle = (c: Circle) => `${c.anglesDeg.length} × ${c.thread ?? `Ø ${number(c.threadDiameterMm)}`}${c.depthMm ? ` ↧ ${number(c.depthMm)} mm` : ""}, Ø ${number(c.circleMm, 3)} mm`;

export function specValue(v: unknown, unit: string): string {
  const all = Array.isArray(v) ? v.map((x) => (x && typeof x === "object" ? `${x.name}: ${word(x.ratio)}` : word(x))).join(", ")
    : v && typeof v === "object" && "circleMm" in v ? circle(v as Circle)
    : v && typeof v === "object" ? Object.entries(v).map(([k, x]) => `${k} ${word(x)}`).join(", ") : word(v);
  return unit ? `${all}${unit === "°" || unit === "%" ? "" : " "}${unit}` : all;
}

/** Each literal text of the window has a Turkish translation. Run: node --test tests/ui/texts.test.mjs */
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";

test("no translation is missing", () => {
  const dir = join(import.meta.dirname, "../../app/ui/src");
  const tr = JSON.parse(readFileSync(join(dir, "tr.json")));
  const texts = readdirSync(dir).filter((f) => /\.tsx?$/.test(f)).flatMap((f) => [...readFileSync(join(dir, f), "utf8").matchAll(/\bt\("((?:[^"\\]|\\.)+)"/g)].map((m) => m[1]));
  assert.ok(texts.length > 200);
  // Tables of texts, and texts that come from the checks
  const tables = ["Works.tsx", "Rules.tsx", "Together.tsx", "Motion.tsx", "Targets.tsx", "FrameStrength.tsx", "Bottom.tsx"].flatMap((f) => [...readFileSync(join(dir, f), "utf8").matchAll(/^const (?:TEXTS|CHECKS|NAMES|KINDS|METALS|FINDINGS)\b.*?(?:^};|\];)$/gms)].flatMap((m) => [...m[0].matchAll(/[[,:] ?"((?:[^"\\]|\\.)+)"/g)].map((x) => x[1])));
  const works = ["works", "motion"].map((f) => readFileSync(join(dir, `../../../crates/frc-engine/src/${f}.rs`), "utf8")).join("");
  const limits = [...works.matchAll(/thumb\("\w+", "([^"]+)"|\b(?:name|basis|THUMB: &str|label): "([^"]+)"(?!\.into)/g)].map((m) => m[1] ?? m[2]);
  assert.ok(tables.length > 90 && limits.length > 20, `${tables.length} ${limits.length}`);
  const places = JSON.parse(readFileSync(join(dir, "../../../data/seasons/targets.json"))).flatMap((y) => y.targets.flatMap((x) => [x.name, x.note]));
  const faults = ["plate", "frame"].flatMap((f) => [...readFileSync(join(dir, `../../../crates/frc-engine/src/${f}.rs`), "utf8").matchAll(/(?:ok_or|Err)\("([^"]+)"/g)].map((m) => m[1]));
  assert.ok(faults.length > 15, `${faults.length}`);
  texts.push(...faults, ...tables, ...limits, ...places);
  assert.deepEqual([...new Set(texts.filter((x) => !tr[x] && !["reach", "over", "under", "aluminium_7075", "aluminium_6061", "steel", "titanium"].includes(x)))], []);
});

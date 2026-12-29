/**
 * Compares projects of the old application here and there. It needs files that are not in this repository:
 * node tests/ui/legacy.mjs <directory with NAME.json and NAME.dump.json of legacy-old.mts> [data directory with parts.json] [NAME ...]
 */
import { cpSync, existsSync, readdirSync, readFileSync, symlinkSync } from "node:fs";
import { join, resolve } from "node:path";
import { temporary } from "./browser.mjs";
import { server } from "./server.mjs";

const [from, parts, ...wanted] = process.argv.slice(2);
if (!from || !existsSync(from)) {
  console.log("no projects of the old application here; nothing was compared");
  process.exit(0);
}
const data = temporary("frc-legacy-");
if (parts && existsSync(join(parts, "parts.json"))) {
  cpSync(join(parts, "parts.json"), join(data, "parts.json"));
  symlinkSync(resolve(parts, "assets"), join(data, "assets"));
}
const s = await server(data);
const read = (f) => JSON.parse(readFileSync(join(from, f)));
const at = (m, [x, y, z]) => [0, 1, 2].map((i) => m[i] * x + m[4 + i] * y + m[8 + i] * z + m[12 + i]);
/** From the coordinates of the robot to the ones of the matrix */
const back = (m, p) => [0, 1, 2].map((i) => [0, 1, 2].reduce((v, k) => v + m[4 * i + k] * (p[k] - m[12 + k]), 0));
const corners = ({ low, high }) => [...Array(8).keys()].map((i) => [0, 1, 2].map((k) => ((i >> k) & 1 ? high[k] : low[k])));
/** The front of an opened old robot is at +X; here it goes back to -Y */
const old_way = (l) => ({ ...l, matrix: l.matrix.map((v, i, m) => (i % 4 === 0 ? m[i + 1] : i % 4 === 1 ? -m[i - 1] : v)) });
const boxOf = (points) => ({ min: [0, 1, 2].map((k) => Math.min(...points.map((p) => p[k]))), max: [0, 1, 2].map((k) => Math.max(...points.map((p) => p[k]))) });
const far = (a, b) => Math.hypot(...a.map((v, i) => v - b[i]));
const boxError = (a, b) => Math.max(...[...a.min, ...a.max].map((v, i) => Math.abs(v - [...b.min, ...b.max][i])));
const one = (v) => v.toFixed(2);
const solids = new Map();
async function solid(key) {
  if (!key) return null;
  if (!solids.has(key)) {
    const d = await s.call("body", { key });
    const { solid: found, error } = JSON.parse(new TextDecoder().decode(new Uint8Array(d, 4, new DataView(d).getUint32(0, true))));
    solids.set(key, found ?? { error });
  }
  return solids.get(key);
}
/** Differences of one kind, the largest first */
function show(title, list, unit = "mm") {
  if (!list.length) return;
  const groups = new Map();
  for (const x of list) groups.set(x.what, [...(groups.get(x.what) ?? []), x.by]);
  console.log(`  ${title}: ${list.length}`);
  for (const [what, by] of [...groups].sort((a, b) => Math.max(...b[1]) - Math.max(...a[1])).slice(0, 25)) console.log(`    ${what} x${by.length}: ${one(Math.min(...by))} to ${one(Math.max(...by))} ${unit}`);
}

const names = readdirSync(from).filter((f) => f.endsWith(".dump.json")).map((f) => f.slice(0, -10)).filter((n) => !wanted.length || wanted.includes(n));
let failed = 0;
for (const n of names) {
  const old = read(`${n}.dump.json`);
  let opened;
  const started = performance.now();
  try {
    opened = await s.call("open", { path: resolve(from, `${n}.json`) });
  } catch (e) {
    (failed++, console.log(`${n}: ${e.message ?? e}`));
    continue;
  }
  const ms = performance.now() - started;
  const { places, moves, notes } = opened.legacy;
  const scene = await s.call("scene");
  const leaves = new Map(scene.leaves.map((l) => [l.path.join(), old_way(l)]));
  const masses = [], library = new Map((await s.call("library")).map((c) => [c.id, c])), density = new Map((await s.call("materials")).map((m) => [m.key, m.density]));
  const madeOf = new Map(opened.state.document.parts.map((p) => [p.id, p]));
  let grams = 0;
  const missing = [], boxes = [], middles = [], errors = [], ours = [], known = new Set();
  for (const p of old.parts) {
    const leaf = places[p.id] && leaves.get(places[p.id].join());
    if (!leaf) { missing.push({ what: p.name, by: 0 }); continue; }
    known.add(leaf);
    const shape = scene.shapes[leaf.shape];
    const body = await solid(shape.key);
    const what = p.name.replace(/ \d+$/, "") + (p.kind === "library" ? ` (${p.item})` : "");
    if (!body || body.error) { errors.push({ what: `${what}: ${body?.error ?? "no shape here"}`, by: 0 }); continue; }
    const part = madeOf.get(shape.origin.part);
    const weight = part ? part.massKg ?? part.mass_kg ?? density.get(part.material) * body.volume * 1e-9 : library.get(shape.origin.component)?.massKg;
    if (weight) grams += weight * 1000;
    if ((weight == null || Number.isNaN(weight)) !== (p.grams == null) || Math.abs(weight * 1000 - p.grams) > 0.005 * p.grams) masses.push({ what: `${what}: ${p.grams && one(p.grams)} g there, ${weight && one(weight * 1000)} g here`, by: Math.abs((weight || 0) * 1000 - p.grams) });
    const box = boxOf(corners(body).map((c) => at(leaf.matrix, c)));
    ours.push(box);
    const middle = (b) => b.min.map((v, i) => (v + b.max[i]) / 2);
    const [d, m] = [boxError(p.box, box), far(middle(p.box), middle(box))];
    if (d > 0.05) boxes.push({ what: `${what} [${p.kind}]`, by: d });
    if (m > 0.05) middles.push({ what: `${what} [${p.kind}]`, by: m });
  }
  const all = boxOf(ours.flatMap((b) => [b.min, b.max]));
  const oldAll = boxOf(old.parts.flatMap((p) => [p.box.min, p.box.max]));
  const mass = (await s.call("analysis")).mass;
  const others = [...leaves.values()].filter((l) => !known.has(l));
  console.log(`\n${n}: ${old.parts.length} parts there, ${known.size} here, opened in ${ms.toFixed(0)} ms, scene ${scene.leaves.length} items of ${scene.shapes.length} shapes`);
  console.log(`  box there ${[...oldAll.min, ...oldAll.max].map(one)}\n  box here  ${[...all.min, ...all.max].map(one)}`);
  console.log(`  mass there ${one(old.mass.grams / 1000)} kg (parts ${one(old.mass.parts / 1000)}, screws ${one(old.mass.fasteners / 1000)}, unknown ${old.mass.unknown.length}), here ${one(mass.mass_kg)} kg, unknown ${mass.unknown.length}`);
  console.log(`  mass of the parts without screws here ${one(grams / 1000)} kg`);
  show("other mass", masses, "g");
  show("not here", missing);
  show("no body", errors);
  show("other box", boxes);
  show("other middle", middles);

  // Screws and nuts: the place of the head and of the lower side of the nut
  const spots = others.map((l) => ({ p: l.matrix.slice(12, 15), z: l.matrix.slice(8, 11), name: l.name }));
  const nearest = (p, z) => spots.reduce((b, x) => { const by = far(p, x.p) + (far(z, x.z) > 0.01 ? 1000 : 0); return by < b.by ? { by, x } : b; }, { by: Infinity });
  const heads = [], nuts = [];
  for (const w of old.screws) {
    const h = nearest(w.head, w.dir.map((v) => -v));
    if (h.by > 0.01) heads.push({ what: `${h.by > 20 ? "no screw" : "screw"} ${w.between}`, by: h.by });
    if (w.hasNut) { const u = nearest(w.nut, w.dir); if (u.by > 0.01) nuts.push({ what: `${u.by > 20 ? "no nut" : "nut"} ${w.between}`, by: u.by }); }
  }
  console.log(`  screws there ${old.screws.length} + ${old.screws.filter((w) => w.hasNut).length} nuts, here ${others.length} items`);
  show("other place of a screw", heads);
  show("other place of a nut", nuts);

  // All movements at 40 % of their range
  console.log(`  movements there ${old.motions}, here ${Object.keys(moves).length}, closed loops there ${old.loops.length}`);
  if (old.moved && old.motions) {
    const values = Object.fromEntries(Object.entries(old.vars).filter(([k]) => moves[k]).map(([k, v]) => [moves[k], v]));
    const moved = new Map((await s.call("scene", { values })).leaves.map((l) => [l.path.join(), old_way(l)]));
    const wrong = [];
    let most = 0;
    for (const p of old.parts) {
      const rest = leaves.get(places[p.id]?.join());
      if (!rest) continue;
      const point = p.box.min, { R, t } = old.moved[p.id];
      const there = R.map((r, i) => r[0] * point[0] + r[1] * point[1] + r[2] * point[2] + t[i]);
      const by = far(there, at(moved.get(rest.path.join()).matrix, back(rest.matrix, point)));
      most = Math.max(most, far(there, point));
      if (by > 0.05) wrong.push({ what: p.name, by });
    }
    console.log(`  largest movement ${one(most)} mm`);
    show("other place after the movement", wrong);
  }
  console.log(`  notes ${notes.map((x) => `${x.what} ${x.count}${x.names.length ? ` (${x.names.slice(0, 4).join("; ")})` : ""}`).join(", ")}`);
}

if (existsSync(join(from, "kinds.solids.json")) && (!wanted.length || wanted.includes("kinds"))) {
  const old = read("kinds.solids.json");
  const { legacy } = await s.call("open", { path: resolve(from, "kinds.json") });
  const scene = await s.call("scene");
  const leaves = new Map(scene.leaves.map((l) => [l.path.join(), old_way(l)]));
  console.log(`\none part of each kind: ${old.length}`);
  for (const p of old) {
    const leaf = leaves.get(legacy.places[p.id]?.join());
    const body = leaf && (await solid(scene.shapes[leaf.shape].key));
    if (!body || body.error) { (failed++, console.log(`  ${p.name}: ${body?.error ?? "not here"}`)); continue; }
    const volume = Math.abs(body.volume / p.volume - 1) * 100;
    const square = Math.max(...leaf.matrix.slice(0, 3).map(Math.abs)) > 0.999999;
    const box = square ? boxError(p.box, boxOf(corners(body).map((c) => at(leaf.matrix, c)))) : 0;
    const center = far(p.center, body.center);
    if (volume > 0.02 || box > 0.02 || center > 0.02) console.log(`  ${p.name}: volume ${one(volume)} %, box ${one(box)} mm, centre of mass ${one(center)} mm (${one(p.volume)} there, ${one(body.volume)} here)  ${JSON.stringify(p.over ?? "")}`);
  }
}
s.stop();
process.exit(failed ? 1 : 0);

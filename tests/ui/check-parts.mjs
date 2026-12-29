// Checks every file of a maker: node tests/ui/check-parts.mjs <data directory> [catalog.json of the older application]
// Each one must open, have a body with the size of its envelope and stand at its place. The files are read, never changed.
import { cpSync, readFileSync, symlinkSync } from "node:fs";
import { join } from "node:path";
import { temporary } from "./browser.mjs";
import { server } from "./server.mjs";

const [parts, list] = process.argv.slice(2);
const data = temporary("frc-check-");
cpSync(join(parts, "parts.json"), join(data, "parts.json"));
symlinkSync(join(parts, "assets"), join(data, "assets"));
const s = await server(data);
await s.call("new", { name: "Parts" });
const library = await s.call("library");
const all = library.filter((c) => c.cad);
const bad = [], say = (id, text) => bad.push(`${id}: ${text}`);
const near = (a, b, by) => Math.abs(a - b) <= by;
let colours = 0, points = 0;
for (let from = 0; from < all.length; from += 40) {
  const some = all.slice(from, from + 40);
  await s.call("new", { name: "Parts" });
  const top = (await s.call("state")).document.root;
  await s.call("run", { command: { do: "batch", label: "Parts", commands: some.map((c, i) => ({ do: "put_instance", assembly: top, instance: { name: c.id, source: { type: "component", key: c.id }, transform: { at: [i * 2000, 0, 0], rotation: [0, 0, 0, 1] } } })) } });
  const scene = await s.call("scene");
  const heads = new Map();
  for (const shape of scene.shapes) {
    const raw = await s.call("body", { key: shape.key });
    heads.set(shape.origin.component, JSON.parse(new TextDecoder().decode(new Uint8Array(raw, 4, new DataView(raw).getUint32(0, true)))));
  }
  const snap = await s.call("snap_points", { moving: [] });
  const size = new DataView(snap).getUint32(0, true);
  const head = JSON.parse(new TextDecoder().decode(new Uint8Array(snap, 4, size)));
  const numbers = new Float32Array(snap.slice(4 + size));
  const mounts = some.map(() => []);
  for (let i = 0; i < head.mounts[0] + head.mounts[1]; i++) {
    const m = numbers.subarray(head.leaves * 6 + i * 13);
    mounts[m[12]].push({ kind: m[0], size: m[1], at: [m[2] - 2000 * m[12], m[3], m[4]], z: [m[5], m[6], m[7]], depth: m[11] });
  }
  some.forEach((c, i) => {
    const h = heads.get(c.id);
    if (!h?.solid) return say(c.id, h?.error ?? "no shape");
    const { low, high, triangles, faces, volume } = h.solid;
    if (!triangles || !faces.length) return say(c.id, "no body");
    const got = low.map((v, k) => high[k] - v);
    if (c.status === "local" && c.envelopeMm && got.some((v, k) => !near(v, c.envelopeMm[k], 0.5))) say(c.id, `size ${got.map((v) => v.toFixed(1))}, envelope ${c.envelopeMm}`);
    // For a component of the application the documented envelope can leave out a shaft, so only the order is looked at
    if (c.status !== "local" && c.envelopeMm) { const [a, b] = [got, c.envelopeMm].map((v) => Math.cbrt(v[0] * v[1] * v[2])); if (a / b > 1.6 || a / b < 0.6) say(c.id, `size ${got.map((v) => v.toFixed(1))}, documented ${c.envelopeMm}`); }
    if (!(volume > 0)) say(c.id, `volume ${volume}`);
    if (!["motor", "swerve_module"].includes(c.category) && !near(low[2], 0, 0.6)) say(c.id, `stands at ${low[2].toFixed(2)}`);
    // A belt or a chain lies on its pulleys and has no own axis
    if (/belt|kayış|zincir \(|chain/i.test(c.name) && !/dişli|sprocket/i.test(c.name)) return;
    if (["wheel", "bearing", "shaft", "power_transmission"].includes(c.category)) {
      if (!mounts[i].some((m) => Math.hypot(m.at[0], m.at[1]) < 0.3 && Math.abs(m.z[2]) > 0.999)) say(c.id, `${c.category} without a bore or a shaft on its axis`);
    }
    if (new Set(faces.map((f) => f.color)).size > 1 || faces.some((f) => f.color)) colours++;
    if (mounts[i].length) points++; else say(c.id, "no connection point");
  });
}
console.log(`${all.length} files checked, ${colours} with colours of the maker, ${points} with connection points`);
if (list) {
  const old = JSON.parse(readFileSync(list, "utf8"));
  const names = new Map([...library].sort((a, b) => !!a.cad - !!b.cad).flatMap((c) => [c.id, c.partNumber, ...(c.aliases ?? [])].filter(Boolean).map((n) => [n, c])));
  const lost = old.filter((e) => !names.get(e.id)?.cad);
  console.log(`${old.length} entries of the older application, ${old.length - lost.length} found with their file`, lost.map((e) => e.id));
}
console.log(bad.join("\n"));
s.stop();
process.exit(0);

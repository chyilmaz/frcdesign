// Pictures of components with the files of makers: node tests/ui/show.mjs <data directory or -> <picture directory> [part of id ...]
// With - they are the ones that the application draws itself.
import { cpSync, symlinkSync } from "node:fs";
import { join } from "node:path";
import { browser, temporary, wait } from "./browser.mjs";
import { server } from "./server.mjs";

const [parts, out, ...wanted] = process.argv.slice(2);
const data = temporary("frc-show-");
const own = parts === "-";
if (!own) {
  cpSync(join(parts, "parts.json"), join(data, "parts.json"));
  symlinkSync(join(parts, "assets"), join(data, "assets"));
}
const s = await server(data);
await s.call("set_settings", { settings: { ...(await s.call("settings")).settings, welcomed: true, language: "en" } });
await s.call("new", { name: "Parts", season: 2026 });
const all = (await s.call("library")).filter((c) => (own ? c.shape : c.cad) && (!wanted.length || wanted.some((w) => c.id.toLowerCase().includes(w.toLowerCase()))));
const root = (await s.call("state")).document.root;
const columns = Math.ceil(Math.sqrt(all.length * 1.6));
const step = Number(process.env.STEP ?? 220);
const commands = all.map((c, i) => ({ do: "put_instance", assembly: root, instance: { name: c.id, source: { type: "component", key: c.id }, transform: { at: [(i % columns) * step, -Math.floor(i / columns) * step, 0], rotation: [0, 0, 0, 1] } } }));
await s.call("run", { command: { do: "batch", label: "Parts", commands } });
console.log(all.map((c, i) => `${Math.floor(i / columns)},${i % columns} ${c.id} ${c.envelopeMm}`).join("\n"));
const b = await browser(s.url);
await b.until("document.documentElement.dataset.ready !== undefined");
await wait(1500);
for (const [name, from] of [["front", [-0.6, -1.3, 0.8]], ["low", [0.5, -1, -0.6]]]) {
  await b.js(`view.fit(${JSON.stringify(from)})`);
  await wait(900);
  await b.shot(`${out}/show-${name}.png`);
}
console.log(await b.js("JSON.stringify(view.about())"), b.problems);
await b.close();
s.stop();
process.exit(0);

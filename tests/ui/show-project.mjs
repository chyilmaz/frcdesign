// Pictures of a project with the files of makers: node tests/ui/show-project.mjs <data directory> <picture directory> <project file> [name]
import { cpSync, mkdirSync, mkdtempSync, symlinkSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";
import { browser, wait } from "./browser.mjs";
import { server } from "./server.mjs";

const [parts, out, file, name = basename(file).replace(/\.\w+$/, "")] = process.argv.slice(2);
mkdirSync(out, { recursive: true });
const data = mkdtempSync(join(tmpdir(), "frc-show-"));
cpSync(join(parts, "parts.json"), join(data, "parts.json"));
symlinkSync(resolve(parts, "assets"), join(data, "assets"));
const s = await server(data);
await s.call("set_settings", { settings: { ...(await s.call("settings")).settings, welcomed: true, language: process.env.LANGUAGE ?? "en" } });
const start = performance.now();
await s.call("open", { path: resolve(file) });
console.log(`opened in ${(performance.now() - start).toFixed(0)} ms`);
const shown = performance.now();
const b = await browser(s.url);
await b.until("document.documentElement.dataset.ready !== undefined", 120000);
await b.until("view.data.leaves.length > 0 && [...view.batches].length > 0", 120000);
console.log(`window with the drawing after ${(performance.now() - shown).toFixed(0)} ms, with the start of the browser`);
await wait(4000);
await b.shot(join(out, `${name}-notes.png`));
await b.js(`document.querySelector("dialog footer .main")?.click()`);
for (const [view, from] of [["front", [-0.6, -1.3, 0.8]], ["back", [0.8, 1.2, 0.5]], ["low", [0.5, -1, -0.6]], ["side", [1, 0, 0.05]], ["top", [0.01, -0.01, 1]]]) {
  await b.js(`view.fit(${JSON.stringify(from)})`);
  await wait(1200);
  await b.shot(join(out, `${name}-${view}.png`));
}
console.log(await b.js("JSON.stringify(view.about())"), b.problems);
await b.close();
s.stop();
process.exit(0);

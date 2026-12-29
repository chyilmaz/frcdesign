/** Pictures while working on the window: look.mjs <directory for pictures> [data directory with parts] */
import { cpSync, mkdtempSync, symlinkSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { browser, wait } from "./browser.mjs";
import { large, small } from "./robots.mjs";
import { server } from "./server.mjs";
const [out, parts] = process.argv.slice(2);
const data = mkdtempSync(join(tmpdir(), "frc-look-"));
if (parts) (cpSync(join(parts, "parts.json"), join(data, "parts.json")), symlinkSync(join(parts, "assets"), join(data, "assets")));
const s = await server(data);
await s.call("set_settings", { settings: { ...(await s.call("settings")).settings, welcomed: true, language: "en", theme: process.env.THEME ?? "" } });
await (process.env.ROBOT === "large" ? large : small)(s.call, "Look");
const b = await browser(s.url);
await b.until("document.documentElement.dataset.ready !== undefined");
await wait(1200);
for (const [name, from] of [["a", [-1, -1.3, 0.9]], ["b", [1, -0.5, 0.25]]]) {
  await b.js(`view.fit(${JSON.stringify(from)})`);
  await wait(900);
  await b.shot(join(out, `look-${name}.png`));
}
let t = performance.now();
const o = await s.call("overlaps");
console.log("overlaps", (performance.now() - t) | 0, "ms", o.compared, o.undecided, o.pairs.slice(0, 12).map((p) => `${p.names.join(" + ")} ${p.volume_mm3 | 0}`));
t = performance.now();
await s.call("analysis");
console.log("analysis", (performance.now() - t) | 0, "ms");
t = performance.now();
console.log("step", await s.call("export", { format: "step", path: join(data, "x.step") }), (performance.now() - t) | 0, "ms");
console.log(await b.js("view.about()"), b.problems);
await b.close();
s.stop();
process.exit(0);

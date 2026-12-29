/** Times on a weak computer: slow.mjs <processor slowed down n times> [data directory with parts]. FLAGS has more flags for Chrome,
 *  for example "--disable-gpu" for a computer without a graphics card. Start it with `taskpolicy -b` to slow the core down too. */
import { cpSync, symlinkSync } from "node:fs";
import { join } from "node:path";
import { browser, temporary, wait } from "./browser.mjs";
import { large } from "./robots.mjs";
import { server } from "./server.mjs";

const [slower = "4", parts] = process.argv.slice(2);
const flags = (process.env.FLAGS ?? "").split(" ").filter(Boolean);
const data = temporary("frc-slow-");
if (parts) (cpSync(join(parts, "parts.json"), join(data, "parts.json")), symlinkSync(join(parts, "assets"), join(data, "assets")));
const s = await server(data);
const time = async (work) => { const t = performance.now(); await work(); return Math.round(performance.now() - t); };
const settings = { ...(await s.call("settings")).settings, welcomed: true, language: "en" };
await s.call("set_settings", { settings });
const result = { slower: +slower, flags, parts: !!parts };
result.make_ms = await time(() => (process.env.FILE ? s.call("open", { path: process.env.FILE }) : large(s.call, "Slow")));
const b = await browser(s.url, { flags, motion: true, scale: +(process.env.SCALE ?? 2) });
await b.send("Emulation.setCPUThrottlingRate", { rate: +slower });
result.open_ms = await time(async () => (await b.js("location.reload()"), await wait(100), await b.until("document.documentElement.dataset.ready !== undefined && view.batches.length > 3", 120000)));
await wait(3000);
const about = await b.js("({ ...view.about(), items: view.data.leaves.length })");
Object.assign(result, about);
for (const quality of ["", "best"]) {
  await b.js(`view.apply({ ...view.look, quality: "${quality}" }, false, 1, true)`);
  await wait(800);
  result[`orbit_${quality || "auto"}`] = await b.js(`new Promise((done) => {
    const times = []; const start = performance.now(); let last = start, k = 0;
    const { position } = view.camera, { target } = view.controls;
    const turn = () => {
      const now = performance.now(); if (k++ > 1) times.push(now - last); last = now;
      if (now - start > 5000) { times.sort((a, b) => a - b); const at = (q) => +times[Math.floor(times.length * q)].toFixed(1);
        return done({ fps: +(1000 / (times.reduce((n, t) => n + t, 0) / times.length)).toFixed(1), middle_ms: at(0.5), p95_ms: at(0.95), ratio: view.renderer.getPixelRatio(), triangles: view.renderer.info.render.triangles, calls: view.renderer.info.render.calls }); }
      const [x, y] = [position.x - target.x, position.y - target.y], a = 0.02;
      position.set(target.x + x * Math.cos(a) - y * Math.sin(a), target.y + x * Math.sin(a) + y * Math.cos(a), position.z);
      view.camera.lookAt(target); view.invalidate(); requestAnimationFrame(turn);
    }; turn(); })`);
  await wait(600);
}
result.rest_ms = await b.js("(() => { const t = performance.now(); view.finish(); view.renderer.getContext().finish(); return Math.round(performance.now() - t); })()");
result.analysis_ms = await time(() => s.call("analysis"));
result.overlaps_ms = await time(() => s.call("overlaps"));
result.step_ms = await time(() => s.call("export", { format: "step", path: join(data, "x.step") }));
result.save_ms = await time(() => s.call("save", { path: join(data, "x.frcdesign") }));
result.problems = b.problems;
console.log(JSON.stringify(result, null, 1));
await b.close();
s.stop();
process.exit(0);

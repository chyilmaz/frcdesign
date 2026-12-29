/** Pictures in a second while a match runs: sim-speed.mjs [seconds] [level …]. Prints JSON. The robot collects and shoots all the time. */
import { loadavg } from "node:os";
import { join } from "node:path";
import { browser, wait } from "./browser.mjs";
import { server } from "./server.mjs";

const seconds = Number(process.argv[2] ?? 12);
const levels = process.argv.slice(3);
const s = await server();
const { settings } = await s.call("settings");
await s.call("set_settings", { settings: { ...settings, welcomed: true, language: "en" } });
await s.call("new", { name: "Sim", season: 2026 });
await s.call("template", { template: { template: "swerve_chassis", length_mm: 700, width_mm: 650, module: "sds-mk4i", motor: "wcp-kraken-x60" } });

for (const level of levels.length ? levels : [""]) for (const [name, flags] of [["vsync", []], ["free", ["--disable-gpu-vsync", "--disable-frame-rate-limit"]]]) {
  if (level) await s.call("set_settings", { settings: { ...settings, welcomed: true, language: "en", sim: { level } } });
  const b = await browser(s.url, { flags, width: 1500, height: 940 });
  await b.until("document.documentElement.dataset.ready !== undefined");
  await b.press("Simulation", ".top");
  await b.until(`document.querySelector(".sim .hud") && document.querySelector(".sim").dataset.mode === "ready"`);
  await b.press("Follow", ".sim .bar");
  await b.press("Start", ".sim .bar");
  await wait(1500);
  await b.js(`performance.clearResourceTimings(); performance.setResourceTimingBufferSize(5000); (() => { window.times = []; let last = performance.now(), f = (t) => (times.push(performance.now() - last), last = performance.now(), requestAnimationFrame(f)); requestAnimationFrame(f); window.from = [simulation.view.frames, simulation.state().t, performance.now()]; })()`);
  // The keys are the ones of a match: shoot with the aim, and drive back and forward
  const hold = ["g", " "].map((k) => b.key(k, { code: k === " " ? "Space" : "KeyG", hold: seconds * 1000 }));
  for (const end = Date.now() + seconds * 1000; Date.now() < end - 1500; ) for (const k of ["w", "s"]) await b.key(k, { code: `Key${k.toUpperCase()}`, hold: 700 });
  await Promise.all(hold);
  const r = await b.js(`(() => { const v = [...times].sort((a, b) => a - b), took = (performance.now() - from[2]) / 1000, i = simulation.view.renderer.info, answers = performance.getEntriesByType('resource').map((e) => e.duration).sort((a, b) => a - b);
    return { pictures: (simulation.view.frames - from[0]) / took, match: (simulation.state().t - from[1]) / took, median_ms: v[v.length >> 1], p95_ms: v[Math.floor(v.length * 0.95)], calls: i.render.calls, triangles: i.render.triangles, answers: answers.length / took, answer_ms: answers[answers.length >> 1], level: simulation.view.level ?? null }; })()`);
  console.log(JSON.stringify({ level, name, load: loadavg()[0], ...Object.fromEntries(Object.entries(r).map(([k, v]) => [k, typeof v === "number" ? +v.toFixed(2) : v])) }));
  if (process.env.SHOTS) await b.shot(join(process.env.SHOTS, `speed-${level || "now"}-${name}.png`));
  await b.close();
}
s.stop();
process.exit(0);

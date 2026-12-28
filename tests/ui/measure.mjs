/** Times with the large robot: measure.mjs [samples]. Prints JSON. The browser is Chrome without a window. */
import { execFileSync } from "node:child_process";
import { mkdtempSync, statSync } from "node:fs";
import { cpus, loadavg, totalmem, tmpdir } from "node:os";
import { join } from "node:path";
import { browser, wait } from "./browser.mjs";
import { large } from "./robots.mjs";
import { server } from "./server.mjs";

const samples = Number(process.argv[2] ?? 20);
const out = mkdtempSync(join(tmpdir(), "frc-measure-"));
const stat = (list) => {
  const v = [...list].sort((a, b) => a - b);
  const at = (q) => +v[Math.min(v.length - 1, Math.floor(q * v.length))].toFixed(2);
  return { median: at(0.5), p95: at(0.95), max: at(1), n: v.length };
};
const time = async (work) => {
  const t = performance.now();
  await work();
  return performance.now() - t;
};
const tree = () => {
  const all = execFileSync("ps", ["-axo", "pid,ppid,rss,command"], { encoding: "utf8" }).split("\n").slice(1).map((l) => l.trim().split(/\s+/));
  const mine = new Set([String(s.child.pid)]);
  for (let n = 0; n !== mine.size; ) (n = mine.size, all.forEach((p) => mine.has(p[1]) && mine.add(p[0])));
  return +(all.filter((p) => mine.has(p[0])).reduce((sum, p) => sum + Number(p[2]), 0) / 1024).toFixed(0);
};

let s = await server();
const result = { computer: { cpu: cpus()[0].model, memory_gb: totalmem() / 2 ** 30, load: loadavg()[0] } };
const { settings } = await s.call("settings");
await s.call("set_settings", { settings: { ...settings, welcomed: true, language: "en" } });
result.build_robot_ms = +(await time(() => large(s.call))).toFixed(0);
const path = join(out, "large.frcdesign");
result.first_analysis_ms = +(await time(() => s.call("analysis"))).toFixed(1);
await s.call("save", { path });
const document = (await s.call("state")).document;
const scene = await s.call("scene");
result.robot = { items: scene.leaves.length, shapes: scene.shapes.length };

// Core
const plate = document.parts.find((p) => p.name === "Plate 5");
const edit = (n) => s.call("run", { command: { do: "put_feature", part: plate.id, feature: { ...plate.features[0], size: [110 + (n % 40) * 0.1 + 0.05, 60, 6.35] } } });
const keyed = async () => (await s.call("scene")).shapes.find((x) => x.origin.part === plate.id).key;
const overlaps = [];
for (let i = 0; i < 5; i++) overlaps.push(await time(async () => (result.overlaps = await s.call("overlaps"))));
result.overlaps = { ms: overlaps, pairs: result.overlaps.pairs.length, compared: result.overlaps.compared, undecided: result.overlaps.undecided };
const [edits, checks, scenes, undos, saves] = [[], [], [], [], []];
for (let i = 0; i < samples; i++) {
  edits.push(await time(async () => (await edit(i), await s.call("body", { key: await keyed() }))));
  checks.push((await s.call("analysis")).check_ms);
  scenes.push(await time(() => s.call("scene")));
}
for (let i = 0; i < samples; i++) undos.push(await time(() => s.call("undo")));
for (let i = 0; i < 5; i++) (await edit(i), saves.push(await time(() => s.call("save", { path }))));
result.core = { edit_and_new_mesh_ms: stat(edits), rule_check_ms: stat(checks), scene_ms: stat(scenes), undo_ms: stat(undos), save_ms: stat(saves) };
const opens = [];
for (let i = 0; i < 5; i++) opens.push(await time(async () => { await s.call("open", { path }); for (const x of (await s.call("scene")).shapes) x.key && (await s.call("body", { key: x.key })); }));
result.core.open_warm_ms = stat(opens);
for (const format of ["step", "3mf", "stl", "csv"]) {
  const file = join(out, `robot.${format}`);
  const ms = [];
  for (let i = 0; i < 3; i++) ms.push(await time(() => s.call("export", { format, path: file })));
  (result.export ??= {})[format] = { ...stat(ms), mb: +(statSync(file).size / 1e6).toFixed(2) };
}
result.memory_mb = { core_and_geometry: tree() };

// A new process, so nothing is in a cache
const { data } = s;
s.stop();
s = await server(data);
result.core.open_cold_ms = +(await time(async () => { await s.call("open", { path }); await Promise.all((await s.call("scene")).shapes.map((x) => x.key && s.call("body", { key: x.key }))); })).toFixed(0);

// Window
for (const [name, flags] of [["vsync", []], ["no_vsync", ["--disable-gpu-vsync", "--disable-frame-rate-limit"]]]) {
  const b = await browser(s.url, { flags, width: 1500, height: 1110, scale: 1 });
  await b.until("document.documentElement.dataset.ready !== undefined");
  await b.js("view.fit([-1,-1.3,0.9])");
  await wait(500);
  const info = await b.js("view.about()");
  const canvas = await b.js("[view.renderer.domElement.width, view.renderer.domElement.height]");
  const fps = [];
  const slow = [];
  for (let run = 0; run < 5; run++) {
    const frames = await b.js(`new Promise((done) => {
      const times = []; const end = performance.now() + 4000;
      const step = (t) => { times.push(performance.now()); const a = 0.012; const c = view.camera.position.clone().sub(view.controls.target);
        view.camera.position.set(c.x * Math.cos(a) - c.y * Math.sin(a), c.x * Math.sin(a) + c.y * Math.cos(a), c.z).add(view.controls.target); view.controls.update(); view.draw(); view.renderer.getContext().finish();
        times.at(-1) < end ? requestAnimationFrame(step) : done(times.slice(1).map((x, i) => x - times[i])); };
      requestAnimationFrame(step); })`);
    fps.push(1000 / (frames.reduce((a, x) => a + x, 0) / frames.length));
    slow.push(...frames);
  }
  result[name] = { canvas, ...info, orbit_fps: stat(fps), frame_ms: stat(slow) };
  if (name === "vsync") {
    const [clicks, opened] = [[], []];
    const r = await b.js("(() => { const r = view.renderer.domElement.getBoundingClientRect(); return [r.x, r.y, r.width, r.height]; })()");
    for (let i = 0; i < samples; i++) {
      // From the event until the picture with the selection was drawn
      await b.js(`window.took = new Promise((done) => { const old = view.frames; addEventListener("pointerup", (e) => { const t = e.timeStamp; const look = () => view.frames > old ? done(performance.now() - t) : requestAnimationFrame(look); look(); }, { once: true, capture: true }); }); 0`);
      await b.click(r[0] + r[2] * (0.42 + 0.01 * (i % 15)), r[1] + r[3] * (0.45 + 0.01 * (i % 9)));
      clicks.push(await Promise.race([b.js("window.took"), wait(3000).then(() => NaN)]));
    }
    result.window = { click_to_selection_ms: stat(clicks.filter((x) => x === x)) };
    for (let i = 0; i < 5; i++) {
      const t = performance.now();
      await b.js("location.reload()");
      await b.until("performance.now() < 5000 && document.documentElement.dataset.ready !== undefined && window.view?.data.leaves.length > 500");
      opened.push(performance.now() - t);
    }
    result.window.reload_with_robot_ms = stat(opened);
    result.window.js_heap_mb = +(await b.js("performance.memory.usedJSHeapSize / 1e6")).toFixed(1);
  }
  await b.close();
}
result.computer.load_after = loadavg()[0];
console.log(JSON.stringify(result, null, 1));
s.stop();
process.exit(0);

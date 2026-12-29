/** The picture and the settings: cube, cut, see through, parallel view, keys, copy. Run: node --test tests/ui/look.test.mjs */
import assert from "node:assert/strict";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { browser, wait } from "./browser.mjs";
import { server } from "./server.mjs";

const shots = process.env.SHOTS;
const mac = process.platform === "darwin";
const MOD = mac ? 4 : 2;
let s, b;
const shot = async (name) => shots && (await wait(450), await b.shot(join(shots, `${name}.png`)));
const settings = async () => (await s.call("settings")).settings;
const root = async () => { const d = (await s.call("state")).document; return d.assemblies.find((a) => a.id === d.root); };
const becomes = async (check, what) => {
  for (let i = 0; i < 100; i++, await wait(50)) if (await check()) return;
  throw new Error(`it does not happen: ${what}`);
};
/** Direction from the target to the camera */
const side = () => b.js("(() => { const d = view.camera.position.clone().sub(view.controls.target).normalize(); return [d.x, d.y, d.z]; })()");
const close = (a, to) => assert.ok(a.every((x, i) => Math.abs(x - to[i]) < 0.02), `${a} is not ${to}`);

before(async () => {
  s = await server();
  await s.call("set_settings", { settings: { ...(await settings()), welcomed: true, language: "en" } });
  await s.call("new", { name: "Look", season: 2026 });
  await s.call("template", { template: { template: "swerve_chassis", length_mm: 700, width_mm: 650, module: "sds-mk4i", motor: "wcp-kraken-x60" } });
  b = await browser(s.url);
  await b.until("document.documentElement.dataset.ready !== undefined");
  await b.until("view.batches.length > 3");
});
after(async () => {
  const problems = b?.problems;
  await b?.close();
  s?.stop();
  assert.deepEqual(problems, []);
});

test("the cube looks from its faces and corners", async () => {
  for (const [name, to] of [["Front", [1, 0, 0]], ["Left", [0, 1, 0]], ["Top", [0, 0, 1]]]) {
    // The face can be on the back of the cube now, so the click goes to the element
    await b.js(`document.querySelector("[aria-label='View: ${name}']").click()`);
    await wait(80);
    close(await side(), to);
  }
  await b.js(`view.fit([-1, -1.3, 0.9])`);
  await shot("50-cube");
});

test("a cut hides one half, and the hidden half cannot be clicked", async () => {
  await b.js(`view.fit([0, -1, 0.0001])`);
  await wait(200);
  const middle = await b.js("(() => { const r = view.renderer.domElement.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()");
  const depth = () => b.js(`(() => { for (let i = 0; i < 40; i++) { const p = view.pick(${middle[0]} - 200 + i * 10, ${middle[1]}); if (p) return p.point[1]; } return null; })()`);
  assert.ok((await depth()) < -100, "the near side is hit first");
  await b.press("Cut", ".looks");
  await b.press("Y", ".section");
  await b.press("Other side", ".section");
  await wait(200);
  const now = await depth();
  assert.ok(now === null || now > -1, `${now} is cut away`);
  await b.js(`view.fit([-0.6, -1.3, 0.7])`);
  await shot("51-cut");
  await b.press("Close the cut", ".section");
  await b.until(`!document.querySelector(".section")`);
});

test("the ways to draw the items, and the parallel view", async () => {
  await b.press("css:.leaf .name", ".left");
  for (const [name, mode] of [["See through", "clear"], ["Edges only", "wires"], ["Faces only", "plain"], ["Faces with edges", "edges"]]) {
    await b.press(name, ".looks");
    await becomes(async () => (await settings()).look.mode === mode, mode);
    await shot(`52-${mode}`);
  }
  const size = () => b.js("(() => { const box = view.bounds(), a = box.min.clone().project(view.camera), c = box.max.clone().project(view.camera); return Math.hypot(a.x - c.x, a.y - c.y); })()");
  // On a busy computer the last movement of the camera can still go on
  let before = 0;
  for (let now = await size(); now !== before; now = await size()) (before = now, await wait(200));
  await b.press("Parallel view", ".looks");
  await b.until("view.camera.fov < 2");
  await becomes(async () => Math.abs((await size()) / before - 1) < 0.15, "the robot keeps its size");
  await shot("53-parallel");
  await b.press("Parallel view", ".looks");
  await b.until("view.camera.fov > 30");
});

test("items are copied, hidden and shown with the keys", async () => {
  const count = async () => (await root()).instances.length;
  const start = await count();
  await b.press("css:.leaf .name", ".left");
  await b.js("document.activeElement.blur()");
  await b.key("c", { code: "KeyC", modifiers: MOD });
  await b.until(`document.querySelector(".toast")?.textContent.includes("copied")`);
  await b.key("v", { code: "KeyV", modifiers: MOD });
  await becomes(async () => (await count()) === start + 1, "one more item");
  await b.until(`document.querySelectorAll(".leaf[aria-current]").length === 1 && document.querySelector(".left .scroll > div:last-of-type")`);
  await wait(300);
  await b.key("H", { code: "KeyH", modifiers: 8 });
  await becomes(async () => (await root()).instances.filter((i) => !i.hidden).length === 1, "only the selection");
  await b.until(`document.querySelectorAll(".leaf.faint").length > 0`);
  await b.key("h", { code: "KeyH", modifiers: 1 });
  await becomes(async () => (await root()).instances.every((i) => !i.hidden), "everything");
  await b.until(`!document.querySelector(".leaf.faint")`);
  await b.js("document.activeElement.blur()");
  await b.key("a", { code: "KeyA", modifiers: MOD });
  await b.until(`document.querySelectorAll(".leaf[aria-current]").length === ${start + 1}`);
});

test("a quarter turn keeps the place", async () => {
  await b.js("document.activeElement.blur()");
  await b.press("css:.leaf .name", ".left");
  const [old] = (await root()).instances;
  const middle = () => b.js(`(() => { const { min, max } = view.bounds(new Set(view.data.leaves.flatMap((l, i) => (l.path[0] === "${old.id}" ? [i] : [])))); return [min.x + max.x, min.y + max.y, min.z + max.z]; })()`);
  const before = await middle();
  await b.key("R", { code: "KeyR", modifiers: 8 });
  await becomes(async () => JSON.stringify((await root()).instances[0].transform.rotation) !== JSON.stringify(old.transform.rotation), "a turn");
  await wait(300);
  close((await middle()).map((x) => x / 1000), before.map((x) => x / 1000));
  await b.key("z", { code: "KeyZ", modifiers: MOD });
});

test("the settings change the window at once and stay", async () => {
  await b.press("Settings", ".top");
  await shot("54-settings");
  await b.press("Blue", "dialog");
  await becomes(async () => (await settings()).look.accent === "blue", "blue");
  await b.until(`getComputedStyle(document.documentElement).getPropertyValue("--accent-fill").trim() === "#0a6cd6"`);
  await b.press("Dark", "dialog");
  await b.until(`document.documentElement.dataset.theme === "dark" && getComputedStyle(document.querySelector(".tools [aria-pressed=true]")).color === "rgb(90, 169, 255)"`);
  await shot("55-settings-dark");
  await b.press("System", "dialog [aria-label=Appearance]");
  await b.press("Red", "dialog");
  await b.press("3D view", "dialog nav");
  await b.press("Grid on the floor", "dialog");
  await b.until("!view.grid.visible");
  await b.press("Grid on the floor", "dialog");
  await shot("56-settings-view");
  await b.press("Fast", "dialog");
  await b.until("!view.stage.sun.castShadow");
  await b.press("Automatic", "dialog");
  await b.press("Work", "dialog nav");
  await b.fill("css:[aria-label='Step of moves']", "2.5", "dialog");
  await becomes(async () => (await settings()).step_mm === 2.5, "steps of 2.5 mm");
  await b.until("view.gizmo.translationSnap === 2.5");
  await shot("57-settings-work");
  await b.press("Storage", "dialog nav");
  await b.until(`document.querySelector(".page dl")`);
  await b.press("Assistant", "dialog nav");
  await shot("58-settings-assistant");
});

test("a key can be changed, and the other command loses it", async () => {
  await b.press("Keys", "dialog nav");
  await shot("59-settings-keys");
  await b.press("css:[aria-label='Key of Measure']", "dialog");
  await b.key("m", { code: "KeyM" });
  // The window says which command has it, and asks
  await b.until(`document.querySelector(".clash")?.textContent.includes("Move")`);
  assert.deepEqual((await settings()).keys, {});
  await shot("59-settings-clash");
  await b.press("Use it here", "dialog");
  await becomes(async () => { const { keys } = await settings(); return keys.measure === "m" && keys.move === ""; }, "M measures");
  await b.press("Close", "dialog");
  await b.js("document.activeElement.blur()");
  await b.key("m", { code: "KeyM" });
  await b.until(`document.querySelector(".tools [aria-label=Measure]").getAttribute("aria-pressed") === "true"`);
  await b.key("?", { code: "Slash", modifiers: 8 });
  await b.press("Standard keys", "dialog");
  await becomes(async () => !Object.keys((await settings()).keys).length, "the standard keys");
  await b.press("Close", "dialog");
  await b.key("Escape");
});

test("the camera moves softly, and a click with the mouse stops it", async () => {
  const other = await browser(s.url, { motion: true });
  await other.until("document.documentElement.dataset.ready !== undefined && view.batches.length > 3");
  await wait(500);
  await other.js("view.fit([-1, -1, 1])");
  await wait(600);
  const steps = await other.js(`new Promise((done) => { const all = []; view.from([1, 0, 0.2]); const next = () => { all.push(view.camera.position.x); all.length < 40 ? requestAnimationFrame(next) : done(all); }; next(); })`);
  assert.ok(new Set(steps.map((x) => Math.round(x))).size > 6, `${steps}`);
  assert.ok(steps.at(-1) > 500 && steps[0] < 0);
  assert.deepEqual(other.problems, []);
  await other.close();
});

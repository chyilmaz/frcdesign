/** Wiring in the window like a person. Run: node --test tests/ui/wires.test.mjs */
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test as step } from "node:test";
import { browser, wait } from "./browser.mjs";
import { small } from "./robots.mjs";
import { server } from "./server.mjs";
import { electronics } from "./wired.mjs";

const shots = process.env.SHOTS;
let s, b;
const doc = async () => (await s.call("state")).document;
const shot = async (name) => shots && (await wait(500), await b.shot(join(shots, `${name}.png`)));
async function becomes(check, what) {
  for (let i = 0; i < 200; i++) {
    const d = await doc();
    if (check(d)) return d;
    await wait(50);
  }
  throw new Error(`the project does not get: ${what}`);
}
const test = (name, work) => step(name, async () => {
  try {
    await work();
  } catch (e) {
    e.message += `\n  window: ${await b.js(`document.querySelector(".toast")?.textContent ?? "no message"`)}`;
    if (shots) await b.shot(join(shots, `FAIL-${name.slice(0, 24).replaceAll(" ", "-")}.png`));
    throw e;
  }
});
const reload = async () => (await b.js("location.reload()"), await wait(300), await b.until("document.documentElement.dataset.ready !== undefined && view.data.leaves.length > 0"), await b.press("Wiring", ".bottom"));
const chosen = () => b.js(`document.querySelector("tr[aria-selected=true]")?.dataset.wire ?? null`);

before(async () => {
  s = await server();
  await s.call("set_settings", { settings: { ...(await s.call("settings")).settings, welcomed: true, language: "en" } });
  await small(s.call, "Wired robot");
  await electronics(s.call, { radio: false });
  b = await browser(s.url);
  await b.until("document.documentElement.dataset.ready !== undefined && view.data.leaves.length > 0");
});
after(async () => {
  await b?.close();
  s?.stop();
});

test("the program proposes all wires and the person accepts them as one step", async () => {
  const steps = (await s.call("state")).undo.length;
  await b.press("Wiring", ".bottom");
  await b.press("Wire automatically", ".bottom");
  const text = await b.until(`document.querySelector("dialog")?.textContent`);
  assert.match(text, /Found 13 electrical devices/);
  assert.match(text, /Not in the drawing.*Radio.*for example/);
  await b.press("All wires", "dialog");
  await shot("40-wires-proposal");
  assert.equal((await doc()).wires.length, 0, "a proposal changes nothing");
  const n = await b.js(`document.querySelectorAll("dialog details tr").length`);
  await b.press(`Add ${n} wires`, "dialog footer");
  await becomes((d) => d.wires.length === n, "the wires");
  assert.equal((await s.call("state")).undo.length, steps + 1);
  assert.equal(await b.until(`view.wires.about.wires`), n, "each wire has a way");
  await b.js("view.fit([-1, -1.3, 0.9])");
  await shot("41-wires");
  await b.press("Wire automatically", ".bottom");
  await b.until(`document.querySelector("dialog")?.textContent.includes("All wires are in the drawing already.")`);
  await b.press("css:footer button", "dialog");
  await b.until(`!document.querySelector("dialog")`);
  await b.press("Undo", ".top");
  await becomes((d) => !d.wires.length, "no wires after undo");
  await b.until(`view.wires.about.wires === 0`);
  await b.press("Redo", ".top");
  await becomes((d) => d.wires.length === n, "the wires again");
  await b.until(`view.wires.about.wires === ${n}`);
});

test("a click on a wire chooses its line, and a click on a line shows the wire", async () => {
  await b.js("view.fit([-0.6, -0.3, 1])");
  for (let last = "", now; (now = await b.js("view.camera.position.toArray().join()")) !== last; last = now) await wait(200);
  const { wires } = await doc();
  // The first wire that nothing hides at its middle
  const found = await b.js(`(() => {
    const V = view.controls.target.constructor, r = view.renderer.domElement.getBoundingClientRect();
    view.camera.updateMatrixWorld();
    for (const id of ${JSON.stringify(wires.map((w) => w.id))}) {
      const p = new V(...view.wires.middle(id)).project(view.camera);
      const at = [r.x + (p.x + 1) / 2 * r.width, r.y + (1 - p.y) / 2 * r.height].map(Math.round); // a click has whole pixels
      if (view.pickWire(...at) === id && document.elementFromPoint(...at) === view.renderer.domElement) return [id, ...at];
    }
  })()`);
  assert.ok(found, "a wire is in the picture");
  await b.click(found[1], found[2]);
  await b.until(`document.querySelector("tr[aria-selected=true]")`);
  assert.equal(await chosen(), found[0]);
  await shot("42-wire-chosen");
  const color = (id) => b.js(`(() => { const l = view.wires.lines.find((l) => l.wire === "${id}"); return [...view.wires.mesh.geometry.getAttribute("color").array.slice(l.from * 3, l.from * 3 + 3)]; })()`);
  const other = wires.find((w) => w.id !== found[0] && w.kind === found.kind) ?? wires.find((w) => w.id !== found[0]);
  const plain = await color(other.id);
  await b.press("css:.swatch", `tr[data-wire="${other.id}"]`);
  await b.until(`document.querySelector("tr[aria-selected=true]")?.dataset.wire === "${other.id}"`);
  assert.notDeepEqual(await color(other.id), plain, "the chosen wire has the colour of the selection");
  // An item takes the selection away from the wire
  await b.js(`[...document.querySelectorAll(".left .leaf .name")].find((x) => x.textContent === "PDH").click()`);
  await b.until(`!document.querySelector("tr[aria-selected=true]")`);
  assert.deepEqual(await color(other.id), plain);
});

test("the wires are one layer with few draw calls that can be hidden", async () => {
  const calls = () => b.js("(view.draw(), view.draw(), view.renderer.info.render.calls)");
  const on = await calls();
  await b.press("Show wires", ".tools");
  assert.equal(await b.js("view.wires.group.visible"), false);
  const off = await calls();
  assert.ok(on - off >= 1 && on - off <= 3, `${on} and ${off} draw calls`);
  await b.press("Show wires", ".tools");
  assert.equal(await b.js("view.wires.group.visible"), true);
});

test("a wire that the person changes belongs to the person", async () => {
  const wire = (await doc()).wires.find((w) => w.name === "Pigeon: power");
  assert.equal(wire.auto, true);
  const row = `tr[data-wire="${wire.id}"]`;
  await b.fill("css:[aria-label=Channel]", "13", row);
  const now = await becomes((d) => d.wires.find((w) => w.id === wire.id).channel === 13, "another channel");
  assert.ok(!now.wires.find((w) => w.id === wire.id).auto);
  await b.choose(`${row} [aria-label="Kind"]`, "signal");
  await becomes((d) => d.wires.find((w) => w.id === wire.id).kind === "signal", "another kind");
  await b.press("Delete", row);
  await becomes((d) => !d.wires.some((w) => w.id === wire.id), "one wire less");
  for (let i = 0; i < 3; i++) await b.press("Undo", ".top");
  await becomes((d) => d.wires.find((w) => w.id === wire.id)?.auto, "the wire as it was");
  // The wire keeps its length, the picture and the table show it
  await b.until(`document.querySelector('${row} [aria-label="Length"]')?.value > 100`);
});

test("the checks say what is wrong with the wires", async () => {
  const d = await doc();
  const wire = d.wires.find((w) => w.name === "Intake controller: power");
  await s.call("run", { command: { do: "put_wire", wire: { ...wire, channel: 77, breaker_a: undefined } } });
  await reload();
  await b.press("css:.tabs button", ".bottom");
  await b.until(`document.querySelector(".bottom table")?.textContent.includes("The power distribution does not have this channel Intake controller: power")`);
  const text = await b.js(`document.querySelector(".bottom table").textContent`);
  assert.match(text, /Power wire without a breaker Intake controller: power/);
  assert.match(text, /Devices that the robot still needs vivid-vh-109/);
  await shot("43-wire-checks");
  await s.call("undo");
  await reload();
});

test("the wires follow a joint", async () => {
  const claw = (await doc()).wires.find((w) => w.name === "Claw motor: power").id;
  const end = () => b.js(`view.wires.lines.find((l) => l.wire === "${claw}")?.points.at(-1).toArray()`);
  const id = (await doc()).assemblies.flatMap((x) => x.instances).find((i) => i.name === "Claw motor").id;
  const motor = () => b.js(`view.matrix(view.data.leaves.findIndex((l) => l.path.at(-1) === "${id}")).toArray()`);
  const near = (p, m) => [0, 1, 2].map((c) => [0, 1, 2].reduce((n, i) => n + (p[i] - m[12 + i]) * m[c * 4 + i], 0));
  const [rest, before] = [await end(), await motor()];
  await b.press("Shoulder", ".left");
  await b.until(`document.querySelector(".right input[type=range]")`);
  await b.js(`(() => { const e = document.querySelector(".right input[type=range]");
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(e, 60); e.dispatchEvent(new Event("input", { bubbles: true })); })()`);
  let up;
  for (let i = 0; i < 100 && !(up && up[2] > rest[2] + 50); i++) (await wait(50), (up = await end()));
  // The end stays at the same place of the motor, which turned with the arm
  const [a, z] = [near(rest, before), near(up, await motor())];
  assert.ok(up[2] > rest[2] + 50 && a.every((v, i) => Math.abs(v - z[i]) < 0.1), `${rest} and ${up}, in the motor ${a} and ${z}`);
  await shot("44-wires-arm-up");
  await reload();
});

test("the wire list is a file", async () => {
  const path = join(mkdtempSync(join(tmpdir(), "frc-list-")), "wires.csv");
  b.answer(path);
  await b.press("Export", ".top");
  await b.press("css:.choices button:last-child", "dialog");
  await b.press("Export", "dialog footer");
  await b.until(`!document.querySelector("dialog")`);
  b.answer(null);
  const lines = readFileSync(path, "utf8").split("\r\n");
  assert.equal(lines.indexOf("") - 1, (await doc()).wires.length);
  assert.ok(lines.some((l) => l.startsWith(`"red",12,`)), "the sum of the red wires");
});

test("everything has a Turkish text", async () => {
  await s.call("set_settings", { settings: { ...(await s.call("settings")).settings, language: "tr", theme: "dark" } });
  await b.js("location.reload()");
  await wait(300);
  await b.until("document.documentElement.dataset.ready !== undefined && view.wires.about.wires > 0");
  await b.press("Kablolama", ".bottom");
  await b.press("Otomatik kabla", ".bottom");
  await b.press("css:footer button", "dialog");
  await b.press("css:.tabs button", ".bottom");
  await b.press("Kablolama", ".bottom");
  await b.js("view.fit([1, 0.6, 0.6])");
  await shot("45-wires-turkish");
  assert.deepEqual(await b.js("[...missing]"), []);
  assert.deepEqual(b.problems, []);
});

/** Works with the window like a person: mouse, keys and the results in the project. Run: node --test tests/ui/app.test.mjs */
import assert from "node:assert/strict";
import { copyFileSync, existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { join } from "node:path";
import { after, before, test as step } from "node:test";
import { browser, temporary, wait } from "./browser.mjs";
import { server } from "./server.mjs";

const shots = process.env.SHOTS;
const out = temporary("frc-out-");
let s, b;
const state = () => s.call("state");
const root = (d) => d.assemblies.find((a) => a.id === d.root);
const shot = async (name) => shots && (await wait(400), await b.shot(join(shots, `${name}.png`)));
const near = (a, b, by = 1e-6) => assert.ok(Math.abs(a - b) <= by, `${a} is not ${b}`);
/** Waits until the project passes the test */
async function becomes(check, what) {
  for (let i = 0; i < 200; i++) {
    const now = await state();
    if (check(now.document, now)) return now.document;
    await wait(50);
  }
  throw new Error(`the project does not get: ${what}`);
}
const screen = (p) => b.js(`(() => { const c = view.camera; c.updateMatrixWorld(); const r = view.renderer.domElement.getBoundingClientRect();
  const V = view.controls.target.constructor, p = new V(...${JSON.stringify(p)}).project(c); return [r.x + (p.x + 1) / 2 * r.width, r.y + (1 - p.y) / 2 * r.height]; })()`);
const drawn = (n) => b.until(`view.data.leaves.length >= ${n} && [...view.batches].length > 0`);
const body = async (part) => {
  const scene = await s.call("scene");
  const shape = scene.shapes.find((x) => x.origin.part === part);
  const data = await s.call("body", { key: shape.key });
  const head = new DataView(data).getUint32(0, true);
  return JSON.parse(new TextDecoder().decode(new Uint8Array(data, 4, head)));
};

/** A failed step shows the message of the window and makes a picture */
const test = (name, work) => step(name, async () => {
  try {
    await work();
  } catch (e) {
    e.message += `\n  window: ${await b.js(`document.querySelector(".toast")?.textContent ?? "no message"`)}`;
    if (shots) await b.shot(join(shots, `FAIL-${name.slice(0, 24).replaceAll(" ", "-")}.png`));
    throw e;
  }
});
const closed = () => b.until(`!document.querySelector("dialog")`);

before(async () => {
  s = await server();
  b = await browser(s.url);
  await b.until("document.documentElement.dataset.ready !== undefined");
});
after(async () => {
  await b?.close();
  s?.stop();
});

const reload = async () => (await b.js("location.reload()"), await wait(300), await b.until("document.documentElement.dataset.ready !== undefined"));

test("the first start shows the welcome window and makes a project", async () => {
  await shot("01-welcome");
  await b.press("New project", "dialog");
  await b.fill("css:.body input:not([type])", "Test robot", "dialog");
  await b.press("Empty project", "dialog");
  const d = await becomes((d) => d.name === "Test robot", "a new name");
  assert.equal(d.season, 2026);
});

test("a part starts with a sketch that takes a dimension", async () => {
  await b.press("Part", ".top");
  await b.find("css:.sketch path.curve");
  const line = await b.js(`(() => { const e = [...document.querySelectorAll(".sketch path.curve")][0], p = e.getPointAtLength(e.getTotalLength() / 3), m = e.getScreenCTM(); return [p.x * m.a + m.e, p.y * m.d + m.f]; })()`);
  await b.click(...line);
  await shot("02-sketch");
  const offered = await b.js(`[...document.querySelectorAll(".sketch .bar button")].map((x) => x.textContent)`);
  assert.ok(offered.includes("Delete"), String(offered));
  await b.press("Select", ".sketch");
  // The default sketch has a length already; its text opens the value
  await b.press("css:text", ".sketch svg:not(.icon)").catch(() => {});
  const label = await b.js(`(() => { const e = [...document.querySelectorAll(".sketch svg:not(.icon) text")].find((x) => /^[0-9.]+$/.test(x.textContent)); const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`);
  await b.click(...label);
  await b.fill("css:.bar .num input", "120", ".sketch");
  await wait(300);
  await b.press("Finish sketch");
  const d = await becomes((d) => JSON.stringify(d.parts[0]?.features[0]).includes('"value":120'), "a length of 120");
  const one = await body(d.parts[0].id);
  assert.ok(one.solid.volume > 0 && one.solid.faces.length === 6, JSON.stringify(one).slice(0, 300));
});

test("a step is placed on a clicked face and an edge is rounded", async () => {
  await drawn(1);
  await b.js("view.fit([-1,-1.3,1.2])");
  await wait(300);
  const { solid } = await body((await state()).document.parts[0].id);
  const top = solid.faces.reduce((a, f) => (f.surface === "plane" && f.normal[2] > a.normal[2] ? f : a));
  await b.press("css:.leaf .name", ".left");
  const place = await screen(top.center);
  await b.click(...place);
  await b.until(`document.querySelector(".float")?.textContent.startsWith("Flat face")`);
  await b.press("Hole", ".right .grid");
  const d = await becomes((d) => d.parts[0].features.length === 2, "a hole step");
  const holed = await body(d.parts[0].id);
  assert.ok(!holed.error, holed.error);
  assert.ok(holed.solid.faces.some((f) => f.hole), "there is a round hole");
  assert.ok(holed.solid.volume < solid.volume);
  await b.press("Fillet", ".right .grid");
  await becomes((d) => d.parts[0].features.length === 3, "a fillet step");
  await shot("03-part");
  const round = await body(d.parts[0].id);
  assert.ok(!round.error, round.error);
});

test("undo and redo work with the keys", async () => {
  await b.js("document.activeElement.blur()");
  await b.key("z", { code: "KeyZ", modifiers: 4 });
  await becomes((d) => d.parts[0].features.length === 2, "two steps after undo");
  await b.until(`!document.querySelector("[aria-label=Redo]").disabled`);
  await b.key("z", { code: "KeyZ", modifiers: 4 + 8 });
  await becomes((d) => d.parts[0].features.length === 3, "three steps after redo");
});

test("components come from the library, and one face goes on another", async () => {
  await b.press("Library", ".tabs");
  await b.fill("css:.search input", "x60 foc", ".left");
  await b.press("css:.component", ".left");
  await shot("04-library");
  await b.press("Add to robot", ".card");
  const d = await becomes((d) => root(d).instances.length === 2, "a motor");
  const [plate, motor] = root(d).instances;
  assert.equal(motor.source.type, "component");
  // The panel gets more rows when the shape is there
  await b.until("view.batches.length === 2");
  // Away from the plate, so that both can be clicked
  // An inch after a fraction is for the whole fraction
  await b.fill("css:.three label:nth-child(1) input", '3/16"', ".right");
  await becomes((d) => Math.abs(root(d).instances[1].transform.at[0] - 4.7625) < 1e-9, "the motor at 3/16 in");
  await b.fill("css:.three label:nth-child(1) input", "250", ".right");
  await becomes((d) => root(d).instances[1].transform.at[0] === 250, "the motor at 250 mm");
  await b.until("view.data.leaves.length === 2 && view.matrices.includes(250)");
  await b.js("view.fit([-0.6,-1.3,1.4])");
  await wait(300);
  const faces = async (leaf) => b.js(`(() => { const [batch] = view.slot[${leaf}]; const m = view.matrix(${leaf}); const V = view.controls.target.constructor;
    return batch.body.solid.faces.map((f, i) => ({ i, surface: f.surface, area: f.area, center: f.center && new V(...f.center).applyMatrix4(m).toArray() })); })()`);
  await b.key("j", { code: "KeyJ" });
  const visible = async (leaf) => {
    for (const f of (await faces(leaf)).filter((f) => f.surface === "plane").sort((a, b) => b.area - a.area)) {
      for (const shift of [0, 0.25]) {
        const p = await screen(f.center.map((v, k) => v + (k === 0 ? shift * 40 : 0)));
        const hit = await b.js(`view.pick(${p[0]}, ${p[1]})`);
        if (hit?.leaf === leaf && hit.face === f.i) return p;
      }
    }
    throw new Error(`no flat face of ${leaf} can be seen`);
  };
  const order = await b.js(`view.data.leaves.map((l) => l.path.at(-1))`);
  await b.click(...(await visible(order.indexOf(motor.id))));
  await b.until(`document.querySelector(".float")?.textContent.startsWith("Now")`);
  await b.click(...(await visible(order.indexOf(plate.id))));
  const joined = await becomes((d) => root(d).joints.length === 1, "a joint");
  assert.equal(root(joined).joints[0].child, motor.id);
  await shot("05-mate");
  await b.key("Escape");
});

test("the gizmo moves the selection", async () => {
  const d = (await state()).document;
  const { id } = root(d).joints[0];
  await s.call("run", { command: { do: "delete_joint", assembly: d.root, joint: id } });
  await reload();
  await drawn(2);
  await b.press("css:.leaf .name", ".left .scroll > div > div:nth-child(2)");
  await b.js("view.fit([-0.2,-1,0.5])");
  await b.key("m", { code: "KeyM" });
  await wait(300);
  const from = root(d).instances[1].transform.at;
  const now = root((await state()).document).instances[1].transform.at;
  const handle = await b.js("view.handle.position.toArray()");
  // The arrow is on the X axis and has half of this length
  const origin = await screen(handle);
  const size = await b.js("view.handle.position.distanceTo(view.camera.position) * Math.tan(view.camera.fov * Math.PI / 360) * 0.8 / 4 * 1.9");
  const tip = await screen([handle[0] + size, handle[1], handle[2]]);
  const grab = [origin[0] + (tip[0] - origin[0]) * 0.4, origin[1] + (tip[1] - origin[1]) * 0.4];
  await b.drag(grab, [grab[0] + (tip[0] - origin[0]) * 0.8, grab[1] + (tip[1] - origin[1]) * 0.8]);
  const moved = await becomes((d) => Math.abs(root(d).instances[1].transform.at[0] - now[0]) > 1, `a motor away from ${from}`);
  const at = root(moved).instances[1].transform.at;
  near(at[1], now[1]);
  near(at[2], now[2]);
  near((at[0] - now[0]) % 1, 0, 1e-6);
  await b.key("s", { code: "KeyS" });
});

test("a template makes a robot that is checked against the season", async () => {
  await b.press("Template", ".top");
  await shot("06-template");
  await b.press("Add to robot", "dialog");
  await becomes((d) => root(d).instances.some((i) => i.name === "Swerve drive"), "a chassis");
  await closed();
  await b.press("Template", ".top");
  await b.press("Arm", "dialog");
  await b.press("Add to robot", "dialog");
  await becomes((d) => d.assemblies.flatMap((a) => a.joints).some((j) => j.kind === "revolute"), "an arm with a joint");
  await closed();
  await b.until(`[...document.querySelectorAll(".bottom td")].some((x) => x.textContent === "R103")`);
  const a = await s.call("analysis");
  assert.ok(a.mass.mass_kg > 10);
  await b.js("view.fit([-1,-1.3,0.9])");
  await shot("07-robot");
  // The items of the template that are drawn into each other, from the exact solids
  await b.press("Find items in the same place", ".bottom");
  await b.until(`[...document.querySelectorAll(".bottom .actions span")].some((x) => /pairs$|same place\\.$/.test(x.textContent))`, 60000);
  await b.js(`document.querySelector(".bottom .actions").scrollIntoView()`);
  await shot("16-overlaps");
  await b.press("Parts list", ".bottom");
  await b.until(`document.querySelectorAll(".bottom tr").length > 4`);
});

test("the colour of a part changes", async () => {
  const { id, name } = (await state()).document.parts[0];
  await b.press("Project", ".left .tabs");
  await b.js(`[...document.querySelectorAll(".left .leaf .name")].find((x) => x.textContent.includes(${JSON.stringify(name)})).click()`);
  await b.until(`document.querySelector(".right input[type=color]")`);
  await b.js(`(() => { const e = document.querySelector(".right input[type=color]"); e.focus(); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(e, "#1144cc"); e.dispatchEvent(new Event("input", { bubbles: true })); e.blur(); })()`);
  await becomes((d) => d.parts.find((p) => p.id === id).color === "#1144cc", "a blue part");
  await s.call("undo");
  await reload();
});

test("the strength of a tube, and the length of a wire", async () => {
  const before = (await state()).document;
  await s.call("run", { command: { do: "put_part", place: { assembly: before.root, transform: { at: [900, 0, 300], rotation: [0, 0, 0, 1] } }, part: { name: "Beam", material: "aluminium_6061", features: [
    { name: "Tube", type: "tube", frame: { origin: [0, 0, 0], z: [0, 0, 1], x: [1, 0, 0] }, width: 25.4, height: 50.8, wall: 3.175, length: 500 }] } } });
  const motor = root(before).instances.find((i) => i.source.type === "component");
  const placed = await s.call("run", { command: { do: "put_instance", assembly: before.root, instance: { ...motor, id: undefined, name: "Second motor", transform: { at: [motor.transform.at[0] + 1000, motor.transform.at[1], motor.transform.at[2]], rotation: [0, 0, 0, 1] } } } });
  await s.call("run", { command: { do: "put_wire", wire: { name: "Long", from: { instance: motor.id }, to: { instance: placed.touched[0] }, awg: 12, breaker_a: 40 } } });
  await reload();
  await b.js(`[...document.querySelectorAll(".left .leaf .name")].find((x) => x.textContent === "Beam").click()`);
  await b.until(`[...document.querySelectorAll(".right summary")].find((x) => x.textContent === "Strength")?.click() ?? true`);
  await b.until(`document.querySelector(".right details[open] table")?.textContent.includes("0.44 mm")`);
  await b.js(`document.querySelector(".right details[open] table").scrollIntoView({ block: "center" })`);
  await b.press("Wiring", ".bottom");
  await b.until(`document.querySelector('.bottom [aria-label="Length"]')?.value === "1100"`);
  await shot("20-strength-and-wire");
  await b.press("css:.tabs button", ".bottom");
  for (let i = 0; i < 3; i++) await s.call("undo");
  await reload();
});

test("a plate gets pockets", async () => {
  const before = (await state()).document;
  await s.call("run", { command: { do: "put_part", place: { assembly: before.root, transform: { at: [800, -150, 300], rotation: [0, 0, 0, 1] } }, part: { name: "Side plate", material: "aluminium_6061", features: [
    { name: "Body", type: "box", size: [300, 200, 6] },
    { name: "Holes", type: "hole", frame: { origin: [0, 0, 6], z: [0, 0, 1], x: [1, 0, 0] }, points: [[60, 100], [240, 100]], diameter: 28.6 }] } } });
  await reload();
  await b.js(`[...document.querySelectorAll(".left .leaf .name")].find((x) => x.textContent === "Side plate").click()`);
  await b.until(`[...document.querySelectorAll(".right summary")].find((x) => x.textContent === "Make lighter")?.click() ?? true`);
  await b.press("Cut pockets", ".right");
  await b.until(`document.body.textContent.includes("% lighter")`);
  await b.js(`document.querySelector(".right details[open]").scrollIntoView({ block: "center" })`);
  await wait(500);
  await shot("21-pockets");
  for (let i = 0; i < 2; i++) await s.call("undo");
  await reload();
});

test("two holes are put together with the mouse, the others meet, and screws go in", async () => {
  const before = (await state()).document;
  const holes = [[10, 10], [40, 10], [40, 30], [10, 30]];
  const plate = (name, at) => s.call("run", { command: { do: "put_part", place: { assembly: before.root, transform: { at, rotation: [0, 0, 0, 1] } }, part: { name, material: "aluminium_6061", features: [
    { name: "Plate", type: "box", frame: { origin: [0, 0, 0], z: [0, 0, 1], x: [1, 0, 0] }, size: [50, 40, 6], mode: "add" },
    { name: "Holes", type: "hole", frame: { origin: [0, 0, 6], z: [0, 0, 1], x: [1, 0, 0] }, points: holes, diameter: 5.1, depth: null }] } } });
  await plate("Lower", [900, 0, 300]);
  await plate("Upper", [980, 30, 340]);
  await reload();
  const leaves = await b.until(`view.data.leaves.length === ${(await s.call("scene")).leaves.length} && view.data.leaves.map((l) => l.name)`);
  const [lower, upper] = ["Lower", "Upper"].map((n) => leaves.indexOf(n));
  /** A place on the wall of the hole that the camera sees, near its end */
  const wall = (leaf, hole) => b.until(`(() => { const m = view.matrix(${leaf}); const V = view.controls.target.constructor; const r = view.renderer.domElement.getBoundingClientRect();
    const p = new V(${hole.join()}).applyMatrix4(m).project(view.camera); const x = r.x + (p.x + 1) / 2 * r.width, y = r.y + (1 - p.y) / 2 * r.height;
    for (let d = 0; d < 40; d++) for (let a = 0; a < 16; a++) { const at = [x + d * Math.cos(a * Math.PI / 8), y + d * Math.sin(a * Math.PI / 8)]; const h = view.pick(...at);
      if (h?.leaf === ${leaf} && view.slot[${leaf}][0].body.solid.faces[h.face].hole) return at; } return false; })()`);
  const look = async (leaf, from) => {
    await b.js(`(() => { const m = view.matrix(${leaf}); const V = view.controls.target.constructor; const c = new V(25, 20, 3).applyMatrix4(m); view.controls.target.copy(c); view.camera.position.copy(c.clone().add(new V(${from}))); view.controls.update(); view.camera.updateMatrixWorld(); })()`);
    await wait(300);
  };
  await b.key("j", { code: "KeyJ" });
  await look(upper, "30, -60, -120");
  await b.click(...(await wall(upper, [10, 10, 0])));
  await b.until(`document.querySelector(".float")?.textContent.startsWith("Now")`);
  await look(lower, "30, -60, 120");
  await b.click(...(await wall(lower, [10, 10, 6])));
  await b.until(`document.querySelector(".toast")?.textContent.includes("4 holes meet")`);
  const at = root((await state()).document).instances.find((i) => i.name === "Upper").transform.at;
  [900, 0, 306].forEach((v, i) => near(at[i], v));
  await b.key("Escape");
  await b.key("s", { code: "KeyS" });
  await s.call("state");
  await b.js(`[...document.querySelectorAll(".left .leaf .name")].find((x) => x.textContent === "Upper").click()`);
  await b.press("Put screws in holes", ".right");
  await b.until(`document.querySelector(".toast")?.textContent.includes("4 screws with nuts")`);
  await b.until(`view.data.leaves.length === ${leaves.length + 8}`);
  await look(lower, "60, -110, 100");
  await shot("17-screws");
  for (let i = 0; i < 4; i++) await s.call("undo");
  assert.equal(root((await state()).document).instances.length, root(before).instances.length);
  await reload();
});

test("the guide sees what the person did", async () => {
  await b.press("Menu", ".top");
  await b.press("First robot, step by step", ".top");
  // The robot has a chassis and an arm already, so the guide goes to the slider alone
  await b.until(`document.querySelector(".lesson h4")?.textContent === "Move the joint"`);
  await shot("22-guide");
  await b.press("Skip", ".lesson");
  await b.press("Show me", ".lesson");
  await b.press("Find items in the same place", ".bottom");
  await b.until(`document.querySelector(".lesson h4").textContent === "Drive"`);
  await b.press("css:[aria-label=Close]", ".lesson");
  await b.until(`!document.querySelector(".lesson")`);
});

/** Clicks an element as soon as the window has it */
const tap = (found) => b.until(`(() => { const e = ${found}; e?.click(); return !!e; })()`);
/** Chooses in a list like a person: the element gets the value and its event */
const choose = (selector, value) => b.js(`(() => { const e = ${selector}; Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set.call(e, ${JSON.stringify(value)}); e.dispatchEvent(new Event("change", { bubbles: true })); return e.value; })()`);

test("every kind of step makes a solid from its button", async () => {
  const before = (await state()).document;
  const made = await s.call("run", { command: { do: "put_part", place: { assembly: before.root, transform: { at: [800, 0, 300], rotation: [0, 0, 0, 1] } }, part: { name: "Steps", material: "aluminium_6061", features: [
    { name: "Body", type: "box", size: [80, 60, 10] }] } } });
  const part = () => state().then((x) => x.document.parts.find((p) => p.id === made.touched[0]));
  await reload();
  await tap(`[...document.querySelectorAll(".left .leaf .name")].find((x) => x.textContent === "Steps")`);
  const wrong = [];
  for (const name of ["Box", "Cylinder", "Tube", "Chamfer", "Linear pattern", "Circular pattern", "Mirror", "Gear", "Sprocket", "Hex shaft", "Hole", "Fillet"]) {
    const steps = (await part()).features.length;
    await b.press(name, ".right .grid");
    await b.until(`document.querySelectorAll(".right .features li").length === ${steps + 1}`).catch(() => wrong.push(`${name}: no step`));
    await wait(700);
    const bad = await b.js(`document.querySelector(".right .err")?.textContent ?? document.querySelector(".toast.error")?.textContent ?? null`);
    if (bad) wrong.push(`${name}: ${bad}`);
    while ((await part()).features.length > 1) await s.call("undo");
    await reload();
    await tap(`[...document.querySelectorAll(".left .leaf .name")].find((x) => x.textContent === "Steps")`);
  }
  assert.deepEqual(wrong, []);
  await b.press("Hole", ".right .grid");
  await b.until(`document.querySelectorAll(".right .features li").length === 2`);
  await b.press("Add a hole", ".right");
  await b.until(`document.querySelectorAll(".right .holes .line").length === 2`);
  await tap(`document.querySelectorAll('.right [title="Switch off"]')[1]`);
  await becomes((d) => d.parts.find((p) => p.id === made.touched[0]).features[1].enabled === false, "a step that is off");
  await tap(`document.querySelectorAll('.right .features [title="Delete"]')[1]`);
  await becomes((d) => d.parts.find((p) => p.id === made.touched[0]).features.length === 1, "one step");
  while ((await state()).document.parts.length > before.parts.length) await s.call("undo");
  await reload();
});

test("the buttons of an item, a joint, a note and the wiring work", async () => {
  const start = (await state()).undo.length;
  const before = (await state()).document;
  const motor = root(before).instances.find((i) => i.source.type === "component");
  const now = async () => root((await state()).document).instances.find((i) => i.id === motor.id);
  const item = (name) => tap(`[...document.querySelectorAll(".left .leaf .name")].find((x) => x.textContent === ${JSON.stringify(name)})`);
  await b.press("Project", ".left .tabs");
  await item(motor.name);
  await tap(`document.querySelector('.right [title="Turn 90° about Z"]')`);
  await becomes((d) => root(d).instances.find((i) => i.id === motor.id).transform.rotation.some((v, i) => Math.abs(v - motor.transform.rotation[i]) > 0.1), "a turned motor");
  (await now()).transform.at.forEach((v, i) => near(v, motor.transform.at[i]));
  await tap(`document.querySelector('.left [aria-current] [title="Hide"]')`);
  await becomes((d) => root(d).instances.find((i) => i.id === motor.id).hidden === true, "a hidden motor");
  await tap(`document.querySelector('.left [aria-current] [title="Show"]')`);
  await becomes((d) => !root(d).instances.find((i) => i.id === motor.id).hidden, "a motor that is shown");

  await b.press("Join to another item", ".right");
  await b.press("Join", ".right");
  await becomes((d) => root(d).joints.some((j) => j.child === motor.id), "a joint");
  await b.press("Release", ".right");
  await becomes((d) => !root(d).joints.some((j) => j.child === motor.id), "no joint");

  // Copy and delete, from the list of commands
  const command = async (name) => (await b.press("Commands", ".top"), await b.fill("css:input", name, "dialog"), await tap(`document.querySelector("dialog .palette button")`), await closed());
  await command("Duplicate");
  await becomes((d) => root(d).instances.length === root(before).instances.length + 1, "a copy");
  await item(motor.name);
  await command("Delete");
  await becomes((d) => root(d).instances.length === root(before).instances.length, "one less");
  await s.call("undo");
  await reload();

  await b.press("Wiring", ".bottom");
  await b.press("Add a wire", ".bottom");
  await becomes((d) => d.wires.length === 1, "a wire");
  await b.press("css:tbody [aria-label=Delete]", ".bottom");
  await becomes((d) => d.wires.length === 0, "no wire");

  await b.press("Simulation", ".bottom");
  const count = before.mechanisms.length;
  await choose(`document.querySelector('.bottom [aria-label="New mechanism"]')`, "flywheel");
  await becomes((d) => d.mechanisms.length === count + 1, "a flywheel");
  await b.until(`document.querySelectorAll(".bottom .chart").length >= 2`);
  await b.press("Delete", ".bottom");
  await becomes((d) => d.mechanisms.length === count, "no flywheel");
  await choose(`document.querySelector('.bottom [aria-label="New mechanism"]')`, "arm");
  const joint = (await becomes((d) => d.mechanisms.length === count + 1, "an arm mechanism")).assemblies.flatMap((a) => a.joints).find((j) => j.kind === "revolute").id;
  await b.until(`document.querySelector('.bottom option[value="${joint}"]')`);
  await choose(`document.querySelector('.bottom option[value="${joint}"]').parentElement`, joint);
  await b.press("Play in the drawing", ".bottom");
  const arm = await b.js("Array.from(view.matrices)");
  await b.until(`(() => { const a = ${JSON.stringify(arm)}; return view.matrices.some((v, i) => Math.abs(v - a[i]) > 0.1); })()`);
  await wait(1500);

  await b.press("css:.leaf[title]", ".left");
  await b.press("Keep this position", ".right");
  await b.press("Reset", ".right");
  await b.press("Delete joint", ".right");
  await becomes((d) => !d.assemblies.some((a) => a.joints.some((j) => j.kind === "revolute")), "no arm joint");

  await b.fill('css:input[placeholder="Title of a new note"]', "Weight goal", ".right");
  await b.press("Add", ".right");
  await becomes((d) => d.notes.some((n) => n.name === "Weight goal"), "a note");
  await b.press("css:.note [aria-label=Delete]", ".right");
  await becomes((d) => d.notes.length === before.notes.length, "no note");

  // The history goes back several steps at once
  await b.press("History", ".bottom");
  const steps = (await state()).undo.length - start;
  await tap(`document.querySelectorAll('.bottom [title="Go back to before this step"]')[${steps - 1}]`);
  await becomes((d) => JSON.stringify(d.assemblies) === JSON.stringify(before.assemblies), "the robot as before");
  await b.press("Log", ".bottom");
  await b.press("Checks", ".bottom");
  for (const [name, title] of [["About FRCDesign", "Version"], ["Recover unsaved work", "did not close normally"], ["Settings", "Appearance"], ["New project", "Season"]]) {
    await b.press("Menu", ".top");
    await tap(`[...document.querySelectorAll(".top .popup button")].find((x) => x.textContent.startsWith(${JSON.stringify(name)}))`);
    await b.until(`document.querySelector("dialog")?.textContent.includes(${JSON.stringify(title)})`);
    await b.press("css:[aria-label=Close]", "dialog");
    await closed();
  }
  await reload();
});

test("the arm moves on its joint", async () => {
  await b.press("Project", ".left .tabs");
  await b.press("css:.leaf[title]", ".left");
  const before = await b.js("Array.from(view.matrices)");
  await b.js(`(() => { const e = document.querySelector(".right input[type=range]"); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(e, 45); e.dispatchEvent(new Event("input", { bubbles: true })); })()`);
  await b.until(`(() => { const a = ${JSON.stringify(before)}; return view.matrices.some((v, i) => Math.abs(v - a[i]) > 0.1); })()`);
  await shot("08-joint");
});

test("a second joint follows the arm", async () => {
  const before = (await state()).document;
  await s.call("template", { template: { template: "elevator", height_mm: 700, width_mm: 400, travel_mm: 1200, base_z_mm: 400, x_mm: 900 } });
  await reload();
  await b.press("Project", ".left .tabs");
  await b.js(`[...document.querySelectorAll(".left .leaf")].find((x) => x.textContent.includes("Second stage")).click()`);
  await b.until(`document.querySelector(".right").textContent.includes("Moves with")`);
  assert.equal(await b.js(`document.querySelectorAll(".right input[type=range]").length`), 0);
  await b.js(`[...document.querySelectorAll(".left .leaf")].filter((x) => x.textContent.includes("Elevator")).at(-1).click()`);
  const count = await b.js(`(() => { const old = Array.from(view.matrices); window.old = old; const e = document.querySelector(".right input[type=range]"); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(e, 600); e.dispatchEvent(new Event("input", { bubbles: true })); return old.length / 16; })()`);
  // The carriage goes 600 mm up and the four items of the second stage 300 mm
  await b.until(`(() => { const up = []; for (let i = 14; i < ${count} * 16; i += 16) up.push(Math.round(view.matrices[i] - old[i])); return up.filter((v) => v === 300).length === 4 && up.filter((v) => v === 600).length === 1; })()`);
  await b.js("view.fit([1,-1.3,0.6])");
  await shot("19-two-stages");
  await s.call("undo");
  assert.equal(root((await state()).document).instances.length, root(before).instances.length);
  await reload();
});

test("the mechanism simulation gives a result and drawings", async () => {
  await b.press("Simulation", ".bottom");
  await b.until(`document.querySelectorAll(".bottom .chart").length >= 2`);
  const facts = await b.js(`document.querySelector(".bottom .facts").textContent`);
  assert.match(facts, /\d/);
  await shot("09-simulation");
});

test("“Drive” opens the simulation screen, and the design comes back", async () => {
  await b.press("Drive", ".bottom");
  await b.until(`document.querySelector(".sim .hud") && !!window.simulation`);
  assert.ok(await b.js(`[[60, 300], [innerWidth / 2, innerHeight / 2], [innerWidth - 60, innerHeight - 60]].every(([x, y]) => document.elementFromPoint(x, y).closest(".sim"))`), "it covers the whole window");
  await b.press("Design", ".top");
  await b.until(`!document.querySelector(".sim") && !!document.querySelector(".bottom")`);
});

test("save, export and open", async () => {
  const path = join(out, "robot.frcdesign");
  b.answer(path);
  await b.press("Save", ".top");
  await becomes((_, x) => x.path === path && !x.dirty, "a saved project");
  assert.ok(existsSync(path));
  for (const [format, name] of [["STEP", "step"], ["3MF", "3mf"], ["CSV", "csv"], ["Assembly guide", "html"], ["Picture", "png"]]) {
    const file = join(out, `robot.${name}`);
    b.answer(file);
    await b.js("document.activeElement.blur()");
    await b.press("Export", ".top");
    await b.js(`[...document.querySelectorAll("dialog .choices button")].find((x) => x.querySelector("b").textContent === "${format}").click()`);
    if (name === "step") await shot("11-export");
    await b.press("Export", "dialog footer");
    await b.until(`!document.querySelector("dialog")`, 60000);
    assert.ok(statSync(file).size > 200, format);
    if (name === "html") assert.ok(readFileSync(file, "utf8").split("data:image/png").length > 3, "pictures in the guide");
    if (shots && name === "png") copyFileSync(file, join(shots, "17-picture.png"));
    if (shots && name === "html") copyFileSync(file, join(shots, "guide.html"));
  }
  // The drill sheet of a drilled part, as the browser prints it
  const sheet = join(out, "sheet.html");
  const part = await s.call("run", { command: { do: "put_part", part: { name: "Gearbox plate", material: "aluminium_6061", features: [
    { name: "Plate", type: "box", frame: { origin: [0, 0, 0], z: [0, 0, 1], x: [1, 0, 0] }, size: [180, 100, 6], mode: "add" },
    { name: "Screws", type: "hole", frame: { origin: [0, 0, 6], z: [0, 0, 1], x: [1, 0, 0] }, points: [[10, 10], [170, 10], [170, 90], [10, 90]], diameter: 5.1, depth: null },
    { name: "Bearings", type: "hole", frame: { origin: [0, 0, 6], z: [0, 0, 1], x: [1, 0, 0] }, points: [[50, 50], [100, 50]], diameter: 28.58, depth: null },
    { name: "Pocket", type: "hole", frame: { origin: [0, 0, 6], z: [0, 0, 1], x: [1, 0, 0] }, points: [[140, 50]], diameter: 12, depth: 3 }] } } });
  await s.call("export", { format: "html", part: part.touched[0], path: sheet });
  if (shots) copyFileSync(sheet, join(shots, "sheet.html"));
  await s.call("undo");
  const angle = await s.call("run", { command: { do: "put_part", part: { name: "Angle", material: "aluminium_6061", features: [
    { name: "Foot", type: "box", size: [80, 50, 6] }, { name: "Back", type: "box", frame: { origin: [0, 44, 0], z: [0, 0, 1], x: [1, 0, 0] }, size: [80, 6, 40] },
    { name: "Foot holes", type: "hole", frame: { origin: [0, 0, 6], z: [0, 0, 1], x: [1, 0, 0] }, points: [[12.5, 20], [67.5, 20]], diameter: 5.1 },
    { name: "Back hole", type: "hole", frame: { origin: [0, 44, 0], z: [0, -1, 0], x: [1, 0, 0] }, points: [[40, 25]], diameter: 28.58 }] } } });
  const drawing = join(out, "drawing.html");
  await s.call("export", { format: "drawing", part: angle.touched[0], path: drawing });
  if (shots) copyFileSync(drawing, join(shots, "drawing.html"));
  // A plate with many edges
  const many = await s.call("run", { command: { do: "put_part", part: { name: "Side plate", material: "aluminium_6061", features: [
    { name: "Body", type: "box", size: [300, 200, 6] }, { name: "Holes", type: "hole", frame: { origin: [0, 0, 6], z: [0, 0, 1], x: [1, 0, 0] }, points: [[60, 100], [240, 100]], diameter: 28.6 }] } } });
  await s.call("lighten", { part: many.touched[0], pattern: { side: 50, rib: 5, margin: 8, radius: 3.2 } });
  await s.call("export", { format: "drawing", part: many.touched[0], path: drawing });
  if (shots) copyFileSync(drawing, join(shots, "drawing2.html"));
  for (let i = 0; i < 2; i++) await s.call("undo");
  await s.call("undo");
  assert.match(readFileSync(join(out, "robot.step"), "latin1").slice(0, 40), /^ISO-10303-21/);
  const saved = (await state()).document;
  await s.call("new", { name: "Other", season: null });
  await s.call("open", { path });
  assert.deepEqual((await state()).document, saved);
  b.answer(null);
});

test("a project of the older application opens with a list of what is different", async () => {
  const { path } = await state();
  const old = join(import.meta.dirname, "../../crates/frc-app/tests/legacy-kinds.json");
  const before = readFileSync(old, "utf8");
  b.answer(old);
  await b.press("Menu", ".top");
  await b.js(`[...document.querySelectorAll(".popup button")].find((x) => x.textContent.startsWith("Open project")).click()`);
  await becomes((d, x) => d.name === "Every kind" && x.path == null, "the older project");
  await b.until(`document.querySelector("dialog")?.textContent.includes("These pulleys have no teeth")`, 60000); // comes after all shapes
  await drawn(56);
  await b.js("view.fit()");
  await shot("12-older-project");
  await b.press("Close", "dialog footer");
  await closed();
  assert.equal(readFileSync(old, "utf8"), before);
  // The same from the list of commands, after a file that is no project
  const wrong = join(out, "wrong.json");
  writeFileSync(wrong, "{}");
  const again = async (file) => {
    b.answer(file);
    await b.js("document.activeElement.blur()");
    await b.press("Commands", ".top");
    await b.js(`[...document.querySelectorAll("dialog button")].find((x) => x.textContent.includes("Open a project of FRC Tasarım")).click()`);
  };
  await again(wrong);
  await b.until(`document.querySelector(".toast")?.textContent.includes("not a project of FRC Tasarım")`);
  await again(old);
  await b.until(`document.querySelector("dialog")?.textContent.includes("These pulleys have no teeth")`, 60000); // comes after all shapes
  await b.press("Close", "dialog footer");
  await s.call("open", { path });
  await reload();
  b.answer(null);
});

test("a folder with files of makers gives the real shape of a component", async () => {
  // Our own part stands for the file of a maker
  const folder = join(out, "makers");
  mkdirSync(folder);
  const made = await s.call("run", { command: { do: "put_part", part: { name: "Stand-in", material: "steel", color: "#2050c0", features: [
    { name: "Body", type: "cylinder", frame: { origin: [0, 0, 0], z: [0, 0, 1], x: [1, 0, 0] }, diameter: 60, length: 70, bore: { shape: "none" }, mode: "add" },
    { name: "Shaft", type: "cylinder", frame: { origin: [0, 0, 70], z: [0, 0, 1], x: [1, 0, 0] }, diameter: 8, length: 25, bore: { shape: "none" }, mode: "add" }] } } });
  await s.call("export", { format: "step", part: made.touched[0], path: join(folder, "Rack.step") });
  await s.call("undo");
  await b.js(`[...document.querySelectorAll(".left .tabs button")][1].click()`);
  b.answer(folder);
  await b.press("Get the real shapes of parts", ".left");
  await b.press("Choose folder", "dialog footer");
  await b.until(`/1 components have a file/.test(document.querySelector("dialog")?.textContent)`, 20000);
  await shot("13-parts-folder");
  await b.js(`document.querySelector("dialog").dispatchEvent(new Event("cancel", { cancelable: true }))`);
  await closed();
  // Another component takes the same file, and loses it again
  const card = () => b.js(`document.querySelector(".left .card")?.textContent`);
  await b.fill("css:.search input", "wcp-kraken-x60", ".left");
  await b.js(`[...document.querySelectorAll(".left .component")].find((x) => /Kraken X60/.test(x.querySelector("span").textContent)).click()`);
  b.answer(join(folder, "Rack.step"));
  await b.press("Use a STEP file", ".left .card");
  await b.until(`/Rack.step/.test(document.querySelector(".left .card").textContent)`);
  assert.match(await card(), /file of the maker/);
  await b.press("Remove file", ".left .card");
  await b.until(`!/Rack.step/.test(document.querySelector(".left .card").textContent)`);
  assert.equal((await s.call("library", { text: "team-rack" }))[0].cad.fileName, "Rack.step");
  b.answer(null);
});

test("the assistant works with a model and the person decides", async () => {
  // A small model server with fixed answers in the format of OpenAI
  const asked = [];
  const model = createServer((q, r) => {
    let text = "";
    q.on("data", (d) => (text += d)).on("end", () => {
      const send = (x) => (r.setHeader("content-type", "application/json"), r.end(JSON.stringify(x)));
      if (q.url.endsWith("/models")) return send({ data: [{ id: "test-model" }] });
      const body = JSON.parse(text);
      asked.push(body);
      const done = body.messages.some((m) => m.role === "tool");
      send({
        choices: [{ message: done ? { role: "assistant", content: "I added a plate of 200 × 100 mm." } : {
          role: "assistant", content: "", tool_calls: [{ id: "1", type: "function", function: { name: "create_plate", arguments: JSON.stringify({ name: "Sensor plate", width_mm: 200, height_mm: 100, thickness_mm: 5, material: "aluminium_6061" }) } }],
        } }], usage: { prompt_tokens: 100, completion_tokens: 20 },
      });
    });
  });
  await new Promise((r) => model.listen(0, "127.0.0.1", r));
  const { settings } = await s.call("settings");
  settings.providers = settings.providers.map((p) => (p.id === "ollama" ? { ...p, enabled: true, model: "test-model", base_url: `http://127.0.0.1:${model.address().port}/v1` } : p));
  await s.call("set_settings", { settings });
  await reload();
  await b.press("Assistant", ".tabs");
  await b.fill("css:.ask textarea", "add a plate for a sensor", ".left");
  const before = (await state()).document;
  await b.press("Send", ".ask");
  await b.until(`document.querySelector(".proposal")`, 30000);
  assert.deepEqual((await state()).document, before, "the project does not change before the decision");
  assert.ok(asked[0].tools.length > 8);
  await b.press("Preview", ".proposal");
  await shot("12-assistant");
  await b.press("Accept", ".proposal");
  await becomes((d) => d.parts.some((p) => p.name === "Sensor plate"), "the plate of the proposal");
  await b.press("Undo", ".top");
  await becomes((d) => !d.parts.some((p) => p.name === "Sensor plate"), "no plate after undo");
  model.close();
});

test("all texts have a Turkish translation", async () => {
  const { settings } = await s.call("settings");
  await s.call("set_settings", { settings: { ...settings, language: "tr", theme: "dark" } });
  await reload();
  for (const tab of ["Kontroller", "Parça listesi", "Simülasyon", "Kablolama", "Geçmiş", "Günlük"]) await b.press(tab, ".bottom .tabs"), await wait(150);
  await b.press("css:button", ".bottom .tabs"); // Kontroller, now perhaps with the number of failures
  await b.press("css:.leaf .name", ".left");
  await b.js("view.fit([-1,-1.3,0.9])");
  await shot("13-turkish-dark");
  await b.press("Kütüphane", ".left .tabs");
  await b.press("css:.component", ".left");
  for (const d of ["Ayarlar", "Komutlar"]) {
    await b.press(d, ".top");
    await b.find("css:dialog[open]");
    if (d === "Ayarlar") await shot("14-settings");
    await b.key("Escape");
    await b.until(`!document.querySelector("dialog")`);
  }
  for (const d of ["Şablon", "Dışa aktar"]) (await b.press(d, ".top"), await b.press("Kapat", "dialog header"));
  assert.deepEqual(await b.js("[...missing]"), []);
});

test("work that was not saved comes back after a crash", async () => {
  await s.call("run", { command: { do: "set_project", name: "Before the crash" } });
  await wait(4500); // the journal is written every 3 s
  const { data } = s;
  s.stop("SIGKILL");
  await wait(300);
  s = await server(data);
  await b.send("Page.navigate", { url: s.url });
  await wait(500);
  await b.until("document.documentElement.dataset.ready !== undefined");
  await b.until(`document.querySelector("dialog")?.textContent.includes("Before the crash")`);
  await shot("15-recovery");
  await b.press("Aç", "dialog");
  await becomes((d) => d.name === "Before the crash" && d.parts.length > 3, "the recovered project");
});

test("the window reports no error", () => assert.deepEqual(b.problems, []));

/** Fits, snapping, checks, motion, targets and frames in the window. Run: node --test tests/ui/checks.test.mjs */
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { after, before, test as step } from "node:test";
import { browser, wait } from "./browser.mjs";
import { large } from "./robots.mjs";
import { server } from "./server.mjs";

const shots = process.env.SHOTS;
let s, b;
const state = () => s.call("state");
const shot = async (name) => shots && (await wait(400), await b.shot(join(shots, `${name}.png`)));
const near = (a, b, by = 1e-3) => assert.ok(Math.abs(a - b) <= by, `${a} is not ${b}`);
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
const test = (name, work) => step(name, async () => {
  try {
    await work();
  } catch (e) {
    e.message += `\n  window: ${await b.js(`document.querySelector(".toast")?.textContent ?? "no message"`)}`;
    if (shots) await b.shot(join(shots, `FAIL-${name.slice(0, 24).replaceAll(" ", "-")}.png`));
    throw e;
  }
});
// The first opening of the large robot makes all its shapes, up to 33 s on a slow computer
const reload = async () => (await b.js("location.reload()"), await wait(300), await b.until("document.documentElement.dataset.ready !== undefined", 60000));
const leaves = async () => (await s.call("scene")).leaves;
const named = async (name) => (await leaves()).find((l) => l.name === name);
const at = (l) => l.matrix.slice(12, 15);
/** Clicks an item in the tree and opens the groups that have it */
const choose = async (name) => {
  const find = `[...document.querySelectorAll(".left .leaf .name")].find((x) => x.textContent.trim() === ${JSON.stringify(name)})`;
  if (!(await b.js(`!!${find}`))) await b.js(`document.querySelectorAll(".left .fold").forEach((x) => x.click())`);
  await b.until(find);
  await b.js(`${find}.scrollIntoView({ block: "nearest" })`);
  await b.click(...(await b.js(`(() => { const r = ${find}.getBoundingClientRect(); return [r.x + 40, r.y + r.height / 2]; })()`)));
};

before(async () => {
  s = await server();
  await s.call("set_settings", { settings: { ...(await s.call("settings")).settings, welcomed: true } });
  await s.call("new", { name: "Checks", season: 2026 });
  await s.call("template", { template: { template: "gearbox", width_mm: 180, height_mm: 100, spacing_mm: 50, thickness_mm: 6 } });
  b = await browser(s.url);
  await b.until("document.documentElement.dataset.ready !== undefined");
  await b.until("view.data.leaves.length === 6 && view.batches.length === 2");
});
after(async () => {
  await b?.close();
  s?.stop();
});

test("a click on a hole shows what fits, and one click puts it there", async () => {
  await b.js("view.fit([0.35, -0.5, 1])");
  await wait(400);
  // The wall of a bearing hole of the upper plate, seen from above
  const wall = [60 - 14.2875 * 0.6, 50 + 14.2875 * 0.8, 60.5];
  for (let i = 0; i < 2; i++) (await b.click(...(await screen(wall))), await wait(500));
  await b.until(`document.querySelector(".float")?.textContent.startsWith("Hole")`);
  await b.press("What fits", ".tabs");
  await b.until(`document.querySelectorAll(".fits tr").length > 3`);
  assert.match(await b.js(`document.querySelector(".fits tr").textContent`), /Bearing.*in the hole of 28\.575 mm/);
  assert.equal(await b.js("view.extra.children.length"), 3);
  await shot("c01-fits");
  await b.press("Put it there", ".fits");
  const d = await becomes((d) => d.assemblies.some((a) => a.instances.length === 7), "a bearing");
  const box = d.assemblies.find((a) => a.instances.length === 7);
  assert.equal(box.joints.at(-1).kind, "fixed");
  assert.equal(await b.js("view.extra.children.length"), 0);
  // The new bearing is chosen, so the list has a shaft for it
  await b.until(`[...document.querySelectorAll(".fits tr")].some((r) => /Shaft.*length 100 mm/.test(r.textContent))`);
  await shot("c02-shaft");
});

test("a dragged bearing snaps into its hole, and not with the switch off", async () => {
  const { document } = await state();
  const box = document.assemblies.find((a) => a.name === "Gearbox").id;
  const put = async (x) => s.call("run", { command: { do: "put_instance", assembly: box, instance: { name: "Loose", source: { type: "component", key: "ttb-bearing-1-2-hex" }, transform: { at: [x, 50, 56], rotation: [0, 0, 0, 1] } } } });
  await put(200);
  await reload();
  await b.until("view.data.leaves.length === 8 && view.batches.length === 3");
  await b.js("view.fit([0.1, -0.7, 1])");
  await wait(300);
  await choose("Loose");
  await b.press("Move", ".right");
  /** Drags the X arrow by this way */
  const drag = async (by, hold) => {
    const from = at(await named("Loose"));
    const [a, c] = [await screen(from), await screen([from[0] + by, from[1], from[2]])];
    const long = Math.hypot(c[0] - a[0], c[1] - a[1]);
    const one = await screen([from[0] + 1, from[1], from[2]]);
    const tip = [a[0] + ((one[0] - a[0]) / Math.hypot(one[0] - a[0], one[1] - a[1])) * 60, a[1] + ((one[1] - a[1]) / Math.hypot(one[0] - a[0], one[1] - a[1])) * 60];
    assert.ok(long > 40);
    await b.mouse("mouseMoved", ...tip, { buttons: 0, button: "none" });
    await b.mouse("mousePressed", ...tip);
    await b.mouse("mouseMoved", tip[0] + (c[0] - a[0]) / 4, tip[1] + (c[1] - a[1]) / 4);
    await wait(500);
    for (let i = 2; i <= 12; i++) (await b.mouse("mouseMoved", tip[0] + ((c[0] - a[0]) * i) / 12, tip[1] + ((c[1] - a[1]) * i) / 12), await wait(16));
    await hold?.();
    await b.mouse("mouseReleased", tip[0] + c[0] - a[0], tip[1] + c[1] - a[1]);
    await wait(400);
  };
  await drag(-77.3, async () => {
    assert.ok(await b.js("view.extra.children.length") > 1, "a hint is shown");
    await shot("c03-snap");
  });
  near(at(await named("Loose"))[0], 120);
  near(at(await named("Loose"))[2], 56);
  await b.press("Undo", ".top");
  await wait(300);
  await b.more("Snap to parts");
  await drag(-77.3);
  const x = at(await named("Loose"))[0];
  assert.ok(Math.abs(x - 120) > 0.9 && Math.abs(x - 122.7) < 4, `${x}`);
  await b.more("Snap to parts");
});

test("snapping stays fast on a robot with more than 550 parts", async () => {
  await large(s.call);
  await reload();
  await b.until("view.data.leaves.length > 550 && view.batches.length > 20", 60000);
  await wait(1500);
  const group = (await state()).document.assemblies.find((a) => a.name === "Group 8");
  await b.js("view.fit([-1, -1.3, 0.9])");
  const target = await b.js(`(() => { const i = view.data.leaves.findIndex((l) => l.path.length === 2 && l.path[1] === ${JSON.stringify(group.instances[0].id)}); return view.data.leaves[i].matrix.slice(12, 15); })()`);
  await b.js(`(() => { const e = [...document.querySelectorAll(".left .leaf .name")].find((x) => x.textContent.trim() === "Group 8"); e.scrollIntoView({ block: "nearest" }); e.click(); })()`);
  await b.press("Move", ".right");
  const a = await screen(target);
  const one = await screen([target[0], target[1], target[2] + 1]);
  const tip = [a[0], a[1] + Math.sign(one[1] - a[1]) * 60];
  await b.mouse("mouseMoved", ...tip, { buttons: 0, button: "none" });
  await b.mouse("mousePressed", ...tip);
  await b.mouse("mouseMoved", tip[0], tip[1] - 5);
  await b.until("snapping.ready > 0", 20000);
  for (let i = 0; i < 40; i++) (await b.mouse("mouseMoved", tip[0], tip[1] - 5 - i * 3), await wait(16));
  await shot("c04-large-snap");
  await b.mouse("mouseReleased", tip[0], tip[1] - 125);
  const time = await b.js("snapping");
  console.log("snapping", JSON.stringify(time));
  assert.ok(time.moves > 20 && time.longest < 8, JSON.stringify(time));
  const started = Date.now();
  const found = await s.call("fits", { path: [] });
  console.log(`fits on every part of the robot: ${Date.now() - started} ms, ${found.mounts} holes and shafts, ${found.items} items`);
  assert.ok(found.fits.length > 5 && Date.now() - started < 10000);
});

test("will it work finds what is wrong and repairs it", async () => {
  await s.call("new", { name: "Checks", season: 2026 });
  await s.call("template", { template: { template: "swerve_chassis", length_mm: 700, width_mm: 650, module: "sds-mk4i", motor: "wcp-kraken-x60" } });
  await reload();
  const rows = (text) => `[...document.querySelectorAll(".issues tr")].filter((r) => r.textContent.includes(${JSON.stringify(text)}))`;
  await b.press("Checks", ".tabs");
  await b.press("Will it work?", ".works");
  await b.until(`${rows("The robot has no battery")}.length === 1`);
  assert.match(await b.js(`${rows("The robot has no battery")}[0].textContent`), /R601/);
  await b.js(`${rows("The robot has no battery")}[0].click()`);
  await b.until(`${rows("Weight and centre of mass need it")}.length === 1`);
  await shot("c05-works");
  await b.js(`${rows("The robot has no battery")}[0].querySelector("button").click()`);
  await becomes((d) => d.assemblies.some((a) => a.instances.some((i) => i.source.key === "mk-es17-12")), "a battery");
  await b.until(`document.querySelectorAll(".issues tr").length > 0 && ${rows("The robot has no battery")}.length === 0`);
  // The battery floats above the robot now, and a click shows it
  await b.js(`${rows("not joined")}[0].click()`);
  await b.until(`document.querySelector(".issues [aria-current]")?.textContent.includes("stays behind")`);
  await b.press("Change the numbers", ".works");
  await b.until(`document.querySelectorAll(".limits tr").length === 16`);
  await b.fill('css:[aria-label="Drivetrain: fastest useful speed"]', "3.5", ".limits");
  await b.key("Enter");
  await becomes((d) => d.extra.check_limits?.drive_fast === 3.5, "the new number");
  await b.until(`${rows("more than 3.5 m/s is hard to use")}.length === 1`);
  await shot("c06-numbers");
  await b.press("Back to 6", ".limits");
  await becomes((d) => !d.extra.check_limits, "the standard number");
});

test("will it work is quick on the large robot", async () => {
  await large(s.call);
  await s.call("works");
  const started = Date.now();
  const r = await s.call("works");
  const codes = {};
  for (const i of r.issues) codes[i.code] = (codes[i.code] ?? 0) + 1;
  console.log(`all checks: ${Date.now() - started} ms`, JSON.stringify(codes));
  assert.ok(r.ms < 3000);
  await reload();
  await b.until("view.data.leaves.length > 550", 60000);
  await b.press("Will it work?", ".works");
  await b.until(`document.querySelectorAll(".issues tr").length > 5`, 20000);
  await shot("c07-large-works");
});

test("collisions in motion show the place, the range and what holds a part", async () => {
  await s.call("new", { name: "Motion", season: 2026 });
  const root = (await state()).document.root;
  const put = async (name, size, at) => (await s.call("run", { command: { do: "put_part", part: { name, material: "aluminium_6061", features: [{ name: "Block", type: "box", size, mode: "add" }] },
    place: { assembly: root, transform: { at, rotation: [0, 0, 0, 1] } } } })).touched[1];
  const base = await put("Base", [400, 40, 10], [0, 0, 0]);
  const carriage = await put("Carriage", [40, 40, 40], [0, 0, 10]);
  await put("Wall", [10, 40, 60], [300, 0, 10]);
  const joint = (await s.call("run", { command: { do: "put_joint", assembly: root, joint: { name: "Slide", kind: "slider", parent: base, child: carriage, axis: [1, 0, 0], limits: [0, 360] } } })).touched[0];
  await reload();
  await b.press("Move joints", ".bottom .tabs");
  await b.press("Find collisions in motion", ".motion");
  await b.until(`document.querySelectorAll(".hits tr").length === 1`);
  await b.click(...(await b.find("css:.hits tr td")));
  await b.until(`document.querySelector('.hits [aria-current]') && view.extra.children.length === 1`);
  assert.match(await b.js(`document.querySelector(".hits tr").textContent`), /Slide 260 mm/);
  await b.until(`Math.abs(view.data.leaves.length - 3) === 0 && document.querySelector('.range input').value > 255`);
  await shot("c08-motion");
  // The slider shows any other position
  await b.js(`(() => { const e = document.querySelector(".range input"); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(e, "90"); e.dispatchEvent(new Event("input", { bubbles: true })); })()`);
  await b.until(`document.querySelector(".range input").value === "90" && view.extra.children.length === 0`);
  await b.press("Back to the drawn position", ".motion");
  await b.until(`document.querySelector(".range input").value === "0"`);
  await choose("Wall");
  await b.press("Why does it not move?", ".motion");
  await b.until(`document.querySelector(".reasons")?.textContent.includes("Wall is not joined to anything")`);
  await choose("Carriage");
  await b.press("Why does it not move?", ".motion");
  await b.until(`document.querySelector(".reasons")?.textContent.includes("Slide can move from 0 to 360")`);
  assert.equal((await state()).document.assemblies[0].joints[0].id, joint);
});

test("shafts in bearings get their joints with one click", async () => {
  await s.call("new", { name: "Shafts", season: 2026 });
  const root = (await state()).document.root;
  const add = (key, x, z, length) => s.call("run", { command: { do: "put_instance", assembly: root, instance: { name: `${key} ${x} ${z}`, source: { type: "component", key, length }, transform: { at: [x, 0, z], rotation: [0, 0, 0, 1] } } } });
  for (const x of [0, 80]) {
    await add("wcp-hex-shaft-1-2", x, 0, 100);
    for (const z of [10, 80]) await add("ttb-bearing-1-2-hex", x, z);
  }
  await reload();
  await b.press("Move joints", ".bottom .tabs");
  await b.press("Suggest joints", ".motion");
  await b.until(`document.querySelectorAll(".reasons li").length === 3`);
  await shot("c09-suggest");
  await b.press("Let it turn", ".reasons");
  await b.until(`document.querySelectorAll(".reasons li").length === 1`);
  await b.press("Let it turn", ".reasons");
  const d = await becomes((d) => d.assemblies[0].joints.filter((j) => j.kind === "revolute").length === 2, "two joints");
  assert.equal(d.assemblies[0].joints.length, 2);
  await b.until(`document.querySelector(".reasons").textContent.includes("Every shaft in two bearings")`);
});

test("collisions of the large robot are quick, and quicker the second time", async () => {
  await large(s.call);
  const first = await s.call("collisions");
  const second = await s.call("collisions");
  console.log(`collisions: ${first.count} of ${first.pairs} pairs in ${first.positions} positions, ${first.ms.toFixed(0)} ms, again ${second.ms.toFixed(0)} ms`);
  console.log(first.hits.map((h) => `${h.names.join(" + ")} ${JSON.stringify(h.ranges)} ${h.share.toFixed(3)}`).join("\n"));
  await s.call("why", { path: (await leaves()).at(-1).path });
  const third = Date.now();
  await s.call("why", { path: (await leaves()).find((l) => l.name === "Carriage" || l.name.includes("rm")).path });
  console.log(`why: ${Date.now() - third} ms`);
  assert.ok(first.pairs > 10 && first.ms < 10000 && second.known === second.pairs && second.ms < first.ms);
  assert.deepEqual(second.hits, first.hits);
});

test("targets of the field and own ones say which position reaches them", async () => {
  const { small } = await import("./robots.mjs");
  await small(s.call, "Reach");
  await reload();
  await b.press("Move joints", ".bottom .tabs");
  await b.press("Which places can it reach?", ".targets");
  await b.until(`document.querySelectorAll(".targets tr").length === 7`);
  const row = (text) => `[...document.querySelectorAll(".targets tr")].find((r) => r.textContent.includes(${JSON.stringify(text)}))`;
  assert.match(await b.js(`${row("low rung")}.textContent`), /^Reached.*°|mm/);
  assert.match(await b.js(`${row("Hub")}.textContent`), /^Not reached.*mm missing/);
  await b.js(`${row("low rung")}.scrollIntoView({ block: "center" })`);
  await b.js(`${row("low rung")}.click()`);
  await b.until(`${row("low rung")}.hasAttribute("aria-current") && view.extra.children.length === 1`);
  await shot("c10-targets");
  await b.press("Own target", ".targets");
  await becomes((d) => d.extra.targets?.length === 1, "an own target");
  await b.until(`document.querySelectorAll(".targets tr").length === 8`);
  await b.fill("css:[aria-label='Lowest height']", "300", ".targets");
  await becomes((d) => d.extra.targets[0].low === 300, "300 mm");
  await b.fill("css:[aria-label='Outside the frame']", "3000", ".targets");
  await becomes((d) => d.extra.targets[0].out === 3000, "3000 mm outside");
  await b.until(`/^Not reached.*mm missing/.test([...document.querySelectorAll(".targets tr")].at(-1).textContent)`);
  await shot("c11-own-target");
  await b.press("Delete", ".targets");
  await becomes((d) => !d.extra.targets, "no own target");
  // Only the chosen part
  await choose("Arm");
  await b.press("Only with the selected part", ".targets");
  await b.until(`document.querySelector(".targets .actions").textContent.includes("with Arm")`);
  await large(s.call);
  const r = await s.call("targets", {});
  console.log(`targets of the large robot: ${r.ms.toFixed(0)} ms`);
  assert.ok(r.targets.length === 7 && r.ms < 5000);
});

test("the stress of a plate with holes is a colour picture", async () => {
  await s.call("new", { name: "Plate", season: 2026 });
  await s.call("template", { template: { template: "gearbox", width_mm: 180, height_mm: 100, spacing_mm: 50, thickness_mm: 6 } });
  await reload();
  const plate = (await leaves()).find((l) => l.name.includes("late"));
  await choose(plate.name);
  await b.press("Strength with the holes…");
  const count = await b.until(`document.querySelectorAll(".sheet .hole").length`);
  assert.ok(count >= 4, `${count} holes`);
  const hole = (n) => `document.querySelectorAll(".sheet .hole")[${n}]`;
  const press = async (n) => b.click(...(await b.js(`(() => { const r = ${hole(n)}.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`)));
  const places = (await s.call("plate_strength", { part: (await state()).document.parts.find((p) => p.name === plate.name)?.id ?? (await state()).document.parts[0].id })).holes;
  const far = places.map((h, n) => [h.at[0], n]).sort((x, y) => x[0] - y[0]).map((x) => x[1]);
  await press(far[0]);
  await press(far[1]);
  assert.match(await b.js(`${hole(far[0])}.getAttribute("aria-label")`), /held/);
  await press(far.at(-1));
  await press(far.at(-1));
  assert.match(await b.js(`${hole(far.at(-1))}.getAttribute("aria-label")`), /with force/);
  await b.until(`document.querySelector(".plate .result")`);
  const safety = () => b.js(`parseFloat(document.querySelector(".plate .result b").textContent.replaceAll(",", "").match(/[\\d.]+/)[0])`);
  const one = await safety();
  await b.fill("css:[aria-label='Force up']", "-1000", ".plate");
  await b.until(`parseFloat(document.querySelector(".plate .result b").textContent.replaceAll(",", "").match(/[\\d.]+/)[0]) < ${one / 5}`);
  near((await safety()) * 10, one, one * 0.05);
  const part = (await state()).document.parts.find((p) => /plate/i.test(p.name)).id;
  const quick = await s.call("plate_strength", { part, held: [far[0]], loaded: [far.at(-1)], force: [0, 100, 50] });
  console.log(`plate: ${quick.result.triangles.length} triangles, ${quick.ms.toFixed(0)} ms, in and out of the plane`);
  // The picture has many colours
  const colours = await b.js(`(() => { const c = document.querySelector(".sheet canvas"), d = c.getContext("2d").getImageData(0, 0, c.width, c.height).data, seen = new Set(); for (let i = 0; i < d.length; i += 4) d[i + 3] === 255 && seen.add((d[i] >> 4) * 256 + (d[i + 1] >> 4) * 16 + (d[i + 2] >> 4)); return seen.size; })()`);
  assert.ok(colours > 15, `${colours} colours`);
  assert.match(await b.js(`document.querySelector(".plate").textContent`), /This is an estimate/);
  await shot("c12-plate");
  await b.fill("css:[aria-label='Force out of the plate']", "200", ".plate");
  await wait(1500);
  await shot("c13-plate-out");
  await b.press("Close", "dialog");
});

test("the strength of a frame colours the tubes", async () => {
  const { small } = await import("./robots.mjs");
  await small(s.call, "Frame");
  await reload();
  console.log((await leaves()).map((l) => l.name).join(", "));
  await b.press("Strength", ".tabs");
  await choose("Arm");
  await b.press("Force on the selected part", ".frames");
  await becomes((d) => d.extra.loads?.forces.length === 1, "a force");
  await b.fill("css:[aria-label='Force along Z']", "-300", ".frames");
  await becomes((d) => d.extra.loads.forces[0].force[2] === -300, "300 N down");
  await choose("Chassis");
  await b.press("Hold the selected part", ".frames");
  await becomes((d) => d.extra.loads.held.length === 1, "a held part");
  await b.until(`document.querySelector(".frames table, .frames > .warn")`);
  await shot("c14-frame");
  assert.ok(await b.js(`document.querySelectorAll(".frames table tr").length > 2 && view.tint.size > 1`));
  await b.press("Delete", ".frames .loads");
  await becomes((d) => d.extra.loads.held.length === 0, "nothing held");
  await b.press("Checks", ".tabs");
});

test("a shaft of the gearbox under a torque", async () => {
  await s.call("new", { name: "Shaft", season: 2026 });
  const root = (await state()).document.root;
  const put = (name, source, z) => s.call("run", { command: { do: "put_instance", assembly: root, instance: { name, source, transform: { at: [0, 0, z], rotation: [0, 0, 0, 1] } } } });
  await put("Axle", { type: "component", key: "wcp-hex-shaft-1-2", length: 100 }, 0);
  for (const z of [0, 90]) await put(`Bearing ${z}`, { type: "component", key: "ttb-bearing-1-2-hex" }, z);
  for (const [teeth, z] of [[20, 20], [40, 60]]) {
    const feature = { name: "Gear", type: "gear", frame: { origin: [0, 0, 0], z: [0, 0, 1], x: [1, 0, 0] }, teeth, module_mm: 1.27, width: 12.7, pressure_angle: 20, bore: { shape: "hex", across_flats: 12.7 } };
    const r = await s.call("run", { command: { do: "put_part", part: { name: `Gear ${teeth}`, material: "steel", features: [feature] } } });
    await put(`Gear ${teeth}`, { type: "part", id: r.touched[0] }, z);
  }
  await reload();
  await b.press("Strength", ".tabs");
  await choose("Axle");
  await b.press("Is the selected shaft strong enough?", ".shaft");
  await b.until(`document.querySelector(".shaft .pad")`);
  await shot("c15-shaft");
  const text = await b.js(`document.querySelector(".shaft .pad").textContent`);
  console.log(text);
  // The same forces as in the test of the core: 10 Nm at 12.7 mm and 20 degrees are 838 N
  assert.match(text, /^Safety [\d.]+×.*Gear 40: 419 N · Gear 20: 838 N/);

});

test("times of the strength on the large robot", async () => {
  await large(s.call);
  const [rail, other] = (await leaves()).filter((l) => /tube|rail|bar/i.test(l.name));
  await s.call("run", { command: { do: "set_data", key: "loads", value: { held: [rail.path], forces: [{ path: other.path, force: [0, 0, -100] }] } } });
  try {
    const r = await s.call("frame_strength");
    console.log(`frame: ${r.members.length} members, ${r.screws.length} screws, ${r.stiff} stiff, ${r.ms.toFixed(0)} ms, safety ${r.lowest_safety}`);
    assert.ok(r.ms < 10000);
  } catch (e) {
    console.log(`frame: ${rail.name}, ${other.name}: ${e.message}`);
    throw e;
  }
});

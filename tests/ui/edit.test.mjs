/** Arranging, groups, locks, box selection, menus, replacing, pieces apart and measures. Run: node --test tests/ui/edit.test.mjs */
import assert from "node:assert/strict";
import { join } from "node:path";
import { after, before, test as step } from "node:test";
import { browser, wait } from "./browser.mjs";
import { server } from "./server.mjs";

const shots = process.env.SHOTS;
let s, b;
const state = () => s.call("state");
const shot = async (name) => shots && (await wait(400), await b.shot(join(shots, `${name}.png`)));
const near = (a, b, by = 1e-3) => assert.ok(Math.abs(a - b) <= by, `${a} is not ${b}`);
async function becomes(check, what) {
  for (let i = 0; i < 200; i++) {
    const now = await state();
    if (check(root(now.document), now)) return root(now.document);
    await wait(50);
  }
  throw new Error(`the project does not get: ${what}`);
}
const root = (d) => d.assemblies.find((a) => a.id === d.root);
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
const reload = async () => (await b.js("location.reload()"), await wait(300), await b.until("document.documentElement.dataset.ready !== undefined"));
const row = (name) => `[...document.querySelectorAll(".left .leaf .name")].find((x) => x.textContent.trim() === ${JSON.stringify(name)})`;
const middle = async (name) => {
  await b.until(row(name));
  return b.js(`(() => { const e = ${row(name)}; e.scrollIntoView({ block: "nearest" }); const r = e.getBoundingClientRect(); return [r.x + 40, r.y + r.height / 2]; })()`);
};
const MOD = 4, SHIFT = 8;
const choose = async (name, modifiers = 0) => b.click(...(await middle(name)), { modifiers });
const chosen = () => b.js(`[...document.querySelectorAll(".left .leaf[aria-current]")].map((x) => x.textContent.trim()).sort()`);
const right = async (x, y) => {
  await b.mouse("mouseMoved", x, y, { buttons: 0, button: "none" });
  await b.mouse("mousePressed", x, y, { button: "right", buttons: 2 });
  await b.mouse("mouseReleased", x, y, { button: "right", buttons: 0 });
};
const at = async (name) => (await s.call("scene")).leaves.find((l) => l.name === name).matrix.slice(12, 15);
const BASE = { origin: [0, 0, 0], z: [0, 0, 1], x: [1, 0, 0] };
const plate = async (name, size, points, place, rotation = [0, 0, 0, 1]) => {
  const hole = { name: "Holes", type: "hole", frame: { ...BASE, origin: [0, 0, size[2]] }, points, diameter: 5.1, depth: null };
  const features = [{ name: "Plate", type: "box", frame: { ...BASE, origin: [-size[0] / 2, -size[1] / 2, 0] }, size, mode: "add" }, ...(points.length ? [hole] : [])];
  const { document } = await state();
  await s.call("run", { command: { do: "put_part", part: { name, material: "aluminium_6061", features }, place: { assembly: document.root, transform: { at: place, rotation } } } });
};
/** Three plates: the tab has its holes over the ones of the base */
const plates = async () => {
  await s.call("new", { name: "Edit", season: 2026 });
  await plate("Base", [200, 100, 6], [[-80, -30], [-80, 30], [80, -30]], [0, 0, 0]);
  await plate("Tab", [60, 100, 6], [[-10, -30], [-10, 30]], [-70, 0, 6]);
  await plate("Loose", [30, 20, 10], [[0, 0]], [200, 0, 0]);
  await reload();
  await b.until("view.data.leaves.length === 3 && view.batches.length === 3");
  await b.js("view.fit([0.1, -0.7, 1])");
  await wait(300);
};

before(async () => {
  s = await server();
  await s.call("set_settings", { settings: { ...(await s.call("settings")).settings, welcomed: true } });
  b = await browser(s.url);
  await b.until("document.documentElement.dataset.ready !== undefined");
});
after(async () => {
  await b?.close();
  s?.stop();
});

test("a row of copies is shown before it is made", async () => {
  await plates();
  await choose("Loose");
  await b.key("a", { code: "KeyA" });
  await b.until(`view.overlay.children[0]?.children.length === 1`);
  await b.fill("css:[aria-label='Number, with this one']", "4", ".arrange");
  await b.until("view.overlay.children[0].children[0]?.count === 3");
  // The distance was found by the program, and now it is written
  await b.until(`document.querySelector(".arrange [aria-label=Distance]").value === "38.1"`);
  await b.fill("css:[aria-label=Distance]", "2in", ".arrange");
  await wait(400);
  await shot("e01-row");
  assert.equal(root((await state()).document).instances.length, 3);
  await b.press("Apply", ".arrange");
  const a = await becomes((a) => a.instances.length === 6, "three copies");
  assert.deepEqual(a.instances.map((i) => i.transform.at[0]).slice(3).sort((x, y) => x - y).map((x) => Math.round(x * 10)), [2508, 3016, 3524]);
  await b.until("view.overlay.children[0].children.length === 0");
  await b.until(`document.querySelectorAll(".left .leaf[aria-current]").length === 3`);
  await b.press("Undo", ".top");
  await becomes((a) => a.instances.length === 3, "one step back");
});

test("circle, mirror, align and between, with what the window says", async () => {
  await choose("Loose");
  await b.key("a", { code: "KeyA" });
  await b.press("Circle of copies", ".arrange");
  await b.fill("css:[aria-label='Number, with this one']", "6", ".arrange");
  await b.until("view.overlay.children[0].children[0]?.count === 5");
  await shot("e02-circle");
  await b.press("Mirror", ".arrange");
  await b.press("Across X", ".arrange");
  await b.until("view.overlay.children[0].children[0]?.count === 1");
  await b.press("Apply", ".arrange");
  const a = await becomes((a) => a.instances.length === 4, "a mirrored item");
  near(a.instances.at(-1).transform.at[0], -200, 0.1);
  await b.press("Undo", ".top");
  await becomes((a) => a.instances.length === 3, "one step back");

  // One item cannot be aligned, and the button is off
  await choose("Loose");
  await b.key("a", { code: "KeyA" });
  await b.press("Align", ".arrange");
  await b.until(`document.querySelector(".arrange .warn")?.textContent.includes("at least two")`);
  assert.ok(await b.js(`document.querySelector(".arrange .main").disabled`));
  await choose("Base");
  await choose("Loose", MOD);
  await b.press("Low", ".arrange");
  await b.until(`!document.querySelector(".arrange .main").disabled`);
  await b.press("Apply", ".arrange");
  await becomes((a) => Math.abs(a.instances[2].transform.at[1] + 40) < 1e-6, "the low sides together");
  await b.press("Undo", ".top");
  await wait(200);
  await b.key("Escape");
  await b.key("Escape");
});

test("exact place and angle, a turn by degrees, and straight again", async () => {
  await choose("Loose");
  await b.fill("css:[aria-label='Angle about Z']", "30", ".right");
  await becomes((a) => Math.abs(a.instances[2].transform.rotation[2] - Math.sin(Math.PI / 12)) < 1e-6, "30° about Z");
  near((await at("Loose"))[0], 200);
  await b.fill("css:[aria-label='Angle about X']", "20", ".right");
  await b.until(`document.querySelector(".right [aria-label='Angle about X']").value === "20" && document.querySelector(".right [aria-label='Angle about Z']").value === "30"`);
  await b.key("S", { code: "KeyS", modifiers: SHIFT });
  await becomes((a) => a.instances[2].transform.rotation.slice(0, 3).every((v) => Math.abs(v) < 1e-6), "a straight part");
  // The middle of two items
  await choose("Base");
  await choose("Loose", MOD);
  await b.until(`document.querySelector(".right").textContent.includes("Middle of the selection")`);
  await b.until(`+document.querySelector(".right .three [aria-label=X]").value > 0`);
  const x = +(await b.js(`document.querySelector(".right .three [aria-label=X]").value`));
  const [was, base] = [await at("Loose"), await at("Base")];
  await b.fill("css:.three [aria-label=X]", String(x + 100), ".right");
  await becomes((a) => Math.abs(a.instances[2].transform.at[0] - was[0] - 100) < 1e-3, "both 100 mm further");
  near((await at("Base"))[0], base[0] + 100);
  await b.press("Undo", ".top");
  await wait(300);
});

test("a rectangle takes what is inside, and to the left what it touches", async () => {
  await b.key("Escape");
  await b.js("view.fit([0, -0.001, 1])");
  await wait(300);
  const [p, q] = [await screen([150, -40, 0]), await screen([260, 40, 0])];
  const drag = async (from, to) => {
    await b.mouse("mouseMoved", ...from, { buttons: 0, button: "none", modifiers: SHIFT });
    await b.mouse("mousePressed", ...from, { modifiers: SHIFT });
    for (let i = 1; i <= 8; i++) (await b.mouse("mouseMoved", from[0] + ((to[0] - from[0]) * i) / 8, from[1] + ((to[1] - from[1]) * i) / 8, { modifiers: SHIFT }), await wait(16));
    if (shots && to[0] < from[0]) await shot("e03-rectangle");
    await b.mouse("mouseReleased", ...to, { modifiers: SHIFT });
    await wait(200);
  };
  const eye = await b.js("view.camera.position.toArray()");
  await drag(p, q);
  assert.deepEqual(await chosen(), ["Loose"]);
  // The base is only partly in it
  const [left, low] = [await screen([60, 60, 0]), await screen([225, -60, 0])];
  await drag(left, low);
  assert.deepEqual(await chosen(), ["Loose"]);
  await drag(low, left);
  assert.deepEqual(await chosen(), ["Base", "Loose"]);
  assert.deepEqual(await b.js("view.camera.position.toArray()"), eye, "the camera stays");
  assert.equal(await b.js(`document.querySelectorAll(".box").length`), 0);
});

test("the menu of the right button groups, locks and dissolves", async () => {
  await choose("Base");
  await choose("Loose", SHIFT);
  assert.deepEqual(await chosen(), ["Base", "Loose", "Tab"], "Shift takes the rows between");
  await right(...(await middle("Tab")));
  await b.find("Make a group", ".context");
  await shot("e04-menu");
  const before = [await at("Base"), await at("Loose")];
  await b.press("Make a group", ".context");
  await becomes((a) => a.instances.length === 1, "one group");
  assert.deepEqual([await at("Base"), await at("Loose")], before);
  const group = (await chosen())[0];
  await right(...(await middle(group)));
  await b.press("Lock", ".context");
  await becomes((a) => a.instances[0].locked === true, "a locked group");
  await b.key("m", { code: "KeyM" });
  assert.equal(await b.js("!!view.gizmo.object"), false, "a locked item has no handle");
  await b.until(`document.querySelector(".float")?.textContent === "It is locked."`);
  await b.key("Escape");
  await b.press("Unlock", ".left");
  await becomes((a) => !a.instances[0].locked, "an open lock");
  await choose(group);
  await right(...(await middle(group)));
  await b.press("Dissolve the group", ".context");
  await becomes((a) => a.instances.length === 3, "three items");
  assert.deepEqual([await at("Base"), await at("Loose")], before);
  // In the view: the item under the pointer, and nothing beside it
  await right(...(await screen([205, 5, 10])));
  await b.find("Duplicate", ".context");
  assert.deepEqual(await chosen(), ["Loose"]);
  await b.key("Escape");
  await b.until(`!document.querySelector(".context")`);
  await right(...(await screen([260, 90, 0])));
  await b.find("Paste", ".context");
  assert.deepEqual(await chosen(), []);
  await b.key("Escape");
});

test("a name is changed in the tree", async () => {
  const p = await middle("Loose");
  await b.click(...p);
  await b.click(...p, { clickCount: 2 });
  await b.until(`document.activeElement.closest(".left .leaf") && document.activeElement.tagName === "INPUT"`);
  await b.send("Input.insertText", { text: "Block" });
  await b.key("Enter");
  await becomes((a) => a.instances[2].name === "Block", "a new name");
  await b.press("Undo", ".top");
  await becomes((a) => a.instances[2].name === "Loose", "the old name");
});

test("another part takes the place, and the window says what could not stay", async () => {
  await plate("Thick tab", [60, 100, 9], [[-10, -30], [-10, 30]], [300, 200, 0]);
  await s.call("add_screws", { paths: [] });
  await reload();
  const screws = root((await state()).document).instances.length - 4;
  assert.ok(screws >= 4, `${screws}`);
  await choose("Tab");
  await right(...(await middle("Tab")));
  await b.press("Replace with another part", ".context");
  await b.fill("css:input[aria-label=Search]", "thick", "dialog");
  await b.press("css:.replace button", "dialog");
  await shot("e05-replace");
  await b.press("Replace", "dialog footer");
  await b.until(`document.querySelector("dialog .notes")?.textContent.includes("were removed")`);
  assert.match(await b.js(`document.querySelector("dialog").textContent`), /2 of 2 holes that hold something meet again/);
  await shot("e06-replaced");
  await b.press("Close", "dialog footer");
  const a = root((await state()).document);
  assert.ok(a.instances.length < 4 + screws);
  await b.press("Undo", ".top");
  await becomes((a) => a.instances.length === 4 + screws, "everything back");
});

test("a box keeps a place free", async () => {
  await b.key("Escape");
  await right(...(await screen([260, -90, 0])));
  await b.press("Box that keeps a place free", ".context");
  await b.fill("css:[aria-label='Height Z']", "40", "dialog");
  await shot("e07-box");
  await b.press("Add to robot", "dialog");
  await becomes((a) => a.instances.some((i) => i.name === "Free space"), "a box");
  const part = (await state()).document.parts.find((p) => p.name === "Free space");
  assert.deepEqual([part.mass_kg, part.features[0].size], [0, [100, 100, 40]]);
  await b.press("Undo", ".top");
  await wait(300);
});

test("Tab goes to the next hole, R turns, and a tilted part becomes straight on it", async () => {
  await plates();
  await b.js("view.fit([0.1, -0.7, 1])");
  // A small plate that is tilted, near the hole of the base at 80, -30
  const { document } = await state();
  await s.call("move", { paths: [[root(document).instances[2].id]], by: { at: [0, -30, 0], rotation: [0, 0, 0, 1] } });
  await plate("Tilted", [16, 16, 4], [[0, 0]], [130, -30, 8], [Math.sin(0.1), 0, 0, Math.cos(0.1)]);
  await reload();
  await b.until("view.data.leaves.length === 4 && view.batches.length === 4");
  await b.js("view.fit([0.1, -0.7, 1])");
  await wait(300);
  const drag = async (name, by, hold) => {
    await choose(name);
    await b.press("Move", ".tools");
    const from = await at(name);
    const [a, c, one] = [await screen(from), await screen([from[0] + by, from[1], from[2]]), await screen([from[0] + 1, from[1], from[2]])];
    const long = Math.hypot(one[0] - a[0], one[1] - a[1]);
    const tip = [a[0] + ((one[0] - a[0]) / long) * 60, a[1] + ((one[1] - a[1]) / long) * 60];
    await b.mouse("mouseMoved", ...tip, { buttons: 0, button: "none" });
    await b.mouse("mousePressed", ...tip);
    await b.mouse("mouseMoved", tip[0] + (c[0] - a[0]) / 4, tip[1] + (c[1] - a[1]) / 4);
    await b.until("snapping.ready > 0");
    for (let i = 2; i <= 12; i++) (await b.mouse("mouseMoved", tip[0] + ((c[0] - a[0]) * i) / 12, tip[1] + ((c[1] - a[1]) * i) / 12), await wait(16));
    await hold?.();
    await b.mouse("mouseReleased", tip[0] + c[0] - a[0], tip[1] + c[1] - a[1]);
    await wait(500);
  };
  const place = async (name) => root((await state()).document).instances.find((i) => i.name === name).transform;
  await drag("Tilted", -49, async () => {
    // The first choice can be a face; Tab finds the hole that also turns the part
    for (let i = 0; i < 12 && Math.abs(await b.js("view.handle.quaternion.x")) > 1e-6; i++) await b.key("Tab");
    await shot("e08-tilted");
  });
  let t = await place("Tilted");
  near(t.rotation[0], 0, 1e-6);
  near(t.at[0], 80, 1e-3);
  near(t.at[1], -30, 1e-3);

  await drag("Loose", -119, async () => {
    await b.until("snapping.choices > 1");
    const first = await b.js("view.handle.position.toArray()");
    await b.key("Tab");
    assert.notDeepEqual(await b.js("view.handle.position.toArray()"), first, "Tab goes to another place");
    await b.key("r", { code: "KeyR" });
    near(await b.js("view.handle.quaternion.z"), Math.SQRT1_2, 1e-6);
    await shot("e09-turned");
  });
  t = await place("Loose");
  near(Math.abs(t.rotation[2]), Math.SQRT1_2, 1e-6);
  await b.press("Undo", ".top");
  await wait(300);

  // With the switch the screw goes in after the drag
  await b.press("Put screws in when a part snaps to a hole", ".tools");
  await s.call("undo");
  await reload();
  await b.js("view.fit([0.1, -0.7, 1])");
  await b.press("Put screws in when a part snaps to a hole", ".tools");
  await plate("Lug", [16, 16, 6], [[0, 0]], [130, -30, 6]);
  await reload();
  await b.js("view.fit([0.1, -0.7, 1])");
  await wait(300);
  await b.press("Put screws in when a part snaps to a hole", ".tools");
  await drag("Lug", -49.5);
  near((await place("Lug")).at[0], 80, 1e-3);
  await becomes((a) => a.instances.some((i) => i.source.type === "component"), "a screw");
});

test("measures: a hole, an edge, two holes and two faces", async () => {
  await plates();
  await b.js("view.fit([0, -0.001, 1])");
  await wait(300);
  await b.press("Measure", ".tools");
  const text = (start) => b.until(`document.querySelector(".float b")?.textContent.startsWith(${JSON.stringify(start)}) && document.querySelector(".float").textContent`);
  // The rim of the hole at 80, -30
  await b.click(...(await screen([82.55, -30, 6])));
  await text("Ø 5.1 mm");
  const other = await screen([200, 2.55, 10]);
  await b.click(...other);
  assert.match(await text("123.693 mm"), /X 120 {2}Y 30 {2}Z/);
  await shot("e10-measure");
  // An edge alone
  await b.click(...(await screen([100, 20, 6])));
  assert.match(await text("100 mm"), /Y 100/);
  await b.key("Escape");
  // Two parallel faces, from the side
  await b.js("view.fit([1, -1.2, 0.8])");
  await wait(300);
  await b.press("Measure", ".tools");
  await b.click(...(await screen([100, 10, 3])));
  await b.until(`document.querySelector(".float b")?.textContent.startsWith("Flat face")`);
  await b.click(...(await screen([215, 0, 5])));
  await text("115 mm");
  await b.key("Escape");
});

test("pieces apart, the steps in 3D and the centre of mass", async () => {
  await s.call("new", { name: "Edit", season: 2026 });
  await s.call("template", { template: { template: "swerve_chassis", length_mm: 700, width_mm: 650, module: "sds-mk4i", motor: "wcp-kraken-x60" } });
  await reload();
  await b.until("view.data.leaves.length > 8 && view.batches.length > 2");
  await b.js("view.fit([-1, -1.3, 0.9])");
  const spread = () => b.js("(() => { const s = view.bounds(); return [s.max.x - s.min.x, s.min.z]; })()");
  const [wide, low] = await spread();
  await b.key("e", { code: "KeyE" });
  await b.until(`document.querySelector(".explode input")`);
  await b.until(`view.bounds().max.x - view.bounds().min.x > ${wide * 1.3}`);
  const [, floor] = await spread();
  assert.ok(floor > low - 0.01 && floor < low + 60, `${floor}`);
  await shot("e11-apart");
  // The project does not change, and all is back after it
  assert.equal((await state()).undo.length, 1);
  await b.key("Escape");
  await b.until(`!document.querySelector(".explode")`);
  near((await spread())[0], wide, 0.01);

  await b.key("E", { code: "KeyE", modifiers: SHIFT });
  await b.until(`/^1 \\/ \\d+$/.test(document.querySelector(".explode .num")?.textContent)`);
  const first = await b.js("view.shown.size");
  await b.press("Next step", ".explode");
  await b.press("Next step", ".explode");
  assert.ok((await b.js("view.shown.size")) > first);
  await shot("e12-steps");
  await b.press("Close the pieces", ".explode");
  assert.equal(await b.js("view.shown"), null);

  await b.key("b", { code: "KeyB" });
  await b.until("view.overlay.children[1]?.children.length === 2");
  await b.until(`document.querySelector(".float.low")?.textContent.startsWith("Centre of mass")`);
  await b.click(...(await b.js(`(() => { const r = document.querySelectorAll(".left .leaf .name")[0].getBoundingClientRect(); return [r.x + 40, r.y + 8]; })()`)));
  await b.until("view.overlay.children[1]?.children.length === 4");
  await shot("e13-centre");
  await b.key("b", { code: "KeyB" });
  await b.until("view.overlay.children[1]?.children.length === 0");
});

test("the side panels go away and come back", async () => {
  const wide = () => b.js(`view.renderer.domElement.getBoundingClientRect().width`);
  const old = await wide();
  await b.key("n", { code: "KeyN" });
  await b.until(`view.renderer.domElement.getBoundingClientRect().width > ${old + 400}`);
  await shot("e14-wide");
  await reload();
  assert.ok((await wide()) > old + 400, "it is remembered");
  await b.press("Hide or show the left panel", ".top");
  await b.press("Hide or show the right panel", ".top");
  await b.until(`Math.abs(view.renderer.domElement.getBoundingClientRect().width - ${old}) < 2`);
});

test("everything in Turkish and dark, without a missing text", async () => {
  const { settings } = await s.call("settings");
  await s.call("set_settings", { settings: { ...settings, language: "tr", theme: "dark" } });
  await plates();
  await choose("Loose");
  for (const name of ["Sırada kopyalar", "Dairede kopyalar", "Aynala", "Hizala", "Eşit aralık", "İki ögenin arasına", "Robotun ortasına", "Açıyla döndür"]) {
    if (!(await b.js(`!!document.querySelector(".arrange")`))) await b.key("a", { code: "KeyA" });
    await b.press(name, ".arrange");
    await wait(250);
  }
  await shot("e15-turkish");
  await b.key("Escape");
  await right(...(await middle("Loose")));
  await wait(200);
  await shot("e16-turkish-menu");
  await b.press("Başka parçayla değiştir", ".context");
  await wait(200);
  await b.press("css:dialog header .icon");
  await b.key("E", { code: "KeyE", modifiers: SHIFT });
  await wait(400);
  await b.key("Escape");
  await b.key("b", { code: "KeyB" });
  await wait(400);
  await shot("e17-turkish-centre");
  assert.deepEqual(await b.js("[...missing]"), []);
  assert.deepEqual(b.problems, []);
});

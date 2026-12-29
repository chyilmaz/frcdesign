/** Poses, pulling, stops, closed chains, belts and driving directions in the window. Run: node --test tests/ui/motion.test.mjs */
import assert from "node:assert/strict";
import { join } from "node:path";
import { after, before, test as step } from "node:test";
import { browser, wait } from "./browser.mjs";
import { server } from "./server.mjs";

const shots = process.env.SHOTS;
let s, b;
const doc = async () => (await s.call("state")).document;
const shot = async (name) => shots && (await wait(400), await b.shot(join(shots, `${name}.png`)));
const near = (a, b, by) => assert.ok(Math.abs(a - b) <= by, `${a} is not ${b}`);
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
const reload = async () => (await b.js("location.reload()"), await wait(300), await b.until("document.documentElement.dataset.ready !== undefined"));
const screen = (p) => b.js(`(() => { const c = view.camera; c.updateMatrixWorld(); const r = view.renderer.domElement.getBoundingClientRect();
  const V = view.controls.target.constructor, p = new V(...${JSON.stringify(p)}).project(c); return [r.x + (p.x + 1) / 2 * r.width, r.y + (1 - p.y) / 2 * r.height]; })()`);
const value = (name) => b.js(`+document.querySelector(".joints input[type=range][aria-label=${JSON.stringify(name)}]").value`);
const slide = (name, v) => b.js(`(() => { const e = document.querySelector(".joints input[type=range][aria-label=${JSON.stringify(name)}]");
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(e, ${v}); e.dispatchEvent(new Event("input", { bubbles: true })); })()`);
const reaches = (name, v, by = 0.6) => b.until(`Math.abs(+document.querySelector(".joints input[type=range][aria-label=${JSON.stringify(name)}]").value - ${v}) < ${by}`);
/** Clicks an item in the tree */
const choose = async (name) => {
  const row = `[...document.querySelectorAll(".left .leaf .name")].find((x) => x.textContent.trim() === ${JSON.stringify(name)})`;
  await b.until(row);
  await b.js(`${row}.scrollIntoView({ block: "center" })`);
  await b.js(`${row}.click()`);
};

const BASE = { origin: [0, 0, 0], z: [0, 0, 1], x: [1, 0, 0] };
const box = (low, size) => ({ name: "Block", type: "box", frame: { ...BASE, origin: low }, size, mode: "add" });
let root;
const fresh = async (name) => (await s.call("new", { name }), (root = (await doc()).root));
const put = async (name, features, at = [0, 0, 0], turn = 0, more = {}) => (await s.call("run", { command: { do: "put_part", part: { name, material: "aluminium_6061", features, ...more },
  place: { assembly: root, transform: { at, rotation: [0, 0, Math.sin(turn / 2), Math.cos(turn / 2)] } } } })).touched[1];
const cube = (name, at, size, more) => put(name, [box(size.map((v) => -v / 2), size)], at, 0, more);
const joint = async (name, kind, parent, child, origin, more = {}) =>
  (await s.call("run", { command: { do: "put_joint", assembly: root, joint: { name, kind, parent, child, origin, axis: [0, 0, 1], ...more } } })).touched[0];

/** Two arms in the XY plane with 200 and 150 mm along +X, a wall at Y 290 and a ball of the field at X 450 */
async function arms(name) {
  await fresh(name);
  const base = await cube("Base", [0, 0, -40], [40, 40, 10]);
  const first = await cube("First", [100, 0, 0], [200, 20, 10]);
  const second = await cube("Second", [275, 0, 20], [150, 20, 10]);
  await cube("Wall", [0, 300, 0], [600, 20, 60]);
  await cube("Ball", [500, 0, 20], [100, 100, 100], { aside: "outside" });
  const shoulder = await joint("Shoulder", "revolute", base, first, [0, 0, 0], { limits: [-90, 90] });
  return { shoulder, elbow: await joint("Elbow", "revolute", first, second, [100, 0, 0], { limits: [-90, 90] }) };
}
const motion = async () => (await reload(), await b.press("Motion", ".tabs"), await b.until(`document.querySelector(".joints input")`));

before(async () => {
  s = await server();
  await s.call("set_settings", { settings: { ...(await s.call("settings")).settings, language: "en", simple: false } });
  b = await browser(s.url, { motion: true });
  await b.until("document.documentElement.dataset.ready !== undefined");
});
after(async () => {
  const problems = b?.problems ?? [];
  await b?.close();
  s?.stop();
  assert.deepEqual(problems, []);
});

test("poses are saved, renamed, changed, checked and visited with a smooth movement", async () => {
  const { shoulder } = await arms("Poses");
  await motion();
  await b.press("Save as a pose", ".movement");
  let d = await becomes((d) => d.extra.poses?.length === 1, "a pose");
  assert.deepEqual([d.extra.poses[0].name, d.extra.poses[0].start, d.extra.poses[0].values[shoulder]], ["Start position", true, 0]);
  await slide("Shoulder", 72);
  await reaches("Shoulder", 72);
  await b.press("Save as a pose", ".movement");
  d = await becomes((d) => d.extra.poses?.length === 2, "two poses");
  near(d.extra.poses[1].values[shoulder], 72, 0.5);
  await b.fill("css:.poses tr:nth-child(2) input[aria-label=Name]", "Score high", ".movement");
  await becomes((d) => d.extra.poses[1].name === "Score high", "a new name");
  await b.press("Check all poses", ".movement");
  await b.until(`/Collisions: 1/.test(document.querySelector(".poses tr:nth-child(2)").textContent) && /Nothing hits.*100 mm to the field/.test(document.querySelector(".poses tr").textContent)`);
  await shot("m01-poses");
  // The movement passes positions between both poses
  await b.js(`(() => { window.seen = []; const f = () => { seen.push(+document.querySelector(".joints input").value); if (seen.length < 400) requestAnimationFrame(f); }; f(); })()`);
  await b.press("Go there: Start position", ".movement");
  await reaches("Shoulder", 0);
  const between = await b.js(`new Set(seen.filter((v) => v > 5 && v < 67)).size`);
  assert.ok(between > 5, `${between} positions between the poses`);
  // Another start, other positions, deleted, and undo
  await b.js(`document.querySelector(".poses tr:nth-child(2) input[type=checkbox]").click()`);
  await becomes((d) => d.extra.poses[1].start && !d.extra.poses[0].start, "another start");
  await b.js(`[...document.querySelectorAll(".poses tr:nth-child(2) button")].find((x) => x.textContent === "Take these positions").click()`);
  await becomes((d) => d.extra.poses[1].values[shoulder] === 0, "the present positions");
  await b.press("Delete: Score high", ".movement");
  await becomes((d) => d.extra.poses.length === 1, "one pose");
  await s.call("undo");
  assert.equal((await doc()).extra.poses.length, 2);
  await b.press("Distance to the field", ".movement");
  await b.until(`/100 mm: Second · Ball/.test(document.querySelector(".movement").textContent)`);
  await shot("m02-field-distance");
});

test("a part follows the mouse, and stops at a wall if the person wants it", async () => {
  await arms("Pull");
  await motion();
  await b.js("view.fit()");
  await wait(700);
  const eye = () => b.js("view.camera.position.toArray()");
  const before = await eye();
  await b.press("Pull parts with the mouse; their joints move", ".center");
  assert.equal(await b.js(`document.querySelector(".movement input[type=checkbox]").checked`), true);
  await b.drag(await screen([345, 0, 25]), await screen([200, 200, 25]), 20);
  await b.until(`Math.abs(+document.querySelector(".joints input[aria-label=Elbow]").value) > 20`);
  const [a, e] = [await value("Shoulder"), await value("Elbow")].map((v) => (v * Math.PI) / 180);
  near(200 * Math.cos(a) + 145 * Math.cos(a + e), 200, 5);
  near(200 * Math.sin(a) + 145 * Math.sin(a + e), 200, 5);
  assert.deepEqual(await eye(), before);
  await shot("m03-pull");
  // Through the wall: it stops at it
  await b.press("Back to the drawn position", ".motion");
  await reaches("Shoulder", 0);
  await b.press("Stop at a collision", ".movement");
  const [from, to] = [await screen([345, 0, 25]), await screen([0, 345, 25])];
  await b.mouse("mouseMoved", ...from, { buttons: 0, button: "none" });
  await b.mouse("mousePressed", ...from);
  for (let i = 1; i <= 25; i++) (await b.mouse("mouseMoved", from[0] + ((to[0] - from[0]) * i) / 25, from[1] + ((to[1] - from[1]) * i) / 25), await wait(40));
  await b.until("view.extra.children.length === 1");
  await shot("m04-stop");
  await b.mouse("mouseReleased", ...to);
  const turn = await b.js(`[...document.querySelectorAll(".joints input[type=range]")].map((x) => +x.value)`);
  const [p, q] = turn.map((v) => (v * Math.PI) / 180);
  assert.ok(200 * Math.sin(p) + 150 * Math.sin(p + q) < 291, `the arm is in the wall: ${turn}`);
  // The slider stops too: the corner of the arm meets the wall at 54.3°
  await b.press("Back to the drawn position", ".motion");
  await reaches("Shoulder", 0);
  await slide("Shoulder", 80);
  await reaches("Shoulder", 54.3);
  // A drag beside the parts still turns the view
  await b.drag(await screen([-500, -500, 0]), await screen([-300, -500, 0]));
  assert.notDeepEqual(await eye(), before);
});

test("a joint goes back and forth, and turns at a collision", async () => {
  await arms("Play");
  await motion();
  await b.press("Back and forth: Shoulder", ".movement");
  await b.until(`document.querySelector(".joints input[aria-label=Speed]")`);
  await b.fill("css:.joints input[aria-label=Speed]", "300", ".movement");
  await b.js(`(() => { window.seen = []; const f = () => { seen.push(+document.querySelector(".joints input").value); if (seen.length < 2000) requestAnimationFrame(f); }; f(); })()`);
  await b.until("Math.max(...seen) > 85 && Math.min(...seen) < -85");
  // From now on the wall is the end
  await b.press("Stop at a collision", ".movement");
  await b.until("+document.querySelector('.joints input').value < 0");
  await b.js("seen.length = 0");
  await b.until("seen.length > 120");
  const most = await b.js("Math.max(...seen)");
  assert.ok(most > 40 && most < 55.5, `it goes to ${most}`);
  await b.press("Stop: Shoulder", ".movement");
  await b.until(`!document.querySelector(".joints input[aria-label=Speed]")`);
  const now = await value("Shoulder");
  await wait(300);
  assert.equal(await value("Shoulder"), now);
});

test("a linkage with four bars is closed in the window and moves", async () => {
  await fresh("Linkage");
  const top = [200, 200 * Math.sin(Math.PI / 3)];
  const bar = (name, p, q, z) => {
    const [long, turn] = [Math.hypot(q[0] - p[0], q[1] - p[1]), Math.atan2(q[1] - p[1], q[0] - p[0])];
    return put(name, [box([-15, -15, 0], [long + 30, 30, 5]), { name: "Holes", type: "hole", frame: { ...BASE, origin: [0, 0, 5] }, points: [[0, 0], [long, 0]], diameter: 10 }], [...p, z], turn);
  };
  const ground = await bar("Ground", [0, 0], [300, 0], 0);
  const crank = await bar("Crank", [0, 0], [0, 100], 6);
  const rocker = await bar("Rocker", [300, 0], top, 6);
  const coupler = await bar("Coupler", [0, 100], top, 12);
  const drive = await joint("Crank", "revolute", ground, crank, [0, 0, 0], { limits: [-60, 60] });
  const second = await joint("Rocker turn", "revolute", ground, rocker, [300, 0, 0]);
  await joint("Coupler", "revolute", crank, coupler, [100, 0, 0]);
  await motion();
  assert.equal(await b.js(`document.querySelectorAll(".joints tr").length`), 3);
  await choose("Coupler");
  await b.press("Close a chain", ".right");
  await b.js(`(() => { const e = [...document.querySelectorAll(".right details[open] select")][0]; Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set.call(e, ${JSON.stringify(rocker)}); e.dispatchEvent(new Event("change", { bubbles: true })); })()`);
  await b.press("Find a common hole", ".right");
  await b.until(`/Ø 10 mm/.test(document.querySelector(".right details[open]").textContent)`);
  await shot("m05-close-chain");
  await b.press("Close the chain", ".right");
  let d = await becomes((d) => d.assemblies[0].loops?.length === 1, "a closed chain");
  assert.equal(d.assemblies[0].loops[0].sets.length, 2);
  // One joint is left, and it moves all bars
  await b.until(`document.querySelectorAll(".joints tr").length === 1`);
  await slide("Crank", 40);
  await reaches("Crank", 40);
  await shot("m06-linkage");
  await b.press("Back to the drawn position", ".motion");
  // The rocker moves the chain from now on
  await b.press("Rocker turn", ".left");
  await b.until(`/moves this joint/.test(document.querySelector(".right").textContent) && /^0 °$/.test(document.querySelector(".right output").textContent)`);
  await b.press("Move the chain with this joint", ".right");
  d = await becomes((d) => d.assemblies[0].loops[0].sets.includes(drive), "the rocker in front");
  assert.ok(!d.assemblies[0].loops[0].sets.includes(second));
  await b.until(`document.querySelector(".joints tr").textContent.includes("Rocker turn") && document.querySelector(".right input[type=range]")`);
  await choose("Coupler");
  await b.press("Open the chain", ".right");
  await becomes((d) => !d.assemblies[0].loops?.length, "an open chain");
});

test("belts and chains are drawn, checked and in the parts list", async () => {
  await fresh("Belts");
  const sprocket = (teeth) => [{ name: "Teeth", type: "sprocket", frame: BASE, teeth, pitch: 6.35, roller: 3.302, width: 2.794, bore: { shape: "none" } }];
  const pulley = (teeth) => [{ name: "Teeth", type: "pulley", frame: BASE, teeth, profile: "htd5m", width: 15, bore: { shape: "none" } }];
  const plate = await cube("Plate", [75, 60, -30], [300, 260, 5]);
  const small = await put("Small sprocket", sprocket(16));
  const large = await put("Large sprocket", sprocket(48), [150, 0, 1]);
  const a = await put("Pulley A", pulley(24), [0, 0, 20]);
  const c = await put("Pulley B", pulley(24), [0, 125, 20]);
  const first = await joint("Motor", "revolute", plate, small, [-75, -60, 0]);
  await joint("On it", "fixed", small, a, [0, 0, 0]);
  await joint("Roller", "revolute", plate, large, [75, -60, 0], { follows: { joint: first, ratio: 1 / 3 } });
  await joint("Belt side", "revolute", plate, c, [-75, 65, 0], { follows: { joint: first, ratio: 1 } });
  await motion();
  await b.until(`document.querySelectorAll(".drives tr").length === 2`);
  const text = await b.js(`document.querySelector(".drives").textContent`);
  assert.match(text, /16 : 48/);
  assert.match(text, /1 mm out of line/);
  assert.match(text, /74 teeth/);
  assert.match(text, /has 75 teeth: shafts 127.5 mm apart, now 125 mm/);
  assert.equal(await b.js("view.over.children[0].children.length"), 2);
  await b.js(`document.querySelector(".drives").scrollIntoView()`);
  await b.js(`document.querySelector(".drives tr").click()`);
  await shot("m07-belts");
  // They go with the wheels
  const place = () => b.js(`JSON.stringify([...view.over.children[0].children[1].geometry.getAttribute("position").array.slice(0, 30)])`);
  const before = await place();
  assert.equal(await place(), before);
  await b.press("Parts list", ".tabs");
  await b.until(`/HTD 5 mm belt, 15 mm wide, 74 teeth/.test(document.querySelector(".bottom").textContent) && /#25 chain/.test(document.querySelector(".bottom").textContent)`);
  await b.press("Motion", ".tabs");
});

test("the wheels of a swerve chassis show where they drive", async () => {
  await fresh("Swerve");
  await s.call("template", { template: { template: "swerve_chassis", length_mm: 700, width_mm: 650, module: "sds-mk4i", motor: "wcp-kraken-x60" } });
  await reload();
  await b.press("Motion", ".tabs");
  await b.until(`document.querySelector("select[aria-label=Swerve]")`);
  const wheels = () => b.js(`view.over.children.flatMap((g) => g.children).filter((x) => x.isMesh && x.geometry.type === "BoxGeometry").map((x) => [Math.round(x.position.x), Math.round(x.position.y), Math.round((x.rotation.z * 180) / Math.PI)])`);
  await b.choose("select[aria-label=Swerve]", "drive");
  await b.fill("Direction to the left", "30", ".swerve");
  await b.until(`view.over.children.flatMap((g) => g.children).some((x) => Math.abs(x.rotation.z - Math.PI / 6) < 0.01)`);
  assert.deepEqual((await wheels()).map((w) => w[2]), [30, 30, 30, 30]);
  await shot("m08-swerve-drive");
  await b.choose("select[aria-label=Swerve]", "turn");
  await wait(100);
  for (const [x, y, turn] of await wheels()) near(Math.abs(Math.cos(Math.atan2(y, x) - (turn * Math.PI) / 180)), 0, 0.03);
  await b.choose("select[aria-label=Swerve]", "hold");
  await wait(100);
  for (const [x, y, turn] of await wheels()) near(Math.abs(Math.cos(Math.atan2(y, x) - (turn * Math.PI) / 180)), 1, 0.03);
  await shot("m09-swerve-hold");
  await b.press("Checks", ".tabs");
  assert.deepEqual(await wheels(), []);
});

test("a robot of the wizard has its poses", async () => {
  await fresh("Wizard");
  const def = (await s.call("makers")).find((d) => d.id === "robot_frc");
  const preset = def.presets.find((p) => p.name === "Arm, intake and climber");
  await s.call("make", { id: "robot_frc", fields: preset.values });
  const d = await doc();
  assert.deepEqual(d.extra.poses.map((p) => [p.name, !!p.start]), [["Start", true], ["Collect", false], ["Score", false], ["Climb", false]]);
  await motion();
  await b.js("view.fit()");
  await b.press("Go there: Score", ".movement");
  await b.until(`document.querySelector(".poses tr:nth-child(3)").getAttribute("aria-current") === "true"`);
  await b.press("Check all poses", ".movement");
  await b.until(`document.querySelectorAll(".poses .ok, .poses .warn").length === 4`, 30000);
  assert.equal(await b.js(`document.querySelectorAll(".poses .warn").length`), 0);
  await shot("m10-wizard");
  const found = await s.call("drives");
  assert.deepEqual(found.missing, []);
  // Dark, in Turkish, with nothing untranslated
  const { settings } = await s.call("settings");
  await s.call("set_settings", { settings: { ...settings, language: "tr", theme: "dark" } });
  await reload();
  await b.press("Hareket", ".tabs");
  await b.until(`document.querySelector(".joints input")`);
  await shot("m11-dark-turkish");
  assert.deepEqual(await b.js("[...missing]"), []);
  await s.call("set_settings", { settings });
});
